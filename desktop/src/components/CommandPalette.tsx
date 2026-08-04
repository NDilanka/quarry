import { useEffect, useMemo, useRef, useState } from 'react';
import { useNotesStore } from '../store/notes';
import { useSettingsStore } from '../store/settings';
import { useUiStore } from '../store/ui';

interface PaletteCommand {
  id: string;
  label: string;
  run: () => void;
}

export function CommandPalette(): JSX.Element | null {
  const open = useUiStore((s) => s.paletteOpen);
  const sections = useNotesStore((s) => s.sections);
  const selectedCount = useNotesStore((s) => s.selected.size);
  const savedViews = useUiStore((s) => s.savedViews);
  const [filter, setFilter] = useState('');
  const [highlight, setHighlight] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const commands = useMemo<PaletteCommand[]>(() => {
    const cmds: PaletteCommand[] = sections.map(([name]) => ({
      id: `section-${name}`,
      label: `Switch to ${name}`,
      run: () => {
        void useSettingsStore.getState().patch('active_section', name);
        useUiStore.getState().closePalette();
      },
    }));

    if (selectedCount >= 2) {
      cmds.push({
        id: 'merge',
        label: 'Merge selected',
        run: () => {
          void useNotesStore.getState().mergeSelected();
        },
      });
    }

    if (selectedCount > 0) {
      cmds.push({
        id: 'copy-list',
        label: 'Copy selected as numbered list',
        run: () => {
          void (async () => {
            const text = await useNotesStore.getState().copySelectedAsList();
            if (text === '') return;
            await navigator.clipboard.writeText(text);
            useUiStore.getState().toast(`Copied ${selectedCount} items`);
            useUiStore.getState().closePalette();
          })();
        },
      });

      cmds.push({
        id: 'clear-selection',
        label: 'Clear selection',
        run: () => useNotesStore.getState().clearSelected(),
      });
    }

    for (const view of savedViews) {
      cmds.push({
        id: `view-${view.id}`,
        label: `View: ${view.name}`,
        run: () => {
          void useNotesStore.getState().setQuery(view.query);
          useUiStore.getState().closePalette();
        },
      });
    }

    cmds.push({
      id: 'save-view',
      label: 'Save current view…',
      run: () => {
        const name = window.prompt('Name this view');
        if (name === null || name.trim() === '') return;
        const trimmed = name.trim();
        useUiStore.getState().saveView(trimmed, useNotesStore.getState().query);
        useUiStore.getState().toast(`Saved "${trimmed}"`);
      },
    });

    for (const view of savedViews) {
      cmds.push({
        id: `delete-view-${view.id}`,
        label: `Delete view: ${view.name}`,
        run: () => {
          useUiStore.getState().deleteView(view.id);
          useUiStore.getState().toast('Deleted');
        },
      });
    }

    return cmds;
  }, [sections, selectedCount, savedViews]);

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (q === '') return commands;
    return commands.filter((c) => c.label.toLowerCase().includes(q));
  }, [commands, filter]);

  useEffect(() => {
    setHighlight(0);
  }, [filter]);

  useEffect(() => {
    if (highlight >= filtered.length) {
      setHighlight(Math.max(0, filtered.length - 1));
    }
  }, [filtered, highlight]);

  useEffect(() => {
    if (!open) return;
    setFilter('');
    setHighlight(0);
    const id = window.setTimeout(() => inputRef.current?.focus(), 0);
    return () => window.clearTimeout(id);
  }, [open]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === 'k' && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        useUiStore.getState().togglePalette();
        return;
      }
      if (e.key === 'Escape') {
        useUiStore.getState().closePalette();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  if (!open) return null;

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setHighlight((h) => (filtered.length === 0 ? 0 : Math.min(h + 1, filtered.length - 1)));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setHighlight((h) => Math.max(h - 1, 0));
    } else if (e.key === 'Enter') {
      const cmd = filtered[highlight];
      if (cmd) cmd.run();
    }
  };

  return (
    <div
      className="bg-bg/70 fixed inset-0 z-50 flex items-start justify-center pt-24"
      onClick={(e) => {
        if (e.target === e.currentTarget) useUiStore.getState().closePalette();
      }}
    >
      <div className="bg-surface border-border w-full max-w-md overflow-hidden rounded-lg border shadow-lg">
        <div className="border-border border-b px-3 py-2">
          <input
            ref={inputRef}
            type="text"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            onKeyDown={onInputKeyDown}
            placeholder="Type a command"
            className="bg-bg text-text w-full rounded px-2 py-1.5 text-sm outline-none"
          />
        </div>
        <ul className="max-h-80 overflow-y-auto py-1">
          {filtered.map((cmd, i) => (
            <li key={cmd.id}>
              <button
                type="button"
                onClick={cmd.run}
                onMouseEnter={() => setHighlight(i)}
                className={`block w-full px-3 py-1.5 text-left text-sm hover:bg-surface-hover ${
                  i === highlight ? 'bg-surface-hover text-text' : 'text-muted'
                }`}
              >
                {cmd.label}
              </button>
            </li>
          ))}
          {filtered.length === 0 && (
            <li className="text-muted px-3 py-1.5 text-sm">No matching commands</li>
          )}
        </ul>
      </div>
    </div>
  );
}
