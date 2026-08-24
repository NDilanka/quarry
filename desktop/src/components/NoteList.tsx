/**
 * The virtualized note list.
 *
 * CI gate: 10,000 notes must scroll at under 16ms frame time. Only the rows in
 * the viewport plus overscan are mounted, so row rendering cost is bounded and
 * never proportional to the result set size.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent as ReactKeyboardEvent, MouseEvent as ReactMouseEvent } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { useVirtualizer } from '@tanstack/react-virtual';
import { chooseVault, getNote, openDeeplink } from '../api/bindings';
import type { SearchHit } from '../api/types';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';
import { ContextMenu, type ContextMenuItem } from './ContextMenu';
import { NoteCard } from './NoteCard';

type Row =
  | { kind: 'header'; section: string }
  | { kind: 'note'; hit: SearchHit };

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

  const [focusedIndex, setFocusedIndex] = useState(0);
  const [listHasFocus, setListHasFocus] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editBody, setEditBody] = useState('');

  // Context menu state
  const [contextMenuOpen, setContextMenuOpen] = useState(false);
  const [contextMenuPos, setContextMenuPos] = useState({ x: 0, y: 0 });
  const [contextMenuHit, setContextMenuHit] = useState<SearchHit | null>(null);

  const canReorder = query.sort === 'manual';

  const parentRef = useRef<HTMLDivElement>(null);

  // Build flattened row array: insert header rows before section boundaries
  const rows = useMemo(() => {
    if (hits.length === 0) return [];
    const result: Row[] = [];
    let lastSection: string | null = null;
    for (const hit of hits) {
      if (hit.section !== lastSection) {
        result.push({ kind: 'header', section: hit.section });
        lastSection = hit.section;
      }
      result.push({ kind: 'note', hit });
    }
    return result;
  }, [hits]);

  // Map a focused note index to its row index for virtualization
  const getRowIndexForHitIndex = useCallback(
    (hitIndex: number): number => {
      let noteCount = 0;
      for (let i = 0; i < rows.length; i++) {
        if (rows[i]?.kind === 'note') {
          if (noteCount === hitIndex) return i;
          noteCount++;
        }
      }
      return rows.length - 1;
    },
    [rows],
  );

  const rowVirtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: (index) => {
      const row = rows[index];
      return row?.kind === 'header' ? 48 : 96;
    },
    overscan: 8,
  });

  useEffect(() => {
    setFocusedIndex(0);
    if (editingId != null && !hits.some((h) => h.id === editingId)) {
      setEditingId(null);
      setEditBody('');
    }
  }, [hits, editingId]);

  // Auto-scroll to the newest note after a save. Manual sort puts new notes
  // at the END of the list (highest ord), so scroll to that row via the
  // virtualizer — not to the top. The flag is consumed ONLY once the note
  // actually appears in hits: on the first pass refresh() has not landed yet,
  // and burning the flag then would skip the scroll entirely.
  const justCreatedId = useNotesStore((s) => s.justCreatedId);
  useEffect(() => {
    if (justCreatedId == null) return;
    const hitIndex = hits.findIndex((h) => h.id === justCreatedId);
    if (hitIndex < 0) return;
    setFocusedIndex(hitIndex);
    rowVirtualizer.scrollToIndex(getRowIndexForHitIndex(hitIndex), { align: 'center' });
    useNotesStore.setState({ justCreatedId: null });
  }, [justCreatedId, hits, getRowIndexForHitIndex, rowVirtualizer]);

  const beginEdit = useCallback(async (id: string) => {
    try {
      const note = await getNote(id);
      setEditBody(note.body);
      setEditingId(id);
    } catch (e) {
      useUiStore.getState().toast(String(e), 'error');
    }
  }, []);

  const commitEdit = useCallback(
    (id: string, body: string) => {
      const previous = editBody;
      setEditingId(null);
      setEditBody('');
      if (previous === body) return;
      void useNotesStore.getState().updateBody(id, body);
    },
    [editBody],
  );

  const cancelEdit = useCallback(() => {
    setEditingId(null);
    setEditBody('');
    parentRef.current?.focus();
  }, []);

  const handleContextMenu = useCallback(
    (e: ReactMouseEvent<HTMLDivElement>, hit: SearchHit) => {
      e.preventDefault();
      // If the clicked note is not selected, select only that note
      if (!selected.has(hit.id)) {
        selectOnly(hit.id);
      }
      setContextMenuHit(hit);
      setContextMenuPos({ x: e.clientX, y: e.clientY });
      setContextMenuOpen(true);
    },
    [selected, selectOnly],
  );

  const handleContextMenuClose = useCallback(() => {
    setContextMenuOpen(false);
    setContextMenuHit(null);
  }, []);

  // Build context menu groups
  const contextMenuGroups = useMemo(() => {
    if (!contextMenuHit) return [];

    const groups: ContextMenuItem[][] = [];
    const notesStore = useNotesStore.getState();
    const uiStore = useUiStore.getState();

    // Group 1: Copy actions
    groups.push([
      {
        label: 'Copy',
        shortcut: 'Ctrl C',
        onSelect: async () => {
          try {
            const text = await notesStore.copySelectedAsList();
            await navigator.clipboard.writeText(text);
            uiStore.toast('Copied', 'info');
          } catch (e) {
            uiStore.toast(String(e), 'error');
          }
        },
      },
      {
        label: 'Copy as List',
        shortcut: 'Ctrl Shift C',
        onSelect: async () => {
          try {
            const text = await notesStore.copySelectedAsList();
            await navigator.clipboard.writeText(text);
            uiStore.toast('Copied as List', 'info');
          } catch (e) {
            uiStore.toast(String(e), 'error');
          }
        },
      },
    ]);

    // Group 2: Status and expand
    groups.push([
      {
        label: contextMenuHit.done ? 'Mark as Not Done' : 'Mark as Done',
        shortcut: 'Space',
        onSelect: () => {
          void notesStore.setDone(contextMenuHit.id, !contextMenuHit.done);
        },
      },
      {
        label: 'Expand',
        disabled: true,
      },
    ]);

    // Group 3: Edit and merge
    groups.push([
      {
        label: 'Edit',
        shortcut: 'Enter',
        onSelect: () => {
          void beginEdit(contextMenuHit.id);
        },
      },
      {
        label: 'Merge Notes',
        shortcut: 'Ctrl Shift M',
        disabled: notesStore.selected.size < 2,
        onSelect: () => {
          void notesStore.mergeSelected();
        },
      },
    ]);

    // Group 4: Deeplink actions
    groups.push([
      {
        label: 'Send to Claude',
        onSelect: async () => {
          try {
            const text = await notesStore.copySelectedAsList();
            const url = `claude://claude.ai/new?q=${encodeURIComponent(text.slice(0, 14000))}`;
            await openDeeplink(url);
          } catch (e) {
            uiStore.toast(String(e), 'error');
          }
        },
      },
      {
        label: 'Send to Cursor',
        onSelect: async () => {
          try {
            const text = await notesStore.copySelectedAsList();
            const url = `cursor://anysphere.cursor-deeplink/prompt?text=${encodeURIComponent(text)}`;
            await openDeeplink(url);
          } catch (e) {
            uiStore.toast(String(e), 'error');
          }
        },
      },
    ]);

    return groups;
  }, [contextMenuHit, beginEdit]);

  const handleKeyDown = useCallback(
    (e: ReactKeyboardEvent<HTMLDivElement>) => {
      if (document.activeElement?.tagName === 'TEXTAREA') return;
      if (hits.length === 0) return;
      const index = Math.min(Math.max(focusedIndex, 0), hits.length - 1);
      const hit = hits[index];
      if (!hit) return;

      switch (e.code) {
        case 'ArrowDown':
          e.preventDefault();
          setFocusedIndex(Math.min(index + 1, hits.length - 1));
          rowVirtualizer.scrollToIndex(getRowIndexForHitIndex(Math.min(index + 1, hits.length - 1)));
          break;
        case 'ArrowUp':
          e.preventDefault();
          setFocusedIndex(Math.max(index - 1, 0));
          rowVirtualizer.scrollToIndex(getRowIndexForHitIndex(Math.max(index - 1, 0)));
          break;
        case 'Space':
          e.preventDefault();
          void useNotesStore.getState().setDone(hit.id, !hit.done);
          break;
        case 'KeyP':
          e.preventDefault();
          void useNotesStore.getState().setPinned(hit.id, !hit.pinned);
          break;
        case 'KeyE':
        case 'Enter':
          e.preventDefault();
          void beginEdit(hit.id);
          break;
        case 'Delete':
        case 'Backspace':
          e.preventDefault();
          void useNotesStore.getState().archive(hit.id);
          break;
        default:
          break;
      }
    },
    [focusedIndex, hits, rowVirtualizer, beginEdit, getRowIndexForHitIndex],
  );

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
        <div className="text-danger text-meta px-3 py-2" role="alert">
          {error}
        </div>
      )}
      {hits.length === 0 && !loading ? (
        noVault ? (
          <div className="flex h-full flex-col items-center justify-end pb-4 gap-3 px-3 text-center">
            <p className="text-meta text-secondary">
              No vault is open. Choose a folder to store your notes.
            </p>
            <button
              type="button"
              className="bg-accent text-white rounded-card px-3 py-1.5 text-meta font-medium disabled:opacity-60"
              onClick={() => void handleChooseVault()}
              disabled={choosing}
            >
              Choose folder…
            </button>
          </div>
        ) : (
          <div className="flex h-full flex-col items-center justify-end pb-4 gap-1 px-3 text-center">
            <p className="text-title font-semibold text-text">Nothing captured yet</p>
            <p className="text-meta text-secondary">
              Press your capture hotkey anywhere to save a selection.
            </p>
          </div>
        )
      ) : (
        <div
          ref={parentRef}
          tabIndex={0}
          onKeyDown={handleKeyDown}
          onFocus={() => setListHasFocus(true)}
          onBlur={() => setListHasFocus(false)}
          className="h-full min-h-0 overflow-auto outline-none px-[15px]"
        >
          <div
            style={{
              height: `${rowVirtualizer.getTotalSize()}px`,
              position: 'relative',
            }}
          >
            {rowVirtualizer.getVirtualItems().map((v) => {
              const row = rows[v.index];
              if (!row) return null;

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
                  {row.kind === 'header' ? (
                    <div className="flex items-center gap-2.5 px-3 py-4 text-section font-semibold uppercase tracking-section text-secondary">
                      <span className="whitespace-nowrap">{row.section}</span>
                      <div className="h-px flex-1 bg-rule" />
                    </div>
                  ) : (
                    <div
                      className={
                        listHasFocus &&
                        focusedIndex < hits.length &&
                        hits[focusedIndex]?.id === row.hit.id
                          ? 'ring-1 ring-accent pb-3'
                          : 'pb-3'
                      }
                    >
                      <NoteCard
                        hit={row.hit}
                        selected={selected.has(row.hit.id)}
                        onToggleSelect={handleToggle}
                        draggable={canReorder}
                        onDragStart={handleDragStart}
                        onDragOver={handleDragOver}
                        onDrop={handleDrop}
                        editing={editingId === row.hit.id}
                        editInitial={editingId === row.hit.id ? editBody : undefined}
                        onBeginEdit={beginEdit}
                        onCommitEdit={commitEdit}
                        onCancelEdit={cancelEdit}
                        onContextMenu={(e) => handleContextMenu(e, row.hit)}
                      />
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      {contextMenuOpen && (
        <ContextMenu
          x={contextMenuPos.x}
          y={contextMenuPos.y}
          groups={contextMenuGroups}
          onClose={handleContextMenuClose}
        />
      )}
    </div>
  );
}
