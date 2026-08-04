/**
 * The bottom composer.
 *
 * CodeMirror 6, never a rich-text editor: pasting "## Foo" must insert those
 * literal characters. With CM6's text document model that is free.
 */
import { useEffect, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { EditorView } from '@codemirror/view';
import { createComposerEditor } from '../editor/codemirror';
import { handleImagePaste, hasImageItem } from '../editor/imagePaste';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

export function Composer(): JSX.Element {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);

  useEffect(() => {
    if (!hostRef.current) return;
    const view = createComposerEditor({
      parent: hostRef.current,
      onSubmit: (text: string) => {
        if (text.trim() === '') return;
        void useNotesStore.getState().create(text);
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '' } });
        view.focus();
      },
      onEscape: () => {
        if (view.state.doc.length > 0) {
          view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '' } });
        } else {
          view.contentDOM.blur();
        }
      },
    });
    viewRef.current = view;
    const onPaste = (e: ClipboardEvent) => {
      if (!hasImageItem(e)) return;
      e.preventDefault();
      void (async () => {
        try {
          const res = await handleImagePaste(e);
          if (res) {
            view.dispatch(view.state.replaceSelection(res.markdown));
            view.focus();
          }
        } catch (err) {
          useUiStore.getState().toast(String(err), 'error');
        }
      })();
    };
    view.dom.addEventListener('paste', onPaste);
    return () => {
      view.dom.removeEventListener('paste', onPaste);
      view.destroy();
    };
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

  const modifier = navigator.platform.toLowerCase().includes('mac') ? 'Cmd' : 'Ctrl';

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
        className="relative bg-field border-field focus-within:ring-2 focus-within:ring-accent/50 min-h-[64px] w-full rounded-composer border"
        style={{
          paddingLeft: '34px',
          paddingRight: '12px',
          paddingTop: '12px',
          paddingBottom: '8px',
        }}
      >
        {/* Leading circle: 16px diameter, 1.5px stroke, positioned at x=12 y=10 */}
        <div
          className="absolute border border-check rounded-full"
          style={{
            left: '12px',
            top: '10px',
            width: '16px',
            height: '16px',
            borderWidth: '1.5px',
          }}
        />
      </div>
      <div className="text-meta text-secondary mt-1.5 flex items-center justify-between text-xs">
        <span>{modifier}+Enter to save</span>
        <span className="opacity-70">Esc to clear</span>
      </div>
    </div>
  );
}
