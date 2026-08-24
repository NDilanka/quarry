//! The SQLite index. Disposable, fully rebuildable, and NEVER stored in the vault.
//!
//! The index lives at `<app-data>/quarry/vaults/<vault_key>/index.sqlite`.
//! If it is ever wrong, corrupt, or on a mismatched schema version, the correct
//! response is to delete it and rebuild from the markdown files. Nothing of
//! value is stored here.

use crate::error::QuarryError;
use crate::types::{Note, NoteId, NoteKind, Provenance};
use crate::Result;
use rusqlite::OptionalExtension;
use std::collections::HashMap;
use std::path::Path;

/// Applied to every connection on open.
pub const PRAGMAS: &str = "\
PRAGMA journal_mode=WAL;\
PRAGMA synchronous=NORMAL;\
PRAGMA busy_timeout=5000;\
PRAGMA foreign_keys=ON;";

/// The full schema. Bump [`crate::types::SCHEMA_VERSION`] when this changes;
/// a version mismatch wipes and rebuilds rather than migrating, because the
/// index holds no authoritative data.
pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS notes (
  id            TEXT PRIMARY KEY,
  rel_path      TEXT NOT NULL UNIQUE,
  created       TEXT NOT NULL,
  updated       TEXT NOT NULL,
  section       TEXT NOT NULL,
  pinned        INTEGER NOT NULL DEFAULT 0,
  done          INTEGER NOT NULL DEFAULT 0,
  ord           REAL NOT NULL DEFAULT 1024.0,
  kind          TEXT NOT NULL DEFAULT 'note',
  source_app    TEXT,
  source_title  TEXT,
  source_url    TEXT,
  body          TEXT NOT NULL,
  n_attachments INTEGER NOT NULL DEFAULT 0,
  mtime_ms      INTEGER NOT NULL,
  size          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_notes_section ON notes(section);
CREATE INDEX IF NOT EXISTS idx_notes_created ON notes(created DESC);
CREATE INDEX IF NOT EXISTS idx_notes_order   ON notes(pinned DESC, ord ASC);

CREATE TABLE IF NOT EXISTS tags (
  note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
  tag     TEXT NOT NULL,
  PRIMARY KEY (note_id, tag)
);
CREATE INDEX IF NOT EXISTS idx_tags_tag ON tags(tag);

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
  body,
  tokenize = 'porter unicode61'
);

CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);

-- note_id -> JSON array of vault-relative attachment paths. The count lives on
-- notes.n_attachments; the paths live here so list results can render image
-- thumbnails without a filesystem round-trip per row.
CREATE TABLE IF NOT EXISTS attachments (
  note_id TEXT PRIMARY KEY,
  paths   TEXT NOT NULL
);
"#;

/// An open index connection. Owned by the Rust core; the frontend never sees SQL.
pub struct Index {
    pub conn: rusqlite::Connection,
}

impl Index {
    /// Open (creating if absent) the index for a vault, apply pragmas, and
    /// ensure the schema. If the stored `schema_version` differs from
    /// [`crate::types::SCHEMA_VERSION`], drop everything and recreate.
    pub fn open(_index_path: impl AsRef<Path>) -> Result<Self> {
        let path = _index_path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|source| QuarryError::io(parent, source))?;
            }
        }
        let mut conn = rusqlite::Connection::open(path)?;
        configure(&mut conn)?;
        Ok(Index { conn })
    }

    /// In-memory index. Used by tests and by the 10k benchmark.
    pub fn open_in_memory() -> Result<Self> {
        let mut conn = rusqlite::Connection::open_in_memory()?;
        configure(&mut conn)?;
        Ok(Index { conn })
    }

    /// Insert or update a note plus its tags and FTS row, in one transaction.
    pub fn upsert(&mut self, _note: &Note, _mtime_ms: i64, _size: u64) -> Result<()> {
        self.upsert_many(&[(_note.clone(), _mtime_ms, _size)])
    }

    /// Batch upsert in a single transaction. Reconcile uses this; doing 10k
    /// individual transactions is the difference between 1 second and 40.
    ///
    /// The `notes` row is upserted with `INSERT … ON CONFLICT(id) DO UPDATE SET`
    /// so its rowid NEVER changes — `notes_fts.rowid` must equal `notes.rowid`
    /// for the life of a note. FTS rows are addressed only by rowid, never by id.
    pub fn upsert_many(&mut self, _notes: &[(Note, i64, u64)]) -> Result<()> {
        if _notes.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut find_rel = tx.prepare("SELECT id FROM notes WHERE rel_path = ?1")?;
            let mut get_rowid = tx.prepare("SELECT rowid FROM notes WHERE id = ?1")?;
            let mut del_note = tx.prepare("DELETE FROM notes WHERE id = ?1")?;
            let mut upsert_note = tx.prepare(
                "INSERT INTO notes \
                 (id, rel_path, created, updated, section, pinned, done, ord, kind, \
                  source_app, source_title, source_url, body, n_attachments, mtime_ms, size) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16) \
                 ON CONFLICT(id) DO UPDATE SET \
                   rel_path=excluded.rel_path, created=excluded.created, updated=excluded.updated, \
                   section=excluded.section, pinned=excluded.pinned, done=excluded.done, \
                   ord=excluded.ord, kind=excluded.kind, source_app=excluded.source_app, \
                   source_title=excluded.source_title, source_url=excluded.source_url, \
                   body=excluded.body, n_attachments=excluded.n_attachments, \
                   mtime_ms=excluded.mtime_ms, size=excluded.size",
            )?;
            let mut del_tags = tx.prepare("DELETE FROM tags WHERE note_id = ?1")?;
            let mut ins_tag =
                tx.prepare("INSERT OR REPLACE INTO tags (note_id, tag) VALUES (?1, ?2)")?;
            let mut del_fts = tx.prepare("DELETE FROM notes_fts WHERE rowid = ?1")?;
            let mut ins_fts = tx.prepare("INSERT INTO notes_fts (rowid, body) VALUES (?1, ?2)")?;

            for (note, mtime_ms, size) in _notes {
                let existing: Option<String> = find_rel
                    .query_row(rusqlite::params![note.rel_path], |row| row.get(0))
                    .optional()?;
                if let Some(id) = existing {
                    if id != note.frontmatter.id {
                        let old_rowid: i64 =
                            get_rowid.query_row(rusqlite::params![id], |row| row.get(0))?;
                        del_fts.execute(rusqlite::params![old_rowid])?;
                        del_note.execute(rusqlite::params![id])?;
                    }
                }
                upsert_note.execute(rusqlite::params![
                    note.frontmatter.id,
                    note.rel_path,
                    note.frontmatter.created,
                    note.frontmatter.updated,
                    note.frontmatter.section,
                    note.frontmatter.pinned as i64,
                    note.frontmatter.done as i64,
                    note.frontmatter.order,
                    kind_str(note.frontmatter.kind),
                    note.frontmatter.source.app,
                    note.frontmatter.source.title,
                    note.frontmatter.source.url,
                    note.body,
                    note.frontmatter.attachments.len() as i64,
                    *mtime_ms,
                    *size as i64,
                ])?;
                del_tags.execute(rusqlite::params![note.frontmatter.id])?;
                let mut tags: Vec<String> = note
                    .frontmatter
                    .tags
                    .iter()
                    .map(|t| t.to_lowercase())
                    .collect();
                tags.sort_unstable();
                tags.dedup();
                for tag in &tags {
                    ins_tag.execute(rusqlite::params![note.frontmatter.id, tag])?;
                }
                let rowid: i64 = get_rowid
                    .query_row(rusqlite::params![note.frontmatter.id], |row| row.get(0))?;
                del_fts.execute(rusqlite::params![rowid])?;
                ins_fts.execute(rusqlite::params![rowid, note.body])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove(&mut self, _id: &NoteId) -> Result<()> {
        let tx = self.conn.transaction()?;
        let rowid: Option<i64> = tx
            .query_row(
                "SELECT rowid FROM notes WHERE id = ?1",
                rusqlite::params![_id],
                |row| row.get(0),
            )
            .optional()?;
        tx.execute(
            "DELETE FROM tags WHERE note_id = ?1",
            rusqlite::params![_id],
        )?;
        if let Some(rowid) = rowid {
            tx.execute(
                "DELETE FROM notes_fts WHERE rowid = ?1",
                rusqlite::params![rowid],
            )?;
        }
        tx.execute("DELETE FROM notes WHERE id = ?1", rusqlite::params![_id])?;
        tx.execute(
            "DELETE FROM attachments WHERE note_id = ?1",
            rusqlite::params![_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_by_path(&mut self, _rel_path: &str) -> Result<()> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM notes WHERE rel_path = ?1",
                rusqlite::params![_rel_path],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = id {
            self.remove(&id)?;
        }
        Ok(())
    }

    /// Persist the attachment path list for a note (replaces any prior list).
    pub fn set_attachments(
        &mut self,
        _id: &NoteId,
        paths: &[String],
    ) -> Result<()> {
        let json = serde_json::to_string(paths).map_err(crate::QuarryError::Json)?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO attachments (note_id, paths) VALUES (?1, ?2) \
             ON CONFLICT(note_id) DO UPDATE SET paths=excluded.paths",
            rusqlite::params![_id, json],
        )?;
        // Keep the denormalised count in sync for cheap list rendering.
        tx.execute(
            "UPDATE notes SET n_attachments = ?1 WHERE id = ?2",
            rusqlite::params![paths.len() as i64, _id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Attachment paths for many notes at once: note_id -> [vault-relative
    /// paths]. Notes without attachments are absent from the map.
    pub fn attachments_map(&self, ids: &[NoteId]) -> Result<HashMap<NoteId, Vec<String>>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let placeholders = vec!["?"; ids.len()].join(", ");
        let sql = format!(
            "SELECT note_id, paths FROM attachments WHERE note_id IN ({placeholders})"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, json): (String, String) = row?;
            let paths: Vec<String> =
                serde_json::from_str::<Vec<String>>(&json)
                    .map_err(|_e| crate::QuarryError::MalformedNote {
                        path: std::path::PathBuf::from(&id),
                        reason: "bad attachment JSON".into(),
                    })?;
            out.insert(id, paths);
        }
        Ok(out)
    }

    pub fn get(&self, _id: &NoteId) -> Result<Option<crate::types::SearchHit>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, rel_path, created, updated, section, pinned, done, ord, kind, \
                 source_app, source_title, source_url, body \
                 FROM notes WHERE id = ?1",
                 rusqlite::params![_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                        row.get::<_, f64>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<String>>(10)?,
                        row.get::<_, Option<String>>(11)?,
                        row.get::<_, String>(12)?,
                    ))
                },
            )
            .optional()?;
        let Some((
            id,
            rel_path,
            created,
            updated,
            section,
            pinned,
            done,
            ord,
            kind,
            source_app,
            source_title,
            source_url,
            body,
        )) = row
        else {
            return Ok(None);
        };
        let mut stmt = self
            .conn
            .prepare("SELECT tag FROM tags WHERE note_id = ?1 ORDER BY tag ASC")?;
        let tags: Vec<String> = stmt
            .query_map(rusqlite::params![_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(crate::types::SearchHit {
            id,
            rel_path,
            section,
            tags,
            pinned: pinned != 0,
            done: done != 0,
            order: ord,
            kind: parse_kind(&kind),
            created,
            updated,
            source: Provenance {
                app: source_app,
                title: source_title,
                url: source_url,
            },
            attachments: Vec::new(),
            snippet: make_snippet(&body),
            score: 0.0,
        }))
    }

    /// `(id, rel_path, mtime_ms, size)` for every indexed note. Reconcile diffs
    /// this against the directory listing.
    pub fn all_stamps(&self) -> Result<Vec<(NoteId, String, i64, u64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, rel_path, mtime_ms, size FROM notes")?;
        let rows = stmt.query_map((), |row| {
            let id: String = row.get(0)?;
            let rel_path: String = row.get(1)?;
            let mtime_ms: i64 = row.get(2)?;
            let size: i64 = row.get(3)?;
            Ok((id, rel_path, mtime_ms, size as u64))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Distinct section names, plus the note count in each.
    pub fn sections(&self) -> Result<Vec<(String, u64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT section, COUNT(*) FROM notes GROUP BY section ORDER BY section ASC")?;
        let rows = stmt.query_map((), |row| {
            let section: String = row.get(0)?;
            let n: i64 = row.get(1)?;
            Ok((section, n as u64))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Distinct tags, plus the note count for each, ordered by count desc.
    pub fn tags(&self) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT tag, COUNT(*) FROM tags GROUP BY tag ORDER BY COUNT(*) DESC, tag ASC",
        )?;
        let rows = stmt.query_map((), |row| {
            let tag: String = row.get(0)?;
            let n: i64 = row.get(1)?;
            Ok((tag, n as u64))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn count(&self) -> Result<u64> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM notes", (), |row| row.get(0))?;
        Ok(n as u64)
    }

    /// Delete every row in every table. Used before a full rebuild.
    pub fn clear(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch("DELETE FROM notes; DELETE FROM tags; DELETE FROM notes_fts;")?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_meta(&self, _k: &str) -> Result<Option<String>> {
        let v = self
            .conn
            .query_row(
                "SELECT v FROM meta WHERE k = ?1",
                rusqlite::params![_k],
                |row| row.get(0),
            )
            .optional()?;
        Ok(v)
    }

    pub fn set_meta(&mut self, _k: &str, _v: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (k, v) VALUES (?1, ?2) \
             ON CONFLICT(k) DO UPDATE SET v = excluded.v",
            rusqlite::params![_k, _v],
        )?;
        Ok(())
    }
}

/// Apply pragmas, ensure the schema, and reconcile `schema_version`.
/// A mismatch drops every table and rebuilds — the index is fully derivable.
fn configure(conn: &mut rusqlite::Connection) -> Result<()> {
    conn.execute_batch(PRAGMAS)?;
    conn.execute_batch(SCHEMA_SQL)?;
    let stored: Option<String> = conn
        .query_row("SELECT v FROM meta WHERE k = 'schema_version'", (), |row| {
            row.get(0)
        })
        .optional()?;
    let current = crate::types::SCHEMA_VERSION.to_string();
    if stored.as_deref() != Some(current.as_str()) {
        if stored.is_some() {
            conn.execute_batch(
                "DROP TABLE IF EXISTS notes; DROP TABLE IF EXISTS tags; \
                 DROP TABLE IF EXISTS notes_fts; DROP TABLE IF EXISTS meta;",
            )?;
            conn.execute_batch(SCHEMA_SQL)?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO meta (k, v) VALUES ('schema_version', ?1)",
            rusqlite::params![current],
        )?;
    }
    Ok(())
}

fn kind_str(kind: NoteKind) -> &'static str {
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

/// First 400 chars of the body with whitespace runs collapsed to single spaces,
/// cut at a word boundary, with "…" appended when truncated.
fn make_snippet(body: &str) -> String {
    let flat: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 400 {
        return flat;
    }
    let chars: Vec<char> = flat.chars().collect();
    let mut end = 400;
    while end > 0 && chars[end - 1] != ' ' {
        end -= 1;
    }
    if end == 0 {
        end = 400;
    }
    let mut snippet: String = chars[..end].iter().collect();
    snippet.push('…');
    snippet
}
