//! Debounced vault file watching.
//!
//! STUB — implemented in Wave 2. Signatures are the contract.
//!
//! CONTRACT: cloud sync clients rewrite files in bursts, and network mounts may
//! emit no inotify events at all. Therefore: debounce at least 500 ms, and fall
//! back to polling when the vault is on a network or known-cloud path. The
//! watcher is an optimization; `reconcile::full_scan` is the correctness
//! mechanism.

use crate::types::VaultEvent;
use crate::Result;
use std::path::Path;
use std::sync::mpsc::Receiver;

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
    pub fn start(_vault_root: &Path) -> Result<(Self, Receiver<VaultEvent>)> {
        todo!("Wave 2: watcher.rs")
    }

    /// Force the polling backend, for network mounts and cloud folders.
    pub fn start_polling(
        _vault_root: &Path,
        _interval_ms: u64,
    ) -> Result<(Self, Receiver<VaultEvent>)> {
        todo!("Wave 2: watcher.rs")
    }
}

/// Heuristic: does this path look like it lives in a cloud-sync folder
/// (Dropbox, iCloud, OneDrive, Google Drive, Syncthing) or on a network mount?
/// When true, the caller should prefer [`VaultWatcher::start_polling`].
pub fn looks_like_synced_path(_path: &Path) -> bool {
    todo!("Wave 2: watcher.rs")
}
