/**
 * The ONLY module allowed to call `invoke()`.
 *
 * ORCHESTRATOR-OWNED FILE. Implementation agents must NOT modify it.
 * Components import these functions; they never touch Tauri directly. That
 * keeps the IPC surface in one reviewable place and makes the whole frontend
 * testable by mocking this module.
 *
 * Rust commands are snake_case; these wrappers are camelCase. Tauri serializes
 * argument names to camelCase on the JS side, which is why the arg objects
 * below use camelCase keys while the Rust signatures use snake_case.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  Capabilities,
  ConflictFile,
  ExportFormat,
  Note,
  NoteId,
  NoteKind,
  PanelMode,
  Provenance,
  Query,
  ReconcileReport,
  SearchHit,
  Settings,
} from './types';

// ---------------------------------------------------------------------------
// Settings & platform
// ---------------------------------------------------------------------------

export const getSettings = () => invoke<Settings>('get_settings');

export const saveSettings = (settings: Settings) =>
  invoke<void>('save_settings', { settings });

export const getCapabilities = () => invoke<Capabilities>('get_capabilities');

/**
 * The user's OS accent colour as `#RRGGBB`.
 *
 * Copper takes its selection ring, checked circle, focus ring and caret from
 * the system accent — which is why its light screenshots are blue and its dark
 * one is purple. Quarry does the same. Falls back to `#007AFF`.
 */
export const getAccentColor = () => invoke<string>('get_accent_color');

/** Point the app at a vault directory. Runs a full reconcile and returns it. */
export const chooseVault = (path: string) =>
  invoke<ReconcileReport>('choose_vault', { path });

export const rebuildIndex = () => invoke<ReconcileReport>('rebuild_index');

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

export const searchNotes = (query: Query) =>
  invoke<SearchHit[]>('search_notes', { query });

export const countNotes = (query: Query) =>
  invoke<number>('count_notes', { query });

export const getNote = (id: NoteId) => invoke<Note>('get_note', { id });

/** `[name, count]` pairs. */
export const listSections = () => invoke<[string, number][]>('list_sections');

/** `[tag, count]` pairs, most-used first. */
export const listTags = () => invoke<[string, number][]>('list_tags');

export const listConflicts = () => invoke<ConflictFile[]>('list_conflicts');

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

export const createNote = (
  body: string,
  section: string,
  kind: NoteKind = 'note',
  source: Provenance = {},
) => invoke<Note>('create_note', { body, section, kind, source });

export const updateNoteBody = (id: NoteId, body: string) =>
  invoke<Note>('update_note_body', { id, body });

export const setDone = (id: NoteId, value: boolean) =>
  invoke<void>('set_done', { id, value });

export const setPinned = (id: NoteId, value: boolean) =>
  invoke<void>('set_pinned', { id, value });

export const setSection = (id: NoteId, value: string) =>
  invoke<void>('set_section', { id, value });

export const bulkTag = (ids: NoteId[], add: string[], remove: string[]) =>
  invoke<void>('bulk_tag', { ids, add, remove });

/** Moves `id` between two neighbours. Rewrites exactly one file. */
export const reorderNote = (
  id: NoteId,
  before: NoteId | null,
  after: NoteId | null,
) => invoke<void>('reorder_note', { id, before, after });

export const mergeNotes = (ids: NoteId[]) => invoke<Note>('merge_notes', { ids });

/** Quarry never hard-deletes user text — this moves the file to `.quarry/archive/`. */
export const archiveNote = (id: NoteId) => invoke<void>('archive_note', { id });

export const exportNotes = (ids: NoteId[], format: ExportFormat) =>
  invoke<string>('export_notes', { ids, format });

// ---------------------------------------------------------------------------
// Capture & attachments
// ---------------------------------------------------------------------------

export const captureSelection = () => invoke<Note>('capture_selection');

/** Returns the vault-relative attachment path. Content-addressed, write-once. */
export const putAttachment = (bytes: Uint8Array, ext: string) =>
  invoke<string>('put_attachment', { bytes: Array.from(bytes), ext });

/** Create a note that carries image attachments (vault-relative paths). */
export const createNoteWithAttachments = (
  body: string,
  section: string,
  attachments: string[],
  kind: NoteKind = 'note',
  source: Provenance = {},
) => invoke<Note>('create_note_with_attachments', { body, section, kind, source, attachments });

/** Read one vault attachment as raw bytes, for <img> rendering. */
export const readAttachment = (path: string) => invoke<number[]>('read_attachment', { path });

/**
 * Capture the primary monitor and store it as an attachment. Returns the
 * vault-relative path.
 *
 * Call this ONLY from an explicit user action. On macOS the first call raises a
 * Screen Recording permission prompt, and triggering that unasked — at startup,
 * or speculatively — is the single most trust-destroying dialog this app could
 * show. Clipboard paste and drag-drop cover the common case and need no
 * permission at all.
 */
export const captureScreen = () => invoke<string>('capture_screen');

/** Result of an explicit update check. */
export interface UpdateCheck {
  /** True when a newer version is available. */
  available: boolean;
  /** The available version, when one is. */
  version: string | null;
  /** The version currently running. */
  current: string;
  /** Populated when the check itself failed, e.g. offline. */
  error: string | null;
}

/**
 * Ask the update endpoint whether a newer version exists. Does NOT install.
 * Never throws — a failed check returns `error` so the UI can say "couldn't
 * reach the update server" rather than showing a broken button.
 */
export const checkForUpdate = () => invoke<UpdateCheck>('check_for_update');

/**
 * Download and install the pending update, then relaunch.
 *
 * The app MUST exit for the installer to replace its own files on Windows, so
 * this closes the window. Warn the user before calling it — an app that
 * vanishes mid-sentence with no explanation reads as a crash.
 */
export const installUpdate = () => invoke<void>('install_update');

/**
 * The running version, e.g. "0.1.2". Always available, no network involved.
 *
 * Displayed unconditionally in Settings. Until this existed there was no way to
 * tell which version you were on from inside the app at all.
 */
export const getAppVersion = () => invoke<string>('get_app_version');

/**
 * Fired from Rust when a startup check finds a newer version.
 *
 * The updater plugin does nothing on its own — something has to ask it. Before
 * this existed the app never polled at all, so shipped releases sat unnoticed
 * however correct the manifest was.
 */
export const onUpdateAvailable = (cb: (version: string) => void): Promise<UnlistenFn> =>
  listen<string>('update-available', (e) => cb(e.payload));

// ---------------------------------------------------------------------------
// Window & shell
// ---------------------------------------------------------------------------

export const setPanelMode = (mode: PanelMode) =>
  invoke<void>('set_panel_mode', { mode });

export const hidePanel = () => invoke<void>('hide_panel');

/**
 * Re-read the saved keybindings and rebind every global shortcut.
 *
 * Shortcuts are registered once at startup, so without this a rebind would only
 * take effect after a restart — and the user would reasonably conclude the
 * setting was broken. Returns the accelerators that could NOT be registered
 * (already owned by another process) so the UI can say which one to change.
 */
export const reregisterHotkeys = () => invoke<string[]>('reregister_hotkeys');

/** `claude://…`, `cursor://…`, `https://…`. Opens in the OS handler. */
export const openDeeplink = (url: string) => invoke<void>('open_deeplink', { url });

export const revealInFileManager = (relPath: string) =>
  invoke<void>('reveal_in_file_manager', { relPath });

// ---------------------------------------------------------------------------
// Events (Rust -> frontend)
// ---------------------------------------------------------------------------

export const onVaultChanged = (cb: (r: ReconcileReport) => void): Promise<UnlistenFn> =>
  listen<ReconcileReport>('vault-changed', (e) => cb(e.payload));

export const onNoteCaptured = (cb: (n: Note) => void): Promise<UnlistenFn> =>
  listen<Note>('note-captured', (e) => cb(e.payload));

export const onSettingsChanged = (cb: (s: Settings) => void): Promise<UnlistenFn> =>
  listen<Settings>('settings-changed', (e) => cb(e.payload));
