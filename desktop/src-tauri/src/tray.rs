//! Tray icon and menu. STUB — Wave 3.
//!
//! Quarry is a tray-first app: it runs all day and should cost nothing to leave
//! running. Note for later waves — Tauri emits NO tray mouse events on Linux,
//! so the tray must stay usable as a menu-only affordance.

/// Install the tray icon and its menu.
///
/// Menu: Show/Hide panel · Toggle pinned HUD · Open vault folder ·
/// Rebuild index · Settings · Quit.
pub fn install(_app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    todo!("Wave 3: tray.rs")
}

/// Show the panel, remembering the previous foreground window first so it can
/// be handed back on hide.
pub fn show_panel(_app: &tauri::AppHandle) -> Result<(), String> {
    todo!("Wave 3: tray.rs")
}

/// Hide the panel and return focus to wherever it came from.
pub fn hide_panel(_app: &tauri::AppHandle) -> Result<(), String> {
    todo!("Wave 3: tray.rs")
}
