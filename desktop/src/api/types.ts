/**
 * TypeScript mirror of `core/src/types.rs`.
 *
 * ORCHESTRATOR-OWNED FILE. Implementation agents must NOT modify it.
 * If a field you need is missing here, it is missing in Rust too — stop and
 * report it rather than adding one on this side only.
 *
 * Serde serializes Rust enums with `#[serde(rename_all = ...)]`, so the string
 * literals below are the exact wire values. Do not "tidy" their casing.
 */

/** A ULID. Identity is the frontmatter `id`, never the filename. */
export type NoteId = string;

/** RFC3339 UTC, second precision: `2026-08-04T14:25:30Z`. */
export type Timestamp = string;

export type NoteKind = 'note' | 'prompt' | 'followup' | 'link';

/**
 * Where a capture came from. Every field is optional because every field is
 * unavailable on at least one supported platform — `title` is empty on macOS
 * without Screen Recording and on GNOME Wayland. Render absence as absence;
 * never prompt the user for a permission to fill it in.
 */
export interface Provenance {
  app?: string | null;
  title?: string | null;
  url?: string | null;
}

/** The YAML frontmatter block, exactly as stored on disk. */
export interface Frontmatter {
  id: NoteId;
  created: Timestamp;
  updated: Timestamp;
  section: string;
  tags: string[];
  pinned: boolean;
  done: boolean;
  /** Fractional index. A reorder rewrites exactly one file. */
  order: number;
  kind: NoteKind;
  /** Flattened into the frontmatter, so these are top-level YAML keys. */
  app?: string | null;
  title?: string | null;
  url?: string | null;
  attachments: string[];
  merged_from?: NoteId[];
  pinned_action?: boolean;
  remind?: string | null;
}

export interface Note {
  frontmatter: Frontmatter;
  /** Markdown body with the frontmatter block removed. */
  body: string;
  /** Vault-relative, forward-slashed, on every OS. */
  rel_path: string;
}

export type SortBy =
  | 'manual'
  | 'created_desc'
  | 'created_asc'
  | 'updated_desc'
  | 'relevance';

export type DoneFilter = 'include' | 'exclude' | 'only';

/** All fields are additive (AND). */
export interface Query {
  text?: string | null;
  section?: string | null;
  /** Notes must carry ALL of these. */
  tags?: string[];
  pinned_only?: boolean;
  done?: DoneFilter;
  kind?: NoteKind | null;
  has_attachments?: boolean | null;
  source_app?: string | null;
  created_after?: Timestamp | null;
  created_before?: Timestamp | null;
  sort?: SortBy;
  limit?: number | null;
  offset?: number;
}

/**
 * One row of a result set. Deliberately flat — the list renders thousands of
 * these and must never need a second round trip to draw a card.
 */
export interface SearchHit {
  id: NoteId;
  rel_path: string;
  section: string;
  tags: string[];
  pinned: boolean;
  done: boolean;
  order: number;
  kind: NoteKind;
  created: Timestamp;
  updated: Timestamp;
  source: Provenance;
  attachments: string[];
  /** First ~400 chars of the body. Not the full body. */
  snippet: string;
  /** Negated BM25, so higher is always better. `0` when there was no text query. */
  score: number;
}

/** A sync client's conflict artifact. Surfaced, never silently indexed. */
export interface ConflictFile {
  rel_path: string;
  original_rel_path?: string | null;
}

export interface ReconcileReport {
  scanned: number;
  inserted: number;
  updated: number;
  removed: number;
  errors: string[];
  conflicts: string[];
  elapsed_ms: number;
}

export type Theme = 'system' | 'light' | 'dark';

/**
 * `normal` takes focus so the user can type, then restores the previously
 * foreground window. `pinned_hud` floats above everything and can NEVER take
 * focus. These are two different sets of OS APIs; do not conflate them.
 */
export type PanelMode = 'normal' | 'pinned_hud';

/**
 * Stored by PHYSICAL key code, never by character. `code` is a
 * `KeyboardEvent.code` value (`"KeyC"`, `"Slash"`, `"Digit1"`).
 * Storing `"/"` is the bug that breaks QWERTZ layouts.
 */
export interface Hotkey {
  code: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  /** Cmd on macOS, Win key elsewhere. */
  meta: boolean;
}

export interface Keybindings {
  capture_selection: Hotkey;
  quick_capture: Hotkey;
  toggle_panel: Hotkey;
  toggle_pinned_hud: Hotkey;
}

export interface Settings {
  vault_path: string | null;
  theme: Theme;
  panel_mode: PanelMode;
  /** 0.3–1.0. Applies to `pinned_hud` only. */
  panel_opacity: number;
  keybindings: Keybindings;
  start_at_login: boolean;
  hide_from_taskbar: boolean;
  /**
   * Force an opaque window. Escape hatch: a minority of graphics drivers
   * render transparent windows fully black, and a user who hits that cannot
   * read the UI well enough to find a setting that is hidden behind it.
   */
  opaque_window: boolean;
  /** Opt-in: needs a low-level keyboard hook. */
  double_shift_capture: boolean;
  double_shift_window_ms: number;
  check_for_updates: boolean;
  /** Opt-in: triggers a 46 MB model download on first use. */
  semantic_search: boolean;
  active_section: string;
  done_display: 'dim' | 'hide' | 'archive';
}

/**
 * What this OS and session honestly support.
 *
 * CONTRACT: the UI reads this and HIDES or ANNOTATES controls it cannot honor.
 * Never render a setting that silently does nothing — that is the specific
 * failure this type exists to prevent (GNOME Wayland).
 */
export interface Capabilities {
  global_hotkey: boolean;
  always_on_top: 'full' | 'degraded' | 'none';
  non_activating_panel: boolean;
  hide_from_taskbar: boolean;
  foreground_app_name: boolean;
  foreground_window_title: boolean;
  tray_mouse_events: boolean;
  clipboard_images: boolean;
  /** Shown in Settings to explain any `false` above. */
  notes: string[];
}

export type ExportFormat = 'markdown' | 'json' | 'numbered';
