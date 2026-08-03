//! Tests for query building, FTS escaping, and snippet generation in `search.rs`.

use quarry_core::index::{Index, PRAGMAS, SCHEMA_SQL};
use quarry_core::search::{build_fts_match, count, make_snippet, search};
use quarry_core::types::*;
use rusqlite::{params, Connection};

/// One note's fixture data. `Default` supplies the dummy values so call sites
/// only set the fields they care about.
struct NoteRow<'a> {
    id: &'a str,
    rel_path: &'a str,
    created: &'a str,
    updated: &'a str,
    section: &'a str,
    tags: &'a [&'a str],
    pinned: bool,
    done: bool,
    ord: f64,
    kind: &'a str,
    source_app: Option<&'a str>,
    body: &'a str,
    n_attachments: i64,
}

impl<'a> Default for NoteRow<'a> {
    fn default() -> Self {
        NoteRow {
            id: "",
            rel_path: "",
            created: "",
            updated: "",
            section: "",
            tags: &[],
            pinned: false,
            done: false,
            ord: 0.0,
            kind: "",
            source_app: None,
            body: "",
            n_attachments: 0,
        }
    }
}

/// Insert one note plus its tags and FTS row. `index.rs` is still a stub, so the
/// fixture builds the schema and rows directly instead of calling `Index::upsert`.
fn insert_note(conn: &Connection, row: NoteRow) {
    let NoteRow {
        id,
        rel_path,
        created,
        updated,
        section,
        tags,
        pinned,
        done,
        ord,
        kind,
        source_app,
        body,
        n_attachments,
    } = row;
    conn.execute(
        "INSERT INTO notes (id, rel_path, created, updated, section, pinned, done, ord, kind, \
         source_app, source_title, source_url, body, n_attachments, mtime_ms, size) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, ?11, ?12, 0, 0)",
        params![
            id,
            rel_path,
            created,
            updated,
            section,
            pinned as i64,
            done as i64,
            ord,
            kind,
            source_app,
            body,
            n_attachments
        ],
    )
    .unwrap();
    let rowid = conn.last_insert_rowid();
    for tag in tags {
        conn.execute(
            "INSERT INTO tags (note_id, tag) VALUES (?1, ?2)",
            params![id, tag],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO notes_fts (rowid, body) VALUES (?1, ?2)",
        params![rowid, body],
    )
    .unwrap();
}

fn sample_index() -> Index {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(PRAGMAS).unwrap();
    conn.execute_batch(SCHEMA_SQL).unwrap();
    insert_note(
        &conn,
        NoteRow {
            id: "n1",
            rel_path: "notes/a.md",
            created: "2026-08-01T00:00:00Z",
            updated: "2026-08-01T00:00:00Z",
            section: "inbox",
            tags: &["auth", "prompt"],
            pinned: false,
            done: false,
            ord: 10.0,
            kind: "note",
            source_app: Some("Code.exe"),
            body: "authentication flow needs a token",
            n_attachments: 0,
        },
    );
    insert_note(
        &conn,
        NoteRow {
            id: "n2",
            rel_path: "notes/b.md",
            created: "2026-08-02T00:00:00Z",
            updated: "2026-08-06T00:00:00Z",
            section: "work",
            tags: &["auth"],
            pinned: true,
            done: true,
            ord: 1.0,
            kind: "prompt",
            source_app: Some("Code.exe"),
            body: "C++ (draft) notes on the token exchange",
            n_attachments: 2,
        },
    );
    insert_note(
        &conn,
        NoteRow {
            id: "n3",
            rel_path: "notes/c.md",
            created: "2026-08-03T00:00:00Z",
            updated: "2026-08-03T00:00:00Z",
            section: "inbox",
            tags: &["quick"],
            pinned: false,
            done: false,
            ord: 5.0,
            kind: "note",
            source_app: Some("Browser"),
            body: "a short snippet here",
            n_attachments: 1,
        },
    );
    insert_note(
        &conn,
        NoteRow {
            id: "n4",
            rel_path: "notes/d.md",
            created: "2026-08-04T00:00:00Z",
            updated: "2026-08-04T00:00:00Z",
            section: "work",
            tags: &["quick", "auth"],
            pinned: false,
            done: false,
            ord: 2.0,
            kind: "link",
            source_app: Some("Browser"),
            body: "the quick brown fox jumps",
            n_attachments: 0,
        },
    );
    insert_note(
        &conn,
        NoteRow {
            id: "n5",
            rel_path: "notes/e.md",
            created: "2026-08-05T00:00:00Z",
            updated: "2026-08-05T00:00:00Z",
            section: "inbox",
            tags: &[],
            pinned: false,
            done: true,
            ord: 1024.0,
            kind: "followup",
            source_app: None,
            body: "日本語のテキストがたくさん入っている文章です",
            n_attachments: 0,
        },
    );
    insert_note(
        &conn,
        NoteRow {
            id: "n6",
            rel_path: "notes/f.md",
            created: "2026-08-06T00:00:00Z",
            updated: "2026-08-05T12:00:00Z",
            section: "archive",
            tags: &["auth"],
            pinned: true,
            done: true,
            ord: 3.0,
            kind: "note",
            source_app: Some("Code.exe"),
            body: "second token exchange reference",
            n_attachments: 0,
        },
    );
    Index { conn }
}

fn ids(hits: &[SearchHit]) -> Vec<&str> {
    hits.iter().map(|h| h.id.as_str()).collect()
}

// ---------------------------------------------------------------------------
// build_fts_match
// ---------------------------------------------------------------------------

#[test]
fn build_fts_match_empty_and_whitespace_is_empty() {
    assert_eq!(build_fts_match(""), "");
    assert_eq!(build_fts_match("   \n\t  "), "");
}

#[test]
fn build_fts_match_single_token_gets_prefix_star() {
    assert_eq!(build_fts_match("auth"), "\"auth\"*");
}

#[test]
fn build_fts_match_only_last_token_gets_star() {
    assert_eq!(build_fts_match("auth token"), "\"auth\" \"token\"*");
}

#[test]
fn build_fts_match_doubles_internal_quotes() {
    assert_eq!(
        build_fts_match("say \"hello\""),
        "\"say\" \"\"\"hello\"\"\"*"
    );
}

#[test]
fn build_fts_match_neutralizes_operator_syntax() {
    assert_eq!(build_fts_match("C++ (draft)"), "\"C++\" \"(draft)\"*");
    assert_eq!(build_fts_match("foo -bar"), "\"foo\" \"-bar\"*");
}

// ---------------------------------------------------------------------------
// make_snippet
// ---------------------------------------------------------------------------

#[test]
fn make_snippet_collapses_newlines() {
    assert_eq!(
        make_snippet("line one\n\nline two\r\n\tline three", 400),
        "line one line two line three"
    );
}

#[test]
fn make_snippet_short_body_unchanged_without_ellipsis() {
    let s = make_snippet("hello world", 400);
    assert_eq!(s, "hello world");
    assert!(!s.contains('…'));
}

#[test]
fn make_snippet_truncates_at_word_boundary_with_ellipsis() {
    assert_eq!(make_snippet("one two three four five", 9), "one two…");
}

#[test]
fn make_snippet_hard_truncates_when_no_space() {
    assert_eq!(make_snippet("abcdefghijklmnop", 5), "abcde…");
}

#[test]
fn make_snippet_multibyte_utf8_is_safe() {
    let body = "日本語".repeat(50);
    let s = make_snippet(&body, 40);
    assert!(std::str::from_utf8(s.as_bytes()).is_ok());
    assert!(s.ends_with('…'));
    assert!(s.chars().count() <= 41);

    let emoji = "😀".repeat(30);
    let e = make_snippet(&emoji, 20);
    assert!(std::str::from_utf8(e.as_bytes()).is_ok());
    assert!(e.ends_with('…'));
    assert!(e.chars().count() <= 21);
}

// ---------------------------------------------------------------------------
// search
// ---------------------------------------------------------------------------

#[test]
fn search_empty_query_returns_every_note() {
    let index = sample_index();
    let hits = search(&index, &Query::default()).unwrap();
    assert_eq!(hits.len(), 6);
    let all_ids = ids(&hits);
    assert!(all_ids.contains(&"n1"));
    assert!(all_ids.contains(&"n6"));
    assert!(hits.iter().all(|h| h.score == 0.0));
    assert!(hits.iter().all(|h| h.attachments.is_empty()));
    let n4 = hits.iter().find(|h| h.id == "n4").unwrap();
    assert_eq!(n4.tags, vec!["auth", "quick"]);
    assert_eq!(n4.snippet, "the quick brown fox jumps");
}

#[test]
fn search_text_finds_matching_and_excludes_others() {
    let index = sample_index();
    let query = Query {
        text: Some("fox".into()),
        ..Default::default()
    };
    let hits = search(&index, &query).unwrap();
    assert_eq!(ids(&hits), vec!["n4"]);
    assert!(hits.iter().all(|h| h.score >= 0.0));
}

#[test]
fn search_prefix_text_matches_word_beginning() {
    let index = sample_index();
    let query = Query {
        text: Some("aut".into()),
        ..Default::default()
    };
    let hits = search(&index, &query).unwrap();
    let all_ids = ids(&hits);
    assert!(all_ids.contains(&"n1"));
    assert_eq!(hits.len(), 1);
}

#[test]
fn search_blank_text_is_treated_as_no_text_filter() {
    let index = sample_index();
    let query = Query {
        text: Some("   ".into()),
        ..Default::default()
    };
    assert_eq!(search(&index, &query).unwrap().len(), 6);
}

#[test]
fn search_section_filter() {
    let index = sample_index();
    let query = Query {
        section: Some("work".into()),
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &query).unwrap()), vec!["n2", "n4"]);
}

#[test]
fn search_tags_requires_all() {
    let index = sample_index();
    let query = Query {
        tags: vec!["auth".into(), "quick".into()],
        ..Default::default()
    };
    let hits = search(&index, &query).unwrap();
    assert_eq!(ids(&hits), vec!["n4"]);
}

#[test]
fn search_pinned_only() {
    let index = sample_index();
    let query = Query {
        pinned_only: true,
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &query).unwrap()), vec!["n2", "n6"]);
}

#[test]
fn search_done_filter_include_exclude_only() {
    let index = sample_index();
    let inc = search(&index, &Query::default()).unwrap();
    let exc = search(
        &index,
        &Query {
            done: DoneFilter::Exclude,
            ..Default::default()
        },
    )
    .unwrap();
    let only = search(
        &index,
        &Query {
            done: DoneFilter::Only,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(inc.len(), 6);
    assert_eq!(exc.len(), 3);
    assert_eq!(only.len(), 3);
    assert!(exc.iter().all(|h| !h.done));
    assert!(only.iter().all(|h| h.done));
    assert!(ids(&exc).contains(&"n1"));
    assert!(!ids(&exc).contains(&"n2"));
}

#[test]
fn search_kind_filter() {
    let index = sample_index();
    let q = Query {
        kind: Some(NoteKind::Prompt),
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &q).unwrap()), vec!["n2"]);
    let q = Query {
        kind: Some(NoteKind::Followup),
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &q).unwrap()), vec!["n5"]);
    let q = Query {
        kind: Some(NoteKind::Link),
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &q).unwrap()), vec!["n4"]);
}

#[test]
fn search_has_attachments_filters() {
    let index = sample_index();
    let q = Query {
        has_attachments: Some(true),
        ..Default::default()
    };
    assert_eq!(ids(&search(&index, &q).unwrap()), vec!["n2", "n3"]);
    let q = Query {
        has_attachments: Some(false),
        ..Default::default()
    };
    assert_eq!(search(&index, &q).unwrap().len(), 4);
}

#[test]
fn search_created_after_inclusive_before_exclusive() {
    let index = sample_index();
    let after = Query {
        created_after: Some("2026-08-03T00:00:00Z".into()),
        ..Default::default()
    };
    let hits = search(&index, &after).unwrap();
    assert_eq!(hits.len(), 4);
    assert!(hits.iter().any(|h| h.id == "n3"));

    let before = Query {
        created_before: Some("2026-08-05T00:00:00Z".into()),
        ..Default::default()
    };
    let hits = search(&index, &before).unwrap();
    assert_eq!(hits.len(), 4);
    assert!(hits.iter().all(|h| h.id != "n5"));

    let both = Query {
        created_after: Some("2026-08-03T00:00:00Z".into()),
        created_before: Some("2026-08-05T00:00:00Z".into()),
        ..Default::default()
    };
    let hits = search(&index, &both).unwrap();
    let all_ids = ids(&hits);
    assert!(all_ids.contains(&"n3"));
    assert!(!all_ids.contains(&"n5"));
    assert_eq!(hits.len(), 2);
}

#[test]
fn search_sort_manual_pinned_then_ord() {
    let index = sample_index();
    let hits = search(&index, &Query::default()).unwrap();
    assert_eq!(ids(&hits), vec!["n2", "n6", "n4", "n3", "n1", "n5"]);
}

#[test]
fn search_relevance_without_text_falls_back_to_updated_desc() {
    let index = sample_index();
    let q = Query {
        sort: SortBy::Relevance,
        ..Default::default()
    };
    let hits = search(&index, &q).unwrap();
    assert_eq!(ids(&hits), vec!["n2", "n6", "n5", "n4", "n3", "n1"]);
}

#[test]
fn search_relevance_with_text_uses_score() {
    let index = sample_index();
    let q = Query {
        text: Some("token".into()),
        sort: SortBy::Relevance,
        ..Default::default()
    };
    let hits = search(&index, &q).unwrap();
    assert_eq!(hits.len(), 3);
    assert!(hits.iter().all(|h| h.score > 0.0));
}

#[test]
fn search_limit_offset_paginates_without_overlap() {
    let index = sample_index();
    let page1 = search(
        &index,
        &Query {
            limit: Some(2),
            offset: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let page2 = search(
        &index,
        &Query {
            limit: Some(2),
            offset: 2,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ids(&page1), vec!["n2", "n6"]);
    assert_eq!(ids(&page2), vec!["n4", "n3"]);
    assert!(page1.iter().all(|a| page2.iter().all(|b| a.id != b.id)));

    let tail = search(
        &index,
        &Query {
            limit: None,
            offset: 3,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ids(&tail), vec!["n3", "n1", "n5"]);
}

// ---------------------------------------------------------------------------
// count
// ---------------------------------------------------------------------------

#[test]
fn count_matches_search_len_without_limit() {
    let index = sample_index();
    assert_eq!(count(&index, &Query::default()).unwrap(), 6);

    let q = Query {
        text: Some("token".into()),
        ..Default::default()
    };
    assert_eq!(count(&index, &q).unwrap(), 3);
    assert_eq!(search(&index, &q).unwrap().len(), 3);

    let q = Query {
        tags: vec!["auth".into()],
        ..Default::default()
    };
    assert_eq!(count(&index, &q).unwrap(), 4);
    assert_eq!(search(&index, &q).unwrap().len(), 4);

    let q = Query {
        pinned_only: true,
        done: DoneFilter::Exclude,
        ..Default::default()
    };
    assert_eq!(
        count(&index, &q).unwrap(),
        search(&index, &q).unwrap().len() as u64
    );
}

// ---------------------------------------------------------------------------
// robustness
// ---------------------------------------------------------------------------

#[test]
fn search_sql_metacharacters_do_not_break_the_database() {
    let index = sample_index();
    let q = Query {
        text: Some("'; DROP TABLE notes; --".into()),
        ..Default::default()
    };
    assert!(search(&index, &q).is_ok());
    let n: i64 = index
        .conn
        .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 6);
}
