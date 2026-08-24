/**
 * Notes store.
 * ORCHESTRATOR-OWNED SHAPE: implement the bodies, do not change the shape.
 *
 * This store owns the query and the result set. Components render from it and
 * never call the API directly (CONTRACTS.md section 7).
 */

import { create } from 'zustand';
import {
  archiveNote,
  createNote,
  createNoteWithAttachments,
  exportNotes,
  listSections,
  listTags,
  mergeNotes,
  reorderNote,
  searchNotes,
  setDone,
  setPinned,
  updateNoteBody,
} from '../api/bindings';
import type { NoteId, Query, SearchHit } from '../api/types';
import { useSettingsStore } from './settings';
import { useUiStore } from './ui';

export interface NotesState {
  hits: SearchHit[];
  query: Query;
  /** Multi-select for merge / bulk tag / copy-as-list. */
  selected: Set<NoteId>;
  loading: boolean;
  error: string | null;
  sections: Array<[string, number]>;
  tags: Array<[string, number]>;

  /** Re-run the current query plus the section/tag facet lists. */
  refresh: () => Promise<void>;
  setQuery: (patch: Partial<Query>) => Promise<void>;

  /** Id of the note just created (drives auto-scroll); null when consumed. */
  justCreatedId: NoteId | null;

  toggleSelected: (id: NoteId) => void;
  clearSelected: () => void;
  selectOnly: (id: NoteId) => void;

  create: (body: string, attachments?: string[]) => Promise<void>;
  updateBody: (id: NoteId, body: string) => Promise<void>;
  setDone: (id: NoteId, value: boolean) => Promise<void>;
  setPinned: (id: NoteId, value: boolean) => Promise<void>;
  archive: (id: NoteId) => Promise<void>;
  mergeSelected: () => Promise<void>;
  /** Fractional reorder: rewrites exactly one file. */
  reorder: (id: NoteId, before: NoteId | null, after: NoteId | null) => Promise<void>;
  copySelectedAsList: () => Promise<string>;
}

export const useNotesStore = create<NotesState>((set, get) => ({
  hits: [],
  justCreatedId: null,
  query: { sort: 'manual', done: 'include', limit: 500, offset: 0, tags: [] },
  selected: new Set<NoteId>(),
  loading: false,
  error: null,
  sections: [],
  tags: [],

  refresh: async () => {
    set({ loading: true, error: null });
    try {
      const [hits, sections, tags] = await Promise.all([
        searchNotes(get().query),
        listSections(),
        listTags(),
      ]);
      set({ hits, sections, tags });
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    } finally {
      set({ loading: false });
    }
  },

  setQuery: async (patch) => {
    set({ query: { ...get().query, ...patch } });
    await get().refresh();
  },

  toggleSelected: (id) => {
    set((s) => {
      const selected = new Set(s.selected);
      if (selected.has(id)) {
        selected.delete(id);
      } else {
        selected.add(id);
      }
      return { selected };
    });
  },

  clearSelected: () => set({ selected: new Set<NoteId>() }),

  selectOnly: (id) => set({ selected: new Set<NoteId>([id]) }),

  create: async (body, attachments) => {
    const section =
      useSettingsStore.getState().settings?.active_section ?? 'inbox';
    try {
      const note =
        attachments && attachments.length > 0
          ? await createNoteWithAttachments(body, section, attachments)
          : await createNote(body, section, 'note', {});
      set({ justCreatedId: note.frontmatter.id });
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  updateBody: async (id, body) => {
    try {
      await updateNoteBody(id, body);
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  setDone: async (id, value) => {
    try {
      await setDone(id, value);
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  setPinned: async (id, value) => {
    try {
      await setPinned(id, value);
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  archive: async (id) => {
    try {
      await archiveNote(id);
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  mergeSelected: async () => {
    const selected = get().selected;
    if (selected.size < 2) return;
    try {
      await mergeNotes([...selected]);
      get().clearSelected();
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  reorder: async (id, before, after) => {
    try {
      await reorderNote(id, before, after);
      await get().refresh();
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
    }
  },

  copySelectedAsList: async () => {
    try {
      return await exportNotes([...get().selected], 'numbered');
    } catch (e) {
      const message = String(e);
      set({ error: message });
      useUiStore.getState().toast(message, 'error');
      return '';
    }
  },
}));
