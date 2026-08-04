import { useEffect, useRef, useState } from 'react';

export interface ContextMenuItem {
  label: string;
  /** Rendered right-aligned, e.g. "Ctrl C". Pre-formatted by the caller. */
  shortcut?: string;
  disabled?: boolean;
  /** Shows a trailing chevron. The submenu itself is not implemented yet. */
  submenu?: boolean;
  onSelect?: () => void;
}

export interface ContextMenuProps {
  /** Viewport coordinates of the click that opened the menu. */
  x: number;
  y: number;
  /** Each inner array is one group; a separator is drawn between groups. */
  groups: ContextMenuItem[][];
  onClose: () => void;
}

interface FlatItem {
  item: ContextMenuItem;
  groupIndex: number;
  itemIndex: number;
}

export function ContextMenu(props: ContextMenuProps): JSX.Element | null {
  const menuRef = useRef<HTMLDivElement>(null);
  const [highlightedIndex, setHighlightedIndex] = useState<number>(-1);
  const [position, setPosition] = useState({ x: props.x, y: props.y });

  // Flatten groups to a single array with group information
  const flatItems: FlatItem[] = props.groups.flatMap((group, groupIndex) =>
    group.map((item, itemIndex) => ({ item, groupIndex, itemIndex }))
  );

  // Calculate estimated height
  const estimatedHeight =
    flatItems.length * 24 + (props.groups.length - 1) * 11 + 10;
  const MENU_WIDTH = 218;

  // Adjust position if menu would overflow viewport
  useEffect(() => {
    const newX = props.x + MENU_WIDTH > window.innerWidth
      ? Math.max(0, props.x - MENU_WIDTH)
      : props.x;
    const newY = props.y + estimatedHeight > window.innerHeight
      ? Math.max(0, props.y - estimatedHeight)
      : props.y;
    setPosition({ x: newX, y: newY });
  }, [props.x, props.y, estimatedHeight]);

  // Get non-disabled item indices
  const enabledIndices = flatItems
    .map((_, i) => i)
    .filter((i) => !flatItems[i]!.item.disabled);

  // Handle keyboard events
  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      props.onClose();
      return;
    }

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (enabledIndices.length === 0) return;

      const currentIndex = enabledIndices.indexOf(highlightedIndex);
      const nextIndex = currentIndex === -1
        ? enabledIndices[0]!
        : enabledIndices[(currentIndex + 1) % enabledIndices.length]!;
      setHighlightedIndex(nextIndex);
    }

    if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (enabledIndices.length === 0) return;

      const currentIndex = enabledIndices.indexOf(highlightedIndex);
      const prevIndex = currentIndex === -1
        ? enabledIndices[enabledIndices.length - 1]!
        : enabledIndices[(currentIndex - 1 + enabledIndices.length) % enabledIndices.length]!;
      setHighlightedIndex(prevIndex);
    }

    if (e.key === 'Enter') {
      e.preventDefault();
      if (highlightedIndex >= 0 && highlightedIndex < flatItems.length) {
        const item = flatItems[highlightedIndex]!.item;
        if (!item.disabled && item.onSelect) {
          item.onSelect();
        }
        props.onClose();
      }
    }
  };

  // Handle document clicks — use mousedown to avoid catching the opening click
  const handleDocumentClick = (e: MouseEvent) => {
    if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
      props.onClose();
    }
  };

  // Handle window blur
  const handleWindowBlur = () => {
    props.onClose();
  };

  // Setup listeners. Hooks must not sit behind a conditional return, so this effect
  // is placed before the early return below.
  useEffect(() => {
    document.addEventListener('keydown', handleKeyDown);
    document.addEventListener('mousedown', handleDocumentClick);
    window.addEventListener('blur', handleWindowBlur);

    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      document.removeEventListener('mousedown', handleDocumentClick);
      window.removeEventListener('blur', handleWindowBlur);
    };
  }, [highlightedIndex, enabledIndices.length, props.onClose]);

  // Return null if no items
  if (flatItems.length === 0) {
    return null;
  }

  // Handle item selection
  const handleItemClick = (index: number) => {
    const flatItem = flatItems[index];
    if (flatItem) {
      const item = flatItem.item;
      if (!item.disabled && item.onSelect) {
        item.onSelect();
      }
    }
    props.onClose();
  };

  // Handle mouse enter to highlight
  const handleItemMouseEnter = (index: number) => {
    const flatItem = flatItems[index];
    if (flatItem && !flatItem.item.disabled) {
      setHighlightedIndex(index);
    }
  };

  return (
    <div
      ref={menuRef}
      role="menu"
      className="fixed bg-panel/95 rounded-menu shadow-menu py-[5px]"
      style={{
        width: `${MENU_WIDTH}px`,
        left: `${position.x}px`,
        top: `${position.y}px`,
        zIndex: 10000,
      }}
    >
      {props.groups.map((group, groupIndex) => (
        <div key={groupIndex}>
          {group.map((item, itemIndex) => {
            const globalIndex = flatItems.findIndex(
              (fi) => fi.groupIndex === groupIndex && fi.itemIndex === itemIndex
            );
            const isHighlighted = globalIndex === highlightedIndex;
            const isDisabled = item.disabled ?? false;

            return (
              <div
                key={itemIndex}
                role="menuitem"
                aria-disabled={isDisabled}
                className={`h-6 flex items-center cursor-default select-none text-body transition-colors ${
                  isDisabled
                    ? 'text-text/30 cursor-not-allowed'
                    : isHighlighted
                      ? 'bg-accent rounded mx-[5px] text-white'
                      : 'text-text'
                }`}
                onClick={() => !isDisabled && handleItemClick(globalIndex)}
                onMouseEnter={() => handleItemMouseEnter(globalIndex)}
              >
                <div className="pl-9 flex-1 flex items-center justify-between">
                  <span>{item.label}</span>
                  <div className="flex items-center gap-2">
                    {item.shortcut && (
                      <span
                        className={
                          isHighlighted
                            ? 'text-white/70'
                            : 'text-text/42'
                        }
                      >
                        {item.shortcut}
                      </span>
                    )}
                    {item.submenu && (
                      <span
                        className={
                          isHighlighted
                            ? 'text-white'
                            : 'text-text'
                        }
                      >
                        ›
                      </span>
                    )}
                  </div>
                </div>
              </div>
            );
          })}
          {groupIndex < props.groups.length - 1 && (
            <div className="my-[5px] h-px bg-rule"></div>
          )}
        </div>
      ))}
    </div>
  );
}
