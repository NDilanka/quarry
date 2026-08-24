/**
 * One capture, rendered as a card. The list virtualizes rows, so this
 * component must stay cheap: no layout reads, no timers, no date library.
 *
 * Geometry from COPPER-THEME.md §3:
 * - Card: 332 px wide, rounded-card (15 px), bg-card (solid — never bg-card/<alpha>),
 *   NO border, NO shadow.
 * - Padding: 12 px left/right (px-3), 8 px top/bottom (py-2).
 * - Circle: Ø16, stroke 1.5 px, at x=12 y=10 from card top-left.
 * - Circle → text gap: text left inset = 34 px from card edge
 *   (12 px padding + 22 px pl to clear the Ø16 circle + 6 px visual gap).
 * - Circle vertically centred on the FIRST LINE of text (text-body 13px/18px:
 *   line centre ≈ 8 + 9 = 17 px; circle centre = 10 + 8 = 18 px, within ±1 px).
 */
import { memo, useRef } from 'react';
import type { DragEvent, KeyboardEvent, MouseEvent } from 'react';
import { useEffect, useState } from 'react';
import { openDeeplink, readAttachment } from '../api/bindings';
import type { SearchHit } from '../api/types';
import { useNotesStore } from '../store/notes';

/** Cache of vault-relative attachment path -> object URL. Survives across
 * cards and refreshes so a thumbnail is fetched from disk only once. */
const thumbCache = new Map<string, string>();

/**
 * One image attachment rendered as a small rounded thumbnail above the note
 * text (reference layout). Bytes come from read_attachment and are turned
 * into an object URL cached for the session.
 */
export function AttachmentThumb({ relPath }: { relPath: string }): JSX.Element {
  const [url, setUrl] = useState<string | null>(thumbCache.get(relPath) ?? null);

  useEffect(() => {
    if (url != null) return;
    let alive = true;
    void readAttachment(relPath)
      .then((bytes) => {
        if (!alive) return;
        const ext = relPath.split('.').pop()?.toLowerCase() ?? 'png';
        const mime = ext === 'jpg' ? 'image/jpeg' : `image/${ext}`;
        const blob = new Blob([new Uint8Array(bytes)], { type: mime });
        const objUrl = URL.createObjectURL(blob);
        thumbCache.set(relPath, objUrl);
        setUrl(objUrl);
      })
      .catch(() => {
        /* missing file: leave the slot empty rather than error-toast */
      });
    return () => {
      alive = false;
    };
  }, [relPath, url]);

  return (
    <span className="block h-11 w-14 overflow-hidden rounded-md bg-panel">
      {url != null && (
        <img src={url} alt="" className="h-full w-full object-cover" draggable={false} />
      )}
    </span>
  );
}

export interface NoteCardProps {
  hit: SearchHit;
  selected: boolean;
  onToggleSelect: (id: string, additive: boolean) => void;
  draggable?: boolean;
  onDragStart?: (id: string) => void;
  onDragOver?: (id: string, position: 'before' | 'after') => void;
  onDrop?: () => void;
  /** Inline edit mode: renders a textarea in place of the snippet. */
  editing?: boolean;
  /** Full body used to seed the editor. NOT hit.snippet — that is truncated. */
  editInitial?: string;
  onBeginEdit?: (id: string) => void;
  onCommitEdit?: (id: string, body: string) => void;
  onCancelEdit?: () => void;
  /** Fired on right-click, with the viewport coordinates of the click. */
  onContextMenu?: (e: MouseEvent<HTMLDivElement>) => void;
}

/** Inline relative time: "now", "2m", "3h", "5d". RFC3339 UTC input. */
function relativeTime(iso: string): string {
  const mins = Math.floor((Date.now() - new Date(iso).getTime()) / 60_000);
  if (mins < 1) return 'now';
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  return `${Math.floor(hours / 24)}d`;
}

export const NoteCard = memo(function NoteCard({
  hit,
  selected,
  onToggleSelect,
  draggable = false,
  onDragStart,
  onDragOver,
  onDrop,
  editing = false,
  editInitial = '',
  onBeginEdit,
  onCommitEdit,
  onCancelEdit,
  onContextMenu,
}: NoteCardProps): JSX.Element {
  const [dropPos, setDropPos] = useState<'before' | 'after' | null>(null);
  const [value, setValue] = useState(editInitial);
  const cancelled = useRef(false);

  useEffect(() => {
    if (editing) {
      cancelled.current = false;
      setValue(editInitial);
    }
  }, [editing, editInitial]);

  const commitEdit = () => {
    if (cancelled.current) return;
    cancelled.current = true;
    onCommitEdit?.(hit.id, value);
  };

  const cancelEdit = () => {
    cancelled.current = true;
    onCancelEdit?.();
  };

  const handleEditorKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      cancelEdit();
    } else if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      commitEdit();
    }
  };

  const onClick = (e: MouseEvent<HTMLDivElement>) => {
    onToggleSelect(hit.id, e.ctrlKey || e.metaKey);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      onClick(e as unknown as MouseEvent<HTMLDivElement>);
    } else if (e.key === ' ') {
      e.preventDefault();
      void useNotesStore.getState().setDone(hit.id, !hit.done);
    }
  };

  const handleDoubleClick = () => onBeginEdit?.(hit.id);

  const handleDragStart = (e: DragEvent<HTMLDivElement>) => {
    e.dataTransfer.effectAllowed = 'move';
    onDragStart?.(hit.id);
  };

  const handleDragOver = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (!onDragOver) return;
    const r = e.currentTarget.getBoundingClientRect();
    const pos = e.clientY < r.top + r.height / 2 ? 'before' : 'after';
    setDropPos(pos);
    onDragOver(hit.id, pos);
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDropPos(null);
    onDrop?.();
  };

  const handleDragLeave = (e: DragEvent<HTMLDivElement>) => {
    if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
    setDropPos(null);
  };

  const handleOpenSource = (e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (!hit.source.url) return;
    void openDeeplink(hit.source.url);
  };

  const handleContextMenu = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    onContextMenu?.(e);
  };

  const baseStyles = [
    'relative block w-full rounded-card bg-card px-3 py-2 text-left transition-colors',
    'hover:bg-card-hover',
    selected ? 'ring-2 ring-accent' : '',
  ].join(' ');

  if (editing) {
    return (
      <div className={baseStyles}>
        <textarea
          value={value}
          autoFocus
          rows={Math.max(3, value.split('\n').length)}
          onChange={(e) => {
            cancelled.current = false;
            setValue(e.target.value);
          }}
          onKeyDown={handleEditorKeyDown}
          onBlur={commitEdit}
          className="w-full resize-none rounded-card bg-field text-text text-body outline-none p-2 ring-2 ring-accent/50"
        />
      </div>
    );
  }

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onClick}
      onKeyDown={handleKeyDown}
      onDoubleClick={handleDoubleClick}
      onContextMenu={handleContextMenu}
      aria-pressed={selected}
      draggable={draggable}
      onDragStart={draggable ? handleDragStart : undefined}
      onDragOver={draggable ? handleDragOver : undefined}
      onDragLeave={draggable ? handleDragLeave : undefined}
      onDrop={draggable ? handleDrop : undefined}
      className={baseStyles}
    >
      {/* Drop-position indicator — before (replacing border-t-2) */}
      {dropPos === 'before' && (
        <div className="absolute left-0 right-0 top-0 h-0.5 bg-accent" />
      )}

      {/* Drop-position indicator — after (replacing border-b-2) */}
      {dropPos === 'after' && (
        <div className="absolute left-0 right-0 bottom-0 h-0.5 bg-accent" />
      )}

      {/* Pinned indicator — accent dot replacing the old left border */}
      {hit.pinned && (
        <div className="absolute right-3 top-2 h-1.5 w-1.5 rounded-full bg-accent" />
      )}

      {/* Done-toggle circle: Ø16, stroke 1.5px, at x=12 y=10 from card top-left */}
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          void useNotesStore.getState().setDone(hit.id, !hit.done);
        }}
        aria-label={hit.done ? 'Mark as not done' : 'Mark as done'}
        aria-pressed={hit.done}
        className={[
          'absolute left-[12px] top-[10px] flex h-4 w-4 items-center justify-center rounded-full border-[1.5px]',
          hit.done ? 'border-accent bg-accent' : 'border-check',
        ].join(' ')}
      >
        {hit.done && (
          <svg
            viewBox="0 0 16 16"
            className="h-3 w-3"
            aria-hidden="true"
          >
            <path
              d="M3 8l3.5 3.5L13 5"
              stroke="white"
              strokeWidth={3}
              strokeLinecap="round"
              strokeLinejoin="round"
              fill="none"
            />
          </svg>
        )}
      </button>

      {/* Content area — text left inset = 34px from card edge */}
      <div className="flex items-start pl-[22px]">
        <div className="min-w-0 flex-1">
          {hit.attachments.length > 0 && (
            <div className="mb-1.5 flex flex-wrap gap-1.5">
              {hit.attachments.slice(0, 4).map((rel) => (
                <AttachmentThumb key={rel} relPath={rel} />
              ))}
            </div>
          )}
          <p
            className={[
              'line-clamp-3 text-body text-text',
              hit.done ? 'text-text/68 line-through' : '',
            ].join(' ')}
          >
            {hit.snippet}
          </p>

          {hit.tags.length > 0 && (
            <div className="mt-1.5 flex flex-wrap gap-1">
              {hit.tags.map((tag) => (
                <span
                  key={tag}
                  className="rounded-full bg-panel px-1.5 py-0.5 text-keycap text-secondary"
                >
                  {tag}
                </span>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Meta row: source app, time, open-source link */}
      <div className="mt-1.5 flex items-center gap-1 text-meta text-secondary">
        {hit.source.app && <span className="min-w-0 truncate">{hit.source.app} · </span>}
        <time dateTime={hit.created}>{relativeTime(hit.created)}</time>
        {hit.source.url ? (
          <button
            type="button"
            aria-label="Open source"
            title={hit.source.url}
            onClick={handleOpenSource}
            className="ml-auto shrink-0 text-secondary hover:text-accent"
          >
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              className="h-3 w-3"
              aria-hidden="true"
            >
              <path d="M15 3h6v6" />
              <path d="M10 14 21 3" />
              <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
            </svg>
          </button>
        ) : null}
      </div>
    </div>
  );
});
