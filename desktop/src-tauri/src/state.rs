//! Shared application state. Signatures are the contract.
//!
//! ORCHESTRATOR-OWNED SIGNATURES: an agent implements the bodies but must not
//! change the shape.

use quarry_core::index::Index;
use quarry_core::types::Settings;
use quarry_core::vault::Vault;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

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

    // The window is shaped by CSS `border-radius` alone, deliberately.
    //
    // SetWindowRgn can clip the window to a rounded rect, but a GDI region is a
    // 1-bit mask with no anti-aliasing, so its curve is a visible stair-step. CSS
    // rounding IS anti-aliased, but it cannot clip a DWM acrylic backdrop, which
    // is painted across the whole window rect underneath the webview and leaks
    // past the CSS curve as a light crescent at each corner. Whichever is more
    // restrictive defines the visible edge, so the two cannot be reconciled.
    //
    // Smooth corners won. `set_backdrop` and `set_rounded_region` remain
    // implemented in platform/ for whenever this trade-off is revisited.

    // The visible edge is produced by BOTH layers, and each needs its own
    // mechanism:
    //
    // 1. CSS `border-radius` + `clip-path` (App.tsx) paints and clips the
    //    webview content — anti-aliased, theme-correct.
    // 2. DWM still treats the window as an ordinary rectangular window: it
    //    rounds the WINDOW RECT at its own fixed 8px, draws its 1px frame and
    //    its square shadow along that rect. On dark wallpapers this reads as a
    //    grey wedge in the bottom cutouts — "sharp corners" reported on the
    //    real install. So DWM must be told DONOTROUND and the window must be
    //    clipped to the same 32px shape. set_rounded_region does exactly that
    //    (it was retained for this moment); its GDI-region stair-step concern
    //    only mattered when the region ALONE carried the curve. With the CSS
    //    arc painting the visible edge and the region merely clipping what is
    //    behind it, the stair-step sits outside the painted pixels.
    if let Err(e) = platform.set_rounded_region(&window, 32.0) {
        eprintln!("startup: could not clip window to rounded region: {e}");
    }

    // Deliberately left HIDDEN and untouched here: tauri.conf.json creates it
    // `visible: false`, and the hotkey path later just show()s and focuses it.
    // The only exception is the first-run case handled at the end of this fn.

    // Reopen the vault the user chose last time, if any. A failure here is not
    // fatal, so this never blocks startup.
    let app_handle = app.handle().clone();
    reopen_last_vault(&app_handle);

    // A tray-only app that shows nothing on launch reads as broken to someone
    // who has never seen it before, and there is no UI left to explain the
    // tray. So show the panel on the first launch of this install, and any
    // time there is still no vault — without a folder the app cannot do
    // anything, and the panel is the only place to choose one. Every other
    // launch keeps the hidden pre-warmed window the hotkey depends on.
    let no_vault = {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        settings.vault_path.is_none()
    };
    let first_run = is_first_run();
    if no_vault || first_run {
        if let Err(e) = crate::tray::show_panel(&app_handle) {
            eprintln!("startup: could not show panel on first run: {e}");
        }
    }
    if first_run {
        mark_shown_once();
    }

    // Last, and off the startup thread: nothing above may ever wait on it.
    spawn_startup_update_check(&app_handle);

    Ok(())
}

/// How long to wait after launch before asking the update endpoint anything.
///
/// Launch is the busiest moment this process has — vault reconcile, window
/// setup, tray, hook registration — and an HTTP request competing with that
/// buys nothing. Nobody needs to hear about an update in the first five
/// seconds.
const STARTUP_UPDATE_CHECK_DELAY: std::time::Duration = std::time::Duration::from_secs(5);

/// Ask the update endpoint once, shortly after launch, and tell the
/// frontend if something newer exists.
///
/// Fire-and-forget by design. The whole thing runs on a spawned task, so a slow
/// or hung request cannot delay the panel — the hotkey opening in ~5ms is the
/// product's core promise and it outranks knowing about a new release.
///
/// It only ever EMITS. Installing exits the app on Windows, and doing that
/// unasked to someone mid-sentence is the behaviour this release exists to fix;
/// the frontend decides what to do with `update-available`.
pub fn spawn_startup_update_check(app: &tauri::AppHandle) {
    // Read the switch first, on this thread, and drop the lock before anything
    // async. With `check_for_updates` off this returns having touched no
    // socket at all — that is the point of the setting, and a check that
    // happened and was then discarded would not honour it.
    let enabled = {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        settings.check_for_updates
    };
    if !enabled {
        return;
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Sleep on the blocking pool rather than tokio::time: this crate does
        // not depend on tokio directly, and the delay is coarse enough that a
        // parked thread costs nothing.
        if tauri::async_runtime::spawn_blocking(|| std::thread::sleep(STARTUP_UPDATE_CHECK_DELAY))
            .await
            .is_err()
        {
            return;
        }

        // Reuses the command the frontend calls, so the version comparison and
        // the pending-update cache exist in exactly one place: if the user acts
        // on the toast, `install_update` already has the answer.
        let report = match crate::commands::check_for_update(app.clone()).await {
            Ok(report) => report,
            // Only reached when the updater is not configured in this build.
            Err(e) => {
                eprintln!("startup: updater unavailable: {e}");
                return;
            }
        };

        // Offline, DNS failure, rate limit — all ordinary for a check the user
        // did not ask for. Log it and stop: no toast, no dialog, no retry.
        if let Some(e) = report.get("error").and_then(|v| v.as_str()) {
            eprintln!("startup: update check failed: {e}");
            return;
        }
        if report.get("available").and_then(|v| v.as_bool()) != Some(true) {
            return;
        }
        let Some(version) = report.get("version").and_then(|v| v.as_str()) else {
            return;
        };

        if let Err(e) = app.emit("update-available", version) {
            eprintln!("startup: could not emit update-available: {e}");
        }
    });
}

/// Name of the marker file whose absence means "this install has never shown
/// its window", so the very first launch can prove itself to the user.
const SHOWN_ONCE_MARKER: &str = ".shown-once";

/// True when the marker is absent, i.e. this is the first launch of this
/// install. An unreadable app-data dir is treated as "not first run": showing
/// the panel every launch is worse than never showing it once.
fn is_first_run() -> bool {
    match quarry_core::config::app_data_dir() {
        Ok(dir) => !dir.join(SHOWN_ONCE_MARKER).exists(),
        Err(e) => {
            eprintln!("startup: could not locate app data dir: {e}");
            false
        }
    }
}

/// Record that the panel has been shown once. Non-fatal: the worst case is
/// that the next launch shows the panel again.
fn mark_shown_once() {
    let dir = match quarry_core::config::app_data_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("startup: could not locate app data dir: {e}");
            return;
        }
    };
    if let Err(e) = std::fs::write(dir.join(SHOWN_ONCE_MARKER), b"") {
        eprintln!("startup: could not write first-run marker: {e}");
    }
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
