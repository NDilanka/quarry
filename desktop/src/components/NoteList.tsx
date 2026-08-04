/**
 * The virtualized note list.
 *
 * CI gate: 10,000 notes must scroll at under 16ms frame time. Only the rows in
 * the viewport plus overscan are mounted, so row rendering cost is bounded and
 * never proportional to the result set size.
 */
import { useCallback, useRef, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { useVirtualizer } from '@tanstack/react-virtual';
import { chooseVault } from '../api/bindings';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';
import { NoteCard } from './NoteCard';

export function NoteList(): JSX.Element {
  const hits = useNotesStore((s) => s.hits);
  const selected = useNotesStore((s) => s.selected);
  const loading = useNotesStore((s) => s.loading);
  const error = useNotesStore((s) => s.error);
  const selectOnly = useNotesStore((s) => s.selectOnly);
  const toggleSelected = useNotesStore((s) => s.toggleSelected);
  const query = useNotesStore((s) => s.query);
  const [choosing, setChoosing] = useState(false);

  const [dragId, setDragId] = useState<string | null>(null);
  const [overId, setOverId] = useState<string | null>(null);
  const [overPos, setOverPos] = useState<'before' | 'after'>('after');

  const canReorder = query.sort === 'manual';

  const parentRef = useRef<HTMLDivElement>(null);
  const rowVirtualizer = useVirtualizer({
    count: hits.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 96,
    overscan: 8,
  });

  const handleToggle = useCallback(
    (id: string, additive: boolean) => {
      if (additive) toggleSelected(id);
      else selectOnly(id);
    },
    [toggleSelected, selectOnly],
  );

  const handleDragStart = useCallback((id: string) => {
    setDragId(id);
    setOverId(null);
  }, []);

  const handleDragOver = useCallback((id: string, pos: 'before' | 'after') => {
    setOverId(id);
    setOverPos(pos);
  }, []);

  const handleDrop = useCallback(() => {
    if (dragId == null || overId == null || dragId === overId) {
      setDragId(null);
      setOverId(null);
      return;
    }
    const rest = hits.filter((h) => h.id !== dragId);
    const idx = rest.findIndex((h) => h.id === overId);
    if (idx === -1) {
      setDragId(null);
      setOverId(null);
      return;
    }
    const before =
      overPos === 'before' ? (rest[idx - 1]?.id ?? null) : (rest[idx]?.id ?? null);
    const after =
      overPos === 'before' ? (rest[idx]?.id ?? null) : (rest[idx + 1]?.id ?? null);
    void useNotesStore.getState().reorder(dragId, before, after);
    setDragId(null);
    setOverId(null);
  }, [dragId, overId, overPos, hits]);

  const noVault = error != null && error.toLowerCase().includes('no vault');

  const handleChooseVault = useCallback(async () => {
    if (choosing) return;
    setChoosing(true);
    try {
      const dir = await open({
        directory: true,
        multiple: false,
        title: 'Choose a folder for your notes',
      });
      if (dir === null) return;
      await chooseVault(dir);
      await useNotesStore.getState().refresh();
    } catch (e) {
      useUiStore.getState().toast(String(e), 'error');
    } finally {
      setChoosing(false);
    }
  }, [choosing]);

  return (
    <div className="flex h-full flex-col">
      {error && (
        <div className="border-b border-border px-3 py-2 text-sm text-danger" role="alert">
          {error}
        </div>
      )}
      {hits.length === 0 && !loading ? (
        noVault ? (
          <div className="flex h-full flex-col items-center justify-center gap-3 px-3 text-center">
            <p className="text-sm text-muted">
              No vault is open. Choose a folder to store your notes.
            </p>
            <button
              type="button"
              className="rounded-md bg-accent px-3 py-1.5 text-xs font-medium text-bg disabled:opacity-60"
              onClick={() => void handleChooseVault()}
              disabled={choosing}
            >
              Choose folder…
            </button>
          </div>
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-1 px-3 text-center">
            <p className="text-sm text-muted">Nothing captured yet</p>
            <p className="text-xs text-muted">
              Press your capture hotkey anywhere to save a selection.
            </p>
          </div>
        )
      ) : (
        <div ref={parentRef} className="h-full min-h-0 overflow-auto">
          <div
            style={{
              height: `${rowVirtualizer.getTotalSize()}px`,
              position: 'relative',
            }}
          >
            {rowVirtualizer.getVirtualItems().map((v) => {
              const hit = hits[v.index];
              if (!hit) return null;
              return (
                <div
                  key={v.key}
                  data-index={v.index}
                  ref={rowVirtualizer.measureElement}
                  style={{
                    position: 'absolute',
                    top: 0,
                    left: 0,
                    width: '100%',
                    transform: `translateY(${v.start}px)`,
                  }}
                >
                  <NoteCard
                    hit={hit}
                    selected={selected.has(hit.id)}
                    onToggleSelect={handleToggle}
                    draggable={canReorder}
                    onDragStart={handleDragStart}
                    onDragOver={handleDragOver}
                    onDrop={handleDrop}
                  />
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
