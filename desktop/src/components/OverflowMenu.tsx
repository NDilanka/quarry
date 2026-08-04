import { useRef, useState } from 'react';
import { ContextMenu, ContextMenuItem } from './ContextMenu';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

export function OverflowMenu(): JSX.Element {
  const [isOpen, setIsOpen] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });
  const buttonRef = useRef<HTMLButtonElement>(null);

  const notesStore = useNotesStore();
  const uiStore = useUiStore();

  // The menu previously closed itself on the opening click because the click event
  // propagated to the document listener before the menu mounted. Now we toggle and
  // stop propagation to prevent that. The ContextMenu also listens on mousedown
  // instead of click, so the opening mousedown completes before the menu mounts.
  const handleButtonClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isOpen) {
      setIsOpen(false);
      return;
    }
    const rect = buttonRef.current?.getBoundingClientRect();
    if (!rect) return;
    setMenuPos({ x: rect.right, y: rect.bottom + 4 });
    setIsOpen(true);
  };

  const handleMenuClose = () => {
    setIsOpen(false);
  };

  // Build menu groups
  const groups: ContextMenuItem[][] = [];

  // Group 1: Sections
  if (notesStore.sections.length > 0) {
    const sectionGroup: ContextMenuItem[] = [];

    // Add section items
    for (const [sectionName] of notesStore.sections) {
      const isActive = notesStore.query.section === sectionName;
      const label = isActive ? `✓ ${sectionName}` : sectionName;
      sectionGroup.push({
        label,
        onSelect: () => {
          notesStore.setQuery({ section: sectionName });
        },
      });
    }

    // Add "All" item
    sectionGroup.push({
      label: 'All',
      onSelect: () => {
        notesStore.setQuery({ section: undefined });
      },
    });

    groups.push(sectionGroup);
  }

  // Group 2: Tags
  if (notesStore.tags.length > 0) {
    const tagGroup: ContextMenuItem[] = [];

    // Sort by count (descending) and take up to 8
    const topTags = [...notesStore.tags]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 8);

    // Add tag items
    for (const [tagName] of topTags) {
      const isActive = notesStore.query.tags?.includes(tagName) ?? false;
      tagGroup.push({
        label: `#${tagName}`,
        onSelect: () => {
          const currentTags = notesStore.query.tags ?? [];
          const newTags = isActive
            ? currentTags.filter((t) => t !== tagName)
            : [...currentTags, tagName];
          notesStore.setQuery({ tags: newTags });
        },
      });
    }

    // Add "Clear filters" if any filter is active
    const hasActiveFilter =
      notesStore.query.section !== undefined ||
      (notesStore.query.tags && notesStore.query.tags.length > 0);
    if (hasActiveFilter) {
      tagGroup.push({
        label: 'Clear filters',
        onSelect: () => {
          notesStore.setQuery({ section: undefined, tags: [] });
        },
      });
    }

    groups.push(tagGroup);
  }

  // Group 3: Actions
  const actionGroup: ContextMenuItem[] = [
    {
      label: 'Rebuild index',
      onSelect: () => {
        notesStore.refresh();
      },
    },
    {
      label: 'Settings',
      onSelect: () => {
        uiStore.openSettings();
      },
    },
  ];
  groups.push(actionGroup);

  return (
    <>
      <button
        ref={buttonRef}
        onClick={handleButtonClick}
        onMouseDown={(e) => e.stopPropagation()}
        aria-label="More"
        aria-haspopup="menu"
        aria-expanded={isOpen}
        className="no-drag w-[30px] h-[30px] rounded-full bg-field border border-field flex items-center justify-center"
      >
        <div className="flex gap-1 items-center">
          <div className="w-1 h-1 rounded-full bg-secondary" />
          <div className="w-1 h-1 rounded-full bg-secondary" />
          <div className="w-1 h-1 rounded-full bg-secondary" />
        </div>
      </button>

      {isOpen && (
        <ContextMenu
          x={menuPos.x}
          y={menuPos.y}
          groups={groups}
          onClose={handleMenuClose}
        />
      )}
    </>
  );
}
