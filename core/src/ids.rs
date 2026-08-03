//! Identifier, slug, filename, and hashing helpers.

use crate::{QuarryError, Result};
use std::path::Path;

/// Generate a fresh ULID string, e.g. `01J8XQ4T7M9K2P5R8V0W3Y6Z1B`.
pub fn new_note_id() -> String {
    ulid::Ulid::new().to_string()
}

/// True if `s` is a syntactically valid ULID (26 chars, Crockford base32).
pub fn is_valid_note_id(s: &str) -> bool {
    s.len() == 26 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z'))
}

/// Lowercase, ASCII, hyphen-separated slug of at most `max_len` characters,
/// derived from the first line of a note body. Never empty — falls back to
/// `"note"`.
pub fn slugify(text: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut in_sep = false;
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            in_sep = false;
        } else if !in_sep && !out.is_empty() {
            out.push('-');
            in_sep = true;
        } else {
            in_sep = true;
        }
    }
    let mut slug = out.trim_end_matches('-').to_string();

    let count = slug.chars().count();
    if count > max_len {
        let chars: Vec<char> = slug.chars().collect();
        let mut cut = None;
        for (i, c) in chars.iter().take(max_len).enumerate() {
            if *c == '-' {
                cut = Some(i);
            }
        }
        slug = match cut {
            Some(i) => chars[..i].iter().collect(),
            None => chars[..max_len].iter().collect(),
        };
    }

    if slug.is_empty() {
        "note".to_string()
    } else {
        slug
    }
}

/// Build the vault-relative note filename:
/// `notes/<RFC3339-basic-UTC>-<4 hex chars>-<slug>.md`
///
/// e.g. `notes/2026-08-04T142530Z-a7f3-fix-the-auth-prompt.md`
///
/// The random suffix is what makes two devices capturing at the same instant
/// produce different filenames instead of a sync conflict.
pub fn note_filename(created_rfc3339: &str, slug: &str) -> String {
    let stamp = created_rfc3339.replace(':', "");
    let hex4: u16 = rand::random();
    format!("notes/{stamp}-{hex4:04x}-{slug}.md")
}

/// Vault-relative attachment path, content-addressed and write-once:
/// `attachments/<YYYY>/<MM>/<blake3-hex>.<ext>`
pub fn attachment_path(bytes: &[u8], ext: &str, now_rfc3339: &str) -> String {
    let year = &now_rfc3339[0..4];
    let month = &now_rfc3339[5..7];
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    format!("attachments/{year}/{month}/{}.{ext}", hash_bytes(bytes))
}

/// Lowercase blake3 hex digest of `bytes`.
pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes)
        .to_hex()
        .to_string()
        .to_ascii_lowercase()
}

/// Stable per-vault key used to name the app-data index directory:
/// `blake3(canonicalized vault path, lowercased, forward-slashed)`.
pub fn vault_key(vault_path: &Path) -> Result<String> {
    let canonical =
        std::fs::canonicalize(vault_path).map_err(|e| QuarryError::io(vault_path, e))?;
    let normalized = canonical
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    Ok(hash_bytes(normalized.as_bytes()))
}

/// Current time as RFC3339 UTC with second precision, e.g. `2026-08-04T14:25:30Z`.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
