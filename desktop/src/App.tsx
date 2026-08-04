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
import { SectionSwitcher } from './components/SectionSwitcher';
import { TagBar } from './components/TagBar';
import { SelectionToolbar } from './components/SelectionToolbar';
import { SettingsPanel } from './components/SettingsPanel';
import { ConflictsView } from './components/ConflictsView';
import { PromptButtons } from './components/PromptButtons';
import { useSettingsStore } from './store/settings';
import { useNotesStore } from './store/notes';
import { useUiStore } from './store/ui';
import { useTrayActions } from './hooks/useTrayActions';
import { useReminders } from './hooks/useReminders';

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

  // Tray menu items and the quick-capture hotkey arrive as `tray-action`
  // events; without this the tray is decorative.
  useTrayActions();

  // Deliberately dumb: fires a note's own `remind` timestamp, nothing inferred.
  // Notification permission is requested lazily, only when one is actually due.
  useReminders();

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
        <div className="no-drag ml-auto w-44">
          <SearchBar />
        </div>
        <button
          type="button"
          onClick={() => useUiStore.getState().openSettings()}
          title="Settings"
          aria-label="Settings"
          className="no-drag rounded p-1 text-muted hover:bg-surface-hover hover:text-text"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.6 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9c.2.6.74 1 1.38 1H21a2 2 0 1 1 0 4h-.09c-.64 0-1.18.4-1.51 1z" />
          </svg>
        </button>
      </header>

      <div className="border-b border-border">
        <SectionSwitcher />
        <TagBar />
      </div>

      <ConflictsView />
      <PromptButtons />

      <main className="min-h-0 flex-1">
        <NoteList />
      </main>

      <SelectionToolbar />

      <footer className="border-t border-border">
        <Composer />
      </footer>

      <CommandPalette />
      <SettingsPanel />
      <Toaster />
    </div>
  );
}
