/**
 * The panel shell. ORCHESTRATOR-OWNED — component agents must NOT edit this
 * file; they implement the components it mounts.
 *
 * Layout is fixed and deliberate:
 *
 *   ┌──────────────────────────┐
 *   │ search · overflow menu   │  drag region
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
import { SettingsPanel } from './components/SettingsPanel';
import { ConflictsView } from './components/ConflictsView';
import { OverflowMenu } from './components/OverflowMenu';
import { Toaster } from './components/Toast';
import { useSettingsStore } from './store/settings';
import { useNotesStore } from './store/notes';
import { useTrayActions } from './hooks/useTrayActions';
import { useReminders } from './hooks/useReminders';
import { getAccentColor } from './api/bindings';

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

  // The app follows the OS accent colour — it drives the selection ring, the
  // checked circle, the focus ring and the caret. The token is stored as an RGB
  // triplet so Tailwind opacity modifiers keep working.
  useEffect(() => {
    void getAccentColor()
      .then((hex) => {
        const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
        if (!m) return;
        const rgb = `${parseInt(m[1]!, 16)} ${parseInt(m[2]!, 16)} ${parseInt(m[3]!, 16)}`;
        document.documentElement.style.setProperty('--q-accent-rgb', rgb);
      })
      .catch(() => {
        /* the stylesheet fallback already covers this */
      });
  }, []);

  return (
    // The OS window is transparent with no decorations, so the panel's rounded
    // corners, fill and drop shadow are all drawn in CSS. overflow-hidden is
    // required or the note list's square corners punch through the 32px radius.
    // overflow-hidden alone is not sufficient on WebView2: a GPU-composited
    // child (the virtualized list) can escape border-radius clipping and paint
    // square corners anyway. clip-path rounds the same shape at the composite
    // level, which composited children cannot escape. Both stay: radius paints
    // the fill, clip-path guarantees the cutout.
    // The panel is fully opaque because with no acrylic backdrop, transparency
    // shows the raw desktop, making windows behind legible and distracting.
    <div
      className="relative flex h-full flex-col overflow-hidden rounded-panel bg-panel shadow-panel"
      style={{ clipPath: 'inset(0 round 32px)' }}
    >
      <div className="drag-region flex items-center gap-2 px-[14px] pb-[13px] pt-[14px]">
        <div className="no-drag min-w-0 flex-1">
          <SearchBar />
        </div>
        <div className="no-drag">
          <OverflowMenu />
        </div>
      </div>

      <ConflictsView />

      <main className="min-h-0 flex-1">
        <NoteList />
      </main>

      <div className="px-[14px] pb-[14px]">
        <Composer />
      </div>

      <CommandPalette />
      <SettingsPanel />
      <Toaster />
    </div>
  );
}
