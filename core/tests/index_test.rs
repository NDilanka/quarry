use quarry_core::index::*;
use quarry_core::types::*;

fn make_note(id: &str, body: &str) -> Note {
    Note {
        frontmatter: Frontmatter {
            id: id.to_string(),
            created: "2026-08-04T14:25:30Z".to_string(),
            updated: "2026-08-04T14:26:02Z".to_string(),
            section: "inbox".to_string(),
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
        rel_path: format!("notes/{id}.md"),
    }
}

#[test]
fn open_in_memory_starts_empty() {
    let idx = Index::open_in_memory().unwrap();
    assert_eq!(idx.count().unwrap(), 0);
}

#[test]
fn upsert_then_get_returns_all_fields() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut note = make_note("n1", "hello body");
    note.frontmatter.section = "work".to_string();
    note.frontmatter.tags = vec!["alpha".to_string(), "beta".to_string()];
    note.frontmatter.pinned = true;
    note.frontmatter.done = true;
    note.frontmatter.order = 7.5;
    note.frontmatter.kind = NoteKind::Prompt;
    note.frontmatter.source = Provenance {
        app: Some("Code.exe".to_string()),
        title: Some("quarry".to_string()),
        url: Some("https://example.com".to_string()),
    };
    note.frontmatter.attachments = vec![
        "attachments/2026/08/abc.png".to_string(),
        "attachments/2026/08/def.png".to_string(),
    ];
    idx.upsert(&note, 1_700_000_000_000, 4096).unwrap();

    let hit = idx.get(&"n1".to_string()).unwrap().unwrap();
    assert_eq!(hit.id, "n1");
    assert_eq!(hit.rel_path, note.rel_path);
    assert_eq!(hit.section, "work");
    assert_eq!(hit.tags, vec!["alpha", "beta"]);
    assert!(hit.pinned);
    assert!(hit.done);
    assert_eq!(hit.order, 7.5);
    assert_eq!(hit.kind, NoteKind::Prompt);
    assert_eq!(hit.source.app.as_deref(), Some("Code.exe"));
    assert_eq!(hit.source.title.as_deref(), Some("quarry"));
    assert_eq!(hit.source.url.as_deref(), Some("https://example.com"));
    assert_eq!(hit.score, 0.0);

    let n: i64 = idx
        .conn
        .query_row(
            "SELECT n_attachments FROM notes WHERE id = ?1",
            [&hit.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
}

#[test]
fn get_missing_id_returns_none() {
    let idx = Index::open_in_memory().unwrap();
    assert!(idx.get(&"nope".to_string()).unwrap().is_none());
}

#[test]
fn upsert_twice_same_id_not_duplicated() {
    let mut idx = Index::open_in_memory().unwrap();
    let note = make_note("n1", "first");
    idx.upsert(&note, 1, 2).unwrap();
    idx.upsert(&note, 3, 4).unwrap();
    assert_eq!(idx.count().unwrap(), 1);
}

#[test]
fn upsert_same_id_changed_rel_path_updates_row() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut note = make_note("n1", "body");
    idx.upsert(&note, 1, 2).unwrap();
    note.rel_path = "notes/renamed.md".to_string();
    idx.upsert(&note, 1, 2).unwrap();
    assert_eq!(idx.count().unwrap(), 1);
    let hit = idx.get(&"n1".to_string()).unwrap().unwrap();
    assert_eq!(hit.rel_path, "notes/renamed.md");
}

#[test]
fn upsert_same_rel_path_different_id_does_not_violate_unique() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut a = make_note("a", "first");
    a.rel_path = "notes/shared.md".to_string();
    idx.upsert(&a, 1, 2).unwrap();
    let mut b = make_note("b", "second");
    b.rel_path = "notes/shared.md".to_string();
    idx.upsert(&b, 1, 2).unwrap();
    assert_eq!(idx.count().unwrap(), 1);
    assert!(idx.get(&"a".to_string()).unwrap().is_none());
    assert!(idx.get(&"b".to_string()).unwrap().is_some());
}

#[test]
fn upsert_many_500_notes_in_one_transaction() {
    let mut idx = Index::open_in_memory().unwrap();
    let notes: Vec<(Note, i64, u64)> = (0..500)
        .map(|i| {
            let mut n = make_note(&format!("n{i}"), &format!("body {i}"));
            n.rel_path = format!("notes/{i}.md");
            (n, i as i64, i as u64)
        })
        .collect();
    idx.upsert_many(&notes).unwrap();
    assert_eq!(idx.count().unwrap(), 500);
    assert_eq!(idx.all_stamps().unwrap().len(), 500);
}

#[test]
fn remove_deletes_note_and_its_tag_rows() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut a = make_note("a", "alpha body");
    a.frontmatter.tags = vec!["only-a".to_string()];
    let mut b = make_note("b", "beta body");
    b.frontmatter.tags = vec!["only-b".to_string()];
    idx.upsert(&a, 1, 2).unwrap();
    idx.upsert(&b, 1, 2).unwrap();

    idx.remove(&"a".to_string()).unwrap();
    assert!(idx.get(&"a".to_string()).unwrap().is_none());
    assert_eq!(idx.count().unwrap(), 1);
    let tags = idx.tags().unwrap();
    assert!(tags.iter().all(|(t, _)| t != "only-a"));
    assert!(tags.iter().any(|(t, _)| t == "only-b"));
}

#[test]
fn remove_of_non_existent_id_is_ok() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.remove(&"ghost".to_string()).unwrap();
    assert_eq!(idx.count().unwrap(), 0);
}

#[test]
fn remove_by_path_works() {
    let mut idx = Index::open_in_memory().unwrap();
    let note = make_note("n1", "body");
    idx.upsert(&note, 1, 2).unwrap();
    idx.remove_by_path("notes/n1.md").unwrap();
    assert!(idx.get(&"n1".to_string()).unwrap().is_none());
    assert_eq!(idx.count().unwrap(), 0);
    idx.remove_by_path("notes/n1.md").unwrap();
}

#[test]
fn tags_ordered_by_count_desc_then_name() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut a = make_note("a", "x");
    a.frontmatter.tags = vec!["hot".to_string(), "warm".to_string()];
    let mut b = make_note("b", "y");
    b.frontmatter.tags = vec!["hot".to_string()];
    idx.upsert(&a, 1, 2).unwrap();
    idx.upsert(&b, 1, 2).unwrap();
    let tags = idx.tags().unwrap();
    assert_eq!(tags, vec![("hot".to_string(), 2), ("warm".to_string(), 1)]);
}

#[test]
fn sections_returns_counts() {
    let mut idx = Index::open_in_memory().unwrap();
    for (id, section) in [("a", "inbox"), ("b", "work"), ("c", "work"), ("d", "inbox")] {
        let mut n = make_note(id, "body");
        n.frontmatter.section = section.to_string();
        idx.upsert(&n, 1, 2).unwrap();
    }
    let sections = idx.sections().unwrap();
    assert_eq!(
        sections,
        vec![("inbox".to_string(), 2), ("work".to_string(), 2)]
    );
}

#[test]
fn tags_are_lowercased_and_deduplicated() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut n = make_note("n1", "body");
    n.frontmatter.tags = vec![
        "Prompt".to_string(),
        "prompt".to_string(),
        "Alpha".to_string(),
    ];
    idx.upsert(&n, 1, 2).unwrap();
    let tags = idx.tags().unwrap();
    assert_eq!(tags.len(), 2);
    assert!(tags.contains(&("alpha".to_string(), 1)));
    assert!(tags.contains(&("prompt".to_string(), 1)));
}

#[test]
fn clear_empties_notes_but_meta_roundtrip_still_works() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.set_meta("sync_cursor", "abc").unwrap();
    let note = make_note("n1", "body");
    idx.upsert(&note, 1, 2).unwrap();
    idx.clear().unwrap();
    assert_eq!(idx.count().unwrap(), 0);
    assert!(idx.get(&"n1".to_string()).unwrap().is_none());
    assert_eq!(idx.tags().unwrap().len(), 0);
    assert_eq!(idx.get_meta("sync_cursor").unwrap().as_deref(), Some("abc"));
}

#[test]
fn meta_unset_none_roundtrip_and_overwrite() {
    let mut idx = Index::open_in_memory().unwrap();
    assert_eq!(idx.get_meta("k").unwrap(), None);
    idx.set_meta("k", "v1").unwrap();
    assert_eq!(idx.get_meta("k").unwrap().as_deref(), Some("v1"));
    idx.set_meta("k", "v2").unwrap();
    assert_eq!(idx.get_meta("k").unwrap().as_deref(), Some("v2"));
}

#[test]
fn snippet_capped_ellipsis_and_no_newlines() {
    let mut idx = Index::open_in_memory().unwrap();
    let long_body = format!("line one\n\n{} tail content", "word ".repeat(200));
    let note = make_note("n1", &long_body);
    idx.upsert(&note, 1, 2).unwrap();
    let hit = idx.get(&"n1".to_string()).unwrap().unwrap();
    assert!(hit.snippet.ends_with('…'));
    assert!(hit.snippet.chars().count() <= 401);
    assert!(!hit.snippet.contains('\n'));
    assert!(!hit.snippet.contains('\r'));
    assert!(!hit.snippet.contains("  "));
}

#[test]
fn snippet_short_body_not_truncated() {
    let mut idx = Index::open_in_memory().unwrap();
    let note = make_note("n1", "short body with \n newlines");
    idx.upsert(&note, 1, 2).unwrap();
    let hit = idx.get(&"n1".to_string()).unwrap().unwrap();
    assert!(!hit.snippet.ends_with('…'));
    assert!(!hit.snippet.contains('\n'));
}

#[test]
fn open_creates_parent_dirs_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("dir").join("index.sqlite");
    let mut idx = Index::open(&path).unwrap();
    assert!(path.exists());
    idx.upsert(&make_note("n1", "body"), 1, 2).unwrap();
    drop(idx);
    let idx2 = Index::open(&path).unwrap();
    assert_eq!(idx2.count().unwrap(), 1);
    assert_eq!(
        idx2.get_meta("schema_version").unwrap().as_deref(),
        Some("1")
    );
}

#[test]
fn open_rebuilds_on_schema_version_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.sqlite");
    let mut idx = Index::open(&path).unwrap();
    idx.upsert(&make_note("n1", "body"), 1, 2).unwrap();
    idx.set_meta("schema_version", "999").unwrap();
    drop(idx);
    let idx2 = Index::open(&path).unwrap();
    assert_eq!(idx2.count().unwrap(), 0);
    assert_eq!(
        idx2.get_meta("schema_version").unwrap().as_deref(),
        Some("1")
    );
}

#[test]
fn all_stamps_returns_rows() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut n = make_note("n1", "body");
    idx.upsert(&n, 42, 100).unwrap();
    n.frontmatter.id = "n2".to_string();
    n.rel_path = "notes/n2.md".to_string();
    idx.upsert(&n, 43, 200).unwrap();
    let mut stamps = idx.all_stamps().unwrap();
    stamps.sort();
    assert_eq!(
        stamps,
        vec![
            ("n1".to_string(), "notes/n1.md".to_string(), 42, 100),
            ("n2".to_string(), "notes/n2.md".to_string(), 43, 200),
        ]
    );
}

#[test]
fn upsert_preserves_rowid_across_updates() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut note = make_note("n1", "first body");
    idx.upsert(&note, 1, 2).unwrap();
    let r1: i64 = idx
        .conn
        .query_row("SELECT rowid FROM notes WHERE id = ?1", ["n1"], |r| {
            r.get(0)
        })
        .unwrap();
    note.body = "second body".to_string();
    idx.upsert(&note, 3, 4).unwrap();
    let r2: i64 = idx
        .conn
        .query_row("SELECT rowid FROM notes WHERE id = ?1", ["n1"], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(r1, r2, "upserting an existing id must not change its rowid");
}

#[test]
fn fts_row_keyed_by_matching_rowid_not_by_id() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha body"), 1, 2).unwrap();
    idx.upsert(&make_note("n2", "beta body"), 1, 2).unwrap();
    let notes: Vec<(i64, String)> = idx
        .conn
        .prepare("SELECT rowid, id FROM notes ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(notes.len(), 2);
    for (rowid, id) in notes {
        let n: i64 = idx
            .conn
            .query_row(
                "SELECT COUNT(*) FROM notes_fts WHERE rowid = ?1",
                rusqlite::params![rowid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "note {id} should have an FTS row at rowid {rowid}");
    }
    let fts_total: i64 = idx
        .conn
        .query_row("SELECT COUNT(*) FROM notes_fts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_total, 2);
}

#[test]
fn remove_deletes_fts_row_by_rowid() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha body"), 1, 2).unwrap();
    idx.upsert(&make_note("n2", "beta body"), 1, 2).unwrap();
    idx.remove(&"n1".to_string()).unwrap();
    let fts_total: i64 = idx
        .conn
        .query_row("SELECT COUNT(*) FROM notes_fts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_total, 1);
    let n: i64 = idx
        .conn
        .query_row("SELECT COUNT(*) FROM notes WHERE id = 'n1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn rel_path_takeover_cleans_up_old_fts_row() {
    let mut idx = Index::open_in_memory().unwrap();
    let mut a = make_note("a", "old occupant body");
    a.rel_path = "notes/shared.md".to_string();
    idx.upsert(&a, 1, 2).unwrap();
    let mut b = make_note("b", "new occupant body");
    b.rel_path = "notes/shared.md".to_string();
    idx.upsert(&b, 1, 2).unwrap();
    assert_eq!(idx.count().unwrap(), 1);
    assert!(idx.get(&"a".to_string()).unwrap().is_none());
    assert!(idx.get(&"b".to_string()).unwrap().is_some());
    let bodies: Vec<String> = idx
        .conn
        .prepare("SELECT body FROM notes_fts ORDER BY rowid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(bodies, vec!["new occupant body".to_string()]);
}
