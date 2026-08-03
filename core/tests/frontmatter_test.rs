use quarry_core::error::QuarryError;
use quarry_core::frontmatter::*;
use quarry_core::types::*;
use std::path::Path;

fn path() -> &'static Path {
    Path::new("note.md")
}

fn fm() -> Frontmatter {
    Frontmatter {
        id: "01J8XQ4T7M9K2P5R8V0W3Y6Z1B".to_string(),
        created: "2026-08-04T14:25:30Z".to_string(),
        updated: "2026-08-04T14:26:02Z".to_string(),
        section: "inbox".to_string(),
        tags: vec!["prompt".to_string(), "auth".to_string()],
        pinned: false,
        done: false,
        order: 1024.0,
        kind: NoteKind::Note,
        source: Provenance::default(),
        attachments: Vec::new(),
        merged_from: Vec::new(),
        pinned_action: false,
        remind: None,
    }
}

#[test]
fn parse_minimal_valid() {
    let raw = "---\nid: 01J8XQ4T7M9K2P5R8V0W3Y6Z1B\ncreated: 2026-08-04T14:25:30Z\nupdated: 2026-08-04T14:26:02Z\nsection: inbox\ntags: [prompt, auth]\npinned: false\ndone: false\norder: 1024.0\nkind: note\n---\nBody line one.\nBody line two.\n";
    let (fm, body) = parse(raw, path()).unwrap();
    assert_eq!(fm.id, "01J8XQ4T7M9K2P5R8V0W3Y6Z1B");
    assert_eq!(fm.created, "2026-08-04T14:25:30Z");
    assert_eq!(fm.updated, "2026-08-04T14:26:02Z");
    assert_eq!(fm.section, "inbox");
    assert_eq!(fm.tags, vec!["prompt".to_string(), "auth".to_string()]);
    assert!(!fm.pinned);
    assert!(!fm.done);
    assert_eq!(fm.order, 1024.0);
    assert_eq!(fm.kind, NoteKind::Note);
    assert_eq!(body, "Body line one.\nBody line two.");
}

#[test]
fn parse_crlf_body_is_normalized_to_lf() {
    let raw = "---\r\nid: 01J8XQ4T7M9K2P5R8V0W3Y6Z1B\r\ncreated: 2026-08-04T14:25:30Z\r\nupdated: 2026-08-04T14:26:02Z\r\n---\r\nFirst line.\r\nSecond line.\r\n";
    let (fm, body) = parse(raw, path()).unwrap();
    assert_eq!(fm.id, "01J8XQ4T7M9K2P5R8V0W3Y6Z1B");
    assert_eq!(fm.created, "2026-08-04T14:25:30Z");
    assert_eq!(body, "First line.\nSecond line.");
    assert!(!body.contains('\r'));
}

#[test]
fn parse_rejects_empty_string() {
    let err = parse("", path()).unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
}

#[test]
fn parse_rejects_file_with_no_frontmatter() {
    let raw = "just some markdown\nwith no block\n";
    let err = parse(raw, path()).unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
}

#[test]
fn parse_rejects_missing_opening_delimiter() {
    let raw = "text before\n---\nid: x\ncreated: c\nupdated: u\n---\n";
    let err = parse(raw, path()).unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
}

#[test]
fn parse_rejects_unterminated_block() {
    let raw = "---\nid: x\ncreated: c\nupdated: u\nbody without closing\n";
    let err = parse(raw, path()).unwrap_err();
    assert!(matches!(err, QuarryError::MalformedNote { .. }));
}

#[test]
fn parse_rejects_malformed_yaml() {
    let raw = "---\nid: x\ncreated: 2026-08-04T14:25:30Z\n\tupdated: broken\n---\n";
    let err = parse(raw, path()).unwrap_err();
    assert!(matches!(err, QuarryError::Yaml(_)));
}

#[test]
fn parse_applies_defaults() {
    let raw = "---\nid: 01J9ABC\ncreated: 2026-08-04T14:25:30Z\nupdated: 2026-08-04T14:26:02Z\n---\nBody\n";
    let (fm, body) = parse(raw, path()).unwrap();
    assert_eq!(fm.id, "01J9ABC");
    assert_eq!(fm.section, "inbox");
    assert_eq!(fm.order, 1024.0);
    assert!(!fm.pinned);
    assert!(!fm.done);
    assert_eq!(fm.kind, NoteKind::Note);
    assert!(fm.tags.is_empty());
    assert!(fm.attachments.is_empty());
    assert!(fm.merged_from.is_empty());
    assert!(!fm.pinned_action);
    assert_eq!(fm.remind, None);
    assert_eq!(body, "Body");
}

#[test]
fn parse_accepts_utf8_bom() {
    let raw = "\u{FEFF}---\nid: x\ncreated: c\nupdated: u\n---\nBody\n";
    let (fm, _) = parse(raw, path()).unwrap();
    assert_eq!(fm.id, "x");
}

#[test]
fn parse_stops_at_first_closing_delimiter() {
    let raw =
        "---\nid: x\ncreated: c\nupdated: u\n---\nFirst paragraph.\n\n---\nSecond paragraph.\n";
    let (fm, body) = parse(raw, path()).unwrap();
    assert_eq!(fm.id, "x");
    assert_eq!(body, "First paragraph.\n\n---\nSecond paragraph.");
}

#[test]
fn serialize_round_trip_is_byte_identical() {
    let s = serialize(&fm(), "Body text.\n\nMore lines.\nHere.").unwrap();
    let (fm2, body2) = parse(&s, path()).unwrap();
    let s2 = serialize(&fm2, &body2).unwrap();
    assert_eq!(s, s2);
}

#[test]
fn serialize_round_trip_rich_frontmatter() {
    let mut f = fm();
    f.tags = vec!["one".to_string(), "two".to_string()];
    f.source = Provenance {
        app: Some("Code.exe".to_string()),
        title: Some("Big Title".to_string()),
        url: Some("https://example.dev/notes".to_string()),
    };
    f.merged_from = vec![
        "01JAAAAAAAAAAAAAAAAAAAAA".to_string(),
        "01JBBBBBBBBBBBBBBBBBBB".to_string(),
    ];
    f.pinned_action = true;
    f.remind = Some("2026-08-05T09:00:00Z".to_string());
    f.kind = NoteKind::Prompt;
    f.order = 512.5;
    f.done = true;
    f.pinned = true;

    let s = serialize(&f, "Captured prompt body.").unwrap();
    let (fm2, body2) = parse(&s, path()).unwrap();
    assert_eq!(f, fm2);
    assert_eq!(body2, "Captured prompt body.");
    let s2 = serialize(&fm2, &body2).unwrap();
    assert_eq!(s, s2);
}

#[test]
fn serialize_round_trip_empty_body() {
    let s = serialize(&fm(), "").unwrap();
    let (fm2, body2) = parse(&s, path()).unwrap();
    assert_eq!(fm2, fm());
    assert_eq!(body2, "");
    assert_eq!(serialize(&fm2, &body2).unwrap(), s);
}

#[test]
fn serialize_output_format() {
    let s = serialize(&fm(), "Body").unwrap();
    assert!(s.starts_with("---\n"));
    let delimiters = s.lines().filter(|l| *l == "---").count();
    assert_eq!(delimiters, 2);
    assert!(s.ends_with('\n'));
    assert!(!s.ends_with("\n\n"));
    assert!(!s.contains('\r'));
}

#[test]
fn provenance_flattens_and_round_trips() {
    let mut f = fm();
    f.source = Provenance {
        app: Some("Code.exe".to_string()),
        title: Some("Big Title".to_string()),
        url: Some("https://example.dev".to_string()),
    };
    let s = serialize(&f, "Body").unwrap();
    assert!(s.contains("app: Code.exe"));
    assert!(s.contains("title:"));
    assert!(s.contains("url:"));
    let (fm2, _) = parse(&s, path()).unwrap();
    assert_eq!(fm2.source, f.source);
}

#[test]
fn provenance_keys_omitted_when_none() {
    let s = serialize(&fm(), "Body").unwrap();
    assert!(!s.contains("app:"));
    assert!(!s.contains("title:"));
    assert!(!s.contains("url:"));
}

#[test]
fn parse_note_builds_note() {
    let raw = "---\nid: x\ncreated: c\nupdated: u\n---\nBody\n";
    let note = parse_note(raw, "notes/2026-08-04T142530Z-a7f3-slug.md", path()).unwrap();
    assert_eq!(note.rel_path, "notes/2026-08-04T142530Z-a7f3-slug.md");
    assert_eq!(note.frontmatter.id, "x");
    assert_eq!(note.body, "Body");
}

#[test]
fn extract_tags_basic() {
    let tags = extract_inline_tags("#prompt and #auth-2");
    assert_eq!(tags, vec!["prompt".to_string(), "auth-2".to_string()]);
}

#[test]
fn extract_tags_ignores_headings() {
    assert!(extract_inline_tags("# Heading").is_empty());
    assert!(extract_inline_tags("## Sub Heading\n\nText").is_empty());
}

#[test]
fn extract_tags_requires_word_boundary() {
    assert!(extract_inline_tags("foo#bar").is_empty());
    assert!(extract_inline_tags("abc#x").is_empty());
}

#[test]
fn extract_tags_deduplicates_and_lowercases() {
    let tags = extract_inline_tags("#Prompt #prompt #PROMPT");
    assert_eq!(tags, vec!["prompt".to_string()]);
}

#[test]
fn extract_tags_ignores_fenced_code() {
    let body = "```rust\n#not_a_tag\n#neither_this_one\n```\n#real_tag";
    let tags = extract_inline_tags(body);
    assert_eq!(tags, vec!["real_tag".to_string()]);
}

#[test]
fn extract_tags_ignores_inline_code() {
    let body = "`#inline #code` and #outer";
    let tags = extract_inline_tags(body);
    assert_eq!(tags, vec!["outer".to_string()]);
}

#[test]
fn extract_tags_allows_slash_underscore_and_dash() {
    let tags = extract_inline_tags("#work/urgent and #v1_2-beta");
    assert_eq!(
        tags,
        vec!["work/urgent".to_string(), "v1_2-beta".to_string()]
    );
}

#[test]
fn title_line_skips_blank_and_heading_lines() {
    let body = "\n\n# Heading One\n## Heading Two\n\n  Real title here  \n";
    assert_eq!(title_line(body), "Real title here");
}

#[test]
fn title_line_empty_and_heading_only() {
    assert_eq!(title_line(""), "");
    assert_eq!(title_line("# Only heading\n## Another"), "");
    assert_eq!(title_line("   \n\t\n"), "");
}

#[test]
fn title_line_returns_first_content_line() {
    assert_eq!(title_line("First line\nSecond line"), "First line");
    assert_eq!(title_line("  spaced  "), "spaced");
}
