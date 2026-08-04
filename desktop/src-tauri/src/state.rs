//! Shared application state. Signatures are the contract.
//!
//! ORCHESTRATOR-OWNED SIGNATURES: an agent implements the bodies but must not
//! change the shape.

use quarry_core::index::Index;
use quarry_core::types::Settings;
use quarry_core::vault::Vault;
use std::sync::Mutex;
use tauri::Manager;

/// The label of the single long-lived panel window, created hidden at startup.
pub const PANEL_LABEL: &str = "panel";

/// Everything the commands need. One mutex around the open vault + index,
/// because SQLite writes are serialized anyway and the UI is single-user.
pub struct AppState {
    pub inner: Mutex<Option<OpenVault>>,
    pub settings: Mutex<Settings>,
}

/// A vault and its index, opened together and always kept in step.
pub struct OpenVault {
    pub vault: Vault,
    pub index: Index,
}

impl AppState {
    pub fn new() -> Self {
        // load_settings() is documented never to error, but a startup panic is
        // not acceptable; fall back to defaults on any error.
        let settings = match quarry_core::config::load_settings() {
            Ok(settings) => settings,
            Err(_) => quarry_core::config::default_settings(),
        };
        AppState {
            inner: Mutex::new(None),
            settings: Mutex::new(settings),
        }
    }

    /// Open (or reopen) a vault and its index, running a full reconcile.
    /// Replaces any currently-open vault.
    pub fn open_vault(
        &self,
        path: &std::path::Path,
    ) -> Result<quarry_core::types::ReconcileReport, String> {
        let vault = quarry_core::vault::Vault::init(path).map_err(|e| e.to_string())?;
        let index_path = quarry_core::config::index_path_for(path).map_err(|e| e.to_string())?;
        let mut index = quarry_core::index::Index::open(index_path).map_err(|e| e.to_string())?;
        let report =
            quarry_core::reconcile::full_scan(&vault, &mut index).map_err(|e| e.to_string())?;

        *self.inner.lock().unwrap_or_else(|e| e.into_inner()) = Some(OpenVault { vault, index });

        let mut settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        settings.vault_path = Some(path.to_path_buf());
        quarry_core::config::save_settings(&settings).map_err(|e| e.to_string())?;

        Ok(report)
    }

    /// Run `f` against the open vault, or return a friendly error when no
    /// vault has been chosen yet (first run).
    pub fn with_vault<T>(
        &self,
        f: impl FnOnce(&Vault, &mut Index) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut() {
            Some(open) => f(&open.vault, &mut open.index),
            None => Err("No vault is open. Choose a folder to store your notes.".to_string()),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Create the panel window HIDDEN at startup and keep it alive for the life of
/// the process, so the hotkey path is show()+focus() rather than a cold start.
/// This is the R1 latency mitigation and it must not be "optimized" into
/// lazy creation.
pub fn init_panel(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let window = app.get_webview_window(PANEL_LABEL).ok_or_else(|| {
        Box::<dyn std::error::Error>::from(format!(
            "panel window '{PANEL_LABEL}' is not declared in tauri.conf.json"
        ))
    })?;
    let state = app.state::<AppState>();
    let (panel_mode, hide_from_taskbar, panel_opacity) = {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        (
            settings.panel_mode,
            settings.hide_from_taskbar,
            settings.panel_opacity,
        )
    };
    let platform = crate::platform::current();

    // Honour the persisted panel mode (Normal vs PinnedHud).
    if let Err(e) = platform.set_panel_mode(&window, panel_mode) {
        eprintln!("startup: could not apply panel mode: {e}");
    }
    // F24: optionally hide from the taskbar and Alt-Tab.
    if let Err(e) = platform.set_skip_taskbar(&window, hide_from_taskbar) {
        eprintln!("startup: could not apply hide_from_taskbar: {e}");
    }
    // Pinned-HUD opacity.
    if let Err(e) = platform.set_opacity(&window, panel_opacity) {
        eprintln!("startup: could not apply opacity: {e}");
    }

    // Deliberately left HIDDEN and untouched here: tauri.conf.json creates it
    // `visible: false`, and the hotkey path later just show()s and focuses it.

    // Reopen the vault the user chose last time, if any. A failure here is not
    // fatal, so this never blocks startup.
    reopen_last_vault(&app.handle().clone());

    Ok(())
}

/// Reopen the vault the user chose last time, if any.
///
/// Called from `init_panel` at startup. A failure here is NOT fatal: the
/// folder may be on a disconnected drive or inside a cloud folder that has
/// not synced yet, and the app must still start so the user can pick a
/// different one.
pub fn reopen_last_vault(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let path = {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        settings.vault_path.clone()
    };
    let Some(path) = path else {
        return;
    };
    if !path.exists() {
        eprintln!(
            "startup: last vault path no longer exists on disk: {}",
            path.display()
        );
        return;
    }
    match state.open_vault(&path) {
        Ok(report) => {
            eprintln!(
                "startup: reopened vault at {} (scanned {}, inserted {}, updated {}, removed {})",
                path.display(),
                report.scanned,
                report.inserted,
                report.updated,
                report.removed,
            );
        }
        Err(e) => {
            eprintln!(
                "startup: failed to reopen last vault at {}: {e}",
                path.display()
            );
        }
    }
}
