//! Tauri IPC handlers.
//!
//! CONTRACT: these contain ZERO logic. Each one parses arguments, calls
//! `quarry_core`, and maps the error to a String for the frontend toast. Any
//! real decision-making here is a bug — it belongs in core, where it is
//! testable without a GUI.
//!
//! Command names and payloads are fixed by CONTRACTS.md section 6 and mirrored
//! in desktop/src/api/bindings.ts. Do not rename them on one side only.

use crate::state::AppState;
use quarry_core::config;
use quarry_core::types::{
    Capabilities, ConflictFile, Note, NoteId, NoteKind, PanelMode, Provenance, Query,
    ReconcileReport, SearchHit, Settings,
};
use quarry_core::{ops, reconcile, search, QuarryError};
use tauri::Manager;
use tauri::State;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

type R<T> = Result<T, String>;

// --- settings & platform ---------------------------------------------------

#[tauri::command]
pub fn get_settings(_state: State<AppState>) -> R<Settings> {
    config::load_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(_state: State<AppState>, _settings: Settings) -> R<()> {
    config::save_settings(&_settings).map_err(|e| e.to_string())?;
    *_state.settings.lock().map_err(|e| e.to_string())? = _settings;
    Ok(())
}

#[tauri::command]
pub fn reregister_hotkeys(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    Ok(crate::tray::rebind_all(&app))
}

/// F2 — turn double-tap-Shift capture on or off right now, with no restart.
/// Installing or removing a global keyboard hook is exactly the kind of thing a
/// user toggles and then immediately expects to work (or to have stopped).
#[allow(dead_code)] // registered in main.rs by the orchestrator, not yet wired
#[tauri::command]
pub fn set_double_shift_enabled(app: tauri::AppHandle, enabled: bool) -> R<()> {
    let window_ms = {
        let state = app.state::<AppState>();
        let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
        settings.double_shift_capture = enabled;
        config::save_settings(&settings).map_err(|e| e.to_string())?;
        settings.double_shift_window_ms
    };
    // The settings lock is released before the hook is touched: nothing on the
    // keyboard-hook side may ever end up waiting on a settings read.
    if enabled {
        crate::tray::start_double_shift(&app, window_ms)
    } else {
        crate::shift_hook::stop();
        Ok(())
    }
}

#[tauri::command]
pub fn get_capabilities() -> R<Capabilities> {
    Ok(crate::platform::current().capabilities())
}

#[tauri::command]
pub fn get_accent_color() -> String {
    crate::platform::current().accent_color()
}

#[tauri::command]
pub fn choose_vault(_state: State<AppState>, _path: String) -> R<ReconcileReport> {
    _state.open_vault(std::path::Path::new(&_path))
}

#[tauri::command]
pub fn rebuild_index(_state: State<AppState>) -> R<ReconcileReport> {
    _state.with_vault(|v, i| reconcile::rebuild(v, i).map_err(|e| e.to_string()))
}

// --- reading ---------------------------------------------------------------

#[tauri::command]
pub fn search_notes(_state: State<AppState>, _query: Query) -> R<Vec<SearchHit>> {
    _state.with_vault(|_v, i| search::search(i, &_query).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn count_notes(_state: State<AppState>, _query: Query) -> R<u64> {
    _state.with_vault(|_v, i| search::count(i, &_query).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn get_note(_state: State<AppState>, _id: NoteId) -> R<Note> {
    _state.with_vault(|v, i| {
        let rel = i
            .get(&_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| QuarryError::NoteNotFound(_id.clone()).to_string())?
            .rel_path;
        v.read_note(&rel)
            .map(|(note, _)| note)
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn list_sections(_state: State<AppState>) -> R<Vec<(String, u64)>> {
    _state.with_vault(|_v, i| i.sections().map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn list_tags(_state: State<AppState>) -> R<Vec<(String, u64)>> {
    _state.with_vault(|_v, i| i.tags().map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn list_conflicts(_state: State<AppState>) -> R<Vec<ConflictFile>> {
    _state.with_vault(|v, _i| v.find_conflicts().map_err(|e| e.to_string()))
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
    _state.with_vault(|v, i| {
        ops::create(v, i, &_body, &_section, _kind, _source).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn update_note_body(_state: State<AppState>, _id: NoteId, _body: String) -> R<Note> {
    _state.with_vault(|v, i| ops::update_body(v, i, &_id, &_body).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn set_done(_state: State<AppState>, _id: NoteId, _value: bool) -> R<()> {
    _state.with_vault(|v, i| ops::set_done(v, i, &_id, _value).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn set_pinned(_state: State<AppState>, _id: NoteId, _value: bool) -> R<()> {
    _state.with_vault(|v, i| ops::set_pinned(v, i, &_id, _value).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn set_section(_state: State<AppState>, _id: NoteId, _value: String) -> R<()> {
    _state.with_vault(|v, i| ops::set_section(v, i, &_id, &_value).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn bulk_tag(
    _state: State<AppState>,
    _ids: Vec<NoteId>,
    _add: Vec<String>,
    _remove: Vec<String>,
) -> R<()> {
    _state.with_vault(|v, i| ops::bulk_tag(v, i, &_ids, &_add, &_remove).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn reorder_note(
    _state: State<AppState>,
    _id: NoteId,
    _before: Option<NoteId>,
    _after: Option<NoteId>,
) -> R<()> {
    _state.with_vault(|v, i| {
        ops::reorder(v, i, &_id, _before.as_ref(), _after.as_ref()).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn merge_notes(_state: State<AppState>, _ids: Vec<NoteId>) -> R<Note> {
    _state.with_vault(|v, i| ops::merge(v, i, &_ids).map_err(|e| e.to_string()))
}

#[tauri::command]
pub fn archive_note(_state: State<AppState>, _id: NoteId) -> R<()> {
    _state.with_vault(|v, i| ops::archive(v, i, &_id).map_err(|e| e.to_string()))
}

/// `format` is "markdown" | "json" | "numbered".
#[tauri::command]
pub fn export_notes(_state: State<AppState>, _ids: Vec<NoteId>, _format: String) -> R<String> {
    _state.with_vault(|v, _i| match _format.as_str() {
        "markdown" => ops::export_markdown(v, &_ids).map_err(|e| e.to_string()),
        "json" => ops::export_json(v, &_ids).map_err(|e| e.to_string()),
        "numbered" => ops::copy_as_numbered_list(v, &_ids).map_err(|e| e.to_string()),
        other => Err(format!("unknown export format: {other}")),
    })
}

// --- capture & attachments -------------------------------------------------

#[tauri::command]
pub fn capture_selection(app: tauri::AppHandle, state: State<AppState>) -> R<Note> {
    let platform = crate::platform::current();
    let (text, source) = crate::capture::capture_selection(&app, platform.as_ref())?;
    let section = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .active_section
        .clone();
    state.with_vault(|v, i| {
        quarry_core::ops::create(
            v,
            i,
            &text,
            &section,
            quarry_core::types::NoteKind::Note,
            source,
        )
        .map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn put_attachment(_state: State<AppState>, _bytes: Vec<u8>, _ext: String) -> R<String> {
    _state.with_vault(|v, _i| v.put_attachment(&_bytes, &_ext).map_err(|e| e.to_string()))
}

/// Create a note carrying image attachments. `attachments` are vault-relative
/// paths produced earlier by `put_attachment`. Paths land in the note's
/// frontmatter AND the index side-table so list results can show thumbnails.
#[tauri::command]
pub fn create_note_with_attachments(
    _state: State<AppState>,
    _body: String,
    _section: String,
    _kind: NoteKind,
    _source: Provenance,
    _attachments: Vec<String>,
) -> R<Note> {
    _state.with_vault(|v, i| {
        ops::create_with_attachments(
            v,
            i,
            &_body,
            &_section,
            _kind,
            _source,
            &_attachments,
        )
        .map_err(|e| e.to_string())
    })
}

/// Read one vault attachment as raw bytes (for <img> rendering in the UI).
/// Path must be a vault-relative path under `attachments/`.
#[tauri::command]
pub fn read_attachment(_state: State<AppState>, _path: String) -> R<Vec<u8>> {
    _state.with_vault(|v, _i| {
        let abs = v.abs(&_path).map_err(|e| e.to_string())?;
        std::fs::read(&abs).map_err(|e| e.to_string())
    })
}

/// Capture the primary monitor and store it as a vault attachment.
/// Returns the vault-relative path, e.g. attachments/2026/08/<blake3>.png
#[allow(dead_code)] // registered in main.rs by the orchestrator, not yet wired
#[tauri::command]
pub fn capture_screen(state: State<AppState>) -> R<String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let monitor = monitors
        .into_iter()
        .next()
        .ok_or_else(|| "No monitor available".to_string())?;
    let image = monitor.capture_image().map_err(|e| e.to_string())?;
    let mut png: Vec<u8> = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut png),
            xcap::image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;
    state.with_vault(|v, _i| v.put_attachment(&png, "png").map_err(|e| e.to_string()))
}

// --- updates ---------------------------------------------------------------

/// The running version, e.g. "0.1.2". Read out of the binary's own package
/// info: no network, no filesystem, never fails.
///
/// Shown unconditionally in Settings — until this existed there was no way to
/// tell which version you were running from inside the app, which is exactly
/// how three shipped releases went unnoticed.
#[allow(dead_code)] // registered in main.rs by the orchestrator, not yet wired
#[tauri::command]
pub fn get_app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

/// The update found by the last successful `check_for_update`, so `install_update`
/// does not have to make a second round trip.
///
/// A module-local static rather than `app.manage(...)` because main.rs is
/// orchestrator-owned and cannot gain a `manage` call. `Update` is
/// `Send + Sync + Clone`, so a plain `Mutex` is enough — and the guard is always
/// dropped before an `.await`, which is what keeps these command futures `Send`.
fn pending_update() -> &'static std::sync::Mutex<Option<tauri_plugin_updater::Update>> {
    static PENDING: std::sync::OnceLock<std::sync::Mutex<Option<tauri_plugin_updater::Update>>> =
        std::sync::OnceLock::new();
    PENDING.get_or_init(|| std::sync::Mutex::new(None))
}

/// Ask the update endpoint whether a newer version exists. Does NOT install.
///
/// CONTRACT: the shape returned here is `UpdateCheck` in bindings.ts —
/// `{ available, version, current, error }`.
///
/// This NEVER returns Err for a network failure. Being offline is an ordinary
/// condition, and an Err makes the frontend raise a red error toast for it;
/// reporting it in `error` instead lets the UI say "couldn't reach the update
/// server" calmly. Err is reserved for something genuinely broken, e.g. the
/// updater is not configured in this build.
#[allow(dead_code)] // registered in main.rs by the orchestrator, not yet wired
#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let current = app.package_info().version.to_string();
    let updater = app.updater().map_err(|e| e.to_string())?;

    let result = match updater.check().await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            *pending_update().lock().unwrap_or_else(|e| e.into_inner()) = Some(update);
            serde_json::json!({
                "available": true,
                "version": version,
                "current": current,
                "error": serde_json::Value::Null,
            })
        }
        Ok(None) => {
            // Already current: drop any stale pending update so a later
            // install_update cannot act on a superseded answer.
            *pending_update().lock().unwrap_or_else(|e| e.into_inner()) = None;
            serde_json::json!({
                "available": false,
                "version": serde_json::Value::Null,
                "current": current,
                "error": serde_json::Value::Null,
            })
        }
        Err(e) => serde_json::json!({
            "available": false,
            "version": serde_json::Value::Null,
            "current": current,
            "error": e.to_string(),
        }),
    };
    Ok(result)
}

/// Download and install the pending update, then relaunch.
#[allow(dead_code)] // registered in main.rs by the orchestrator, not yet wired
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    // Cloned, not taken: a download that fails halfway should still leave the
    // update installable on a retry without another check.
    let cached = {
        let guard = pending_update().lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };

    let update = match cached {
        Some(update) => update,
        None => app
            .updater()
            .map_err(|e| e.to_string())?
            .check()
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "No update available".to_string())?,
    };

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;

    *pending_update().lock().unwrap_or_else(|e| e.into_inner()) = None;

    // On Windows the running exe cannot be replaced in place, so the app must
    // exit for the installer to swap it. restart() does the exit and relaunch,
    // and never returns.
    app.restart()
}

// --- window & shell --------------------------------------------------------

#[tauri::command]
pub fn set_panel_mode(_app: tauri::AppHandle, _mode: PanelMode) -> R<()> {
    let window = _app
        .get_webview_window(crate::state::PANEL_LABEL)
        .ok_or_else(|| "panel window not found".to_string())?;
    crate::platform::current().set_panel_mode(&window, _mode)
}

#[tauri::command]
pub fn hide_panel(_app: tauri::AppHandle) -> R<()> {
    let window = _app
        .get_webview_window(crate::state::PANEL_LABEL)
        .ok_or_else(|| "panel window not found".to_string())?;
    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_deeplink(_app: tauri::AppHandle, _url: String) -> R<()> {
    _app.opener()
        .open_url(_url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_in_file_manager(
    app: tauri::AppHandle,
    _state: State<AppState>,
    _rel_path: String,
) -> R<()> {
    let abs = _state.with_vault(|v, _i| v.abs(&_rel_path).map_err(|e| e.to_string()))?;
    app.opener()
        .reveal_item_in_dir(abs)
        .map_err(|e| e.to_string())
}
