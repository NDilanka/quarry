/**
 * F7. Stream-Deck-style grid of reusable prompts.
 *
 * Any note with `pinned_action: true` in its frontmatter appears here. One
 * click copies it, so a prompt you use daily costs one keystroke instead of a
 * search. Supports {{variable}} placeholders.
 */
import { useEffect, useState } from 'react';
import { getNote, searchNotes } from '../api/bindings';
import type { SearchHit } from '../api/types';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

const PLACEHOLDER_RE = /\{\{(\w+)\}\}/g;

/** First line of the snippet, capped at ~28 chars so buttons stay compact. */
function labelFor(snippet: string): string {
  const line = snippet.split('\n')[0] ?? '';
  return line.length > 28 ? `${line.slice(0, 28)}…` : line;
}

async function copyPrompt(hit: SearchHit): Promise<void> {
  // `snippet` is truncated to ~400 chars; copying it would be a silent data
  // bug, so always fetch the full body.
  const note = await getNote(hit.id);
  const names = [...note.body.matchAll(PLACEHOLDER_RE)]
    .map((m) => m[1])
    .filter((n): n is string => n !== undefined);
  const unique = [...new Set(names)];

  if (unique.length > 0) {
    const values: Record<string, string> = {};
    for (const name of unique) {
      const value = window.prompt(`Value for ${name}`);
      if (value === null) return;
      values[name] = value;
    }
    let body = note.body;
    for (const [name, value] of Object.entries(values)) {
      body = body.replaceAll(`{{${name}}}`, value);
    }
    await navigator.clipboard.writeText(body);
  } else {
    await navigator.clipboard.writeText(note.body);
  }
  useUiStore.getState().toast('Copied');
}

export function PromptButtons(): JSX.Element | null {
  const hits = useNotesStore((s) => s.hits);
  const [prompts, setPrompts] = useState<SearchHit[]>([]);

  useEffect(() => {
    let cancelled = false;
    searchNotes({ kind: 'prompt', sort: 'manual', limit: 12, tags: [] })
      .then((result) => {
        if (!cancelled) setPrompts(result);
      })
      .catch(() => {
        // A failing prompt grid must not nag on every refresh.
        if (!cancelled) setPrompts([]);
      });
    return () => {
      cancelled = true;
    };
  }, [hits]);

  if (prompts.length === 0) return null;

  const onCopy = (hit: SearchHit) => {
    copyPrompt(hit).catch((e) => {
      useUiStore.getState().toast(String(e), 'error');
    });
  };

  return (
    <div className="flex items-center gap-1 overflow-x-auto border-b border-border px-2 py-1.5">
      {prompts.map((hit) => (
        <button
          key={hit.id}
          type="button"
          onClick={() => onCopy(hit)}
          title={hit.snippet}
          className="shrink-0 whitespace-nowrap rounded bg-surface-hover px-2 py-1 text-xs text-text hover:bg-accent hover:text-bg"
        >
          {labelFor(hit.snippet)}
        </button>
      ))}
    </div>
  );
}
