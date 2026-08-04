import { useEffect, useRef, useState } from 'react';
import { useNotesStore } from '../store/notes';

export function SearchBar(): JSX.Element {
  const hits = useNotesStore((s) => s.hits);
  const queryText = useNotesStore((s) => s.query.text);
  const [value, setValue] = useState<string>(() => queryText ?? '');
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    setValue(queryText ?? '');
  }, [queryText]);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const next = e.target.value;
    setValue(next);
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      void useNotesStore.getState().setQuery({ text: next === '' ? null : next });
    }, 150);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      setValue('');
      void useNotesStore.getState().setQuery({ text: null });
    }
  };

  return (
    <div className="relative">
      <input
        type="text"
        value={value}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        placeholder="Search captures"
        className="no-drag bg-surface border-border text-text placeholder:text-muted h-8 w-full rounded border px-2 pr-10 text-sm outline-none focus:border-accent"
      />
      <span className="text-muted pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs tabular-nums">
        {hits.length}
      </span>
    </div>
  );
}
