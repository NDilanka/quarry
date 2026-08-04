#![cfg(feature = "semantic")]

use quarry_core::embed::{
    ensure_vec_table, nearest, remove_vector, unembedded_ids, upsert_vector, EMBED_DIM,
};
use quarry_core::error::QuarryError;
use quarry_core::index::Index;
use quarry_core::types::{Frontmatter, Note, NoteKind, Provenance};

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

/// A vector with the given leading entries and zeros everywhere else.
fn vecn(vals: &[f32]) -> Vec<f32> {
    let mut v = vec![0.0; EMBED_DIM];
    for (i, x) in vals.iter().enumerate() {
        v[i] = *x;
    }
    v
}

#[test]
fn ensure_vec_table_is_idempotent() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "body"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    let n: i64 = idx
        .conn
        .query_row("SELECT COUNT(*) FROM note_vec", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn upsert_then_nearest_returns_that_note_first() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    let v = vecn(&[1.0, 0.0, 0.5]);
    upsert_vector(&mut idx, &"n1".to_string(), &v).unwrap();
    let hits = nearest(&idx, &v, 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0, "n1");
}

#[test]
fn wrong_length_vector_rejected_by_upsert_and_nearest() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    let bad = vec![1.0, 2.0, 3.0];
    match upsert_vector(&mut idx, &"n1".to_string(), &bad) {
        Err(QuarryError::InvalidArgument(_)) => {}
        other => panic!("expected InvalidArgument, got {other:?}"),
    }
    match nearest(&idx, &bad, 5) {
        Err(QuarryError::InvalidArgument(_)) => {}
        other => panic!("expected InvalidArgument, got {other:?}"),
    }
}

#[test]
fn upsert_twice_replaces_previous_vector() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    let id = "n1".to_string();
    upsert_vector(&mut idx, &id, &vecn(&[1.0, 0.0, 0.0])).unwrap();
    upsert_vector(&mut idx, &id, &vecn(&[0.0, 1.0, 0.0])).unwrap();
    let n: i64 = idx
        .conn
        .query_row("SELECT COUNT(*) FROM note_vec", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
    let hits = nearest(&idx, &vecn(&[1.0, 0.0, 0.0]), 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(
        hits[0].1 < 0.5,
        "old vector should be gone, new one is nearly orthogonal"
    );
}

#[test]
fn remove_vector_deletes_and_missing_id_is_ok() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    let id = "n1".to_string();
    upsert_vector(&mut idx, &id, &vecn(&[1.0, 0.0, 0.0])).unwrap();
    remove_vector(&mut idx, &id).unwrap();
    assert!(nearest(&idx, &vecn(&[1.0, 0.0, 0.0]), 5)
        .unwrap()
        .is_empty());
    remove_vector(&mut idx, &id).unwrap();
    remove_vector(&mut idx, &"ghost".to_string()).unwrap();
}

#[test]
fn nearest_orders_by_similarity() {
    let mut idx = Index::open_in_memory().unwrap();
    for (id, body, v) in [
        ("a", "first", vecn(&[1.0, 0.0, 0.0])),
        ("b", "second", vecn(&[0.9, 0.1, 0.0])),
        ("c", "third", vecn(&[0.0, 1.0, 0.0])),
    ] {
        idx.upsert(&make_note(id, body), 1, 2).unwrap();
        ensure_vec_table(&mut idx).unwrap();
        upsert_vector(&mut idx, &id.to_string(), &v).unwrap();
    }
    let hits = nearest(&idx, &vecn(&[1.0, 0.0, 0.0]), 5).unwrap();
    let order: Vec<&str> = hits.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(order, vec!["a", "b", "c"]);
}

#[test]
fn zero_vector_does_not_panic_or_produce_nan() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "alpha"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    upsert_vector(&mut idx, &"n1".to_string(), &vecn(&[])).unwrap();
    let zero = vec![0.0; EMBED_DIM];
    let hits = nearest(&idx, &zero, 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(
        hits[0].1.is_finite(),
        "score must be finite, got {}",
        hits[0].1
    );
    assert!(!hits[0].1.is_nan());
}

#[test]
fn unembedded_ids_returns_only_notes_without_vectors() {
    let mut idx = Index::open_in_memory().unwrap();
    idx.upsert(&make_note("n1", "has vector"), 1, 2).unwrap();
    idx.upsert(&make_note("n2", "no vector"), 1, 2).unwrap();
    idx.upsert(&make_note("n3", "also none"), 1, 2).unwrap();
    ensure_vec_table(&mut idx).unwrap();
    upsert_vector(&mut idx, &"n1".to_string(), &vecn(&[1.0, 0.0, 0.0])).unwrap();
    let mut ids = unembedded_ids(&idx, 10).unwrap();
    ids.sort();
    assert_eq!(
        ids,
        vec![
            ("n2".to_string(), "no vector".to_string()),
            ("n3".to_string(), "also none".to_string()),
        ]
    );
    let limited = unembedded_ids(&idx, 1).unwrap();
    assert_eq!(limited.len(), 1);
}
