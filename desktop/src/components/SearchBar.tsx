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
        className="no-drag h-[30px] w-full rounded-full border border-field bg-field pl-[34px] pr-10 text-body text-text outline-none placeholder:text-placeholder focus:outline-none"
      />
      {/* The 11px icon inset and 34px placeholder inset are measured values from
          the reference app (COPPER-THEME.md §3), not arbitrary padding. */}
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={2}
        className="text-placeholder pointer-events-none absolute left-[11px] top-1/2 h-[13px] w-[13px] -translate-y-1/2"
        aria-hidden="true"
      >
        <circle cx="11" cy="11" r="7" />
        <line x1="21" y1="21" x2="16.65" y2="16.65" />
      </svg>
      <span className="text-secondary pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs tabular-nums">
        {hits.length}
      </span>
    </div>
  );
}
