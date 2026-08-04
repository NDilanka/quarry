//! Tests for disk-versus-index reconciliation in `reconcile.rs`.

use quarry_core::error::QuarryError;
use quarry_core::frontmatter;
use quarry_core::ids;
use quarry_core::index::Index;
use quarry_core::reconcile::{full_scan, rebuild, reconcile_path};
use quarry_core::types::{Frontmatter, Note, NoteKind, Provenance};
use quarry_core::vault::Vault;
use std::fs;

fn make_note(body: &str, section: &str) -> Note {
    let created = ids::now_rfc3339();
    let slug = ids::slugify(body, 40);
    let rel_path = ids::note_filename(&created, &slug);
    Note {
        frontmatter: Frontmatter {
            id: ids::new_note_id(),
            created: created.clone(),
            updated: created,
            section: section.to_string(),
            tags: Vec::new(),
            pinned: false,
            done: false,
            order: 1024.0,
            kind: NoteKind::Note,
            source: Provenance::default(),
            attachments: Vec::new(),
            merged_from: Vec::new(),
            pinned_action: false,
            remind: None,
        },
        body: body.to_string(),
        rel_path,
    }
}

fn init_vault(dir: &tempfile::TempDir) -> Vault {
    Vault::init(dir.path()).unwrap()
}

fn write_raw(vault: &Vault, rel: &str, contents: &str) {
    let abs = vault.abs(rel).unwrap();
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&abs, contents).unwrap();
}

#[test]
fn full_scan_empty_vault() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let mut index = Index::open_in_memory().unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.scanned, 0);
    assert_eq!(report.inserted, 0);
    assert_eq!(report.updated, 0);
    assert_eq!(report.removed, 0);
    assert!(report.errors.is_empty());
    assert!(report.conflicts.is_empty());
    assert_eq!(index.count().unwrap(), 0);
}

#[test]
fn full_scan_indexes_three_notes() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    for i in 0..3 {
        vault
            .create_note(&make_note(&format!("Note number {i}"), "inbox"))
            .unwrap();
    }
    let mut index = Index::open_in_memory().unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.scanned, 3);
    assert_eq!(report.inserted, 3);
    assert_eq!(report.updated, 0);
    assert_eq!(report.removed, 0);
    assert!(report.errors.is_empty());
    assert_eq!(index.count().unwrap(), 3);
}

#[test]
fn full_scan_twice_skips_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    for i in 0..3 {
        vault
            .create_note(&make_note(&format!("Note number {i}"), "inbox"))
            .unwrap();
    }
    let mut index = Index::open_in_memory().unwrap();
    let first = full_scan(&vault, &mut index).unwrap();
    assert_eq!(first.inserted, 3);
    let second = full_scan(&vault, &mut index).unwrap();
    assert_eq!(second.inserted, 0);
    assert_eq!(second.updated, 0);
    assert_eq!(second.removed, 0);
    assert!(second.errors.is_empty());
    assert_eq!(index.count().unwrap(), 3);
}

#[test]
fn full_scan_detects_modified_file() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&make_note("Original body.", "inbox"))
        .unwrap();
    let mut index = Index::open_in_memory().unwrap();
    full_scan(&vault, &mut index).unwrap();
    let rels = vault.list_note_paths().unwrap();
    let (note, stamp) = vault.read_note(&rels[0]).unwrap();
    let mut edited = note.clone();
    edited.body = "Edited body text.".to_string();
    vault.write_note(&edited, stamp).unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.updated, 1);
    assert_eq!(report.inserted, 0);
    assert_eq!(report.removed, 0);
    assert!(report.errors.is_empty());
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn full_scan_detects_deleted_file() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    for i in 0..2 {
        vault
            .create_note(&make_note(&format!("Note number {i}"), "inbox"))
            .unwrap();
    }
    let mut index = Index::open_in_memory().unwrap();
    full_scan(&vault, &mut index).unwrap();
    assert_eq!(index.count().unwrap(), 2);
    let rels = vault.list_note_paths().unwrap();
    fs::remove_file(vault.abs(&rels[0]).unwrap()).unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(report.inserted, 0);
    assert_eq!(report.updated, 0);
    assert!(report.errors.is_empty());
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn malformed_file_does_not_abort_scan() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&make_note("A healthy note.", "inbox"))
        .unwrap();
    let malformed_rel = "notes/2026-08-04T140000Z-ffff-malformed.md";
    write_raw(
        &vault,
        malformed_rel,
        "this is not a note, no frontmatter at all\n",
    );
    let mut index = Index::open_in_memory().unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.inserted, 1);
    assert_eq!(report.scanned, 2);
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains(malformed_rel));
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn malformed_file_previously_indexed_is_not_removed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&make_note("Healthy body.", "inbox"))
        .unwrap();
    let mut index = Index::open_in_memory().unwrap();
    full_scan(&vault, &mut index).unwrap();
    assert_eq!(index.count().unwrap(), 1);
    let rels = vault.list_note_paths().unwrap();
    let rel = rels[0].clone();
    write_raw(&vault, &rel, "corrupted: no frontmatter\n");
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains(&rel));
    assert_eq!(report.updated, 0);
    assert_eq!(report.removed, 0);
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn conflicts_listed_and_not_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&make_note("A healthy note.", "inbox"))
        .unwrap();
    let conflict_rel = "notes/2026-08-04T120000Z-a1b2-note.sync-conflict-20260804-120000-ABCDEF.md";
    write_raw(
        &vault,
        conflict_rel,
        "---\nid: 01J8XQ4T7M9K2P5R8V0W3Y6Z1B\ncreated: 2026-08-04T12:00:00Z\nupdated: 2026-08-04T12:00:00Z\n---\nconflict body\n",
    );
    let mut index = Index::open_in_memory().unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert!(report.conflicts.iter().any(|c| c == conflict_rel));
    assert_eq!(report.scanned, 1);
    assert_eq!(index.count().unwrap(), 1);
    let stamps = index.all_stamps().unwrap();
    assert!(!stamps.iter().any(|(_, rel, _, _)| rel == conflict_rel));
}

#[test]
fn reconcile_path_inserts_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = make_note("Fresh capture.", "inbox");
    vault.create_note(&note).unwrap();
    let mut index = Index::open_in_memory().unwrap();
    reconcile_path(&vault, &mut index, &note.rel_path).unwrap();
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn reconcile_path_updates_modified_file() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = make_note("First body text.", "inbox");
    vault.create_note(&note).unwrap();
    let mut index = Index::open_in_memory().unwrap();
    reconcile_path(&vault, &mut index, &note.rel_path).unwrap();
    let (current, stamp) = vault.read_note(&note.rel_path).unwrap();
    let mut edited = current.clone();
    edited.body = "Second body text entirely different.".to_string();
    vault.write_note(&edited, stamp).unwrap();
    reconcile_path(&vault, &mut index, &note.rel_path).unwrap();
    let hit = index.get(&note.frontmatter.id).unwrap().unwrap();
    assert!(hit.snippet.contains("Second body"));
    assert_eq!(index.count().unwrap(), 1);
}

#[test]
fn reconcile_path_removes_deleted_file() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = make_note("Doomed note.", "inbox");
    vault.create_note(&note).unwrap();
    let mut index = Index::open_in_memory().unwrap();
    reconcile_path(&vault, &mut index, &note.rel_path).unwrap();
    assert_eq!(index.count().unwrap(), 1);
    fs::remove_file(vault.abs(&note.rel_path).unwrap()).unwrap();
    reconcile_path(&vault, &mut index, &note.rel_path).unwrap();
    assert_eq!(index.count().unwrap(), 0);
}

#[test]
fn reconcile_path_malformed_returns_err() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let malformed_rel = "notes/2026-08-04T150000Z-bead-malformed.md";
    write_raw(&vault, malformed_rel, "no frontmatter block here\n");
    let mut index = Index::open_in_memory().unwrap();
    let err = reconcile_path(&vault, &mut index, malformed_rel).unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
    assert_eq!(index.count().unwrap(), 0);
}

#[test]
fn rebuild_corrects_corrupt_index() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    for i in 0..2 {
        vault
            .create_note(&make_note(&format!("Note number {i}"), "inbox"))
            .unwrap();
    }
    let mut index = Index::open_in_memory().unwrap();
    full_scan(&vault, &mut index).unwrap();
    assert_eq!(index.count().unwrap(), 2);
    let bogus = make_note("Bogus ghost note.", "inbox");
    index.upsert(&bogus, 1, 1).unwrap();
    assert_eq!(index.count().unwrap(), 3);
    let report = rebuild(&vault, &mut index).unwrap();
    assert_eq!(report.inserted, 2);
    assert_eq!(report.scanned, 2);
    assert_eq!(index.count().unwrap(), 2);
    let stamps = index.all_stamps().unwrap();
    assert!(!stamps.iter().any(|(_, rel, _, _)| rel == &bogus.rel_path));
}

#[test]
fn report_elapsed_and_scanned_populated() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    for i in 0..3 {
        vault
            .create_note(&make_note(&format!("Note number {i}"), "inbox"))
            .unwrap();
    }
    let mut index = Index::open_in_memory().unwrap();
    let report = full_scan(&vault, &mut index).unwrap();
    assert_eq!(report.scanned, 3);
    assert_eq!(report.inserted, 3);
    // Not `> 0`: scanning three notes takes under a millisecond on Linux and
    // macOS, so a positive-duration assertion fails whenever the code is fast.
    // Bound it instead — this catches a hang or a runaway loop, which is the
    // only thing worth asserting about a duration here.
    assert!(
        report.elapsed_ms < 10_000,
        "scan took {} ms",
        report.elapsed_ms
    );
    assert_eq!(index.count().unwrap(), 3);
}

/// Write 10,000 notes straight to disk with plain `fs::write` (no fsync, no
/// temp-file + rename) so fixture generation is not what the scan timings
/// measure. Returns the generation duration, printed separately from the scan.
fn write_10k_notes(vault: &Vault) -> std::time::Duration {
    let start = std::time::Instant::now();
    let mut note = make_note("note body 0", "inbox");
    for i in 0..10_000 {
        note.frontmatter.id = ids::new_note_id();
        note.body = format!("note body {i}");
        note.frontmatter.created = ids::now_rfc3339();
        note.frontmatter.updated = note.frontmatter.created.clone();
        note.rel_path =
            ids::note_filename(&note.frontmatter.created, &ids::slugify(&note.body, 40));
        let contents = frontmatter::serialize(&note.frontmatter, &note.body).unwrap();
        let abs = vault.abs(&note.rel_path).unwrap();
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&abs, contents).unwrap();
    }
    assert_eq!(vault.list_note_paths().unwrap().len(), 10_000);
    start.elapsed()
}

/// Cold + warm 10k gates in ONE test: the fixture is built once and the warm
/// scan runs serially after the cold scan on the same vault and index. Splitting
/// them into two tests would make cargo run them concurrently, so the warm scan
/// would be measured while the cold scan hammers the disk.
#[test]
fn full_scan_10k_cold_under_5s_and_warm_under_500ms() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let gen = write_10k_notes(&vault);
    println!("FIXTURE GEN (10k, no fsync): {:?}", gen);

    let mut index = Index::open_in_memory().unwrap();
    let cold = full_scan(&vault, &mut index).unwrap();
    println!("COLD full_scan 10k elapsed_ms: {}", cold.elapsed_ms);
    assert_eq!(cold.inserted, 10_000);
    assert!(cold.errors.is_empty());
    assert_eq!(index.count().unwrap(), 10_000);
    assert!(
        cold.elapsed_ms < 5000,
        "cold full_scan of 10k notes took {} ms (gate: < 5000 ms)",
        cold.elapsed_ms
    );

    let warm = full_scan(&vault, &mut index).unwrap();
    println!("WARM full_scan 10k elapsed_ms: {}", warm.elapsed_ms);
    assert_eq!(warm.inserted, 0);
    assert_eq!(warm.updated, 0);
    assert_eq!(warm.removed, 0);
    assert!(warm.errors.is_empty());
    assert!(
        warm.elapsed_ms < 500,
        "warm full_scan of 10k notes took {} ms (gate: < 500 ms)",
        warm.elapsed_ms
    );
}

/// Manual profiling aid: breaks a 10k scan into LIST / READ+PARSE / READ+UPSERT
/// phases and prints each. Ignored so `cargo test` does not pay for a second
/// 10k fixture. Run it explicitly:
/// `cargo test -p quarry-core --release --test reconcile_test bench_phases -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_phases() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let t0 = std::time::Instant::now();
    let mut note = make_note("note body 0", "inbox");
    for i in 0..10_000 {
        note.frontmatter.id = ids::new_note_id();
        note.body = format!("note body {i}");
        note.frontmatter.created = ids::now_rfc3339();
        note.frontmatter.updated = note.frontmatter.created.clone();
        note.rel_path =
            ids::note_filename(&note.frontmatter.created, &ids::slugify(&note.body, 40));
        let contents = frontmatter::serialize(&note.frontmatter, &note.body).unwrap();
        let abs = vault.abs(&note.rel_path).unwrap();
        fs::write(&abs, contents).unwrap();
    }
    println!("GEN: {:?}", t0.elapsed());

    let t1 = std::time::Instant::now();
    let paths = vault.list_note_paths().unwrap();
    println!("LIST: {:?} ({} paths)", t1.elapsed(), paths.len());

    let t2 = std::time::Instant::now();
    for p in &paths {
        let _ = vault.read_note(p).unwrap();
    }
    println!("READ+PARSE 10k: {:?}", t2.elapsed());

    let mut index = Index::open_in_memory().unwrap();
    let t3 = std::time::Instant::now();
    let mut batch = Vec::new();
    for p in &paths {
        let (n, s) = vault.read_note(p).unwrap();
        batch.push((n, s.mtime_ms, s.size));
        if batch.len() >= 1000 {
            index.upsert_many(&batch).unwrap();
            batch.clear();
        }
    }
    index.upsert_many(&batch).unwrap();
    println!("READ+UPSERT(batched): {:?}", t3.elapsed());
}
