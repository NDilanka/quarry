//! Disk-versus-index reconciliation.
//!
//! CONTRACT: run a full scan on startup AND on window focus, regardless of what
//! the file watcher reported. Watchers miss events on network mounts, cloud
//! folders, and bulk operations; the full scan is what makes the app correct
//! rather than merely usually-correct.
//!
//! SYNC-SAFETY RULE 10: a read error is retryable, never a deletion. A note is
//! removed from the index ONLY when its path is genuinely absent from disk.
//! That is what this module does: malformed or unreadable files are reported,
//! never evicted.

use crate::error::QuarryError;
use crate::index::Index;
use crate::types::{Note, ReconcileReport};
use crate::vault::Vault;
use crate::Result;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::time::Instant;

/// How many notes are flushed per `upsert_many` call. One big batched call per
/// note is the difference between a ~1s scan and a 40s one, but a single
/// unbounded transaction is harder on SQLite; 1000 keeps each commit small.
const BATCH_SIZE: usize = 1000;

/// Full scan: list every note on disk, diff against the index by
/// `(rel_path, mtime_ms, size)`, then insert/update/remove.
///
/// A file that fails to parse is recorded in `ReconcileReport::errors` and the
/// pass CONTINUES. One malformed file must never prevent the other 9,999 notes
/// from being indexed.
///
/// Performance gate: under 2 seconds for 10,000 notes on a warm cache.
pub fn full_scan(vault: &Vault, index: &mut Index) -> Result<ReconcileReport> {
    let start = Instant::now();
    let mut report = ReconcileReport::default();

    let disk = vault.scan()?;
    report.scanned = disk.notes.len();

    let on_disk: HashSet<&str> = disk.notes.iter().map(|(rel, _)| rel.as_str()).collect();
    let index_stamps: HashMap<String, (i64, u64)> = index
        .all_stamps()?
        .into_iter()
        .map(|(_, rel, mtime_ms, size)| (rel, (mtime_ms, size)))
        .collect();

    let mut batch: Vec<(Note, i64, u64)> = Vec::new();

    for (rel, disk_stamp) in &disk.notes {
        match index_stamps.get(rel.as_str()) {
            None => {
                // New on disk, absent from the index: an insert.
                match vault.read_note(rel) {
                    Ok((note, stamp)) => {
                        batch.push((note, stamp.mtime_ms, stamp.size));
                        report.inserted += 1;
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(index, &mut batch)?;
                        }
                    }
                    Err(e) => report.errors.push(format!("{rel}: {e}")),
                }
            }
            Some(stored) => {
                // Already indexed: only touch the file if its stamp moved.
                if disk_stamp.mtime_ms == stored.0 && disk_stamp.size == stored.1 {
                    continue;
                }
                match vault.read_note(rel) {
                    Ok((note, stamp)) => {
                        batch.push((note, stamp.mtime_ms, stamp.size));
                        report.updated += 1;
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(index, &mut batch)?;
                        }
                    }
                    Err(e) => report.errors.push(format!("{rel}: {e}")),
                }
            }
        }
    }
    flush_batch(index, &mut batch)?;

    for rel in index_stamps.keys() {
        if !on_disk.contains(rel.as_str()) {
            index.remove_by_path(rel)?;
            report.removed += 1;
        }
    }

    report.conflicts = disk.conflicts.into_iter().map(|c| c.rel_path).collect();

    report.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(report)
}

/// Reconcile a single path after a watcher event. Cheaper than a full scan.
/// A path that no longer exists on disk is removed from the index.
pub fn reconcile_path(vault: &Vault, index: &mut Index, rel_path: &str) -> Result<()> {
    match vault.read_note(rel_path) {
        Ok((note, stamp)) => {
            index.upsert(&note, stamp.mtime_ms, stamp.size)?;
            Ok(())
        }
        Err(e) if is_not_found(&e) => {
            // Genuinely absent: evict. Only `ErrorKind::NotFound` proves the
            // path is gone — `Path::exists()` would also report false for a
            // permission error, which is precisely the transient case rule 10
            // forbids treating as a deletion.
            index.remove_by_path(rel_path)?;
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Wipe the index and re-index everything. Backs the "Rebuild index" button.
pub fn rebuild(vault: &Vault, index: &mut Index) -> Result<ReconcileReport> {
    index.clear()?;
    full_scan(vault, index)
}

/// Push pending inserts/updates into the index in `BATCH_SIZE`-sized chunks.
/// `upsert_many` wraps each chunk in one transaction.
fn flush_batch(index: &mut Index, batch: &mut Vec<(Note, i64, u64)>) -> Result<()> {
    for chunk in batch.chunks(BATCH_SIZE) {
        index.upsert_many(chunk)?;
    }
    batch.clear();
    Ok(())
}

fn is_not_found(e: &QuarryError) -> bool {
    matches!(e, QuarryError::Io { source, .. } if source.kind() == ErrorKind::NotFound)
}
