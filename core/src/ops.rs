//! Note operations: create, edit, merge, reorder, bulk edits, export.
//!
//! Every function here writes through [`crate::vault`] (never `std::fs`
//! directly) and updates the index afterwards, so the two never diverge.

use crate::error::QuarryError;
use crate::frontmatter;
use crate::ids;
use crate::index::Index;
use crate::types::{Frontmatter, Note, NoteId, NoteKind, Provenance};
use crate::vault::{FileStamp, Vault};
use crate::Result;
use serde::Serialize;

/// Create a note from captured text. Generates the id, timestamps, filename,
/// and `order`, extracts inline `#tags`, writes the file, and indexes it.
pub fn create(
    vault: &Vault,
    index: &mut Index,
    body: &str,
    section: &str,
    kind: NoteKind,
    source: Provenance,
) -> Result<Note> {
    let now = ids::now_rfc3339();
    let slug = ids::slugify(&frontmatter::title_line(body), 40);
    let rel_path = ids::note_filename(&now, &slug);
    let note = Note {
        frontmatter: Frontmatter {
            id: ids::new_note_id(),
            created: now.clone(),
            updated: now,
            section: section.to_string(),
            tags: frontmatter::extract_inline_tags(body),
            pinned: false,
            done: false,
            order: next_order(index, section)?,
            kind,
            source,
            attachments: Vec::new(),
            merged_from: Vec::new(),
            pinned_action: false,
            remind: None,
        },
        body: body.to_string(),
        rel_path,
    };
    let stamp = vault.create_note(&note)?;
    index.upsert(&note, stamp.mtime_ms, stamp.size)?;
    Ok(note)
}

/// Create a note that carries image attachments. Each path must already exist
/// under the vault's `attachments/` (the frontend stores bytes via
/// `put_attachment` before calling this). The paths are persisted in the note
/// frontmatter (source of truth, survives re-index); the index carries a count
/// plus a JSON side-table keyed by note id so list results can render
/// thumbnails without touching the filesystem per row.
pub fn create_with_attachments(
    vault: &Vault,
    index: &mut Index,
    body: &str,
    section: &str,
    kind: NoteKind,
    source: Provenance,
    attachments: &[String],
) -> Result<Note> {
    for rel in attachments {
        // Fail fast on paths that escape the vault or do not exist.
        vault.abs(rel)?;
    }
    let mut note = create(vault, index, body, section, kind, source)?;
    if attachments.is_empty() {
        return Ok(note);
    }
    note.frontmatter.attachments = attachments.to_vec();
    // Rewrite through the stamped path so mtime/size stay consistent.
    let stamp = vault.stamp(&note.rel_path)?;
    vault.write_note(&note, stamp)?;
    index.upsert(&note, stamp.mtime_ms, stamp.size)?;
    index.set_attachments(&note.frontmatter.id, attachments)?;
    Ok(note)
}

/// Replace a note's body. Bumps `updated`, re-extracts inline tags, and
/// re-indexes. Uses the safe stamped write, so a concurrent sync-client change
/// surfaces as [`crate::QuarryError::WriteConflict`] instead of data loss.
pub fn update_body(vault: &Vault, index: &mut Index, id: &NoteId, body: &str) -> Result<Note> {
    let (mut note, stamp) = read_by_id(vault, Some(index), id)?;
    note.body = body.to_string();
    note.frontmatter.updated = ids::now_rfc3339();
    let inline = frontmatter::extract_inline_tags(body);
    note.frontmatter.tags = union_tags(&note.frontmatter.tags, &inline);
    let new_stamp = vault.write_note(&note, stamp)?;
    index.upsert(&note, new_stamp.mtime_ms, new_stamp.size)?;
    Ok(note)
}

pub fn set_done(vault: &Vault, index: &mut Index, id: &NoteId, done: bool) -> Result<()> {
    set_field(vault, index, id, |note| note.frontmatter.done = done)
}

pub fn set_pinned(vault: &Vault, index: &mut Index, id: &NoteId, pinned: bool) -> Result<()> {
    set_field(vault, index, id, |note| note.frontmatter.pinned = pinned)
}

pub fn set_section(vault: &Vault, index: &mut Index, id: &NoteId, section: &str) -> Result<()> {
    set_field(vault, index, id, |note| {
        note.frontmatter.section = section.to_string()
    })
}

/// Add and/or remove tags across many notes in one pass.
pub fn bulk_tag(
    vault: &Vault,
    index: &mut Index,
    ids: &[NoteId],
    add: &[String],
    remove: &[String],
) -> Result<()> {
    for id in ids {
        match tag_one(vault, index, id, add, remove) {
            Ok(()) => {}
            // A sync client changed the file under us; skip this note and keep
            // going rather than aborting the whole pass.
            Err(QuarryError::WriteConflict { .. }) => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Move `id` to sit between `before` and `after` in manual order.
///
/// CONTRACT: computes the midpoint of the two neighbours' `order` values and
/// rewrites EXACTLY ONE file. An integer index would rewrite every note after
/// the insertion point, which in a synced vault is a conflict storm.
/// When the gap underflows f64 precision, rebalance the whole section — and
/// only then is a multi-file write acceptable.
pub fn reorder(
    vault: &Vault,
    index: &mut Index,
    id: &NoteId,
    before: Option<&NoteId>,
    after: Option<&NoteId>,
) -> Result<()> {
    let (mut note, stamp) = read_by_id(vault, Some(index), id)?;
    let before_order = resolve_order(index, before)?;
    let after_order = resolve_order(index, after)?;
    let new_order = match (before_order, after_order) {
        (Some(b), Some(a)) => {
            if b >= a {
                return rebalance_section(vault, index, id, before, after);
            }
            let midpoint = b + (a - b) / 2.0;
            if midpoint <= b || midpoint >= a {
                return rebalance_section(vault, index, id, before, after);
            }
            midpoint
        }
        (None, Some(a)) => a - 1024.0,
        (Some(b), None) => b + 1024.0,
        (None, None) => 1024.0,
    };
    note.frontmatter.order = new_order;
    note.frontmatter.updated = ids::now_rfc3339();
    let new_stamp = vault.write_note(&note, stamp)?;
    index.upsert(&note, new_stamp.mtime_ms, new_stamp.size)?;
    Ok(())
}

/// Merge notes into one (F19).
///
/// Bodies joined by `\n\n---\n\n` in the given order, tags unioned, attachments
/// concatenated, `merged_from` recording every source id. Sources are ARCHIVED,
/// never deleted.
pub fn merge(vault: &Vault, index: &mut Index, ids: &[NoteId]) -> Result<Note> {
    if ids.is_empty() {
        return Err(QuarryError::InvalidArgument(
            "merge requires at least one note".to_string(),
        ));
    }
    let mut notes: Vec<Note> = Vec::new();
    for id in ids {
        let (note, _) = read_by_id(vault, Some(index), id)?;
        notes.push(note);
    }
    let body = notes
        .iter()
        .map(|note| note.body.as_str())
        .collect::<Vec<_>>()
        .join("\n\n---\n\n");
    let mut tags: Vec<String> = Vec::new();
    for note in &notes {
        for tag in &note.frontmatter.tags {
            let tag = tag.to_lowercase();
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    tags.sort();
    let mut attachments: Vec<String> = Vec::new();
    for note in &notes {
        for attachment in &note.frontmatter.attachments {
            if !attachments.contains(attachment) {
                attachments.push(attachment.clone());
            }
        }
    }
    let first = &notes[0].frontmatter;
    let now = ids::now_rfc3339();
    let id = ids::new_note_id();
    let slug = ids::slugify(&frontmatter::title_line(&body), 40);
    let rel_path = ids::note_filename(&now, &slug);
    let merged = Note {
        frontmatter: Frontmatter {
            id: id.clone(),
            created: now.clone(),
            updated: now,
            section: first.section.clone(),
            tags,
            pinned: false,
            done: false,
            order: 1024.0,
            kind: first.kind,
            source: Provenance::default(),
            attachments,
            merged_from: ids.to_vec(),
            pinned_action: false,
            remind: None,
        },
        body,
        rel_path,
    };
    let stamp = vault.create_note(&merged)?;
    index.upsert(&merged, stamp.mtime_ms, stamp.size)?;
    for note in &notes {
        vault.archive_note(&note.rel_path)?;
        index.remove(&note.frontmatter.id)?;
    }
    Ok(merged)
}

/// Archive a note (Quarry never hard-deletes user text).
pub fn archive(vault: &Vault, index: &mut Index, id: &NoteId) -> Result<()> {
    let rel_path = index
        .get(id)?
        .ok_or_else(|| QuarryError::NoteNotFound(id.clone()))?
        .rel_path;
    vault.archive_note(&rel_path)?;
    index.remove(id)?;
    Ok(())
}

/// Render notes as one markdown document, `## ` separated, frontmatter omitted.
pub fn export_markdown(vault: &Vault, ids: &[NoteId]) -> Result<String> {
    let mut parts: Vec<String> = Vec::new();
    for id in ids {
        let (note, _) = read_by_id(vault, None, id)?;
        let title = frontmatter::title_line(&note.body);
        parts.push(format!("## {title}\n\n{}", note.body));
    }
    Ok(parts.join("\n\n"))
}

/// Render notes as a JSON array of full note objects, frontmatter included.
pub fn export_json(vault: &Vault, ids: &[NoteId]) -> Result<String> {
    let mut notes: Vec<ExportNote> = Vec::new();
    for id in ids {
        let (note, _) = read_by_id(vault, None, id)?;
        notes.push(ExportNote {
            id: note.frontmatter.id,
            created: note.frontmatter.created,
            updated: note.frontmatter.updated,
            section: note.frontmatter.section,
            tags: note.frontmatter.tags,
            pinned: note.frontmatter.pinned,
            done: note.frontmatter.done,
            kind: note.frontmatter.kind,
            body: note.body,
            rel_path: note.rel_path,
        });
    }
    Ok(serde_json::to_string_pretty(&notes)?)
}

/// Bodies joined as `1. …\n2. …` — the "fire my three follow-ups at once" move
/// bound to Ctrl/Cmd+Shift+C.
pub fn copy_as_numbered_list(vault: &Vault, ids: &[NoteId]) -> Result<String> {
    let mut items: Vec<String> = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        let (note, _) = read_by_id(vault, None, id)?;
        items.push(format!(
            "{}. {}",
            index + 1,
            indent_continuations(&note.body)
        ));
    }
    Ok(items.join("\n"))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Look up a note by id and read it. With an index this is a single indexed
/// lookup; without one (export paths have no index), scan the vault.
fn read_by_id(vault: &Vault, index: Option<&Index>, id: &NoteId) -> Result<(Note, FileStamp)> {
    if let Some(index) = index {
        let rel_path = index
            .get(id)?
            .ok_or_else(|| QuarryError::NoteNotFound(id.clone()))?
            .rel_path;
        return vault.read_note(&rel_path);
    }
    for rel_path in vault.list_note_paths()? {
        let (note, stamp) = vault.read_note(&rel_path)?;
        if note.frontmatter.id == *id {
            return Ok((note, stamp));
        }
    }
    Err(QuarryError::NoteNotFound(id.clone()))
}

/// Highest existing `order` in `section` plus 1024.0, or the default 1024.0
/// when the section has no notes yet.
fn next_order(index: &Index, section: &str) -> Result<f64> {
    let mut max = 0.0;
    for (id, _, _, _) in index.all_stamps()? {
        let hit = index
            .get(&id)?
            .ok_or_else(|| QuarryError::NoteNotFound(id.clone()))?;
        if hit.section == section && hit.order > max {
            max = hit.order;
        }
    }
    if max == 0.0 {
        Ok(1024.0)
    } else {
        Ok(max + 1024.0)
    }
}

/// Mutate one field of a note, bump `updated`, write with the read stamp, and
/// re-index.
fn set_field<F>(vault: &Vault, index: &mut Index, id: &NoteId, apply: F) -> Result<()>
where
    F: FnOnce(&mut Note),
{
    let (mut note, stamp) = read_by_id(vault, Some(index), id)?;
    apply(&mut note);
    note.frontmatter.updated = ids::now_rfc3339();
    let new_stamp = vault.write_note(&note, stamp)?;
    index.upsert(&note, new_stamp.mtime_ms, new_stamp.size)?;
    Ok(())
}

/// Union of `existing` and `incoming` tags, deduplicated case-insensitively,
/// preserving the first-seen spelling and order.
fn union_tags(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for tag in existing.iter().chain(incoming.iter()) {
        let key = tag.to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            out.push(tag.clone());
        }
    }
    out
}

/// Lowercase and deduplicate a list of tags.
fn dedup_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.to_lowercase();
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// Add and remove tags on one note. A stale on-disk stamp is a write conflict.
fn tag_one(
    vault: &Vault,
    index: &mut Index,
    id: &NoteId,
    add: &[String],
    remove: &[String],
) -> Result<()> {
    let (mut note, stamp) = read_by_id(vault, Some(index), id)?;
    let add_tags = dedup_tags(add);
    let remove_keys: Vec<String> = remove.iter().map(|t| t.to_lowercase()).collect();
    let mut tags: Vec<String> = note
        .frontmatter
        .tags
        .iter()
        .map(|t| t.to_lowercase())
        .collect();
    for tag in add_tags {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags.retain(|tag| !remove_keys.contains(tag));
    note.frontmatter.tags = tags;
    note.frontmatter.updated = ids::now_rfc3339();
    let new_stamp = vault.write_note(&note, stamp)?;
    index.upsert(&note, new_stamp.mtime_ms, new_stamp.size)?;
    Ok(())
}

fn resolve_order(index: &Index, neighbor: Option<&NoteId>) -> Result<Option<f64>> {
    match neighbor {
        Some(id) => {
            let order = index
                .get(id)?
                .ok_or_else(|| QuarryError::NoteNotFound(id.clone()))?
                .order;
            Ok(Some(order))
        }
        None => Ok(None),
    }
}

/// The midpoint between two neighbours' orders collapsed below f64 precision,
/// so give every note in the section a fresh evenly-spaced order. This is the
/// only case where a reorder may rewrite more than one file.
fn rebalance_section(
    vault: &Vault,
    index: &mut Index,
    id: &NoteId,
    before: Option<&NoteId>,
    after: Option<&NoteId>,
) -> Result<()> {
    let (moved, _) = read_by_id(vault, Some(index), id)?;
    let section = moved.frontmatter.section;
    let mut notes: Vec<(Note, FileStamp)> = Vec::new();
    for (sid, rel, _, _) in index.all_stamps()? {
        let hit = index
            .get(&sid)?
            .ok_or_else(|| QuarryError::NoteNotFound(sid.clone()))?;
        if hit.section == section {
            let (note, stamp) = vault.read_note(&rel)?;
            notes.push((note, stamp));
        }
    }
    notes.sort_by(|x, y| {
        x.0.frontmatter
            .order
            .partial_cmp(&y.0.frontmatter.order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| x.0.frontmatter.id.cmp(&y.0.frontmatter.id))
    });
    let position = notes
        .iter()
        .position(|(note, _)| note.frontmatter.id == *id)
        .ok_or_else(|| QuarryError::NoteNotFound(id.clone()))?;
    let moved_note = notes.remove(position);
    let insert_at = insert_position(&notes, before, after);
    notes.insert(insert_at, moved_note);
    for (i, (mut note, stamp)) in notes.into_iter().enumerate() {
        let new_order = 1024.0 * (i as f64 + 1.0);
        if note.frontmatter.order == new_order {
            continue;
        }
        note.frontmatter.order = new_order;
        note.frontmatter.updated = ids::now_rfc3339();
        let new_stamp = vault.write_note(&note, stamp)?;
        index.upsert(&note, new_stamp.mtime_ms, new_stamp.size)?;
    }
    Ok(())
}

/// Where the moved note belongs in the sorted section: just after `before`,
/// just before `after`.
fn insert_position(
    notes: &[(Note, FileStamp)],
    before: Option<&NoteId>,
    after: Option<&NoteId>,
) -> usize {
    let position = |id: &NoteId| notes.iter().position(|(n, _)| n.frontmatter.id == *id);
    match (before.and_then(position), after.and_then(position)) {
        (Some(bp), Some(ap)) if bp < ap => bp + 1,
        (Some(bp), Some(_)) => bp,
        (Some(bp), None) => bp + 1,
        (None, Some(ap)) => ap,
        (None, None) => 0,
    }
}

/// Indent every line after the first by three spaces, so a multi-line body
/// reads cleanly inside a numbered list item.
fn indent_continuations(body: &str) -> String {
    body.lines()
        .enumerate()
        .map(|(index, line)| {
            if index == 0 {
                line.to_string()
            } else {
                format!("   {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One exported JSON object.
#[derive(Serialize)]
struct ExportNote {
    id: NoteId,
    created: String,
    updated: String,
    section: String,
    tags: Vec<String>,
    pinned: bool,
    done: bool,
    kind: NoteKind,
    body: String,
    rel_path: String,
}
