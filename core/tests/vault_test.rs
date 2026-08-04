//! Tests for vault file I/O in `vault.rs` — the only module that touches user
//! notes on disk.

use quarry_core::error::QuarryError;
use quarry_core::ids;
use quarry_core::types::{Frontmatter, Note, NoteKind, Provenance, SCHEMA_VERSION};
use quarry_core::vault::{atomic_write, is_conflict_filename, FileStamp, Vault};
use std::fs;

fn sample_note(rel_path: &str) -> Note {
    Note {
        frontmatter: Frontmatter {
            id: ids::new_note_id(),
            created: "2026-08-04T14:25:30Z".to_string(),
            updated: "2026-08-04T14:26:02Z".to_string(),
            section: "inbox".to_string(),
            tags: vec!["prompt".to_string(), "auth".to_string()],
            pinned: false,
            done: false,
            order: 1024.0,
            kind: NoteKind::Note,
            source: Provenance {
                app: Some("Code.exe".to_string()),
                title: None,
                url: None,
            },
            attachments: Vec::new(),
            merged_from: Vec::new(),
            pinned_action: false,
            remind: None,
        },
        body: "Body line.\nMore body.".to_string(),
        rel_path: rel_path.to_string(),
    }
}

fn init_vault(dir: &tempfile::TempDir) -> Vault {
    Vault::init(dir.path()).unwrap()
}

#[test]
fn init_creates_directories_and_vault_json() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_vault(&dir);
    assert!(root.join("notes").is_dir());
    assert!(root.join("attachments").is_dir());
    assert!(root.join(".quarry").is_dir());
    assert!(root.join(".quarry/archive").is_dir());
    assert!(root.join(".quarry/vault.json").is_file());
}

#[test]
fn init_is_idempotent_keeps_vault_id() {
    let dir = tempfile::tempdir().unwrap();
    let v1 = init_vault(&dir);
    let id1 = v1.meta().unwrap().vault_id;
    let v2 = init_vault(&dir);
    let id2 = v2.meta().unwrap().vault_id;
    assert_eq!(id1, id2);
    let meta = v1.meta().unwrap();
    assert_eq!(meta.schema_version, SCHEMA_VERSION);
}

#[test]
fn init_rejects_dot_quarry_directory_and_names_the_parent() {
    let dir = tempfile::tempdir().unwrap();
    let vault_root = dir.path().join("Quarry");
    let meta_dir = vault_root.join(".quarry");
    fs::create_dir_all(&meta_dir).unwrap();

    let err = Vault::init(&meta_dir).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
    let msg = err.to_string();
    assert!(
        msg.contains("metadata folder"),
        "message should say what went wrong: {msg}"
    );
    assert!(
        msg.contains(&vault_root.display().to_string()),
        "message should name the parent to pick instead: {msg}"
    );
    // Nothing was created inside the metadata folder.
    assert!(!meta_dir.join("notes").exists());
    assert!(!meta_dir.join("attachments").exists());
    assert!(!meta_dir.join(".quarry").exists());
}

#[test]
fn init_rejects_directory_holding_top_level_vault_json() {
    let dir = tempfile::tempdir().unwrap();
    let meta_dir = dir.path().join("metadata");
    fs::create_dir_all(&meta_dir).unwrap();
    fs::write(meta_dir.join("vault.json"), b"{}").unwrap();

    let err = Vault::init(&meta_dir).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
    assert!(!meta_dir.join("notes").exists());
}

#[test]
fn init_still_succeeds_on_a_normal_empty_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Quarry");
    fs::create_dir_all(&root).unwrap();
    let vault = Vault::init(&root).unwrap();
    assert_eq!(vault.root, root);
    assert!(root.join(".quarry/vault.json").is_file());
}

#[test]
fn init_on_existing_vault_is_not_tripped_by_nested_vault_json() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let id1 = Vault::init(root).unwrap().meta().unwrap().vault_id;
    // The vault root now holds `.quarry/vault.json` (nested), NOT a top-level
    // `vault.json` — the guard must not confuse the two.
    assert!(root.join(".quarry/vault.json").is_file());
    assert!(!root.join("vault.json").exists());
    let id2 = Vault::init(root).unwrap().meta().unwrap().vault_id;
    assert_eq!(id1, id2);
}

#[test]
fn open_rejects_dot_quarry_directory() {
    let dir = tempfile::tempdir().unwrap();
    let vault_root = dir.path().join("Quarry");
    Vault::init(&vault_root).unwrap();
    let meta_dir = vault_root.join(".quarry");

    let err = Vault::open(&meta_dir).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
    let msg = err.to_string();
    assert!(msg.contains("metadata folder"), "{msg}");
    assert!(msg.contains(&vault_root.display().to_string()), "{msg}");
}

#[test]
fn open_fails_when_root_missing() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-vault");
    let err = Vault::open(&missing).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
}

#[test]
fn open_fails_when_root_is_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("file");
    fs::write(&f, "not a vault").unwrap();
    let err = Vault::open(&f).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
}

#[test]
fn open_fails_when_no_vault_json() {
    let dir = tempfile::tempdir().unwrap();
    let err = Vault::open(dir.path()).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidVault { .. }));
}

#[test]
fn open_succeeds_after_init() {
    let dir = tempfile::tempdir().unwrap();
    init_vault(&dir);
    assert!(Vault::open(dir.path()).is_ok());
}

#[test]
fn meta_roundtrips() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let meta = vault.meta().unwrap();
    assert_eq!(meta.schema_version, SCHEMA_VERSION);
    assert!(!meta.vault_id.is_empty());
    let reopened = Vault::open(dir.path()).unwrap();
    assert_eq!(reopened.meta().unwrap(), meta);
}

#[test]
fn abs_rejects_absolute_path() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let abs = dir.path().join("notes").join("x.md");
    assert!(vault.abs(&abs.to_string_lossy()).is_err());
    assert!(vault.abs("/etc/passwd").is_err());
}

#[cfg(windows)]
#[test]
fn abs_rejects_windows_drive_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    assert!(vault.abs("C:\\x.md").is_err());
    assert!(vault.abs("C:relative.md").is_err());
}

#[test]
fn abs_rejects_parent_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    assert!(vault.abs("notes/../secret.md").is_err());
    assert!(vault.abs("../secret.md").is_err());
}

#[test]
fn abs_rejects_double_parent_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    assert!(vault.abs("../../secret.md").is_err());
    assert!(vault.abs("notes/../../secret.md").is_err());
}

#[test]
fn abs_accepts_forward_slashed_rel_path() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let p = vault.abs("notes/x.md").unwrap();
    assert_eq!(p, dir.path().join("notes").join("x.md"));
    let sub = vault.abs("notes/sub/deep/y.md").unwrap();
    assert_eq!(
        sub,
        dir.path()
            .join("notes")
            .join("sub")
            .join("deep")
            .join("y.md")
    );
}

#[test]
fn create_note_roundtrips() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/2026-08-04T142530Z-a7f3-test.md");
    let stamp = vault.create_note(&note).unwrap();
    assert!(stamp.mtime_ms > 0);
    assert!(stamp.size > 0);
    let (read, read_stamp) = vault.read_note(&note.rel_path).unwrap();
    assert_eq!(read, note);
    assert_eq!(read_stamp, stamp);
}

#[test]
fn create_note_on_existing_errors() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/a.md");
    vault.create_note(&note).unwrap();
    let err = vault.create_note(&note).unwrap_err();
    assert!(matches!(err, QuarryError::InvalidArgument(_)));
}

#[test]
fn create_note_makes_parent_directories() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/deep/nested/a.md");
    vault.create_note(&note).unwrap();
    assert!(dir.path().join("notes/deep/nested/a.md").is_file());
}

#[test]
fn read_note_roundtrips() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/read.md");
    vault.create_note(&note).unwrap();
    let (read, _) = vault.read_note("notes/read.md").unwrap();
    assert_eq!(read, note);
}

#[test]
fn read_note_missing_errors() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let err = vault.read_note("notes/nope.md").unwrap_err();
    assert!(matches!(err, QuarryError::Io { .. }));
}

#[test]
fn read_note_invalid_utf8_is_malformed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let abs = vault.abs("notes/bin.md").unwrap();
    fs::create_dir_all(abs.parent().unwrap()).unwrap();
    fs::write(&abs, b"\xFF\xFE\x00\x41").unwrap();
    let err = vault.read_note("notes/bin.md").unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
}

#[test]
fn write_note_with_correct_stamp_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/w.md");
    let s1 = vault.create_note(&note).unwrap();

    let mut edited = note.clone();
    edited.frontmatter.updated = "2026-08-04T14:30:00Z".to_string();
    edited.body = "Edited body.".to_string();
    let s2 = vault.write_note(&edited, s1).unwrap();
    assert_ne!(s1, s2);
    assert_eq!(s2, vault.stamp("notes/w.md").unwrap());

    let (read, _) = vault.read_note("notes/w.md").unwrap();
    assert_eq!(read.body, "Edited body.");
    assert_eq!(read.frontmatter.updated, "2026-08-04T14:30:00Z");
}

#[test]
fn write_note_with_stale_stamp_conflicts_and_leaves_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/w.md");
    let s1 = vault.create_note(&note).unwrap();

    let stale = FileStamp {
        mtime_ms: s1.mtime_ms - 1,
        size: s1.size,
    };
    let mut clobber = note.clone();
    clobber.body = "Clobber attempt.".to_string();
    let err = vault.write_note(&clobber, stale).unwrap_err();
    assert!(matches!(err, QuarryError::WriteConflict { .. }));

    let (read, _) = vault.read_note("notes/w.md").unwrap();
    assert_eq!(read.body, "Body line.\nMore body.");
    assert_eq!(read, note);
}

#[test]
fn atomic_write_leaves_no_tmp_files() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    fs::create_dir_all(&sub).unwrap();
    let target = sub.join("out.txt");
    atomic_write(&target, b"hello").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"hello");
    let tmps: Vec<String> = fs::read_dir(&sub)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(tmps.is_empty());
}

#[test]
fn atomic_write_overwrites_existing() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("out.txt");
    atomic_write(&target, b"first").unwrap();
    atomic_write(&target, b"second").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"second");
}

#[test]
fn put_attachment_same_bytes_same_path_no_error() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let p1 = vault.put_attachment(b"same bytes", "PNG").unwrap();
    let p2 = vault.put_attachment(b"same bytes", "png").unwrap();
    assert_eq!(p1, p2);
    assert!(p1.starts_with("attachments/"));
    assert!(p1.ends_with(".png"));
    assert!(vault.abs(&p1).unwrap().is_file());
}

#[test]
fn put_attachment_different_bytes_different_path() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let p1 = vault.put_attachment(b"aaa", "png").unwrap();
    let p2 = vault.put_attachment(b"bbb", "png").unwrap();
    assert_ne!(p1, p2);
    assert!(vault.abs(&p1).unwrap().is_file());
    assert!(vault.abs(&p2).unwrap().is_file());
}

#[test]
fn archive_note_moves_to_archive() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/a.md");
    vault.create_note(&note).unwrap();
    let archived = vault.archive_note("notes/a.md").unwrap();
    assert_eq!(archived, ".quarry/archive/a.md");
    assert!(dir.path().join(".quarry/archive/a.md").is_file());
    assert!(!dir.path().join("notes/a.md").exists());
    assert!(vault.read_note("notes/a.md").is_err());
}

#[test]
fn archive_note_twice_keeps_both() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/a.md")).unwrap();
    let a1 = vault.archive_note("notes/a.md").unwrap();
    vault.create_note(&sample_note("notes/a.md")).unwrap();
    let a2 = vault.archive_note("notes/a.md").unwrap();
    assert_eq!(a1, ".quarry/archive/a.md");
    assert_ne!(a1, a2);
    assert!(a2.starts_with(".quarry/archive/a-"));
    assert!(a2.ends_with(".md"));
    assert!(vault.abs(&a1).unwrap().is_file());
    assert!(vault.abs(&a2).unwrap().is_file());
}

#[test]
fn list_note_paths_subdirs_forward_slash_no_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/a.md")).unwrap();
    vault
        .create_note(&sample_note("notes/sub/deep/b.md"))
        .unwrap();

    let conflict = vault
        .abs("notes/conflicted.md.sync-conflict-20260804-123456-ABC")
        .unwrap();
    fs::create_dir_all(conflict.parent().unwrap()).unwrap();
    fs::write(&conflict, b"---\nid: x\ncreated: c\nupdated: u\n---\n").unwrap();
    let icloud = vault.abs("notes/iCloud 2.md").unwrap();
    fs::write(&icloud, b"---\nid: x\ncreated: c\nupdated: u\n---\n").unwrap();

    let list = vault.list_note_paths().unwrap();
    assert!(list.contains(&"notes/a.md".to_string()));
    assert!(list.contains(&"notes/sub/deep/b.md".to_string()));
    assert!(!list
        .iter()
        .any(|p| is_conflict_filename(p.split('/').next_back().unwrap())));
    assert!(!list.iter().any(|p| p.contains('\\')));
    assert!(list.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn is_conflict_filename_true_cases() {
    assert!(is_conflict_filename(
        "a.md.sync-conflict-20260804-123456-ABC"
    ));
    assert!(is_conflict_filename("note (conflicted copy 2026-08-04).md"));
    assert!(is_conflict_filename("note (conflicted copy 2).md"));
    assert!(is_conflict_filename("note 2.md"));
    assert!(is_conflict_filename("note 12.md"));
    assert!(is_conflict_filename("note(1).md"));
    assert!(is_conflict_filename("note(2).md"));
    assert!(is_conflict_filename("note (1).md"));
}

#[test]
fn is_conflict_filename_false_cases() {
    assert!(!is_conflict_filename("note.md"));
    assert!(!is_conflict_filename("notes 2024.md"));
    assert!(!is_conflict_filename("note 202.md"));
    assert!(!is_conflict_filename("note2.md"));
    assert!(!is_conflict_filename("regular note.md"));
    assert!(!is_conflict_filename("readme"));
    assert!(!is_conflict_filename("2024.md"));
}

#[test]
fn find_conflicts_lists_with_original() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&sample_note("notes/original.md"))
        .unwrap();

    let files = [
        "notes/original.md.sync-conflict-20260804-123456-ABC",
        "notes/original (conflicted copy 2026-08-04).md",
        "notes/original 2.md",
        "notes/original(1).md",
    ];
    for rel in files {
        let abs = vault.abs(rel).unwrap();
        fs::create_dir_all(abs.parent().unwrap()).unwrap();
        fs::write(&abs, b"---\nid: x\ncreated: c\nupdated: u\n---\n").unwrap();
    }

    let conflicts = vault.find_conflicts().unwrap();
    assert_eq!(conflicts.len(), 4);
    for c in &conflicts {
        assert_eq!(c.original_rel_path.as_deref(), Some("notes/original.md"));
        assert!(vault.abs(&c.rel_path).unwrap().is_file());
    }
}

#[test]
fn find_conflicts_empty_when_none() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/clean.md")).unwrap();
    assert!(vault.find_conflicts().unwrap().is_empty());
}

#[test]
fn body_with_frontmatter_marker_survives_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let mut note = sample_note("notes/dash.md");
    note.body = "Some text.\n\n---\n\nMore text.".to_string();
    vault.create_note(&note).unwrap();
    let (read, _) = vault.read_note("notes/dash.md").unwrap();
    assert_eq!(read.body, note.body);
    assert_eq!(read.frontmatter, note.frontmatter);
}

#[test]
fn stamp_reports_mtime_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/s.md");
    vault.create_note(&note).unwrap();
    let stamp = vault.stamp("notes/s.md").unwrap();
    assert!(stamp.mtime_ms > 0);
    assert!(stamp.size > 0);
    let (_, read_stamp) = vault.read_note("notes/s.md").unwrap();
    assert_eq!(stamp, read_stamp);
}

#[test]
fn write_note_stamp_advances() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    let note = sample_note("notes/w.md");
    let s1 = vault.create_note(&note).unwrap();
    let mut edited = note.clone();
    edited.body = "Longer body text to change the file size.".to_string();
    let s2 = vault.write_note(&edited, s1).unwrap();
    assert_ne!(s1, s2);
    assert!(s2.size > s1.size);
}

#[test]
fn scan_returns_every_note_with_matching_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/a.md")).unwrap();
    vault.create_note(&sample_note("notes/b.md")).unwrap();
    vault
        .create_note(&sample_note("notes/sub/deep/c.md"))
        .unwrap();

    let scan = vault.scan().unwrap();
    let mut paths: Vec<&str> = scan.notes.iter().map(|(p, _)| p.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        vec!["notes/a.md", "notes/b.md", "notes/sub/deep/c.md"]
    );
    for (rel, stamp) in &scan.notes {
        assert_eq!(*stamp, vault.stamp(rel).unwrap());
    }
    assert!(scan.conflicts.is_empty());
}

#[test]
fn scan_excludes_conflicts_and_reports_them() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault
        .create_note(&sample_note("notes/original.md"))
        .unwrap();

    let conflict_rel = "notes/original.md.sync-conflict-20260804-123456-ABC.md";
    fs::write(
        vault.abs(conflict_rel).unwrap(),
        b"---\nid: x\ncreated: c\nupdated: u\n---\n",
    )
    .unwrap();
    let icloud_rel = "notes/original 2.md";
    fs::write(
        vault.abs(icloud_rel).unwrap(),
        b"---\nid: x\ncreated: c\nupdated: u\n---\n",
    )
    .unwrap();

    let scan = vault.scan().unwrap();
    let note_paths: Vec<&str> = scan.notes.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(note_paths, vec!["notes/original.md"]);
    let conflict_paths: Vec<&str> = scan.conflicts.iter().map(|c| c.rel_path.as_str()).collect();
    assert!(conflict_paths.contains(&conflict_rel));
    assert!(conflict_paths.contains(&icloud_rel));
    assert!(scan
        .conflicts
        .iter()
        .all(|c| c.original_rel_path.as_deref() == Some("notes/original.md")));
}

#[test]
fn scan_finds_nested_notes_forward_slashed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/top.md")).unwrap();
    vault
        .create_note(&sample_note("notes/sub/a/b/c.md"))
        .unwrap();

    let scan = vault.scan().unwrap();
    let paths: Vec<&str> = scan.notes.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, vec!["notes/sub/a/b/c.md", "notes/top.md"]);
    assert!(paths.iter().all(|p| !p.contains('\\')));
    assert!(scan.conflicts.is_empty());
}

#[test]
fn scan_ignores_non_md_files_and_quarry() {
    let dir = tempfile::tempdir().unwrap();
    let vault = init_vault(&dir);
    vault.create_note(&sample_note("notes/real.md")).unwrap();
    fs::write(vault.abs("notes/readme.txt").unwrap(), b"not a note").unwrap();
    fs::write(vault.abs("notes/notes 2024.txt").unwrap(), b"not a note").unwrap();

    let quarry_dir = vault.abs("notes/.quarry/archive").unwrap();
    fs::create_dir_all(&quarry_dir).unwrap();
    fs::write(
        quarry_dir.join("ghost.md"),
        b"---\nid: g\ncreated: c\nupdated: u\n---\n",
    )
    .unwrap();

    let scan = vault.scan().unwrap();
    let paths: Vec<&str> = scan.notes.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, vec!["notes/real.md"]);
    assert!(scan.conflicts.is_empty());
}
