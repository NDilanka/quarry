import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, beforeEach } from 'vitest';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';
import { OverflowMenu } from './OverflowMenu';

function setupStores() {
  useNotesStore.setState({
    sections: [['inbox', 5], ['archive', 2]],
    tags: [['urgent', 3], ['review', 1]],
    query: { sort: 'manual', done: 'include', limit: 500, offset: 0, tags: [] },
    hits: [],
    loading: false,
    error: null,
    selected: new Set(),
  });
  useUiStore.setState({
    settingsOpen: false,
  });
}

beforeEach(() => {
  setupStores();
});

describe('OverflowMenu', () => {
  it('renders the more button', () => {
    render(<OverflowMenu />);
    const button = screen.getByRole('button', { name: 'More' });
    expect(button).toBeTruthy();
  });

  it('opens the menu on click and it stays open', () => {
    render(<OverflowMenu />);
    const button = screen.getByRole('button', { name: 'More' });
    fireEvent.click(button);
    // Settings is in the actions group which is always present
    const settingsItem = screen.getByText('Settings');
    expect(settingsItem).toBeTruthy();
  });

  it('closes when the button is clicked again', () => {
    render(<OverflowMenu />);
    const button = screen.getByRole('button', { name: 'More' });
    fireEvent.click(button);
    expect(screen.getByText('Settings')).toBeTruthy();
    fireEvent.click(button);
    expect(screen.queryByText('Settings')).toBeNull();
  });

  it('renders without crashing when there are no sections or tags', () => {
    useNotesStore.setState({
      sections: [],
      tags: [],
    });
    render(<OverflowMenu />);
    const button = screen.getByRole('button', { name: 'More' });
    expect(button).toBeTruthy();
    fireEvent.click(button);
    const settingsItem = screen.getByText('Settings');
    expect(settingsItem).toBeTruthy();
  });
});
