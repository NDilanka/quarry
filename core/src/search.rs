//! Query building over the index: FTS5 full-text plus structured filters.
//!
//! Performance target: under 50 ms for any query at 5,000 notes, and the 10k
//! benchmark in `tests/integration_test.rs` is a CI gate.

use crate::index::Index;
use crate::types::{DoneFilter, NoteId, NoteKind, Provenance, Query, SearchHit, SortBy};
use crate::Result;
use rusqlite::params_from_iter;
use std::collections::HashMap;

/// Run a query and return matching hits.
///
/// Behaviour contract:
///  - `Query::text` empty/`None` → pure structured filter, no FTS join.
///  - `Query::text` set → FTS5 MATCH with BM25; the LAST token gets a `*`
///    prefix wildcard so search-as-you-type works.
///  - `SortBy::Relevance` without text falls back to `UpdatedDesc`.
///  - `SortBy::Manual` orders by `pinned DESC, ord ASC, created DESC`.
///  - `Query::tags` requires ALL listed tags (AND, not OR).
///  - `SearchHit::score` is the NEGATED BM25 score, so higher is always better.
pub fn search(_index: &Index, _query: &Query) -> Result<Vec<SearchHit>> {
    let (conds, params, has_text) = filters(_query);

    let mut sql = String::from(
        "SELECT notes.id, notes.rel_path, notes.section, notes.pinned, notes.done, \
         notes.ord, notes.kind, notes.created, notes.updated, notes.source_app, \
         notes.source_title, notes.source_url, notes.body",
    );
    if has_text {
        sql.push_str(
            ", -bm25(notes_fts) AS score FROM notes \
                      JOIN notes_fts ON notes_fts.rowid = notes.rowid",
        );
    } else {
        sql.push_str(", 0.0 AS score FROM notes");
    }
    if !conds.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conds.join(" AND "));
    }
    sql.push_str(&order_clause(_query, has_text));
    if let Some(limit) = _query.limit {
        sql.push_str(&format!(" LIMIT {limit} OFFSET {}", _query.offset));
    } else if _query.offset > 0 {
        sql.push_str(&format!(" LIMIT -1 OFFSET {}", _query.offset));
    }

    let mut stmt = _index.conn.prepare(&sql)?;
    let mut hits: Vec<SearchHit> = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(SearchHit {
                id: row.get(0)?,
                rel_path: row.get(1)?,
                section: row.get(2)?,
                tags: Vec::new(),
                pinned: row.get::<_, i64>(3)? != 0,
                done: row.get::<_, i64>(4)? != 0,
                order: row.get(5)?,
                kind: parse_kind(&row.get::<_, String>(6)?),
                created: row.get(7)?,
                updated: row.get(8)?,
                source: Provenance {
                    app: row.get(9)?,
                    title: row.get(10)?,
                    url: row.get(11)?,
                },
                attachments: Vec::new(),
                snippet: make_snippet(&row.get::<_, String>(12)?, 400),
                score: row.get(13)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    fill_tags(_index, &mut hits)?;

    // Attachment paths for the whole page in one query, so cards can render
    // image thumbnails without a filesystem round-trip per row.
    let ids: Vec<NoteId> = hits.iter().map(|h| h.id.clone()).collect();
    let att = _index.attachments_map(&ids)?;
    for hit in hits.iter_mut() {
        hit.attachments = att.get(&hit.id).cloned().unwrap_or_default();
    }

    Ok(hits)
}

/// Number of notes matching a query, ignoring `limit`/`offset`.
pub fn count(_index: &Index, _query: &Query) -> Result<u64> {
    let (conds, params, has_text) = filters(_query);
    let mut sql = String::from("SELECT COUNT(*) FROM notes");
    if has_text {
        sql.push_str(" JOIN notes_fts ON notes_fts.rowid = notes.rowid");
    }
    if !conds.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conds.join(" AND "));
    }
    let n: i64 = _index
        .conn
        .query_row(&sql, params_from_iter(params.iter()), |row| row.get(0))?;
    Ok(n as u64)
}

/// Escape and prepare user input for an FTS5 `MATCH` expression.
///
/// SECURITY/ROBUSTNESS CONTRACT: FTS5 has its own query syntax, and unescaped
/// user input containing `"`, `*`, `:`, `^`, `(`, `)`, `-`, `NEAR`, `OR`, `AND`
/// either errors or silently means something the user did not intend. Quote
/// every token; append `*` to the final token only.
pub fn build_fts_match(_raw: &str) -> String {
    let mut tokens = _raw.split_whitespace();
    let Some(last) = tokens.next_back() else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    for token in tokens {
        parts.push(format!("\"{}\"", token.replace('"', "\"\"")));
    }
    parts.push(format!("\"{}\"*", last.replace('"', "\"\"")));
    parts.join(" ")
}

/// First `max_chars` of a body, collapsed to single-line whitespace, cut at a
/// word boundary, with an ellipsis when truncated.
pub fn make_snippet(_body: &str, _max_chars: usize) -> String {
    let collapsed = _body.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= _max_chars {
        return collapsed;
    }
    let mut cut = _max_chars;
    for (i, ch) in collapsed.chars().take(_max_chars).enumerate() {
        if ch == ' ' {
            cut = i;
        }
    }
    let mut out: String = collapsed.chars().take(cut).collect();
    out.push('…');
    out
}

/// Build the additive `WHERE` conditions plus their bound parameters.
///
/// Returns `(conditions, params, needs_fts_join)`. Every user value is a bound
/// parameter — nothing user-controlled is ever formatted into the SQL string.
fn filters(_query: &Query) -> (Vec<String>, Vec<String>, bool) {
    let mut conds: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    let mut has_text = false;

    if let Some(text) = _query.text.as_deref() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            conds.push("notes_fts MATCH ?".into());
            params.push(build_fts_match(trimmed));
            has_text = true;
        }
    }
    if let Some(section) = &_query.section {
        conds.push("notes.section = ?".into());
        params.push(section.clone());
    }
    if !_query.tags.is_empty() {
        let placeholders = vec!["?"; _query.tags.len()].join(", ");
        conds.push(format!(
            "(SELECT COUNT(*) FROM tags WHERE tags.note_id = notes.id AND tags.tag IN ({placeholders})) = {}",
            _query.tags.len()
        ));
        params.extend(_query.tags.iter().cloned());
    }
    if _query.pinned_only {
        conds.push("notes.pinned = 1".into());
    }
    match _query.done {
        DoneFilter::Include => {}
        DoneFilter::Exclude => conds.push("notes.done = 0".into()),
        DoneFilter::Only => conds.push("notes.done = 1".into()),
    }
    if let Some(kind) = _query.kind {
        conds.push("notes.kind = ?".into());
        params.push(kind_string(kind).into());
    }
    if let Some(has_attachments) = _query.has_attachments {
        if has_attachments {
            conds.push("notes.n_attachments > 0".into());
        } else {
            conds.push("notes.n_attachments = 0".into());
        }
    }
    if let Some(app) = &_query.source_app {
        conds.push("notes.source_app = ?".into());
        params.push(app.clone());
    }
    if let Some(after) = &_query.created_after {
        conds.push("notes.created >= ?".into());
        params.push(after.clone());
    }
    if let Some(before) = &_query.created_before {
        conds.push("notes.created < ?".into());
        params.push(before.clone());
    }

    (conds, params, has_text)
}

fn order_clause(_query: &Query, has_text: bool) -> String {
    match (_query.sort, has_text) {
        (SortBy::Manual, _) => {
            " ORDER BY notes.pinned DESC, notes.ord ASC, notes.created DESC".into()
        }
        (SortBy::CreatedDesc, _) => " ORDER BY notes.created DESC".into(),
        (SortBy::CreatedAsc, _) => " ORDER BY notes.created ASC".into(),
        (SortBy::UpdatedDesc, _) => " ORDER BY notes.updated DESC".into(),
        (SortBy::Relevance, true) => " ORDER BY score DESC".into(),
        (SortBy::Relevance, false) => " ORDER BY notes.updated DESC".into(),
    }
}

/// Populate `tags` on every hit with one grouped query, sorted by tag.
fn fill_tags(_index: &Index, hits: &mut [SearchHit]) -> Result<()> {
    if hits.is_empty() {
        return Ok(());
    }
    let placeholders = vec!["?"; hits.len()].join(", ");
    let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();
    let sql =
        format!("SELECT note_id, tag FROM tags WHERE note_id IN ({placeholders}) ORDER BY tag");
    let mut stmt = _index.conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(ids.iter()), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut by_note: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (note_id, tag) = row?;
        by_note.entry(note_id).or_default().push(tag);
    }
    for hit in hits.iter_mut() {
        hit.tags = by_note.remove(&hit.id).unwrap_or_default();
    }
    Ok(())
}

fn kind_string(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Note => "note",
        NoteKind::Prompt => "prompt",
        NoteKind::Followup => "followup",
        NoteKind::Link => "link",
    }
}

fn parse_kind(s: &str) -> NoteKind {
    match s {
        "prompt" => NoteKind::Prompt,
        "followup" => NoteKind::Followup,
        "link" => NoteKind::Link,
        _ => NoteKind::Note,
    }
}
