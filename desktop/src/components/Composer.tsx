/**
 * The bottom composer.
 *
 * CodeMirror 6, never a rich-text editor: pasting "## Foo" must insert those
 * literal characters. With CM6's text document model that is free.
 *
 * Attachments follow the reference design: images land as pending thumbnail
 * chips inside the box (via paste, the "+" picker, or drag-drop), each attach
 * pops an "Image attached" confirmation, and submit persists them with the
 * note. While a drag hovers the box it switches to the dashed "Drop to
 * attach" state.
 */
import { useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { EditorView } from '@codemirror/view';
import { createComposerEditor } from '../editor/codemirror';
import { hasImageItem } from '../editor/imagePaste';
import { putAttachment } from '../api/bindings';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

/** One queued attachment chip: vault-relative path + object URL preview. */
interface PendingChip {
  relPath: string;
  url: string;
}

export function Composer(): JSX.Element {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  // The editor closure is created once; refs keep the submit path current.
  const pendingRef = useRef<PendingChip[]>([]);
  const [pending, setPending] = useState<PendingChip[]>([]);
  const [dragOver, setDragOver] = useState(false);

  const setBoth = (next: PendingChip[]) => {
    pendingRef.current = next;
    setPending(next);
  };

  /** Store bytes, queue a chip, confirm with a toast. */
  const addAttachment = async (bytes: Uint8Array, ext: string) => {
    try {
      const relPath = await putAttachment(bytes, ext);
      const mime = ext === 'jpg' ? 'image/jpeg' : `image/${ext}`;
      const url = URL.createObjectURL(
        new Blob([new Uint8Array(bytes)], { type: mime }),
      );
      setBoth([...pendingRef.current, { relPath, url }]);
      useUiStore.getState().toast('Image attached', 'info');
    } catch (e) {
      useUiStore.getState().toast(String(e), 'error');
    }
  };

  const bytesFromFile = async (file: File): Promise<[Uint8Array, string]> => {
    const buf = await file.arrayBuffer();
    let ext = (file.name.split('.').pop() ?? file.type.split('/')[1] ?? 'png').toLowerCase();
    if (ext === 'jpeg') ext = 'jpg';
    return [new Uint8Array(buf), ext];
  };

  useEffect(() => {
    if (!hostRef.current) return;
    const view = createComposerEditor({
      parent: hostRef.current,
      onSubmit: (text: string) => {
        const chips = pendingRef.current;
        if (text.trim() === '' && chips.length === 0) return;
        void useNotesStore.getState().create(text, chips.map((c) => c.relPath));
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '' } });
        setBoth([]);
        view.focus();
      },
      onEscape: () => {
        if (view.state.doc.length > 0 || pendingRef.current.length > 0) {
          view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '' } });
          setBoth([]);
        } else {
          view.contentDOM.blur();
        }
      },
    });
    viewRef.current = view;

    // Paste an image -> queued chip (not inline markdown like before).
    const onPaste = (e: ClipboardEvent) => {
      if (!hasImageItem(e)) return;
      e.preventDefault();
      const items = e.clipboardData?.items ?? [];
      for (const it of items) {
        if (it.kind !== 'file' || !it.type.startsWith('image/')) continue;
        const file = it.getAsFile();
        if (!file) continue;
        void (async () => {
          const [bytes, ext] = await bytesFromFile(file);
          await addAttachment(bytes, ext);
        })();
        break;
      }
    };
    view.dom.addEventListener('paste', onPaste);
    return () => {
      view.dom.removeEventListener('paste', onPaste);
      view.destroy();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Focus on first mount. `onFocusChanged` only fires on a focus TRANSITION, so
  // when the window already had focus as the panel mounted it never fires and
  // the caret never lands anywhere. The rAF retry covers the first frame, where
  // the host is still being laid out and CM can lose the focus call.
  useEffect(() => {
    viewRef.current?.focus();
    const raf = requestAnimationFrame(() => viewRef.current?.focus());
    return () => cancelAnimationFrame(raf);
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void getCurrentWindow()
      .onFocusChanged(({ payload: focused }) => {
        if (focused) viewRef.current?.focus();
      })
      .then((un) => {
        if (disposed) un();
        else unlisten = un;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    // Clicking anywhere in the composer focuses the editor. Without this the
    // only hit target is the text itself, and an empty document is a thin
    // strip — the user has to hunt for a caret that is not there yet.
    <div className="cursor-text px-3">
      {/*
        The box, not the text, is what tells a first-time user "type here". The
        host div carries the field affordance itself — its own background one
        step off the surrounding panel, a real border, and a min-height —
        because a transparent, borderless editor sitting on the panel is
        invisible no matter how tall it is.
      */}
      <div
        ref={hostRef}
        className={`relative min-h-[64px] w-full rounded-composer border bg-field ${
          dragOver
            ? 'border-accent border-dashed ring-2 ring-accent/50'
            : 'border-field focus-within:ring-2 focus-within:ring-accent/50'
        }`}
        style={{
          paddingLeft: '34px',
          paddingRight: '12px',
          paddingTop: '12px',
          paddingBottom: '8px',
        }}
        onDragOver={(e) => {
          e.preventDefault();
          setDragOver(true);
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragOver(false);
          for (const file of Array.from(e.dataTransfer.files)) {
            if (!file.type.startsWith('image/')) continue;
            void (async () => {
              const [bytes, ext] = await bytesFromFile(file);
              await addAttachment(bytes, ext);
            })();
          }
        }}
      >
        {/* Leading "+" button: opens the file picker (reference layout). */}
        <button
          type="button"
          aria-label="Attach an image"
          title="Attach an image"
          onClick={() => fileRef.current?.click()}
          className="absolute flex items-center justify-center rounded-full border border-check text-secondary hover:text-text hover:border-accent"
          style={{ left: '8px', top: '8px', width: '16px', height: '16px' }}
        >
          <svg viewBox="0 0 16 16" className="h-2.5 w-2.5" aria-hidden="true">
            <path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
          </svg>
        </button>
        <input
          ref={fileRef}
          type="file"
          accept="image/*"
          multiple
          className="hidden"
          onChange={(e) => {
            for (const file of Array.from(e.target.files ?? [])) {
              void (async () => {
                const [bytes, ext] = await bytesFromFile(file);
                await addAttachment(bytes, ext);
              })();
            }
            e.target.value = '';
          }}
        />

        {/* Pending attachment chips, above the text line. */}
        {pending.length > 0 && (
          <div className="mb-1.5 flex flex-wrap gap-1.5">
            {pending.map((chip) => (
              <span key={chip.relPath} className="relative block">
                <img
                  src={chip.url}
                  alt=""
                  className="block h-11 w-14 rounded-md object-cover"
                  draggable={false}
                />
                <button
                  type="button"
                  aria-label="Remove attachment"
                  onClick={() =>
                    setBoth(pendingRef.current.filter((c) => c.relPath !== chip.relPath))
                  }
                  className="absolute -right-1 -top-1 flex h-3.5 w-3.5 items-center justify-center rounded-full bg-panel text-[9px] leading-none text-secondary"
                >
                  ×
                </button>
              </span>
            ))}
          </div>
        )}

        {/* Drag-over affordance from the reference shot. */}
        {dragOver && (
          <div className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 text-center">
            <span className="inline-flex items-center gap-1 rounded-full bg-panel px-2 py-0.5 text-meta text-secondary">
              Drop to attach
            </span>
          </div>
        )}
      </div>
    </div>
  );
}
