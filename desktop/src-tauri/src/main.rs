// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Quarry desktop shell.
//!
//! ORCHESTRATOR-OWNED FILE. Implementation agents must NOT modify it.
//!
//! This crate is deliberately thin. All vault, index, search, and note logic
//! lives in `quarry-core`, which has no GUI dependency and is fully covered by
//! `cargo test`. Everything here is the part that can only be verified by
//! looking at a real window — see `docs/UI-VERIFICATION.md`.

mod capture;
mod commands;
mod platform;
mod shift_hook;
mod state;
mod tray;

use state::AppState;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // The ONLY network call Quarry ever makes, and the user can turn it off
        // in Settings. Signature verification is mandatory and cannot be
        // disabled — an update that does not verify against the public key
        // baked into this binary is refused.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState::new())
        .setup(|app| {
            tray::install(app)?;

            // The panel is created hidden at startup and kept alive for the
            // life of the process. The hotkey path is then show() + focus(),
            // never a cold start — that is what buys the sub-100ms target in
            // R1. Published Tauri benchmarks measure process startup, which is
            // the wrong metric for this app.
            state::init_panel(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_capabilities,
            commands::get_accent_color,
            commands::choose_vault,
            commands::rebuild_index,
            commands::search_notes,
            commands::count_notes,
            commands::get_note,
            commands::create_note,
            commands::create_note_with_attachments,
            commands::read_attachment,
            commands::update_note_body,
            commands::set_done,
            commands::set_pinned,
            commands::set_section,
            commands::bulk_tag,
            commands::reorder_note,
            commands::merge_notes,
            commands::archive_note,
            commands::list_sections,
            commands::list_tags,
            commands::list_conflicts,
            commands::export_notes,
            commands::capture_selection,
            commands::put_attachment,
            commands::capture_screen,
            commands::get_app_version,
            commands::check_for_update,
            commands::install_update,
            commands::set_panel_mode,
            commands::hide_panel,
            commands::reregister_hotkeys,
            commands::set_double_shift_enabled,
            commands::open_deeplink,
            commands::reveal_in_file_manager,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quarry");
}
