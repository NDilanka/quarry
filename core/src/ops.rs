//! Note operations: create, edit, merge, reorder, bulk edits, export.
//!
//! STUB — implemented in Wave 2. Signatures are the contract.
//!
//! Every function here writes through [`crate::vault`] (never `std::fs`
//! directly) and updates the index afterwards, so the two never diverge.

use crate::index::Index;
use crate::types::{Note, NoteId, NoteKind, Provenance};
use crate::vault::Vault;
use crate::Result;

/// Create a note from captured text. Generates the id, timestamps, filename,
/// and `order`, extracts inline `#tags`, writes the file, and indexes it.
pub fn create(
    _vault: &Vault,
    _index: &mut Index,
    _body: &str,
    _section: &str,
    _kind: NoteKind,
    _source: Provenance,
) -> Result<Note> {
    todo!("Wave 2: ops.rs")
}

/// Replace a note's body. Bumps `updated`, re-extracts inline tags, and
/// re-indexes. Uses the safe stamped write, so a concurrent sync-client change
/// surfaces as [`crate::QuarryError::WriteConflict`] instead of data loss.
pub fn update_body(_vault: &Vault, _index: &mut Index, _id: &NoteId, _body: &str) -> Result<Note> {
    todo!("Wave 2: ops.rs")
}

pub fn set_done(_vault: &Vault, _index: &mut Index, _id: &NoteId, _done: bool) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

pub fn set_pinned(_vault: &Vault, _index: &mut Index, _id: &NoteId, _pinned: bool) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

pub fn set_section(_vault: &Vault, _index: &mut Index, _id: &NoteId, _section: &str) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

/// Add and/or remove tags across many notes in one pass.
pub fn bulk_tag(
    _vault: &Vault,
    _index: &mut Index,
    _ids: &[NoteId],
    _add: &[String],
    _remove: &[String],
) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

/// Move `id` to sit between `before` and `after` in manual order.
///
/// CONTRACT: computes the midpoint of the two neighbours' `order` values and
/// rewrites EXACTLY ONE file. An integer index would rewrite every note after
/// the insertion point, which in a synced vault is a conflict storm.
/// When the gap underflows f64 precision, rebalance the whole section — and
/// only then is a multi-file write acceptable.
pub fn reorder(
    _vault: &Vault,
    _index: &mut Index,
    _id: &NoteId,
    _before: Option<&NoteId>,
    _after: Option<&NoteId>,
) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

/// Merge notes into one (F19).
///
/// Bodies joined by `\n\n---\n\n` in the given order, tags unioned, attachments
/// concatenated, `merged_from` recording every source id. Sources are ARCHIVED,
/// never deleted.
pub fn merge(_vault: &Vault, _index: &mut Index, _ids: &[NoteId]) -> Result<Note> {
    todo!("Wave 2: ops.rs")
}

/// Archive a note (Quarry never hard-deletes user text).
pub fn archive(_vault: &Vault, _index: &mut Index, _id: &NoteId) -> Result<()> {
    todo!("Wave 2: ops.rs")
}

/// Render notes as one markdown document, `## ` separated, frontmatter omitted.
pub fn export_markdown(_vault: &Vault, _ids: &[NoteId]) -> Result<String> {
    todo!("Wave 2: ops.rs")
}

/// Render notes as a JSON array of full note objects, frontmatter included.
pub fn export_json(_vault: &Vault, _ids: &[NoteId]) -> Result<String> {
    todo!("Wave 2: ops.rs")
}

/// Bodies joined as `1. …\n2. …` — the "fire my three follow-ups at once" move
/// bound to Ctrl/Cmd+Shift+C.
pub fn copy_as_numbered_list(_vault: &Vault, _ids: &[NoteId]) -> Result<String> {
    todo!("Wave 2: ops.rs")
}
