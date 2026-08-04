//! The authoritative data contract for Quarry.
//!
//! ORCHESTRATOR-OWNED FILE. Implementation agents must NOT modify this file.
//! If a task needs a type or field that is not here, the agent must stop and
//! report it rather than adding one.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Identity
// ---------------------------------------------------------------------------

/// A note's stable identity: a ULID string, e.g. `01J8XQ4T7M9K2P5R8V0W3Y6Z1B`.
///
/// CONTRACT: identity is the frontmatter `id`, NEVER the filename or path.
/// Renaming a file on one device and re-downloading it on another must not
/// create a second note.
pub type NoteId = String;

// ---------------------------------------------------------------------------
// Note
// ---------------------------------------------------------------------------

/// What kind of thing a capture is. Affects display and default sorting only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    #[default]
    Note,
    /// A reusable prompt, eligible for the prompt-button grid (F7).
    Prompt,
    /// A follow-up to fire at an AI tool later.
    Followup,
    /// A captured URL.
    Link,
}

/// Where a capture came from. Every field is optional because every field is
/// unavailable on at least one supported platform:
/// - `app` is free on Windows/X11, needs no permission on macOS.
/// - `title` is empty on macOS without Screen Recording, and on GNOME Wayland.
/// - `url` is only present when a URL was on the clipboard or in the selection.
///
/// CONTRACT: degrade silently. Never prompt for a permission to fill these in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The YAML frontmatter block of a note file, exactly as serialized.
///
/// CONTRACT: field names here are the on-disk format. Renaming any of them is a
/// breaking change to every user's vault and requires a migration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frontmatter {
    pub id: NoteId,
    /// RFC3339 UTC, e.g. `2026-08-04T14:25:30Z`.
    pub created: String,
    /// RFC3339 UTC.
    pub updated: String,
    /// Section name. `"inbox"` is the default section and always exists.
    #[serde(default = "default_section")]
    pub section: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub done: bool,
    /// Fractional index for manual ordering. Inserting between two notes uses
    /// the midpoint, so a reorder rewrites exactly ONE file — which is what
    /// keeps a synced vault from producing conflict storms.
    #[serde(default = "default_order")]
    pub order: f64,
    #[serde(default)]
    pub kind: NoteKind,
    #[serde(default, flatten)]
    pub source: Provenance,
    /// Vault-relative paths under `attachments/`.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// Populated by a merge operation (F19) with the ids of the merged notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged_from: Vec<NoteId>,
    /// Marks this note as available in the prompt-button grid (F7).
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned_action: bool,
    /// Optional reminder timestamp, RFC3339 UTC (F15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind: Option<String>,
}

fn default_section() -> String {
    "inbox".to_string()
}
fn default_order() -> f64 {
    1024.0
}
fn is_false(b: &bool) -> bool {
    !*b
}

/// A parsed note: its frontmatter, its markdown body, and where it lives.
///
/// Serialize/Deserialize are REQUIRED, not incidental: `Note` is a return type
/// of several Tauri commands (CONTRACTS.md section 6), and Tauri will not
/// compile a command whose result is not `Serialize`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub frontmatter: Frontmatter,
    /// The markdown body with the frontmatter block removed. No leading blank line.
    pub body: String,
    /// Vault-relative path, always forward-slashed, e.g. `notes/2026-08-04T…-a7f3-slug.md`.
    pub rel_path: String,
}

// ---------------------------------------------------------------------------
// Vault
// ---------------------------------------------------------------------------

/// `.quarry/vault.json` — written ONCE at vault init and never rewritten.
/// Rewriting it in a synced folder would be a guaranteed conflict source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VaultMeta {
    pub vault_id: String,
    pub schema_version: u32,
}

/// The current on-disk schema version. Bump only with a migration.
pub const SCHEMA_VERSION: u32 = 1;

/// A file that a sync client produced when two devices edited the same note.
/// Surfaced in the Conflicts view; never indexed as an ordinary new note.
///
/// Serialize/Deserialize required — this crosses the IPC boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConflictFile {
    pub rel_path: String,
    /// The note the conflict belongs to, when it can be determined.
    pub original_rel_path: Option<String>,
}

// ---------------------------------------------------------------------------
// Query / search
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    /// Pinned first, then manual `order`, then `created` descending.
    Manual,
    CreatedDesc,
    CreatedAsc,
    UpdatedDesc,
    /// Only meaningful when `text` is set; falls back to `UpdatedDesc` otherwise.
    Relevance,
}

/// Controls whether checked-off notes appear in a result set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DoneFilter {
    #[default]
    /// Include done notes; the UI dims them.
    Include,
    Exclude,
    Only,
}

/// A search / filter request. All fields are additive (AND).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Query {
    /// FTS5 full-text term. Empty or `None` means "no text filter".
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub section: Option<String>,
    /// Notes must carry ALL of these tags.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned_only: bool,
    #[serde(default)]
    pub done: DoneFilter,
    #[serde(default)]
    pub kind: Option<NoteKind>,
    #[serde(default)]
    pub has_attachments: Option<bool>,
    #[serde(default)]
    pub source_app: Option<String>,
    /// RFC3339 UTC, inclusive.
    #[serde(default)]
    pub created_after: Option<String>,
    /// RFC3339 UTC, exclusive.
    #[serde(default)]
    pub created_before: Option<String>,
    #[serde(default)]
    pub sort: SortBy,
    /// `None` means unlimited. The UI always passes a limit.
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: u32,
}

/// One row of a search result. Deliberately flat and cheap — the UI renders
/// thousands of these and must never need a second round trip to draw a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: NoteId,
    pub rel_path: String,
    pub section: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub done: bool,
    pub order: f64,
    pub kind: NoteKind,
    pub created: String,
    pub updated: String,
    pub source: Provenance,
    pub attachments: Vec<String>,
    /// First ~400 chars of the body, for the card. Not the full body.
    pub snippet: String,
    /// BM25 score when `Query::text` was set; `0.0` otherwise. Lower is better
    /// in raw BM25, so this field stores the NEGATED score: higher is better.
    pub score: f64,
}

// ---------------------------------------------------------------------------
// Watcher
// ---------------------------------------------------------------------------

/// A debounced change observed in the vault directory.
#[derive(Debug, Clone, PartialEq)]
pub enum VaultEvent {
    Created(String),
    Modified(String),
    Removed(String),
    /// Something happened that cannot be expressed incrementally (bulk rename,
    /// directory moved, watcher overflow). The caller must run a full reconcile.
    NeedsFullScan,
}

// ---------------------------------------------------------------------------
// Reconcile
// ---------------------------------------------------------------------------

/// The outcome of a disk-vs-index reconciliation pass.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReconcileReport {
    pub scanned: usize,
    pub inserted: usize,
    pub updated: usize,
    pub removed: usize,
    /// Files that could not be parsed. The pass does NOT abort on these.
    pub errors: Vec<String>,
    pub conflicts: Vec<String>,
    pub elapsed_ms: u64,
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// How the panel window behaves. These are two genuinely different sets of OS
/// APIs; conflating them is why "always on top" is broken in most apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PanelMode {
    #[default]
    /// Appears on hotkey, TAKES focus so the user can type, and restores the
    /// previously-foreground window on dismiss.
    Normal,
    /// Floats above everything and can NEVER take focus.
    /// Windows: `WS_EX_NOACTIVATE`. macOS: non-activating `NSPanel`.
    PinnedHud,
}

/// A hotkey stored by PHYSICAL key code, not by character.
///
/// CONTRACT: this is the fix for the reported QWERTZ failure. `code` is a
/// KeyboardEvent.code value (`"KeyC"`, `"Slash"`, `"Digit1"`), never a
/// character. Never store `"/"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub code: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    /// Cmd on macOS, Win key elsewhere.
    #[serde(default)]
    pub meta: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keybindings {
    pub capture_selection: Hotkey,
    pub quick_capture: Hotkey,
    pub toggle_panel: Hotkey,
    pub toggle_pinned_hud: Hotkey,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub vault_path: Option<PathBuf>,
    pub theme: Theme,
    pub panel_mode: PanelMode,
    /// 0.3–1.0. Applies to `PinnedHud` only.
    pub panel_opacity: f32,
    pub keybindings: Keybindings,
    pub start_at_login: bool,
    pub hide_from_taskbar: bool,
    /// Force an opaque window. Escape hatch: a minority of graphics drivers
    /// render transparent windows fully black, and a user who hits that cannot
    /// read the UI well enough to find a setting that is hidden behind it.
    #[serde(default)]
    pub opaque_window: bool,
    /// Opt-in, default false — it requires a low-level keyboard hook (F2).
    pub double_shift_capture: bool,
    /// Milliseconds; the double-tap window for `double_shift_capture`.
    pub double_shift_window_ms: u32,
    pub check_for_updates: bool,
    /// Opt-in; triggers the 46 MB model download on first use (F27).
    pub semantic_search: bool,
    pub active_section: String,
    /// How to display checked-off notes: `"dim" | "hide" | "archive"`.
    pub done_display: String,
}

// ---------------------------------------------------------------------------
// Platform capabilities
// ---------------------------------------------------------------------------

/// What the current OS + session honestly supports.
///
/// CONTRACT: the UI queries this and HIDES or ANNOTATES controls it cannot
/// honor. Never render a setting that silently does nothing — that is the
/// specific failure this type exists to prevent (GNOME Wayland).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub global_hotkey: bool,
    /// `"full" | "degraded" | "none"`.
    pub always_on_top: String,
    pub non_activating_panel: bool,
    pub hide_from_taskbar: bool,
    pub foreground_app_name: bool,
    pub foreground_window_title: bool,
    pub tray_mouse_events: bool,
    pub clipboard_images: bool,
    /// Human-readable explanation shown in Settings when something is false.
    pub notes: Vec<String>,
}
