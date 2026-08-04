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
        // Every colour here comes from a theme token so the editor follows
        // light/dark with the rest of the app.
        //
        // The caret rules are NOT cosmetic. CodeMirror's base theme assumes a
        // light background and sets `caret-color: black`; on the dark surface
        // that is black-on-near-black, so the editor looks dead even when it
        // has focus and is accepting input. Combined with a collapsed height
        // that reads as "there is no input field at all".
        //
        // The height is set on BOTH `&` (.cm-editor) and `.cm-content`. A
        // min-height on the content alone only guarantees the content box; the
        // editor and scroller around it are free to size themselves from the
        // document, so the field can still collapse. The visible box — border,
        // background, rounding — lives on the host element in Composer.tsx.
        EditorView.theme({
          '&': {
            fontSize: '13px',
            color: 'var(--q-text)',
            backgroundColor: 'transparent',
            minHeight: '70px',
          },
          // CM6 draws its own focus ring; the container shows focus instead.
          '&.cm-focused': { outline: 'none' },
          '.cm-content': {
            fontFamily: 'var(--q-font-sans)',
            padding: '10px 12px',
            // Without a min-height an empty document is a ~20px sliver that is
            // near-impossible to click.
            minHeight: '70px',
            caretColor: 'var(--q-accent)',
          },
          '.cm-scroller': {
            overflow: 'auto',
            // Fills the editor's min-height, so a click in the empty space
            // below the first line still lands on the content and moves the
            // caret instead of hitting dead space.
            flexGrow: 1,
            // Grows with the text, then scrolls rather than pushing the note
            // list off the top of a 760px panel.
            maxHeight: '180px',
            lineHeight: '1.55',
          },
          '.cm-cursor, .cm-dropCursor': {
            borderLeftColor: 'var(--q-accent)',
            borderLeftWidth: '2px',
          },
          '.cm-placeholder': { color: 'var(--q-text-muted)' },
          '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
            { backgroundColor: 'var(--q-surface-hover)' },
          '.cm-line': { padding: '0' },
        }),
      ],
    }),
  });
  view = result;
  return result;
}
