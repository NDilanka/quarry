//! Tests for the identifier, slug, filename, and hashing helpers in `ids.rs`.

use quarry_core::ids::*;

#[test]
fn new_note_id_is_26_chars_valid_and_unique() {
    let a = new_note_id();
    let b = new_note_id();
    assert_eq!(a.len(), 26);
    assert!(is_valid_note_id(&a));
    assert_ne!(a, b);
}

#[test]
fn is_valid_note_id_rejects_empty() {
    assert!(!is_valid_note_id(""));
}

#[test]
fn is_valid_note_id_rejects_wrong_length() {
    let id = new_note_id();
    assert!(!is_valid_note_id(&id[..25]));
    assert!(!is_valid_note_id(&format!("{id}X")));
}

#[test]
fn is_valid_note_id_rejects_lowercase() {
    assert!(!is_valid_note_id("01j8xq4t7m9k2p5r8v0w3y6z1b"));
}

#[test]
fn is_valid_note_id_rejects_forbidden_letters() {
    assert!(!is_valid_note_id("01J8XQ4T7M9K2P5R8V0W3Y6ZI1"));
    assert!(!is_valid_note_id("01J8XQ4T7M9K2P5R8V0W3Y6ZU1"));
    assert!(!is_valid_note_id("01J8XQ4T7M9K2P5R8V0W3Y6ZL1"));
    assert!(!is_valid_note_id("01J8XQ4T7M9K2P5R8V0W3Y6ZO1"));
}

#[test]
fn slugify_basic_sentence() {
    assert_eq!(slugify("Fix the auth prompt", 60), "fix-the-auth-prompt");
}

#[test]
fn slugify_collapses_separator_runs() {
    assert_eq!(slugify("  Hello,   World!! ", 60), "hello-world");
}

#[test]
fn slugify_empty_input_falls_back() {
    assert_eq!(slugify("", 60), "note");
    assert_eq!(slugify("!!!", 60), "note");
}

#[test]
fn slugify_truncates_to_max_len() {
    let long = "word-".repeat(40);
    let slug = slugify(&long, 30);
    assert!(slug.len() <= 30);
    assert!(slug.is_ascii());
}

#[test]
fn slugify_unicode_does_not_panic_and_stays_ascii() {
    let slug = slugify("café ☕ 日本語", 60);
    assert!(slug.is_ascii());
    assert_eq!(slug, "caf");
}

#[test]
fn slugify_truncates_at_word_boundary() {
    let slug = slugify("alpha-beta-gamma", 10);
    assert_eq!(slug, "alpha");
}

#[test]
fn note_filename_shape_and_no_colons() {
    let name = note_filename("2026-08-04T14:25:30Z", "fix-the-auth-prompt");
    assert!(name.starts_with("notes/2026-08-04T142530Z-"));
    assert!(name.ends_with("-fix-the-auth-prompt.md"));
    assert!(!name.contains(':'));
    let between =
        &name["notes/2026-08-04T142530Z-".len()..name.len() - "-fix-the-auth-prompt.md".len()];
    assert_eq!(between.len(), 4);
    assert!(between.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn note_filename_twice_with_same_args_differs() {
    let a = note_filename("2026-08-04T14:25:30Z", "slug");
    let b = note_filename("2026-08-04T14:25:30Z", "slug");
    assert_ne!(a, b);
}

#[test]
fn attachment_path_is_content_addressed() {
    let now = "2026-08-04T14:25:30Z";
    let bytes = b"hello world";
    let a = attachment_path(bytes, "PNG", now);
    let b = attachment_path(bytes, "png", now);
    assert_eq!(a, b);
    assert!(a.starts_with("attachments/2026/08/"));
    assert!(a.ends_with(".png"));
    let c = attachment_path(b"different", "png", now);
    assert_ne!(a, c);
}

#[test]
fn attachment_path_uses_its_own_month() {
    let bytes = b"hello world";
    let jan = attachment_path(bytes, "png", "2026-01-04T14:25:30Z");
    assert!(jan.starts_with("attachments/2026/01/"));
    let dec = attachment_path(bytes, "png", "2025-12-31T23:59:59Z");
    assert!(dec.starts_with("attachments/2025/12/"));
    assert_ne!(jan, dec);
}

#[test]
fn hash_bytes_is_64_lowercase_hex_and_differs() {
    let a = hash_bytes(b"one");
    let b = hash_bytes(b"two");
    assert_eq!(a.len(), 64);
    assert_eq!(b.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!a.chars().any(|c| c.is_ascii_uppercase()));
    assert_ne!(a, b);
}

#[test]
fn now_rfc3339_has_exact_shape() {
    let s = now_rfc3339();
    assert_eq!(s.len(), 20);
    assert!(s.ends_with('Z'));
    assert_eq!(s.as_bytes()[10], b'T');
}

#[test]
fn vault_key_is_stable_across_path_spellings() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path();
    let dotted = dir.path().join(".");
    let key_a = vault_key(plain).unwrap();
    let key_b = vault_key(&dotted).unwrap();
    assert_eq!(key_a, key_b);
}

#[test]
fn vault_key_errors_on_missing_path() {
    let missing = std::env::temp_dir().join("quarry-definitely-missing-9f8a1c");
    assert!(vault_key(&missing).is_err());
}
