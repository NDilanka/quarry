/**
 * Transient UI state.
 * ORCHESTRATOR-OWNED SHAPE: implement the bodies, do not change the shape.
 */

import { create } from 'zustand';
import type { Query } from '../api/types';

export interface Toast {
  id: number;
  kind: 'info' | 'error';
  message: string;
}

export interface SavedView {
  id: string;
  name: string;
  query: Query;
}

export interface UiState {
  paletteOpen: boolean;
  settingsOpen: boolean;
  toasts: Toast[];
  savedViews: SavedView[];

  openPalette: () => void;
  closePalette: () => void;
  togglePalette: () => void;

  openSettings: () => void;
  closeSettings: () => void;

  /** Errors from the Rust side surface here, never in a console the user cannot see. */
  toast: (message: string, kind?: 'info' | 'error') => void;
  dismissToast: (id: number) => void;
  saveView: (name: string, query: Query) => void;
  deleteView: (id: string) => void;
}

function loadSavedViews(): SavedView[] {
  try {
    const raw = localStorage.getItem('quarry.savedViews');
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (v): v is SavedView =>
        v !== null &&
        typeof v === 'object' &&
        typeof (v as SavedView).id === 'string' &&
        typeof (v as SavedView).name === 'string' &&
        typeof (v as SavedView).query === 'object',
    );
  } catch {
    return [];
  }
}

function persistSavedViews(views: SavedView[]): void {
  try {
    localStorage.setItem('quarry.savedViews', JSON.stringify(views));
  } catch {
    // Quota exceeded or storage unavailable — the app must keep running.
  }
}

export const useUiStore = create<UiState>((set) => {
  let nextId = 0;
  return {
    paletteOpen: false,
    settingsOpen: false,
    toasts: [],
    savedViews: loadSavedViews(),

    openPalette: () => set({ paletteOpen: true }),
    closePalette: () => set({ paletteOpen: false }),
    togglePalette: () => set((s) => ({ paletteOpen: !s.paletteOpen })),

    openSettings: () => set({ settingsOpen: true }),
    closeSettings: () => set({ settingsOpen: false }),

    toast: (message, kind = 'info') => {
      const id = nextId++;
      set((s) => ({ toasts: [...s.toasts, { id, kind, message }] }));
      setTimeout(() => useUiStore.getState().dismissToast(id), 4000);
    },

    dismissToast: (id) => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    },

    saveView: (name, query) => {
      set((s) => {
        const views = [...s.savedViews, { id: crypto.randomUUID(), name, query }];
        persistSavedViews(views);
        return { savedViews: views };
      });
    },

    deleteView: (id) => {
      set((s) => {
        const views = s.savedViews.filter((v) => v.id !== id);
        persistSavedViews(views);
        return { savedViews: views };
      });
    },
  };
});
