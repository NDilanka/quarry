/**
 * Transient UI state.
 * ORCHESTRATOR-OWNED SHAPE: implement the bodies, do not change the shape.
 */

import { create } from 'zustand';

export interface Toast {
  id: number;
  kind: 'info' | 'error';
  message: string;
}

export interface UiState {
  paletteOpen: boolean;
  settingsOpen: boolean;
  toasts: Toast[];

  openPalette: () => void;
  closePalette: () => void;
  togglePalette: () => void;

  openSettings: () => void;
  closeSettings: () => void;

  /** Errors from the Rust side surface here, never in a console the user cannot see. */
  toast: (message: string, kind?: 'info' | 'error') => void;
  dismissToast: (id: number) => void;
}

export const useUiStore = create<UiState>((set) => {
  let nextId = 0;
  return {
    paletteOpen: false,
    settingsOpen: false,
    toasts: [],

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
  };
});
