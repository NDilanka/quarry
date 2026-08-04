import { useNotesStore } from '../store/notes';

export function TagBar(): JSX.Element | null {
  const tags = useNotesStore((s) => s.tags);
  const activeTags = useNotesStore((s) => s.query.tags) ?? [];

  if (tags.length === 0) return null;

  const toggle = (tag: string) => {
    const next = activeTags.includes(tag)
      ? activeTags.filter((t) => t !== tag)
      : [...activeTags, tag];
    void useNotesStore.getState().setQuery({ tags: next });
  };

  const chipClass = (isActive: boolean): string =>
    `rounded-full px-2 py-0.5 text-[11px] ${
      isActive ? 'bg-accent text-bg' : 'bg-surface-hover text-muted'
    }`;

  return (
    <div className="border-border flex flex-wrap items-center gap-1 border-b px-2 py-1.5">
      {tags.slice(0, 12).map(([tag, count]) => {
        const isActive = activeTags.includes(tag);
        return (
          <button
            key={tag}
            type="button"
            onClick={() => toggle(tag)}
            aria-pressed={isActive}
            className={chipClass(isActive)}
          >
            #{tag}
            <span className="opacity-70">{count}</span>
          </button>
        );
      })}
      {activeTags.length > 0 && (
        <button
          type="button"
          onClick={() => void useNotesStore.getState().setQuery({ tags: [] })}
          className="text-muted ml-auto text-[11px] underline-offset-2 hover:underline"
        >
          clear
        </button>
      )}
    </div>
  );
}
