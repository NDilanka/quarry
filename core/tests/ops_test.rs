//! Tests for note operations in `ops.rs`: create, edit, tag, reorder, merge,
//! archive, and export.

use quarry_core::error::QuarryError;
use quarry_core::ids;
use quarry_core::index::Index;
use quarry_core::ops;
use quarry_core::types::{Frontmatter, Note, NoteKind, Provenance};
use quarry_core::vault::Vault;
use std::fs;

fn fixture() -> (tempfile::TempDir, Vault, Index) {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::init(dir.path()).unwrap();
    let index = Index::open_in_memory().unwrap();
    (dir, vault, index)
}

fn make_note(body: &str, tags: &[&str], updated: &str) -> Note {
    let now = ids::now_rfc3339();
    let note_id = ids::new_note_id();
    Note {
        frontmatter: Frontmatter {
            id: note_id.clone(),
            created: now,
            updated: updated.to_string(),
            section: "inbox".to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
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
        rel_path: format!("notes/{note_id}.md"),
    }
}

fn seed(vault: &Vault, index: &mut Index, body: &str, tags: &[&str]) -> Note {
    let note = make_note(body, tags, &ids::now_rfc3339());
    let stamp = vault.create_note(&note).unwrap();
    index.upsert(&note, stamp.mtime_ms, stamp.size).unwrap();
    note
}

#[test]
fn create_writes_real_file_and_indexes() {
    let (_dir, vault, mut index) = fixture();
    let note = ops::create(
        &vault,
        &mut index,
        "First note body",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    assert!(vault.abs(&note.rel_path).unwrap().is_file());
    let (read, _) = vault.read_note(&note.rel_path).unwrap();
    assert_eq!(read.body, "First note body");
    assert_eq!(read, note);
    let hit = index.get(&note.frontmatter.id).unwrap().unwrap();
    assert_eq!(hit.id, note.frontmatter.id);
    assert_eq!(hit.rel_path, note.rel_path);
}

#[test]
fn create_extracts_inline_tags() {
    let (_dir, vault, mut index) = fixture();
    let note = ops::create(
        &vault,
        &mut index,
        "#work note about #auth",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    assert_eq!(
        note.frontmatter.tags,
        vec!["work".to_string(), "auth".to_string()]
    );
    let mut indexed = index.get(&note.frontmatter.id).unwrap().unwrap().tags;
    indexed.sort();
    assert_eq!(indexed, vec!["auth".to_string(), "work".to_string()]);
}

#[test]
fn create_assigns_increasing_order_in_section() {
    let (_dir, vault, mut index) = fixture();
    let n1 = ops::create(
        &vault,
        &mut index,
        "one",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let n2 = ops::create(
        &vault,
        &mut index,
        "two",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let other = ops::create(
        &vault,
        &mut index,
        "three",
        "work",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    assert_eq!(n1.frontmatter.order, 1024.0);
    assert_eq!(n2.frontmatter.order, 2048.0);
    assert_eq!(other.frontmatter.order, 1024.0);
    assert!(n1.frontmatter.order < n2.frontmatter.order);
}

#[test]
fn update_body_changes_body_and_bumps_updated() {
    let (_dir, vault, mut index) = fixture();
    let note = make_note("old body", &[], "2026-01-01T00:00:00Z");
    let stamp = vault.create_note(&note).unwrap();
    index.upsert(&note, stamp.mtime_ms, stamp.size).unwrap();
    let updated = ops::update_body(&vault, &mut index, &note.frontmatter.id, "new body").unwrap();
    assert_eq!(updated.body, "new body");
    assert_ne!(updated.frontmatter.updated, "2026-01-01T00:00:00Z");
    let (read, _) = vault.read_note(&note.rel_path).unwrap();
    assert_eq!(read.body, "new body");
    assert_eq!(read.frontmatter.id, note.frontmatter.id);
}

#[test]
fn update_body_preserves_frontmatter_only_tag() {
    let (_dir, vault, mut index) = fixture();
    let note = make_note("#alpha body", &["manual", "alpha"], "2026-01-01T00:00:00Z");
    let stamp = vault.create_note(&note).unwrap();
    index.upsert(&note, stamp.mtime_ms, stamp.size).unwrap();
    let updated = ops::update_body(
        &vault,
        &mut index,
        &note.frontmatter.id,
        "#alpha #beta new body",
    )
    .unwrap();
    let tags = updated.frontmatter.tags;
    assert!(tags.iter().any(|t| t == "manual"));
    assert!(tags.iter().any(|t| t == "alpha"));
    assert!(tags.iter().any(|t| t == "beta"));
}

#[test]
fn update_body_missing_id_returns_not_found() {
    let (_dir, vault, mut index) = fixture();
    let missing = "01JAAAAAAAAAAAAAAAAAAAAA".to_string();
    let err = ops::update_body(&vault, &mut index, &missing, "x").unwrap_err();
    assert!(matches!(err, QuarryError::NoteNotFound(_)));
}

#[test]
fn set_done_persists_to_disk_and_index() {
    let (_dir, vault, mut index) = fixture();
    let note = seed(&vault, &mut index, "body", &[]);
    ops::set_done(&vault, &mut index, &note.frontmatter.id, true).unwrap();
    let (read, _) = vault.read_note(&note.rel_path).unwrap();
    assert!(read.frontmatter.done);
    assert!(index.get(&note.frontmatter.id).unwrap().unwrap().done);
}

#[test]
fn set_pinned_persists_to_disk_and_index() {
    let (_dir, vault, mut index) = fixture();
    let note = seed(&vault, &mut index, "body", &[]);
    ops::set_pinned(&vault, &mut index, &note.frontmatter.id, true).unwrap();
    let (read, _) = vault.read_note(&note.rel_path).unwrap();
    assert!(read.frontmatter.pinned);
    assert!(index.get(&note.frontmatter.id).unwrap().unwrap().pinned);
}

#[test]
fn set_section_persists_to_disk_and_index() {
    let (_dir, vault, mut index) = fixture();
    let note = seed(&vault, &mut index, "body", &[]);
    ops::set_section(&vault, &mut index, &note.frontmatter.id, "projects").unwrap();
    let (read, _) = vault.read_note(&note.rel_path).unwrap();
    assert_eq!(read.frontmatter.section, "projects");
    assert_eq!(
        index.get(&note.frontmatter.id).unwrap().unwrap().section,
        "projects"
    );
}

#[test]
fn bulk_tag_adds_and_removes_across_three_notes() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "one", &["a"]);
    let n2 = seed(&vault, &mut index, "two", &["b"]);
    let n3 = seed(&vault, &mut index, "three", &["c"]);
    let ids = [
        n1.frontmatter.id.clone(),
        n2.frontmatter.id.clone(),
        n3.frontmatter.id.clone(),
    ];
    ops::bulk_tag(
        &vault,
        &mut index,
        &ids,
        &["b".to_string(), "d".to_string()],
        &["a".to_string()],
    )
    .unwrap();
    let mut t1 = index.get(&n1.frontmatter.id).unwrap().unwrap().tags;
    let mut t2 = index.get(&n2.frontmatter.id).unwrap().unwrap().tags;
    let mut t3 = index.get(&n3.frontmatter.id).unwrap().unwrap().tags;
    t1.sort();
    t2.sort();
    t3.sort();
    assert_eq!(t1, vec!["b".to_string(), "d".to_string()]);
    assert_eq!(t2, vec!["b".to_string(), "d".to_string()]);
    assert_eq!(t3, vec!["b".to_string(), "c".to_string(), "d".to_string()]);
    let (read, _) = vault.read_note(&n1.rel_path).unwrap();
    let mut disk = read.frontmatter.tags;
    disk.sort();
    assert_eq!(disk, vec!["b".to_string(), "d".to_string()]);
}

#[test]
fn bulk_tag_lowercases_added_tags() {
    let (_dir, vault, mut index) = fixture();
    let note = seed(&vault, &mut index, "body", &[]);
    ops::bulk_tag(
        &vault,
        &mut index,
        std::slice::from_ref(&note.frontmatter.id),
        &["PROMO".to_string(), "Work".to_string()],
        &[],
    )
    .unwrap();
    let mut tags = index.get(&note.frontmatter.id).unwrap().unwrap().tags;
    tags.sort();
    assert_eq!(tags, vec!["promo".to_string(), "work".to_string()]);
}

#[test]
fn reorder_gives_order_strictly_between() {
    let (_dir, vault, mut index) = fixture();
    let a = ops::create(
        &vault,
        &mut index,
        "a",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let b = ops::create(
        &vault,
        &mut index,
        "b",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let c = ops::create(
        &vault,
        &mut index,
        "c",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &c.frontmatter.id,
        Some(&a.frontmatter.id),
        Some(&b.frontmatter.id),
    )
    .unwrap();
    let a_hit = index.get(&a.frontmatter.id).unwrap().unwrap();
    let b_hit = index.get(&b.frontmatter.id).unwrap().unwrap();
    let c_hit = index.get(&c.frontmatter.id).unwrap().unwrap();
    assert!(c_hit.order > a_hit.order && c_hit.order < b_hit.order);
    let (read, _) = vault.read_note(&c.rel_path).unwrap();
    assert_eq!(read.frontmatter.order, c_hit.order);
}

#[test]
fn reorder_rewrites_only_the_moved_note() {
    let (_dir, vault, mut index) = fixture();
    let a = ops::create(
        &vault,
        &mut index,
        "a",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let b = ops::create(
        &vault,
        &mut index,
        "b",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let c = ops::create(
        &vault,
        &mut index,
        "c",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let a_before = fs::read(vault.abs(&a.rel_path).unwrap()).unwrap();
    let b_before = fs::read(vault.abs(&b.rel_path).unwrap()).unwrap();
    let c_before = fs::read(vault.abs(&c.rel_path).unwrap()).unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &c.frontmatter.id,
        Some(&a.frontmatter.id),
        Some(&b.frontmatter.id),
    )
    .unwrap();
    assert_eq!(a_before, fs::read(vault.abs(&a.rel_path).unwrap()).unwrap());
    assert_eq!(b_before, fs::read(vault.abs(&b.rel_path).unwrap()).unwrap());
    assert_ne!(c_before, fs::read(vault.abs(&c.rel_path).unwrap()).unwrap());
}

#[test]
fn reorder_before_none_places_note_before_everything() {
    let (_dir, vault, mut index) = fixture();
    let a = ops::create(
        &vault,
        &mut index,
        "a",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let b = ops::create(
        &vault,
        &mut index,
        "b",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let c = ops::create(
        &vault,
        &mut index,
        "c",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &c.frontmatter.id,
        None,
        Some(&a.frontmatter.id),
    )
    .unwrap();
    let a_hit = index.get(&a.frontmatter.id).unwrap().unwrap();
    let b_hit = index.get(&b.frontmatter.id).unwrap().unwrap();
    let c_hit = index.get(&c.frontmatter.id).unwrap().unwrap();
    assert!(c_hit.order < a_hit.order);
    assert!(c_hit.order < b_hit.order);
}

#[test]
fn reorder_after_none_places_note_after_everything() {
    let (_dir, vault, mut index) = fixture();
    let a = ops::create(
        &vault,
        &mut index,
        "a",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let b = ops::create(
        &vault,
        &mut index,
        "b",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    let c = ops::create(
        &vault,
        &mut index,
        "c",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &c.frontmatter.id,
        None,
        Some(&a.frontmatter.id),
    )
    .unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &a.frontmatter.id,
        Some(&b.frontmatter.id),
        None,
    )
    .unwrap();
    let a_hit = index.get(&a.frontmatter.id).unwrap().unwrap();
    let b_hit = index.get(&b.frontmatter.id).unwrap().unwrap();
    let c_hit = index.get(&c.frontmatter.id).unwrap().unwrap();
    assert!(a_hit.order > b_hit.order);
    assert!(a_hit.order > c_hit.order);
}

#[test]
fn reorder_rebalances_section_when_midpoint_collapses() {
    let (_dir, vault, mut index) = fixture();
    let mut a = make_note("a note", &[], "2026-01-01T00:00:00Z");
    a.frontmatter.order = 1.0;
    let stamp = vault.create_note(&a).unwrap();
    index.upsert(&a, stamp.mtime_ms, stamp.size).unwrap();
    let mut b = make_note("b note", &[], "2026-01-01T00:00:00Z");
    b.frontmatter.order = 1.0 + f64::EPSILON;
    let stamp = vault.create_note(&b).unwrap();
    index.upsert(&b, stamp.mtime_ms, stamp.size).unwrap();
    let x = ops::create(
        &vault,
        &mut index,
        "x note",
        "inbox",
        NoteKind::Note,
        Provenance::default(),
    )
    .unwrap();
    ops::reorder(
        &vault,
        &mut index,
        &x.frontmatter.id,
        Some(&a.frontmatter.id),
        Some(&b.frontmatter.id),
    )
    .unwrap();
    let a_hit = index.get(&a.frontmatter.id).unwrap().unwrap();
    let b_hit = index.get(&b.frontmatter.id).unwrap().unwrap();
    let x_hit = index.get(&x.frontmatter.id).unwrap().unwrap();
    assert!(a_hit.order < x_hit.order && x_hit.order < b_hit.order);
    for order in [a_hit.order, b_hit.order, x_hit.order] {
        assert!(
            order == 1024.0 || order == 2048.0 || order == 3072.0,
            "section was not rebalanced to even spacing, got {order}"
        );
    }
}

#[test]
fn merge_joins_bodies_with_separators() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "First body.", &[]);
    let n2 = seed(&vault, &mut index, "Second body.", &[]);
    let n3 = seed(&vault, &mut index, "Third body.", &[]);
    let ids = [
        n1.frontmatter.id.clone(),
        n2.frontmatter.id.clone(),
        n3.frontmatter.id.clone(),
    ];
    let merged = ops::merge(&vault, &mut index, &ids).unwrap();
    assert_eq!(
        merged.body,
        "First body.\n\n---\n\nSecond body.\n\n---\n\nThird body."
    );
    assert!(merged.body.contains("First body."));
    assert!(merged.body.contains("Second body."));
    assert!(merged.body.contains("Third body."));
}

#[test]
fn merge_unions_and_deduplicates_tags() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "one", &["a"]);
    let n2 = seed(&vault, &mut index, "two", &["a", "b"]);
    let n3 = seed(&vault, &mut index, "three", &["B", "c"]);
    let ids = [
        n1.frontmatter.id.clone(),
        n2.frontmatter.id.clone(),
        n3.frontmatter.id.clone(),
    ];
    let merged = ops::merge(&vault, &mut index, &ids).unwrap();
    assert_eq!(
        merged.frontmatter.tags,
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
}

#[test]
fn merge_sets_merged_from_to_source_ids() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "one", &[]);
    let n2 = seed(&vault, &mut index, "two", &[]);
    let n3 = seed(&vault, &mut index, "three", &[]);
    let ids = [
        n1.frontmatter.id.clone(),
        n2.frontmatter.id.clone(),
        n3.frontmatter.id.clone(),
    ];
    let merged = ops::merge(&vault, &mut index, &ids).unwrap();
    assert_eq!(merged.frontmatter.merged_from, ids);
}

#[test]
fn merge_archives_the_sources() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "one", &[]);
    let n2 = seed(&vault, &mut index, "two", &[]);
    let n3 = seed(&vault, &mut index, "three", &[]);
    let rels = [
        n1.rel_path.clone(),
        n2.rel_path.clone(),
        n3.rel_path.clone(),
    ];
    let ids = [
        n1.frontmatter.id.clone(),
        n2.frontmatter.id.clone(),
        n3.frontmatter.id.clone(),
    ];
    let merged = ops::merge(&vault, &mut index, &ids).unwrap();
    for rel in &rels {
        assert!(
            !vault.abs(rel).unwrap().exists(),
            "source not archived: {rel}"
        );
    }
    for id in &ids {
        assert!(index.get(id).unwrap().is_none());
    }
    assert_eq!(index.count().unwrap(), 1);
    assert_eq!(
        index.get(&merged.frontmatter.id).unwrap().unwrap().id,
        merged.frontmatter.id
    );
    let archive_dir = vault.root.join(".quarry").join("archive");
    assert_eq!(fs::read_dir(&archive_dir).unwrap().count(), 3);
}

#[test]
fn merge_empty_id_list_returns_invalid_argument() {
    let (_dir, vault, mut index) = fixture();
    let err = ops::merge(&vault, &mut index, &[]).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidArgument(_)));
}

#[test]
fn archive_removes_from_index_and_moves_file() {
    let (_dir, vault, mut index) = fixture();
    let note = seed(&vault, &mut index, "body", &[]);
    ops::archive(&vault, &mut index, &note.frontmatter.id).unwrap();
    assert!(index.get(&note.frontmatter.id).unwrap().is_none());
    assert!(!vault.abs(&note.rel_path).unwrap().exists());
    let name = note.rel_path.split('/').next_back().unwrap();
    let archived = vault.root.join(".quarry").join("archive").join(name);
    assert!(archived.is_file());
}

#[test]
fn export_markdown_contains_bodies_and_no_frontmatter() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "First export body.", &["t1"]);
    let n2 = seed(&vault, &mut index, "Second export body.", &["t2"]);
    let ids = [n1.frontmatter.id.clone(), n2.frontmatter.id.clone()];
    let out = ops::export_markdown(&vault, &ids).unwrap();
    assert!(out.starts_with("## "));
    assert!(out.contains("First export body."));
    assert!(out.contains("Second export body."));
    assert!(!out.contains("---\nid:"));
}

#[test]
fn export_json_is_valid_array_with_right_length() {
    let (_dir, vault, mut index) = fixture();
    for body in ["one", "two", "three"] {
        seed(&vault, &mut index, body, &["tag"]);
    }
    let ids: Vec<String> = index
        .all_stamps()
        .unwrap()
        .into_iter()
        .map(|(id, _, _, _)| id)
        .collect();
    let out = ops::export_json(&vault, &ids).unwrap();
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), 3);
    for element in array {
        let object = element.as_object().unwrap();
        for key in [
            "id", "created", "updated", "section", "tags", "pinned", "done", "kind", "body",
            "rel_path",
        ] {
            assert!(object.contains_key(key), "missing key {key}");
        }
    }
}

#[test]
fn copy_as_numbered_list_numbers_from_one_and_indents() {
    let (_dir, vault, mut index) = fixture();
    let n1 = seed(&vault, &mut index, "Follow up on thing", &[]);
    let n2 = seed(
        &vault,
        &mut index,
        "First line.\nSecond line.\nThird line.",
        &[],
    );
    let ids = [n1.frontmatter.id.clone(), n2.frontmatter.id.clone()];
    let out = ops::copy_as_numbered_list(&vault, &ids).unwrap();
    assert!(out.starts_with("1. Follow up on thing\n"));
    assert!(out.contains("2. First line."));
    assert!(out.contains("\n   Second line."));
    assert!(out.contains("\n   Third line."));
}
