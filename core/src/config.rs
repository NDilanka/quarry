//! Settings load/save and the app-data directory layout.

use crate::types::{Hotkey, Keybindings, PanelMode, Settings, Theme};
use crate::{QuarryError, Result};
use std::path::{Path, PathBuf};

/// `%APPDATA%\quarry` / `~/Library/Application Support/quarry` /
/// `$XDG_DATA_HOME/quarry` (falling back to `~/.local/share/quarry`).
///
/// CONTRACT: nothing under this directory is ever placed inside the user's
/// vault, and nothing here is authoritative — it is all rebuildable.
///
/// An override environment variable `QUARRY_DATA_DIR`, when set, wins over the
/// platform logic and is what makes this function testable.
pub fn app_data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("QUARRY_DATA_DIR") {
        let path = PathBuf::from(dir);
        std::fs::create_dir_all(&path).map_err(|e| QuarryError::io(&path, e))?;
        return Ok(path);
    }

    let base: PathBuf;
    if cfg!(target_os = "windows") {
        let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
            QuarryError::InvalidArgument("APPDATA is not set; cannot locate app data".to_string())
        })?;
        base = PathBuf::from(appdata).join("quarry");
    } else if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").ok_or_else(|| {
            QuarryError::InvalidArgument("HOME is not set; cannot locate app data".to_string())
        })?;
        base = PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("quarry");
    } else {
        match std::env::var_os("XDG_DATA_HOME") {
            Some(xdg) => base = PathBuf::from(xdg).join("quarry"),
            None => {
                let home = std::env::var_os("HOME").ok_or_else(|| {
                    QuarryError::InvalidArgument(
                        "neither XDG_DATA_HOME nor HOME is set; cannot locate app data".to_string(),
                    )
                })?;
                base = PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("quarry");
            }
        }
    }

    std::fs::create_dir_all(&base).map_err(|e| QuarryError::io(&base, e))?;
    Ok(base)
}

/// Stable per-vault key derived from the canonicalized, lowercased,
/// forward-slashed vault path, hashed with blake3. Computed inline so this
/// module never depends on `ids::vault_key`.
fn vault_key(vault_path: &Path) -> Result<String> {
    let canonical =
        std::fs::canonicalize(vault_path).map_err(|e| QuarryError::io(vault_path, e))?;
    let normalized = canonical
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    Ok(blake3::hash(normalized.as_bytes()).to_hex().to_string())
}

/// `<app-data>/vaults/<vault_key>/index.sqlite`
pub fn index_path_for(vault_path: &Path) -> Result<PathBuf> {
    let path = app_data_dir()?
        .join("vaults")
        .join(vault_key(vault_path)?)
        .join("index.sqlite");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| QuarryError::io(parent, e))?;
    }
    Ok(path)
}

/// `<app-data>/settings.json`
pub fn settings_path() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("settings.json"))
}

/// Move a corrupt settings file aside to `settings.json.bak`, overwriting any
/// previous backup. Failures here are deliberately swallowed: the app must
/// start even when the settings file cannot be moved.
fn backup_corrupt(path: &Path) {
    let bak = path.with_extension("json.bak");
    let _ = std::fs::rename(path, &bak);
}

/// Load settings, or return [`default_settings`] when the file is absent.
///
/// ROBUSTNESS CONTRACT: a corrupt or partially-unknown settings file must NOT
/// prevent the app from starting. Unknown keys are ignored; missing keys take
/// their default; an unparseable file is backed up to `settings.json.bak` and
/// replaced with defaults.
pub fn load_settings() -> Result<Settings> {
    let path = settings_path()?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(default_settings()),
        Err(e) => return Err(QuarryError::io(&path, e)),
    };

    let loaded: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(_) => {
            backup_corrupt(&path);
            return Ok(default_settings());
        }
    };

    let mut merged = serde_json::to_value(default_settings())?;
    let defaults = match merged.as_object_mut() {
        Some(obj) => obj,
        None => return Ok(default_settings()),
    };
    if let Some(overrides) = loaded.as_object() {
        for (key, value) in overrides {
            defaults.insert(key.clone(), value.clone());
        }
    }

    match serde_json::from_value(merged) {
        Ok(settings) => Ok(settings),
        Err(_) => {
            backup_corrupt(&path);
            Ok(default_settings())
        }
    }
}

pub fn save_settings(s: &Settings) -> Result<()> {
    let path = settings_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| QuarryError::io(parent, e))?;
    }
    let json = serde_json::to_string_pretty(s)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| QuarryError::io(&tmp, e))?;
    std::fs::rename(&tmp, &path).map_err(|e| QuarryError::io(&path, e))?;
    Ok(())
}

/// A default modifier set: `Ctrl+Shift` everywhere except macOS, where `Meta`
/// replaces Ctrl (and Ctrl stays off).
fn default_modifier() -> (bool, bool) {
    if cfg!(target_os = "macos") {
        (false, true) // (ctrl, meta)
    } else {
        (true, false)
    }
}

fn default_hotkey(code: &str) -> Hotkey {
    let (ctrl, meta) = default_modifier();
    Hotkey {
        code: code.to_string(),
        ctrl,
        shift: true,
        alt: false,
        meta,
    }
}

/// Platform-appropriate defaults.
///
/// Defaults that are NOT negotiable:
///  - `double_shift_capture: false` — it needs a low-level keyboard hook.
///  - `semantic_search: false` — it triggers a 46 MB model download.
///  - `vault_path: None` — first run asks the user to choose a folder.
///
/// Default hotkeys are stored by physical `code`, never by character: capture
/// `Ctrl+Shift+KeyC`, quick capture `Ctrl+Shift+KeyN`, toggle panel
/// `Ctrl+Shift+Space`, pinned HUD `Ctrl+Shift+KeyP`. Meta replaces Ctrl on macOS.
pub fn default_settings() -> Settings {
    Settings {
        vault_path: None,
        theme: Theme::System,
        panel_mode: PanelMode::Normal,
        panel_opacity: 1.0,
        keybindings: Keybindings {
            capture_selection: default_hotkey("KeyC"),
            quick_capture: default_hotkey("KeyN"),
            toggle_panel: default_hotkey("Space"),
            toggle_pinned_hud: default_hotkey("KeyP"),
        },
        start_at_login: false,
        hide_from_taskbar: false,
        opaque_window: false,
        double_shift_capture: false,
        double_shift_window_ms: 300,
        check_for_updates: true,
        semantic_search: false,
        active_section: "inbox".to_string(),
        done_display: "dim".to_string(),
    }
}
