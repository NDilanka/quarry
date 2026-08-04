/**
 * Settings store.
 * ORCHESTRATOR-OWNED SHAPE: implement the bodies, do not change the shape.
 */

import { create } from 'zustand';
import { getCapabilities, getSettings, saveSettings } from '../api/bindings';
import type { Capabilities, Settings } from '../api/types';
import { useUiStore } from './ui';

export interface SettingsState {
  settings: Settings | null;
  /**
   * What this OS/session actually supports. The UI reads this and HIDES or
   * annotates controls it cannot honor — never render a setting that silently
   * does nothing.
   */
  capabilities: Capabilities | null;
  loading: boolean;
  error: string | null;

  load: () => Promise<void>;
  save: (next: Settings) => Promise<void>;
  /** Patch one field and persist. */
  patch: <K extends keyof Settings>(key: K, value: Settings[K]) => Promise<void>;
}

export const useSettingsStore = create<SettingsState>((set, get) => ({
  settings: null,
  capabilities: null,
  loading: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const [settings, capabilities] = await Promise.all([
        getSettings(),
        getCapabilities(),
      ]);
      set({ settings, capabilities });
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    } finally {
      set({ loading: false });
    }
  },

  save: async (next) => {
    set({ loading: true, error: null });
    try {
      await saveSettings(next);
      set({ settings: next });
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    } finally {
      set({ loading: false });
    }
  },

  patch: async <K extends keyof Settings>(key: K, value: Settings[K]) => {
    const current = get().settings;
    if (!current) return;
    await get().save({ ...current, [key]: value });
  },
}));
