import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, beforeEach, vi } from 'vitest';
import { useNotesStore } from '../store/notes';
import { NoteCard } from './NoteCard';
import type { SearchHit } from '../api/types';

function hit(i: number, overrides?: Partial<SearchHit>): SearchHit {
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
    ...overrides,
  };
}

beforeEach(() => {
  useNotesStore.setState({ hits: [], selected: new Set() });
});

describe('NoteCard', () => {
  it('renders the note body', () => {
    const testHit = hit(0, { snippet: 'This is a test note' });
    render(
      <NoteCard
        hit={testHit}
        selected={false}
        onToggleSelect={() => {}}
      />
    );
    expect(screen.getByText('This is a test note')).toBeTruthy();
  });

  it('clicking the circle toggles done without selecting the card', () => {
    const testHit = hit(0, { done: false });
    const onToggleSelect = vi.fn();

    // Spy on the store action
    const setDoneSpy = vi.spyOn(useNotesStore.getState(), 'setDone');

    render(
      <NoteCard
        hit={testHit}
        selected={false}
        onToggleSelect={onToggleSelect}
      />
    );

    const doneButton = screen.getByLabelText('Mark as done');
    fireEvent.click(doneButton);

    // The done-toggle should have been called
    expect(setDoneSpy).toHaveBeenCalledWith(testHit.id, true);

    // The selection handler should NOT have been called
    expect(onToggleSelect).not.toHaveBeenCalled();

    setDoneSpy.mockRestore();
  });

  it('clicking the card body selects it', () => {
    const testHit = hit(0, { snippet: 'Click me' });
    const onToggleSelect = vi.fn();

    render(
      <NoteCard
        hit={testHit}
        selected={false}
        onToggleSelect={onToggleSelect}
      />
    );

    const snippet = screen.getByText('Click me');
    fireEvent.click(snippet);

    expect(onToggleSelect).toHaveBeenCalledWith(testHit.id, false);
  });

  it('a done note renders struck through', () => {
    const testHit = hit(0, { done: true, snippet: 'Completed task' });
    render(
      <NoteCard
        hit={testHit}
        selected={false}
        onToggleSelect={() => {}}
      />
    );

    const snippet = screen.getByText('Completed task');
    expect(snippet.className).toContain('line-through');
    expect(snippet.className).toContain('text-text/68');
  });

  it('a done note does not render struck through with done=false', () => {
    const testHit = hit(0, { done: false, snippet: 'Incomplete task' });
    render(
      <NoteCard
        hit={testHit}
        selected={false}
        onToggleSelect={() => {}}
      />
    );

    const snippet = screen.getByText('Incomplete task');
    expect(snippet.className).not.toContain('line-through');
  });
});
