//! Debounced vault file watching.
//!
//! CONTRACT: cloud sync clients rewrite files in bursts, and network mounts may
//! emit no inotify events at all. Therefore: debounce at least 500 ms, and fall
//! back to polling when the vault is on a network or known-cloud path. The
//! watcher is an optimization; `reconcile::full_scan` is the correctness
//! mechanism.

use crate::error::QuarryError;
use crate::types::VaultEvent;
use crate::Result;
use notify::event::{ModifyKind, RenameMode};
use notify::{Config, EventKind, PollWatcher, RecursiveMode};
use notify_debouncer_full::{
    new_debouncer, new_debouncer_opt, DebounceEventResult, DebouncedEvent, RecommendedCache,
};
use std::path::{Component, Path};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// Minimum debounce. Do not lower this — Dropbox and OneDrive write the same
/// file several times in under a second.
pub const DEBOUNCE_MS: u64 = 500;

pub struct VaultWatcher {
    /// Holds the concrete backend (`RecommendedWatcher` or `PollWatcher`) alive.
    /// Dropping `VaultWatcher` stops the watch.
    #[allow(dead_code)]
    pub(crate) inner: Option<Box<dyn std::any::Any + Send>>,
}

impl VaultWatcher {
    /// Start watching `vault_root/notes` recursively. Returns the watcher (which
    /// must be kept alive) and a receiver of debounced [`VaultEvent`]s carrying
    /// vault-relative, forward-slashed paths.
    ///
    /// Emits [`VaultEvent::NeedsFullScan`] rather than guessing whenever the
    /// backend reports overflow, a rescan, or a directory-level change.
    pub fn start(vault_root: &Path) -> Result<(Self, Receiver<VaultEvent>)> {
        let notes_dir = vault_root.join("notes");
        if !notes_dir.is_dir() {
            return Err(QuarryError::Watch(format!(
                "notes directory does not exist: {}",
                notes_dir.display()
            )));
        }

        let (tx, rx) = channel::<VaultEvent>();
        let root = vault_root.to_path_buf();
        let tx_clone = tx.clone();

        let mut debouncer = new_debouncer(
            Duration::from_millis(DEBOUNCE_MS),
            None,
            move |result: DebounceEventResult| {
                dispatch(&root, &tx_clone, result);
            },
        )
        .map_err(|e| QuarryError::Watch(e.to_string()))?;

        debouncer
            .watch(&notes_dir, RecursiveMode::Recursive)
            .map_err(|e| QuarryError::Watch(e.to_string()))?;

        Ok((
            VaultWatcher {
                inner: Some(Box::new(debouncer)),
            },
            rx,
        ))
    }

    /// Force the polling backend, for network mounts and cloud folders.
    pub fn start_polling(
        vault_root: &Path,
        interval_ms: u64,
    ) -> Result<(Self, Receiver<VaultEvent>)> {
        let notes_dir = vault_root.join("notes");
        if !notes_dir.is_dir() {
            return Err(QuarryError::Watch(format!(
                "notes directory does not exist: {}",
                notes_dir.display()
            )));
        }

        let (tx, rx) = channel::<VaultEvent>();
        let root = vault_root.to_path_buf();
        let tx_clone = tx.clone();

        let config = Config::default().with_poll_interval(Duration::from_millis(interval_ms));

        let mut debouncer = new_debouncer_opt::<_, PollWatcher, RecommendedCache>(
            Duration::from_millis(DEBOUNCE_MS),
            None,
            move |result: DebounceEventResult| {
                dispatch(&root, &tx_clone, result);
            },
            RecommendedCache::new(),
            config,
        )
        .map_err(|e| QuarryError::Watch(e.to_string()))?;

        debouncer
            .watch(&notes_dir, RecursiveMode::Recursive)
            .map_err(|e| QuarryError::Watch(e.to_string()))?;

        Ok((
            VaultWatcher {
                inner: Some(Box::new(debouncer)),
            },
            rx,
        ))
    }
}

/// Route a batch of debounced results from the backend onto our channel.
fn dispatch(root: &Path, tx: &Sender<VaultEvent>, result: DebounceEventResult) {
    match result {
        // A backend error, watch overflow, or forced rescan: never guess.
        Err(_errors) => {
            let _ = tx.send(VaultEvent::NeedsFullScan);
        }
        Ok(events) => {
            for debounced in events {
                for event in convert(root, &debounced) {
                    // Receiver is gone: stop forwarding.
                    if tx.send(event).is_err() {
                        return;
                    }
                }
            }
        }
    }
}

/// Turn one debounced notify event into zero or more [`VaultEvent`]s.
fn convert(root: &Path, debounced: &DebouncedEvent) -> Vec<VaultEvent> {
    let path = match debounced.event.paths.first() {
        Some(p) => p,
        None => return vec![VaultEvent::NeedsFullScan],
    };
    let rel = match to_rel(root, path) {
        Some(r) => r,
        None => return vec![VaultEvent::NeedsFullScan],
    };

    // Anything under `.quarry` is app-private; ignore it entirely.
    if has_quarry_component(&rel) {
        return Vec::new();
    }

    match &debounced.event.kind {
        EventKind::Create(_) => {
            if path.is_dir() {
                vec![VaultEvent::NeedsFullScan]
            } else if is_note_rel(&rel) {
                vec![VaultEvent::Created(rel)]
            } else {
                Vec::new()
            }
        }
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
            // A complete rename: both ends are known. Report the old path as
            // removed and the new path as created.
            let from = debounced.event.paths.first();
            let to = debounced.event.paths.get(1);
            let (Some(from), Some(to)) = (from, to) else {
                return vec![VaultEvent::NeedsFullScan];
            };
            if from.is_dir() || to.is_dir() {
                return vec![VaultEvent::NeedsFullScan];
            }
            let mut out = Vec::new();
            if let Some(r) = to_rel(root, from) {
                if !has_quarry_component(&r) && is_note_rel(&r) {
                    out.push(VaultEvent::Removed(r));
                }
            }
            if let Some(r) = to_rel(root, to) {
                if !has_quarry_component(&r) && is_note_rel(&r) {
                    out.push(VaultEvent::Created(r));
                }
            }
            if out.is_empty() {
                Vec::new()
            } else {
                out
            }
        }
        // A rename/move whose other end we cannot see: don't guess.
        EventKind::Modify(ModifyKind::Name(_)) => vec![VaultEvent::NeedsFullScan],
        EventKind::Modify(_) => {
            if path.is_dir() {
                vec![VaultEvent::NeedsFullScan]
            } else if is_note_rel(&rel) {
                vec![VaultEvent::Modified(rel)]
            } else {
                Vec::new()
            }
        }
        EventKind::Remove(_) => {
            if is_note_rel(&rel) {
                vec![VaultEvent::Removed(rel)]
            } else if Path::new(&rel).extension().is_none() {
                // Extension-less remove: a directory (or a bulk remove) went
                // away, which cannot be expressed incrementally.
                vec![VaultEvent::NeedsFullScan]
            } else {
                Vec::new()
            }
        }
        _ => vec![VaultEvent::NeedsFullScan],
    }
}

/// Absolute path → vault-relative, forward-slashed string, or `None` when the
/// path is outside the vault.
fn to_rel(root: &Path, abs: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    let s = rel.to_string_lossy().replace('\\', "/");
    Some(s.trim_start_matches('/').to_string())
}

/// True when `rel` is a `.md` file directly under `notes/` — the only paths we
/// report incrementally.
fn is_note_rel(rel: &str) -> bool {
    let p = Path::new(rel);
    let mut comps = p.components();
    if !matches!(comps.next(), Some(Component::Normal(n)) if n == "notes") {
        return false;
    }
    p.extension().is_some_and(|e| e == "md")
}

/// True when any component of the vault-relative path is `.quarry`.
fn has_quarry_component(rel: &str) -> bool {
    Path::new(rel)
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n == ".quarry"))
}

/// Heuristic: does this path look like it lives in a cloud-sync folder
/// (Dropbox, iCloud, OneDrive, Google Drive, Syncthing) or on a network mount?
/// When true, the caller should prefer [`VaultWatcher::start_polling`].
///
/// Matches whole path components, case-insensitively — a component like
/// `dropboxes-research` must NOT match `dropbox`.
pub fn looks_like_synced_path(path: &Path) -> bool {
    let slashed = path.to_string_lossy().replace('\\', "/");

    // Windows UNC path (e.g. `\\server\share` or `//server/share`).
    if slashed.starts_with("//") {
        return true;
    }

    let components: Vec<&str> = slashed.split('/').filter(|c| !c.is_empty()).collect();

    // Unix network mounts live under `/net`, `/mnt`, `/media`.
    if cfg!(unix) {
        if let Some(top) = components.first() {
            if matches!(*top, "net" | "mnt" | "media") {
                return true;
            }
        }
    }

    const SYNCED: [&str; 13] = [
        "dropbox",
        "onedrive",
        "google drive",
        "googledrive",
        "icloud",
        "com~apple~clouddocs",
        "syncthing",
        "nextcloud",
        "owncloud",
        "pcloud",
        "mega",
        "yandexdisk",
        "box sync",
    ];

    components.iter().any(|c| {
        let lower = c.to_lowercase();
        SYNCED.contains(&lower.as_str())
    })
}
