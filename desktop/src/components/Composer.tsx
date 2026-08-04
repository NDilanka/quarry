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

  useEffect(() => {
    viewRef.current?.focus();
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
    <div className="border-border bg-surface border-t">
      <div ref={hostRef} />
      <div className="text-muted text-xs px-2 pb-1">{modifier}+Enter to save</div>
    </div>
  );
}
