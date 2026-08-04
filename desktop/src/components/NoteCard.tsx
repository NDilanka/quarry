/**
 * One capture, rendered as a card. The list virtualizes rows, so this
 * component must stay cheap: no layout reads, no timers, no date library.
 */
import { memo } from 'react';
import type { MouseEvent } from 'react';
import type { SearchHit } from '../api/types';

export interface NoteCardProps {
  hit: SearchHit;
  selected: boolean;
  onToggleSelect: (id: string, additive: boolean) => void;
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
}: NoteCardProps): JSX.Element {
  const onClick = (e: MouseEvent<HTMLButtonElement>) => {
    onToggleSelect(hit.id, e.ctrlKey || e.metaKey);
  };

  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      className={[
        'block w-full border-l-2 bg-surface px-3 py-2.5 text-left',
        hit.pinned ? 'border-accent' : 'border-transparent',
        'hover:bg-surface-hover',
        selected ? 'ring-2 ring-accent' : 'ring-0',
        hit.done ? 'opacity-50' : '',
      ].join(' ')}
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p
            className={`line-clamp-3 text-sm leading-snug text-text ${
              hit.done ? 'line-through' : ''
            }`}
          >
            {hit.snippet}
          </p>
          {hit.tags.length > 0 && (
            <div className="mt-1.5 flex flex-wrap gap-1">
              {hit.tags.map((tag) => (
                <span
                  key={tag}
                  className="rounded-full bg-surface-hover px-1.5 py-0.5 text-[10px] text-muted"
                >
                  {tag}
                </span>
              ))}
            </div>
          )}
        </div>
        {hit.attachments.length > 0 && (
          <span
            className="mt-1 shrink-0 text-muted"
            title={`${hit.attachments.length} attachment${hit.attachments.length === 1 ? '' : 's'}`}
          >
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              className="h-3.5 w-3.5"
              aria-hidden="true"
            >
              <path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />
            </svg>
          </span>
        )}
      </div>
      <div className="mt-1.5 text-xs text-muted">
        {hit.source.app && <span className="truncate">{hit.source.app} · </span>}
        <time dateTime={hit.created}>{relativeTime(hit.created)}</time>
      </div>
    </button>
  );
});
