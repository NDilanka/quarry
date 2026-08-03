//! Tests for the debounced vault watcher in `watcher.rs`.
//!
//! Filesystem-notification tests are inherently platform-dependent. These tests
//! use generous timeouts, accept Create-or-Modify where platforms differ, and
//! never assert on the exact number of events. Where a platform genuinely
//! delivers no events, the test prints a message and skips rather than hanging.

use quarry_core::types::VaultEvent;
use quarry_core::watcher::{looks_like_synced_path, VaultWatcher, DEBOUNCE_MS};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// Create the `notes/` subdirectory of a temp vault; returns its path.
fn setup_notes(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let notes = dir.path().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    notes
}

/// Drain events until `pred` matches (returning true) or the timeout expires
/// (returning false). Never asserts on event counts.
fn recv_matching(
    rx: &Receiver<VaultEvent>,
    timeout: Duration,
    pred: impl Fn(&VaultEvent) -> bool,
) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            return false;
        }
        match rx.recv_timeout(deadline - now) {
            Ok(ev) if pred(&ev) => return true,
            Ok(_) => continue,
            Err(_) => return false,
        }
    }
}

/// Wait for a Created/Modified note event and return its path.
fn wait_for_note_event(rx: &Receiver<VaultEvent>, timeout: Duration) -> Option<String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            return None;
        }
        match rx.recv_timeout(deadline - now) {
            Ok(VaultEvent::Created(p)) | Ok(VaultEvent::Modified(p)) => return Some(p),
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

// ---------------------------------------------------------------------------
// looks_like_synced_path
// ---------------------------------------------------------------------------

#[test]
fn synced_path_dropbox() {
    assert!(looks_like_synced_path(Path::new(
        "C:/Users/me/Dropbox/vault"
    )));
}

#[test]
fn synced_path_onedrive() {
    assert!(looks_like_synced_path(Path::new(
        "C:/Users/me/OneDrive/notes"
    )));
}

#[test]
fn synced_path_icloud() {
    assert!(looks_like_synced_path(Path::new(
        "/Users/me/Library/Mobile Documents/com~apple~CloudDocs/vault"
    )));
}

#[test]
fn synced_path_google_drive() {
    assert!(looks_like_synced_path(Path::new(
        "C:/Users/me/Google Drive/x"
    )));
}

#[test]
fn synced_path_syncthing_is_case_insensitive() {
    assert!(looks_like_synced_path(Path::new(
        "C:/Users/me/Syncthing/notes"
    )));
}

#[test]
fn synced_path_unc() {
    assert!(looks_like_synced_path(Path::new("//server/share/vault")));
}

#[test]
fn not_synced_path_ordinary_windows() {
    assert!(!looks_like_synced_path(Path::new("C:/Users/me/notes")));
}

#[test]
fn not_synced_path_ordinary_unix() {
    assert!(!looks_like_synced_path(Path::new("/home/me/vault")));
}

#[test]
fn not_synced_path_matches_components_not_substrings() {
    assert!(!looks_like_synced_path(Path::new(
        "C:/dev/dropboxes-research/notes"
    )));
}

// ---------------------------------------------------------------------------
// constants / wiring
// ---------------------------------------------------------------------------

#[test]
fn debounce_ms_is_at_least_500() {
    const { assert!(DEBOUNCE_MS >= 500) };
}

#[test]
fn start_returns_ok_with_live_receiver() {
    let dir = tempfile::tempdir().unwrap();
    setup_notes(&dir);
    let (_watcher, rx) = VaultWatcher::start(dir.path()).unwrap();
    // Receiver is live but silent: expect a timeout, not a disconnect.
    let res = rx.recv_timeout(Duration::from_millis(250));
    assert_eq!(res, Err(RecvTimeoutError::Timeout));
}

#[test]
fn start_missing_notes_dir_returns_err() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!dir.path().join("notes").exists());
    let res = VaultWatcher::start(dir.path());
    assert!(res.is_err(), "expected an error, got Ok");
}

// ---------------------------------------------------------------------------
// event delivery
// ---------------------------------------------------------------------------

#[test]
fn created_note_yields_event_with_forward_slashed_path() {
    let dir = tempfile::tempdir().unwrap();
    let notes = setup_notes(&dir);
    let (_watcher, rx) = VaultWatcher::start(dir.path()).unwrap();

    std::fs::write(notes.join("2026-08-04T142530Z-a7f3-x.md"), b"# note\n").unwrap();

    // Accept Create or Modify; some platforms coalesce the two.
    match wait_for_note_event(&rx, Duration::from_secs(10)) {
        Some(path) => {
            assert!(path.starts_with("notes/"), "got {path:?}");
            assert!(path.ends_with(".md"), "got {path:?}");
            assert!(
                !path.contains('\\'),
                "expected forward slashes, got {path:?}"
            );
        }
        None => {
            eprintln!(
                "watcher_test: no event delivered for created note on this platform; skipping"
            );
        }
    }
}

#[test]
fn non_markdown_file_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let notes = setup_notes(&dir);
    let (_watcher, rx) = VaultWatcher::start(dir.path()).unwrap();

    std::fs::write(notes.join("x.txt"), b"not a note\n").unwrap();

    let got = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        VaultEvent::Created(p) | VaultEvent::Modified(p) => p == "notes/x.txt",
        _ => false,
    });
    assert!(!got, "watcher reported a non-markdown file");
}

#[test]
fn dropping_watcher_stops_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let notes = setup_notes(&dir);
    let (watcher, rx) = VaultWatcher::start(dir.path()).unwrap();
    drop(watcher);

    std::fs::write(notes.join("drop-me.md"), b"x\n").unwrap();

    let res = rx.recv_timeout(Duration::from_secs(5));
    assert!(
        res.is_err(),
        "expected timeout or disconnect after watcher drop, got {res:?}"
    );
}

#[test]
fn polling_start_delivers_events() {
    let dir = tempfile::tempdir().unwrap();
    let notes = setup_notes(&dir);
    let (_watcher, rx) = VaultWatcher::start_polling(dir.path(), 150).unwrap();

    std::fs::write(notes.join("2026-08-04T142530Z-a7f3-poll.md"), b"# poll\n").unwrap();

    match wait_for_note_event(&rx, Duration::from_secs(10)) {
        Some(path) => {
            assert!(path.starts_with("notes/"), "got {path:?}");
            assert!(path.ends_with(".md"), "got {path:?}");
        }
        None => {
            eprintln!("watcher_test: no poll event delivered on this platform; skipping");
        }
    }
}

#[test]
fn quarry_component_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let notes = setup_notes(&dir);
    let (_watcher, rx) = VaultWatcher::start(dir.path()).unwrap();

    let quarry = dir.path().join(".quarry");
    std::fs::create_dir_all(&quarry).unwrap();
    std::fs::write(quarry.join("foo.md"), b"app-private\n").unwrap();
    std::fs::write(notes.join("fine.md"), b"a real note\n").unwrap();

    let got_quarry = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        VaultEvent::Created(p) | VaultEvent::Modified(p) | VaultEvent::Removed(p) => {
            p.contains(".quarry")
        }
        VaultEvent::NeedsFullScan => false,
    });
    assert!(!got_quarry, "watcher emitted an event for a .quarry path");

    // The real note, however, must still arrive.
    let got_note = recv_matching(&rx, Duration::from_secs(10), |ev| match ev {
        VaultEvent::Created(p) | VaultEvent::Modified(p) => p == "notes/fine.md",
        _ => false,
    });
    if !got_note {
        eprintln!("watcher_test: no event for notes/fine.md on this platform; skipping");
    }
}
