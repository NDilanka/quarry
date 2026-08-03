//! Parse and serialize the `---` YAML frontmatter block of a note file.
//!
//! CONTRACT: `parse` then `serialize` must be byte-identical for any file this
//! crate wrote. That round-trip guarantee is what lets users edit notes in
//! their own editor without the app silently reformatting their files.

use crate::error::{QuarryError, Result};
use crate::types::{Frontmatter, Note};
use std::path::Path;

/// Split raw file contents into (frontmatter, body).
///
/// Accepts CRLF and LF. The frontmatter block must be the first thing in the
/// file: a line of exactly `---`, YAML, then a line of exactly `---`.
/// A file with no frontmatter block is an error, not a default.
pub fn parse(raw: &str, path: &Path) -> Result<(Frontmatter, String)> {
    let raw = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);

    let first_end = line_end(raw, 0);
    if strip_line_ending(&raw[..first_end]) != "---" {
        return Err(QuarryError::malformed(path, "missing frontmatter block"));
    }

    let mut pos = first_end;
    let mut close_start = None;
    while pos < raw.len() {
        let end = line_end(raw, pos);
        if strip_line_ending(&raw[pos..end]) == "---" {
            close_start = Some(pos);
            break;
        }
        pos = end;
    }

    let close_start = match close_start {
        Some(offset) => offset,
        None => {
            return Err(QuarryError::malformed(
                path,
                "unterminated frontmatter block",
            ))
        }
    };

    let yaml_text = raw[first_end..close_start].replace("\r\n", "\n");
    let fm: Frontmatter = serde_yaml_ng::from_str(&yaml_text)?;

    let body = normalize_body(&raw[line_end(raw, close_start)..]);

    Ok((fm, body))
}

/// Render frontmatter + body back to file contents.
/// Always emits LF line endings and a single trailing newline.
pub fn serialize(fm: &Frontmatter, body: &str) -> Result<String> {
    let mut out = String::from("---\n");
    out.push_str(&serde_yaml_ng::to_string(fm)?);
    out.push_str("---\n");
    out.push_str(body);
    out.push('\n');
    Ok(out)
}

/// Convenience: parse raw contents into a full [`Note`] with its relative path.
pub fn parse_note(raw: &str, rel_path: &str, path: &Path) -> Result<Note> {
    let (frontmatter, body) = parse(raw, path)?;
    Ok(Note {
        frontmatter,
        body,
        rel_path: rel_path.to_string(),
    })
}

/// Extract inline `#tag` tokens from a markdown body.
///
/// A tag is `#` followed by 1..=64 chars of `[A-Za-z0-9_/-]`, not preceded by a
/// word character. Deliberately does NOT match markdown headings (`# Foo` has a
/// space) or fenced code blocks or inline code spans.
pub fn extract_inline_tags(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let mut tags: Vec<String> = Vec::new();
    let mut in_fence = false;
    let mut in_code = false;
    let mut prev_word = false;
    let mut at_line_start = true;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if in_fence {
            if c == '\n' {
                at_line_start = true;
                prev_word = false;
                i += 1;
                continue;
            }
            if at_line_start {
                if c == ' ' || c == '\t' {
                    i += 1;
                    continue;
                }
                if c == '`' && count_backticks(&chars, i) >= 3 {
                    in_fence = false;
                    i += count_backticks(&chars, i);
                    at_line_start = false;
                    prev_word = false;
                    continue;
                }
                at_line_start = false;
            }
            i += 1;
            continue;
        }

        if c == '\n' {
            at_line_start = true;
            prev_word = false;
            i += 1;
            continue;
        }
        if at_line_start && (c == ' ' || c == '\t') {
            i += 1;
            continue;
        }
        if at_line_start && c == '`' && !in_code {
            let backticks = count_backticks(&chars, i);
            if backticks >= 3 {
                in_fence = true;
                i += backticks;
                at_line_start = false;
                prev_word = false;
                continue;
            }
        }
        at_line_start = false;

        if c == '`' {
            in_code = !in_code;
            prev_word = false;
            i += 1;
            continue;
        }
        if in_code {
            prev_word = false;
            i += 1;
            continue;
        }

        if c == '#' && !prev_word {
            let mut j = i + 1;
            while j < chars.len() && j - i <= 64 && is_tag_char(chars[j]) {
                j += 1;
            }
            if j > i + 1 {
                let tag: String = chars[i + 1..j].iter().collect();
                let tag = tag.to_lowercase();
                if !tags.iter().any(|t| t == &tag) {
                    tags.push(tag);
                }
                prev_word = false;
                i = j;
                continue;
            }
            prev_word = false;
            i += 1;
            continue;
        }

        prev_word = is_word_char(c);
        i += 1;
    }

    tags
}

/// First non-empty, non-heading line of a body, trimmed — used for the slug and
/// the card title. Returns `""` for an empty body.
pub fn title_line(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or("")
        .to_string()
}

/// Index of the byte just past the next `\n` starting at `start`, or `len` if
/// there is no `\n` before the end of the string.
fn line_end(raw: &str, start: usize) -> usize {
    match raw[start..].find('\n') {
        Some(rel) => start + rel + 1,
        None => raw.len(),
    }
}

/// A raw line (possibly ending in `\n` and/or `\r`) with its line ending
/// removed, so delimiter comparison can ignore LF/CRLF differences.
fn strip_line_ending(line: &str) -> &str {
    match line.strip_suffix('\n') {
        Some(without_lf) => without_lf.strip_suffix('\r').unwrap_or(without_lf),
        None => line.strip_suffix('\r').unwrap_or(line),
    }
}

/// Normalize the body: LF-only, no leading blank lines, no trailing whitespace,
/// and no trailing newline.
fn normalize_body(raw: &str) -> String {
    let lf = raw.replace("\r\n", "\n");
    lf.trim_start_matches('\n').trim_end().to_string()
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_tag_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '/' || c == '-'
}

fn count_backticks(chars: &[char], start: usize) -> usize {
    let mut n = 0;
    while start + n < chars.len() && chars[start + n] == '`' {
        n += 1;
    }
    n
}
