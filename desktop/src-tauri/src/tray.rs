//! Tray icon and menu. Wave 3.
//!
//! Quarry is a tray-first app: it runs all day and should cost nothing to leave
//! running. Note for later waves — Tauri emits NO tray mouse events on Linux,
//! so the tray must stay usable as a menu-only affordance.

use quarry_core::types::{Hotkey, NoteKind, PanelMode};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Where the user was before we showed the panel, so hide can hand focus back.
static PREV: std::sync::OnceLock<std::sync::Mutex<Option<crate::platform::ForegroundHandle>>> =
    std::sync::OnceLock::new();

fn prev_lock() -> &'static std::sync::Mutex<Option<crate::platform::ForegroundHandle>> {
    PREV.get_or_init(|| std::sync::Mutex::new(None))
}

/// Install the tray icon and its menu.
///
/// Menu: Show/Hide panel · Toggle pinned HUD · Open vault folder ·
/// Rebuild index · Quit.
pub fn install(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "toggle_panel", "Show / Hide panel", true, None::<&str>)?;
    let hud = MenuItem::with_id(app, "toggle_hud", "Toggle pinned HUD", true, None::<&str>)?;
    let vault = MenuItem::with_id(app, "open_vault", "Open vault folder", true, None::<&str>)?;
    let rebuild = MenuItem::with_id(app, "rebuild_index", "Rebuild index", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &hud, &vault, &rebuild, &sep, &quit])?;

    TrayIconBuilder::new()
        .icon(
            app.default_window_icon()
                .cloned()
                .ok_or("no default window icon")?,
        )
        .menu(&menu)
        .tooltip("Quarry")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle_panel" => toggle_panel(app),
            "toggle_hud" => toggle_hud(app),
            "open_vault" => emit_action(app, "open_vault"),
            "rebuild_index" => emit_action(app, "rebuild_index"),
            // Unhook before exiting. Windows would tear the hook down with the
            // process anyway, but doing it explicitly means the keyboard is
            // provably released before anything else starts shutting down.
            "quit" => {
                crate::shift_hook::stop();
                app.exit(0)
            }
            other => eprintln!("tray: unknown menu event: {other}"),
        })
        // Left-click the icon to toggle the panel: the discoverable gesture
        // people already expect from a tray app. Windows and macOS only —
        // Linux emits no mouse events, which is why the menu above stays the
        // one path that works everywhere.
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_panel(tray.app_handle());
            }
        })
        .build(app)?;

    // Register all four hotkeys from settings. A conflict with another
    // process must never prevent startup — warn for the one that failed and
    // let the user rebind it; the others keep working. The settings lock is
    // dropped before any registration so a stuck shortcut can never deadlock
    // against a settings read.
    rebind_all(app.handle());

    // F2 — double-tap Shift. Strictly opt-in: it installs a low-level keyboard
    // hook that sees every keystroke on the machine, so it is only ever started
    // when the user has actually asked for it. The settings lock is dropped
    // before the hook goes in, for the same reason as above.
    let state = app.state::<crate::state::AppState>();
    let (double_shift, window_ms) = {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        (
            settings.double_shift_capture,
            settings.double_shift_window_ms,
        )
    };
    if double_shift {
        if let Err(e) = start_double_shift(app.handle(), window_ms) {
            // A hook that will not install must never block startup.
            eprintln!("tray: could not start double-shift capture: {e}");
        }
    }

    Ok(())
}

/// Start the F2 double-tap-Shift hook, firing the same capture path as the
/// capture hotkey. The gesture runs `capture_and_create` on the hook's worker
/// thread — never inside the keyboard callback itself.
pub fn start_double_shift(app: &tauri::AppHandle, window_ms: u32) -> Result<(), String> {
    let handle = app.clone();
    crate::shift_hook::start(window_ms, move || capture_and_create(&handle))
}

/// Unregister every global shortcut and rebind from the CURRENT settings.
/// Returns the accelerators that could not be registered, so the UI can
/// tell the user which specific binding is already taken.
pub fn rebind_all(app: &tauri::AppHandle) -> Vec<String> {
    let _ = app.global_shortcut().unregister_all();

    let keybindings = app
        .state::<crate::state::AppState>()
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keybindings
        .clone();

    let mut failed = Vec::new();
    failed.extend(register_hotkey(
        app,
        "capture_selection",
        &keybindings.capture_selection,
        capture_and_create,
    ));
    failed.extend(register_hotkey(
        app,
        "quick_capture",
        &keybindings.quick_capture,
        on_quick_capture_shortcut,
    ));
    failed.extend(register_hotkey(
        app,
        "toggle_panel",
        &keybindings.toggle_panel,
        toggle_panel,
    ));
    failed.extend(register_hotkey(
        app,
        "toggle_pinned_hud",
        &keybindings.toggle_pinned_hud,
        toggle_hud,
    ));
    failed
}

/// Register one hotkey, warning and continuing on parse or registration
/// failure so a single bad binding can never break the others or startup.
/// Returns the accelerator string when that binding could not be registered.
fn register_hotkey<F>(
    app: &tauri::AppHandle,
    name: &'static str,
    hotkey: &Hotkey,
    handler: F,
) -> Vec<String>
where
    F: Fn(&tauri::AppHandle) + Send + Sync + 'static,
{
    let accelerator = accelerator_string(hotkey);
    let sc: Shortcut = match accelerator.parse() {
        Ok(sc) => sc,
        Err(e) => {
            eprintln!("tray: could not parse {name} hotkey '{accelerator}': {e:?}");
            return vec![accelerator];
        }
    };
    if let Err(e) = app
        .global_shortcut()
        .on_shortcut(sc, move |app, _shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            handler(app)
        })
    {
        eprintln!(
            "tray: could not register {name} hotkey '{accelerator}' \
             (in use by another app?); rebind it in Settings: {e:?}"
        );
        return vec![accelerator];
    }
    Vec::new()
}

/// Silent capture: grab the selection, create the note, emit — then return.
/// No panel, no focus change; capturing must not interrupt the user.
///
/// Shared by the capture hotkey and the F2 double-shift hook, so both triggers
/// are the same code path by construction. Never call this from the keyboard
/// callback: it sleeps ~150ms waiting on the clipboard.
pub fn capture_and_create(app: &tauri::AppHandle) {
    match crate::capture::capture_selection(app, crate::platform::current().as_ref()) {
        Ok((text, source)) => {
            let state = app.state::<crate::state::AppState>();
            let section = state
                .settings
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .active_section
                .clone();
            match state.with_vault(|v, i| {
                quarry_core::ops::create(v, i, &text, &section, NoteKind::Note, source)
                    .map_err(|e| e.to_string())
            }) {
                Ok(note) => {
                    if let Err(e) = app.emit("note-captured", note) {
                        eprintln!("tray: failed to emit note-captured: {e}");
                    }
                }
                Err(e) => eprintln!("tray: failed to create note from capture: {e}"),
            }
        }
        Err(e) => eprintln!("tray: hotkey capture failed: {e}"),
    }
}

/// Open the panel for a fresh capture: always show + focus, never hide, and
/// tell the frontend to clear the composer.
fn on_quick_capture_shortcut(app: &tauri::AppHandle) {
    if let Err(e) = show_panel(app) {
        eprintln!("tray: hotkey quick_capture show_panel failed: {e}");
    }
    emit_action(app, "quick_capture");
}

/// Show the panel, remembering the previous foreground window first so it can
/// be handed back on hide.
pub fn show_panel(app: &tauri::AppHandle) -> Result<(), String> {
    let plat = crate::platform::current();
    if let Some(h) = plat.remember_foreground() {
        *prev_lock().lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    }
    let window = app
        .get_webview_window(crate::state::PANEL_LABEL)
        .ok_or_else(|| format!("panel window '{}' not found", crate::state::PANEL_LABEL))?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    Ok(())
}

/// Hide the panel and return focus to wherever it came from.
pub fn hide_panel(app: &tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(crate::state::PANEL_LABEL)
        .ok_or_else(|| format!("panel window '{}' not found", crate::state::PANEL_LABEL))?;
    window.hide().map_err(|e| e.to_string())?;
    let prev = prev_lock().lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(h) = prev {
        if let Err(e) = crate::platform::current().restore_foreground(h) {
            eprintln!("tray: failed to restore foreground window: {e}");
        }
    }
    Ok(())
}

fn toggle_panel(app: &tauri::AppHandle) {
    let result = match app.get_webview_window(crate::state::PANEL_LABEL) {
        Some(window) => match window.is_visible() {
            Ok(true) => hide_panel(app),
            Ok(false) => show_panel(app),
            Err(e) => Err(e.to_string()),
        },
        None => Err(format!(
            "panel window '{}' not found",
            crate::state::PANEL_LABEL
        )),
    };
    if let Err(e) = result {
        eprintln!("tray: toggle_panel failed: {e}");
    }
}

fn toggle_hud(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(crate::state::PANEL_LABEL) else {
        eprintln!(
            "tray: panel window '{}' not found",
            crate::state::PANEL_LABEL
        );
        return;
    };
    let settings = app.state::<crate::state::AppState>();
    let mut guard = settings.settings.lock().unwrap_or_else(|e| e.into_inner());
    let new_mode = match guard.panel_mode {
        PanelMode::Normal => PanelMode::PinnedHud,
        PanelMode::PinnedHud => PanelMode::Normal,
    };
    if let Err(e) = crate::platform::current().set_panel_mode(&window, new_mode) {
        eprintln!("tray: failed to set panel mode: {e}");
        return;
    }
    guard.panel_mode = new_mode;
}

fn emit_action(app: &tauri::AppHandle, action: &'static str) {
    if let Err(e) = app.emit("tray-action", action) {
        eprintln!("tray: failed to emit '{action}': {e}");
    }
}

/// Turn a stored `Hotkey` into a `Shortcut` accelerator string, in the same
/// order the plugin expects: modifiers first, then the physical key code.
fn accelerator_string(h: &Hotkey) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if h.ctrl {
        parts.push("Ctrl");
    }
    if h.shift {
        parts.push("Shift");
    }
    if h.alt {
        parts.push("Alt");
    }
    if h.meta {
        parts.push("Super");
    }
    parts.push(h.code.as_str());
    parts.join("+")
}
