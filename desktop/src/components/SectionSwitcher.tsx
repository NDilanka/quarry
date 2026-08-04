import { useNotesStore } from '../store/notes';
import { useSettingsStore } from '../store/settings';

export function SectionSwitcher(): JSX.Element | null {
  const sections = useNotesStore((s) => s.sections);
  const sectionFilter = useNotesStore((s) => s.query.section);
  const activeSection =
    useSettingsStore((s) => s.settings?.active_section) ?? 'inbox';

  if (sections.length === 0) return null;

  const onSelect = (name: string | null) => {
    if (name === null) {
      void useNotesStore.getState().setQuery({ section: null });
      return;
    }
    void useSettingsStore.getState().patch('active_section', name);
    void useNotesStore.getState().setQuery({ section: name });
  };

  const buttonClass = (isActive: boolean): string =>
    `shrink-0 rounded px-2 py-1 text-sm ${
      isActive ? 'bg-surface-hover text-text' : 'text-muted'
    }`;

  return (
    <div className="border-border flex items-center gap-1 overflow-x-auto border-b px-2 py-1.5">
      <button
        type="button"
        onClick={() => onSelect(null)}
        className={buttonClass(sectionFilter === null)}
      >
        All
      </button>
      {sections.map(([name, count]) => (
        <button
          key={name}
          type="button"
          onClick={() => onSelect(name)}
          className={buttonClass(activeSection === name)}
        >
          {name}
          <span className="text-muted ml-1 text-xs tabular-nums">{count}</span>
        </button>
      ))}
    </div>
  );
}
