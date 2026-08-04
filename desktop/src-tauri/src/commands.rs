//! Tauri IPC handlers. STUB — Wave 3.
//!
//! CONTRACT: these contain ZERO logic. Each one parses arguments, calls
//! `quarry_core`, and maps the error to a String for the frontend toast. Any
//! real decision-making here is a bug — it belongs in core, where it is
//! testable without a GUI.
//!
//! Command names and payloads are fixed by CONTRACTS.md section 6 and mirrored
//! in desktop/src/api/bindings.ts. Do not rename them on one side only.

use crate::state::AppState;
use quarry_core::types::{
    Capabilities, ConflictFile, Note, NoteId, NoteKind, PanelMode, Provenance, Query,
    ReconcileReport, SearchHit, Settings,
};
use tauri::State;

type R<T> = Result<T, String>;

// --- settings & platform ---------------------------------------------------

#[tauri::command]
pub fn get_settings(_state: State<AppState>) -> R<Settings> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn save_settings(_state: State<AppState>, _settings: Settings) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn get_capabilities() -> R<Capabilities> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn choose_vault(_state: State<AppState>, _path: String) -> R<ReconcileReport> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn rebuild_index(_state: State<AppState>) -> R<ReconcileReport> {
    todo!("Wave 3: commands.rs")
}

// --- reading ---------------------------------------------------------------

#[tauri::command]
pub fn search_notes(_state: State<AppState>, _query: Query) -> R<Vec<SearchHit>> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn count_notes(_state: State<AppState>, _query: Query) -> R<u64> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn get_note(_state: State<AppState>, _id: NoteId) -> R<Note> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn list_sections(_state: State<AppState>) -> R<Vec<(String, u64)>> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn list_tags(_state: State<AppState>) -> R<Vec<(String, u64)>> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn list_conflicts(_state: State<AppState>) -> R<Vec<ConflictFile>> {
    todo!("Wave 3: commands.rs")
}

// --- writing ---------------------------------------------------------------

#[tauri::command]
pub fn create_note(
    _state: State<AppState>,
    _body: String,
    _section: String,
    _kind: NoteKind,
    _source: Provenance,
) -> R<Note> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn update_note_body(_state: State<AppState>, _id: NoteId, _body: String) -> R<Note> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn set_done(_state: State<AppState>, _id: NoteId, _value: bool) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn set_pinned(_state: State<AppState>, _id: NoteId, _value: bool) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn set_section(_state: State<AppState>, _id: NoteId, _value: String) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn bulk_tag(
    _state: State<AppState>,
    _ids: Vec<NoteId>,
    _add: Vec<String>,
    _remove: Vec<String>,
) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn reorder_note(
    _state: State<AppState>,
    _id: NoteId,
    _before: Option<NoteId>,
    _after: Option<NoteId>,
) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn merge_notes(_state: State<AppState>, _ids: Vec<NoteId>) -> R<Note> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn archive_note(_state: State<AppState>, _id: NoteId) -> R<()> {
    todo!("Wave 3: commands.rs")
}

/// `format` is "markdown" | "json" | "numbered".
#[tauri::command]
pub fn export_notes(_state: State<AppState>, _ids: Vec<NoteId>, _format: String) -> R<String> {
    todo!("Wave 3: commands.rs")
}

// --- capture & attachments -------------------------------------------------

#[tauri::command]
pub fn capture_selection(_app: tauri::AppHandle, _state: State<AppState>) -> R<Note> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn put_attachment(_state: State<AppState>, _bytes: Vec<u8>, _ext: String) -> R<String> {
    todo!("Wave 3: commands.rs")
}

// --- window & shell --------------------------------------------------------

#[tauri::command]
pub fn set_panel_mode(_app: tauri::AppHandle, _mode: PanelMode) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn hide_panel(_app: tauri::AppHandle) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn open_deeplink(_app: tauri::AppHandle, _url: String) -> R<()> {
    todo!("Wave 3: commands.rs")
}

#[tauri::command]
pub fn reveal_in_file_manager(_state: State<AppState>, _rel_path: String) -> R<()> {
    todo!("Wave 3: commands.rs")
}
