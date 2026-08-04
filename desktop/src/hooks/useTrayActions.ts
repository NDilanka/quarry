/**
 * Wires the tray menu to the frontend.
 *
 * tray.rs emits `tray-action` with a string payload for the items it cannot
 * handle in Rust without duplicating command logic: "open_vault", "rebuild_index"
 * and "quick_capture". We subscribe once and dispatch on the payload. Handlers
 * read stores via getState() so the effect never needs them as deps.
 */
import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { chooseVault, rebuildIndex } from '../api/bindings';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

export function useTrayActions(): void {
  useEffect(() => {
    let dead = false;
    let un: (() => void) | undefined;

    const handlers: Record<string, () => Promise<void>> = {
      open_vault: async () => {
        const dir = await open({
          directory: true,
          multiple: false,
          title: 'Choose a folder for your notes',
        });
        if (dir === null) return;
        await chooseVault(dir);
        await useNotesStore.getState().refresh();
        useUiStore.getState().toast('Vault opened');
      },

      rebuild_index: async () => {
        const report = await rebuildIndex();
        await useNotesStore.getState().refresh();
        useUiStore.getState().toast(`Reindexed ${report.scanned} notes`);
      },

      quick_capture: async () => {
        document.querySelector<HTMLElement>('.cm-content')?.focus();
      },
    };

    listen<string>('tray-action', (e) => {
      const action = handlers[e.payload];
      if (!action) return;
      action().catch((err) => useUiStore.getState().toast(String(err), 'error'));
    }).then((f) => {
      if (dead) f();
      else un = f;
    });

    return () => {
      dead = true;
      un?.();
    };
  }, []);
}
