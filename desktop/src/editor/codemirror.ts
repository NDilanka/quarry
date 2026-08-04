/**
 * CodeMirror 6 setup for the composer.
 *
 * The document model IS the markdown string, so file round-trips are
 * byte-identical and markdown paste is literal by construction.
 */
import { EditorView, keymap, placeholder } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { markdown } from '@codemirror/lang-markdown';

export interface ComposerEditorOptions {
  parent: HTMLElement;
  initialDoc?: string;
  onSubmit: (text: string) => void;
  onEscape: () => void;
}

export function createComposerEditor(opts: ComposerEditorOptions): EditorView {
  let view: EditorView | null = null;
  const result = new EditorView({
    parent: opts.parent,
    state: EditorState.create({
      doc: opts.initialDoc ?? '',
      extensions: [
        history(),
        markdown(),
        placeholder('Capture a thought, or type your next prompt...'),
        EditorView.lineWrapping,
        keymap.of([
          {
            key: 'Mod-Enter',
            run: () => {
              opts.onSubmit(view!.state.doc.toString());
              return true;
            },
          },
          {
            key: 'Escape',
            run: () => {
              opts.onEscape();
              return true;
            },
          },
          ...historyKeymap,
          ...defaultKeymap,
        ]),
        EditorView.theme({
          '&': { fontSize: '13px' },
          '.cm-content': { fontFamily: 'var(--q-font-sans)' },
        }),
      ],
    }),
  });
  view = result;
  return result;
}
