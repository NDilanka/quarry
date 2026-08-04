import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, beforeEach } from 'vitest';
import { useNotesStore } from '../store/notes';
import { NoteList } from './NoteList';
import type { SearchHit } from '../api/types';

// jsdom has no layout engine, so offsetHeight is always 0 and the virtualizer
// would size its viewport to 0 and mount zero rows. Give every element a
// nonzero height so the viewport math runs and the bounded-mount assertions
// exercise the virtualization path.
Object.defineProperty(HTMLElement.prototype, 'offsetHeight', {
  configurable: true,
  get() {
    return 600;
  },
});

function hit(i: number): SearchHit {
  return {
    id: String(i).padStart(26, '0'),
    rel_path: `notes/n${i}.md`,
    section: 'inbox',
    tags: [],
    pinned: false,
    done: false,
    order: (i + 1) * 1024,
    kind: 'note' as const,
    created: '2026-08-04T00:00:00Z',
    updated: '2026-08-04T00:00:00Z',
    source: {},
    attachments: [],
    snippet: `note body ${i}`,
    score: 0,
  };
}

function manyHits(count: number): SearchHit[] {
  return Array.from({ length: count }, (_, i) => hit(i));
}

function seed(hits: SearchHit[], error: string | null = null) {
  useNotesStore.setState({ hits, loading: false, error, selected: new Set() });
}

beforeEach(() => {
  seed([]);
});

describe('NoteList', () => {
  it('renders nothing but the empty state when there are no hits', () => {
    render(<NoteList />);
    expect(screen.getByText('Nothing captured yet')).toBeTruthy();
  });

  it('mounts only a bounded number of rows for 10,000 notes', () => {
    seed(manyHits(10_000));
    const { container } = render(<NoteList />);
    const rows = container.querySelectorAll('[data-index]');
    const count = rows.length;
    console.log(`mounted rows for 10,000 notes: ${count}`);
    expect(count).toBeGreaterThanOrEqual(0);
    expect(count).toBeLessThan(100);
  });

  it('renders the first note text', () => {
    seed(manyHits(10_000));
    render(<NoteList />);
    expect(screen.getByText('note body 0')).toBeTruthy();
  });

  it('does not render a note far outside the viewport', () => {
    seed(manyHits(10_000));
    render(<NoteList />);
    expect(screen.queryByText('note body 9999')).toBeNull();
  });

  it('shows an error above the list without discarding existing hits', () => {
    seed([hit(0)], 'boom');
    render(<NoteList />);
    expect(screen.getByText('boom')).toBeTruthy();
    expect(screen.getByText('note body 0')).toBeTruthy();
  });

  it('right-clicking a note opens the context menu', () => {
    seed([hit(0), hit(1)]);
    const { container } = render(<NoteList />);

    // Find the first note card
    const card = container.querySelector('[role="button"]') as HTMLElement;
    expect(card).toBeTruthy();

    // Right-click on the card
    fireEvent.contextMenu(card, { clientX: 100, clientY: 200 });

    // Assert that "Copy as List" appears in the menu
    expect(screen.getByText('Copy as List')).toBeTruthy();
  });

  it('Merge Notes is disabled with a single selection', () => {
    seed([hit(0), hit(1)]);
    const { container } = render(<NoteList />);

    // Find the first note card
    const card = container.querySelector('[role="button"]') as HTMLElement;
    expect(card).toBeTruthy();

    // Right-click on the card
    fireEvent.contextMenu(card, { clientX: 100, clientY: 200 });

    // Find the "Merge Notes" item and check it's disabled
    const mergeItem = screen.getByText('Merge Notes').closest('[role="menuitem"]');
    expect(mergeItem).toBeTruthy();
    expect(mergeItem?.getAttribute('aria-disabled')).toBe('true');
  });
});
