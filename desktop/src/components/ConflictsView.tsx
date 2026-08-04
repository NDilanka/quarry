import { useEffect, useState } from 'react';
import { listConflicts } from '../api/bindings';
import type { ConflictFile } from '../api/types';
import { useNotesStore } from '../store/notes';

export function ConflictsView(): JSX.Element | null {
  const hits = useNotesStore((s) => s.hits);
  const [conflicts, setConflicts] = useState<ConflictFile[]>([]);

  useEffect(() => {
    let cancelled = false;
    listConflicts()
      .then((result) => {
        if (!cancelled) setConflicts(result);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [hits]);

  if (conflicts.length === 0) return null;

  return (
    <div className="border-b border-rule bg-card px-3 py-2 text-meta">
      <p className="text-danger font-medium">
        {conflicts.length} sync conflict{conflicts.length === 1 ? '' : 's'}
      </p>
      <ul className="mt-1 space-y-0.5">
        {conflicts.map((c) => (
          <li key={c.rel_path} className="text-secondary truncate">
            {c.rel_path}
          </li>
        ))}
      </ul>
      <p className="text-secondary mt-1">
        Your sync client saved competing copies. Open the vault folder to resolve them.
      </p>
    </div>
  );
}
