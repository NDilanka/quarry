//! Tests for settings load/save and the app-data directory layout in `config.rs`.
//!
//! `QUARRY_DATA_DIR` redirects `app_data_dir`, which is what makes these tests
//! hermetic. The variable is process-global, so every test that touches it
//! takes `ENV_LOCK` first — otherwise parallel tests would race each other.
//! `DataDirGuard` restores the previous value (or removes it) on drop, even on
//! panic.

use quarry_core::config::{
    app_data_dir, default_settings, index_path_for, load_settings, save_settings, settings_path,
};
use quarry_core::{Hotkey, Keybindings, PanelMode, Settings, Theme};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct DataDirGuard {
    original: Option<OsString>,
}

impl Drop for DataDirGuard {
    fn drop(&mut self) {
        match self.original.take() {
            Some(value) => std::env::set_var("QUARRY_DATA_DIR", value),
            None => std::env::remove_var("QUARRY_DATA_DIR"),
        }
    }
}

fn with_data_dir(dir: &Path) -> DataDirGuard {
    let original = std::env::var_os("QUARRY_DATA_DIR");
    std::env::set_var("QUARRY_DATA_DIR", dir);
    DataDirGuard { original }
}

/// A temp root that actually exists. Some CI harnesses set `TMP` to a
/// non-existent path, which makes `std::env::temp_dir()` (and therefore plain
/// `tempfile::tempdir()`) fail; `TEMP`/`TMPDIR`/`USERPROFILE` usually still
/// point at a real directory.
fn scratch_root() -> PathBuf {
    for key in ["TMP", "TEMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            let candidate = PathBuf::from(value);
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let candidate = PathBuf::from(home)
            .join("AppData")
            .join("Local")
            .join("Temp");
        if candidate.is_dir() {
            return candidate;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// A tempdir created under a validated root, immune to a poisoned `TMP`.
fn test_tempdir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("quarry-config-")
        .tempdir_in(scratch_root())
        .unwrap()
}

fn non_default_settings() -> Settings {
    Settings {
        vault_path: Some(PathBuf::from("C:\\Notes\\My Vault")),
        theme: Theme::Dark,
        panel_mode: PanelMode::PinnedHud,
        panel_opacity: 0.5,
        keybindings: Keybindings {
            capture_selection: Hotkey {
                code: "KeyA".into(),
                ctrl: true,
                shift: false,
                alt: true,
                meta: false,
            },
            quick_capture: Hotkey {
                code: "KeyB".into(),
                ctrl: false,
                shift: true,
                alt: false,
                meta: true,
            },
            toggle_panel: Hotkey {
                code: "Slash".into(),
                ctrl: true,
                shift: true,
                alt: false,
                meta: false,
            },
            toggle_pinned_hud: Hotkey {
                code: "KeyZ".into(),
                ctrl: false,
                shift: false,
                alt: false,
                meta: true,
            },
        },
        start_at_login: true,
        hide_from_taskbar: true,
        opaque_window: false,
        double_shift_capture: true,
        double_shift_window_ms: 500,
        check_for_updates: false,
        semantic_search: true,
        active_section: "work".into(),
        done_display: "hide".into(),
    }
}

#[test]
fn default_settings_safety_defaults_are_false() {
    let s = default_settings();
    assert!(!s.double_shift_capture);
    assert!(!s.semantic_search);
}

#[test]
fn default_settings_vault_path_none_and_active_section_inbox() {
    let s = default_settings();
    assert_eq!(s.vault_path, None);
    assert_eq!(s.active_section, "inbox");
}

#[test]
fn default_hotkeys_use_physical_codes_not_characters() {
    let s = default_settings();
    let codes = [
        &s.keybindings.capture_selection.code,
        &s.keybindings.quick_capture.code,
        &s.keybindings.toggle_panel.code,
        &s.keybindings.toggle_pinned_hud.code,
    ];
    for code in codes {
        assert!(
            code.chars().count() != 1,
            "hotkey code must be a physical KeyboardEvent.code, got {code:?}"
        );
        assert!(
            code.chars().all(|c| c.is_ascii_alphanumeric()),
            "hotkey code must be a physical KeyboardEvent.code, got {code:?}"
        );
    }
    assert_eq!(s.keybindings.capture_selection.code, "KeyC");
    assert_eq!(s.keybindings.quick_capture.code, "KeyN");
    assert_eq!(s.keybindings.toggle_panel.code, "Space");
    assert_eq!(s.keybindings.toggle_pinned_hud.code, "KeyP");
}

#[test]
fn app_data_dir_honours_override_and_creates_directory() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let target = tmp.path().join("deep").join("nested").join("quarry-data");
    let _guard = with_data_dir(&target);
    let dir = app_data_dir().unwrap();
    assert_eq!(dir, target);
    assert!(target.is_dir());
}

#[test]
fn settings_path_is_inside_app_data_and_named_settings_json() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(tmp.path());
    let dir = app_data_dir().unwrap();
    let path = settings_path().unwrap();
    assert_eq!(path.parent(), Some(dir.as_path()));
    assert_eq!(path.file_name(), Some("settings.json".as_ref()));
}

#[test]
fn index_path_same_for_same_directory_two_spellings() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    let vault = test_tempdir();
    let plain = index_path_for(vault.path()).unwrap();
    let dotted = index_path_for(&vault.path().join(".")).unwrap();
    assert_eq!(plain, dotted);
}

#[test]
fn index_path_differs_for_different_vaults() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    let v1 = test_tempdir();
    let v2 = test_tempdir();
    assert_ne!(
        index_path_for(v1.path()).unwrap(),
        index_path_for(v2.path()).unwrap()
    );
}

#[test]
fn index_path_parent_directory_is_created() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    let vault = test_tempdir();
    let path = index_path_for(vault.path()).unwrap();
    assert_eq!(path.file_name(), Some("index.sqlite".as_ref()));
    let parent = path.parent().unwrap();
    assert!(parent.is_dir());
}

#[test]
fn load_settings_missing_file_returns_defaults_without_writing() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    assert_eq!(load_settings().unwrap(), default_settings());
    assert!(!settings_path().unwrap().exists());
}

#[test]
fn save_then_load_round_trips_non_default_settings() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    let settings = non_default_settings();
    save_settings(&settings).unwrap();
    assert_eq!(load_settings().unwrap(), settings);
}

#[test]
fn load_settings_corrupt_file_backs_up_and_returns_defaults() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    let path = settings_path().unwrap();
    std::fs::write(&path, "{not json").unwrap();
    assert_eq!(load_settings().unwrap(), default_settings());
    assert!(path.with_extension("json.bak").exists());
    assert!(!path.exists());
}

#[test]
fn load_settings_subset_of_keys_fills_rest_from_defaults() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    std::fs::write(settings_path().unwrap(), r#"{"theme":"dark"}"#).unwrap();
    let s = load_settings().unwrap();
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(s.vault_path, None);
    assert_eq!(s.active_section, "inbox");
    assert!(!s.double_shift_capture);
    assert!(s.check_for_updates);
    assert_eq!(s.panel_opacity, 1.0);
}

#[test]
fn load_settings_unknown_extra_key_still_succeeds() {
    let _lock = env_lock();
    let tmp = test_tempdir();
    let _guard = with_data_dir(&tmp.path().join("data"));
    std::fs::write(
        settings_path().unwrap(),
        r#"{"theme":"light","totally_unknown":42}"#,
    )
    .unwrap();
    let s = load_settings().unwrap();
    assert_eq!(s.theme, Theme::Light);
    assert_eq!(s.done_display, "dim");
    assert_eq!(s.active_section, "inbox");
}
