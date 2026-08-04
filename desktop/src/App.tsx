/**
 * The panel shell. ORCHESTRATOR-OWNED — component agents must NOT edit this
 * file; they implement the components it mounts.
 *
 * Layout is fixed and deliberate:
 *
 *   ┌──────────────────────────┐
 *   │ header (drag region)     │  SearchBar
 *   ├──────────────────────────┤
 *   │ SectionSwitcher · TagBar │
 *   ├──────────────────────────┤
 *   │                          │
 *   │ NoteList (virtualized)   │  the only scrolling region
 *   │                          │
 *   ├──────────────────────────┤
 *   │ Composer                 │  always reachable, never scrolls away
 *   └──────────────────────────┘
 *
 * The composer is pinned to the bottom because the product's core loop is
 * "type the next three prompts while the AI is still generating". It must never
 * require scrolling to reach.
 */

import { useEffect } from 'react';
import { Composer } from './components/Composer';
import { NoteList } from './components/NoteList';
import { SearchBar } from './components/SearchBar';
import { CommandPalette } from './components/CommandPalette';
import { useSettingsStore } from './store/settings';
import { useNotesStore } from './store/notes';
import { useUiStore } from './store/ui';

/**
 * Errors from Rust reach the user here or not at all — the panel has no visible
 * console, and a swallowed error in a capture app reads as "it silently didn't
 * save my note", which is the worst failure this product can have.
 */
function Toaster() {
  const toasts = useUiStore((s) => s.toasts);
  const dismiss = useUiStore((s) => s.dismissToast);
  if (toasts.length === 0) return null;
  return (
    <div className="pointer-events-none absolute inset-x-3 bottom-16 z-50 flex flex-col gap-1.5">
      {toasts.map((t) => (
        <button
          key={t.id}
          type="button"
          onClick={() => dismiss(t.id)}
          className={`pointer-events-auto rounded-md border px-3 py-2 text-left text-xs shadow-lg ${
            t.kind === 'error'
              ? 'border-danger/40 bg-surface text-danger'
              : 'border-border bg-surface text-text'
          }`}
        >
          {t.message}
        </button>
      ))}
    </div>
  );
}

export default function App() {
  const loadSettings = useSettingsStore((s) => s.load);
  const theme = useSettingsStore((s) => s.settings?.theme ?? 'system');
  const refresh = useNotesStore((s) => s.refresh);

  useEffect(() => {
    void loadSettings();
    void refresh();
  }, [loadSettings, refresh]);

  // Theme::System leaves the attribute off so the prefers-color-scheme media
  // query in tailwind.css takes over.
  useEffect(() => {
    const el = document.documentElement;
    if (theme === 'system') el.removeAttribute('data-theme');
    else el.setAttribute('data-theme', theme);
  }, [theme]);

  return (
    <div className="relative flex h-full flex-col bg-bg text-text">
      <header className="drag-region flex items-center gap-2 border-b border-border px-3 py-2">
        <span className="h-2.5 w-2.5 rounded-full bg-accent" aria-hidden />
        <span className="text-xs font-semibold tracking-wide">Quarry</span>
        <div className="no-drag ml-auto w-48">
          <SearchBar />
        </div>
      </header>

      <main className="min-h-0 flex-1">
        <NoteList />
      </main>

      <footer className="border-t border-border">
        <Composer />
      </footer>

      <CommandPalette />
      <Toaster />
    </div>
  );
}
