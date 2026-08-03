//! Disk-versus-index reconciliation.
//!
//! STUB — implemented in Wave 2. Signatures are the contract.
//!
//! CONTRACT: run a full scan on startup AND on window focus, regardless of what
//! the file watcher reported. Watchers miss events on network mounts, cloud
//! folders, and bulk operations; the full scan is what makes the app correct
//! rather than merely usually-correct.

use crate::index::Index;
use crate::types::ReconcileReport;
use crate::vault::Vault;
use crate::Result;

/// Full scan: list every note on disk, diff against the index by
/// `(rel_path, mtime_ms, size)`, then insert/update/remove.
///
/// A file that fails to parse is recorded in `ReconcileReport::errors` and the
/// pass CONTINUES. One malformed file must never prevent the other 9,999 notes
/// from being indexed.
///
/// Performance gate: under 2 seconds for 10,000 notes on a warm cache.
pub fn full_scan(_vault: &Vault, _index: &mut Index) -> Result<ReconcileReport> {
    todo!("Wave 2: reconcile.rs")
}

/// Reconcile a single path after a watcher event. Cheaper than a full scan.
/// A path that no longer exists on disk is removed from the index.
pub fn reconcile_path(_vault: &Vault, _index: &mut Index, _rel_path: &str) -> Result<()> {
    todo!("Wave 2: reconcile.rs")
}

/// Wipe the index and re-index everything. Backs the "Rebuild index" button.
pub fn rebuild(_vault: &Vault, _index: &mut Index) -> Result<ReconcileReport> {
    todo!("Wave 2: reconcile.rs")
}
