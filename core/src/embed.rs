//! On-device embeddings and semantic search.
//!
//! ORCHESTRATOR-OWNED SIGNATURES: implement the bodies, do not change the shape.
//!
//! # Why this is opt-in and ships no model
//!
//! FTS5 already handles the common case — "what did I write about X" — and it
//! is fast and free. Embeddings only earn their keep for resurfacing, where the
//! user has not typed a query at all. So:
//!
//!  - `Settings::semantic_search` defaults to FALSE;
//!  - no model is bundled in the installer, keeping it small and first run
//!    free of any download or prompt;
//!  - the model is fetched on the first semantic operation, after the user has
//!    explicitly asked for one, and cached;
//!  - loading happens off the hotkey path. The panel must never wait on ONNX.
//!
//! Vectors live beside the FTS index in the same disposable app-data database,
//! never in the vault: they are derived data and rebuildable, and writing a
//! binary blob store into the user's markdown folder would be a sync disaster.
//!
//! # Storage: plain table + brute force, not sqlite-vec
//!
//! `sqlite-vec` 0.1 registers its extension through the unsafe
//! `sqlite3_vec_init` entry point, and this crate is `#![forbid(unsafe_code)]`.
//! Its only other listed path, `sqlite_vec::load`, is not present in the 0.1
//! API we depend on. So vectors live as little-endian `f32` BLOBs in an
//! ordinary table and nearest-neighbour is a linear cosine scan in Rust.
//! That is exactly what the module contract already says is fine: 384 dims
//! over 50k notes is ~77 MB scanned, milliseconds, and a `vec0` ANN index
//! would be solving a problem we do not have.

use crate::index::Index;
use crate::types::NoteId;
use crate::{QuarryError, Result};
use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};

/// Dimensions of the default model (`all-MiniLM-L6-v2`, quantized, ~46 MB).
/// Changing the model changes this, and every stored vector must be discarded —
/// mixing dimensions silently returns nonsense rather than an error.
pub const EMBED_DIM: usize = 384;

/// A lazily-initialised embedding model.
pub struct Embedder {
    inner: Option<Box<dyn std::any::Any + Send>>,
}

impl Embedder {
    /// Download (first time only) and load the model.
    ///
    /// This blocks and may take seconds. Call it from a background thread, never
    /// from a command that the panel is waiting on.
    pub fn load() -> Result<Self> {
        let model = TextEmbedding::try_new(
            InitOptions::new(EmbeddingModel::AllMiniLML6V2Q).with_show_download_progress(false),
        )
        .map_err(|source| {
            QuarryError::InvalidArgument(format!("failed to load embedding model: {source}"))
        })?;
        Ok(Embedder {
            inner: Some(Box::new(model)),
        })
    }

    /// Embed a batch of texts. Batching matters: per-text inference calls are
    /// dominated by fixed overhead.
    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let model = self
            .inner
            .as_ref()
            .and_then(|m| m.downcast_ref::<TextEmbedding>())
            .ok_or_else(|| {
                QuarryError::InvalidArgument(
                    "embedding model not loaded; call Embedder::load() first".to_string(),
                )
            })?;
        model
            .embed(texts.to_vec(), None)
            .map_err(|source| QuarryError::InvalidArgument(format!("embedding failed: {source}")))
    }
}

/// Create the vector table if absent. Safe to call repeatedly.
pub fn ensure_vec_table(index: &mut Index) -> Result<()> {
    index.conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS note_vec (
           note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
           dim     INTEGER NOT NULL,
           vec     BLOB NOT NULL
         );",
    )?;
    Ok(())
}

/// Store one note's vector, replacing any previous one.
pub fn upsert_vector(index: &mut Index, id: &NoteId, vector: &[f32]) -> Result<()> {
    if vector.len() != EMBED_DIM {
        return Err(QuarryError::InvalidArgument(format!(
            "vector for note {id} has {} dimensions, expected {EMBED_DIM}",
            vector.len()
        )));
    }
    ensure_vec_table(index)?;
    index.conn.execute(
        "INSERT INTO note_vec (note_id, dim, vec) VALUES (?1, ?2, ?3) \
         ON CONFLICT(note_id) DO UPDATE SET dim = excluded.dim, vec = excluded.vec",
        rusqlite::params![id, EMBED_DIM as i64, vec_to_blob(vector)],
    )?;
    Ok(())
}

/// Remove a note's vector. Removing a missing id is a no-op.
pub fn remove_vector(index: &mut Index, id: &NoteId) -> Result<()> {
    ensure_vec_table(index)?;
    index.conn.execute(
        "DELETE FROM note_vec WHERE note_id = ?1",
        rusqlite::params![id],
    )?;
    Ok(())
}

/// Nearest neighbours by cosine similarity, closest first.
///
/// Brute force is deliberate. At vault scale — 384 dims over even 50k notes is
/// ~77 MB scanned — a linear pass is milliseconds, and `sqlite-vec`'s ANN
/// indexes are still experimental. Do not add one for a problem we do not have.
pub fn nearest(index: &Index, vector: &[f32], limit: usize) -> Result<Vec<(NoteId, f64)>> {
    if vector.len() != EMBED_DIM {
        return Err(QuarryError::InvalidArgument(format!(
            "query vector has {} dimensions, expected {EMBED_DIM}",
            vector.len()
        )));
    }
    if limit == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = index
        .conn
        .prepare("SELECT note_id, dim, vec FROM note_vec")?;
    let rows = stmt.query_map((), |row| {
        let id: String = row.get(0)?;
        let dim: i64 = row.get(1)?;
        let blob: Vec<u8> = row.get(2)?;
        Ok((id, dim as usize, blob))
    })?;
    let mut scored: Vec<(NoteId, f64)> = Vec::new();
    for row in rows {
        let (id, dim, blob) = row?;
        // A stored vector from a different model is worse than missing: skip it
        // rather than comparing vectors of different lengths.
        if dim != EMBED_DIM || blob.len() != dim * 4 {
            continue;
        }
        let stored = blob_to_vec(&blob);
        scored.push((id, cosine(vector, &stored)));
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(limit);
    Ok(scored)
}

/// Which notes have no stored vector yet, so indexing can resume after a
/// restart instead of re-embedding everything.
pub fn unembedded_ids(index: &Index, limit: usize) -> Result<Vec<(NoteId, String)>> {
    let mut stmt = index.conn.prepare(
        "SELECT n.id, n.body FROM notes n \
         LEFT JOIN note_vec v ON v.note_id = n.id \
         WHERE v.note_id IS NULL \
         ORDER BY n.rowid ASC \
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(rusqlite::params![limit as i64], |row| {
        let id: String = row.get(0)?;
        let body: String = row.get(1)?;
        Ok((id, body))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Cosine similarity in [0, 1]. A zero-norm vector has no defined angle, so it
/// scores 0.0 against everything — never NaN.
fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (x, y) in a.iter().zip(b.iter()) {
        let x = *x as f64;
        let y = *y as f64;
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

/// Little-endian `f32` bytes, `dim * 4` bytes total.
fn vec_to_blob(vector: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Inverse of [`vec_to_blob`].
fn blob_to_vec(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}
