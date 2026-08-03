# CONTRACTS.md — the authoritative interface spec for Quarry

**Read this file completely before writing a single line of code.**

If your task requires a type, field, function, error variant, table, or command
that is not defined here or in `core/src/types.rs` / `core/src/error.rs`:
**STOP and report what is missing. Do not invent it.** An invented API compiles
in your file and breaks in someone else's.

---

## 0. Rules that apply to every task

1. **You may only create or modify the files your task names.** Not `Cargo.toml`,
   not `core/src/types.rs`, not `core/src/lib.rs`, not `core/src/error.rs`, not
   `package.json`, not `tauri.conf.json`. Those are orchestrator-owned. If you
   believe one must change, stop and say so.
2. **No new dependencies.** Everything you may use is already declared. If you
   need something that is not there, stop and report.
3. **No stubs.** `todo!()`, `unimplemented!()`, `panic!("not implemented")`, or a
   function that returns `Ok(())` without doing the work is a **failed task**.
   Your file must be complete when you finish.
4. **Write the tests your task names, in the same task.** Tests are the
   acceptance criterion; they cannot be deferred.
5. **Run the acceptance command before you finish** and paste its real output in
   your summary. Do not claim it passes without running it.
6. **No `unsafe`.** `core/` sets `#![forbid(unsafe_code)]`. Only
   `desktop/src-tauri/src/platform/*` may use `unsafe`, and only for direct OS
   API calls.
7. **The repository path contains a space** (`D:\dev\Apps\New folder`). Quote
   every path in every shell command you run.
8. **Return a summary, not file dumps.** State what you changed and paste the
   test output. Nothing else.

---

## 1. Error handling

Every fallible function in `quarry-core` returns `crate::Result<T>`, which is
`std::result::Result<T, QuarryError>`. See `core/src/error.rs` for the variants.

- Never define a new error type in a module.
- Never `unwrap()` or `expect()` on anything that can fail at runtime. In tests,
  `unwrap()` is fine and expected.
- Wrap I/O errors with `QuarryError::io(path, source)` so the path is always
  reported. Never construct `QuarryError::Io { .. }` directly.
- Wrap parse failures with `QuarryError::malformed(path, reason)`.
- `?` on `rusqlite::Error`, `serde_yaml_ng::Error`, and `serde_json::Error`
  works via `#[from]`. Use it.

---

## 2. Data types

Defined in `core/src/types.rs`. **Read that file — it is the contract, and it is
commented.** Summary of what matters most:

| Type | Role |
|---|---|
| `NoteId` = `String` | A ULID. **Identity is the frontmatter `id`, never the filename.** |
| `Frontmatter` | The exact on-disk YAML block. Renaming a field breaks every user's vault. |
| `Note` | `{ frontmatter, body, rel_path }`. `body` has the frontmatter block removed. |
| `Provenance` | `{ app, title, url }`, all `Option`. Every one is unavailable on some platform — degrade silently, never prompt. |
| `Query` | Additive (AND) filter + optional FTS text + sort + limit/offset. |
| `SearchHit` | Flat, cheap row. The UI renders thousands and must never need a second round trip. |
| `Settings`, `Hotkey`, `Keybindings` | `Hotkey.code` is a **physical** `KeyboardEvent.code` (`"KeyC"`, `"Slash"`), never a character. |
| `Capabilities` | What this OS/session honestly supports. The UI hides controls it cannot honor. |
| `PanelMode` | `Normal` (takes focus, restores previous window on dismiss) vs `PinnedHud` (can never take focus). Two different OS API sets. |

### Path conventions — non-negotiable

- **`rel_path` is always vault-relative and forward-slashed**, on every OS:
  `notes/2026-08-04T142530Z-a7f3-slug.md`. Never a backslash, never absolute.
- Convert to an absolute `PathBuf` only inside `vault.rs`, via `Vault::abs()`.
- `Vault::abs()` rejects `..` traversal and absolute inputs with
  `QuarryError::InvalidArgument`.

### Time convention

RFC3339, UTC, second precision, `Z` suffix: `2026-08-04T14:25:30Z`. Produced by
`ids::now_rfc3339()`. Never local time, never subsecond precision — subsecond
noise makes two devices disagree about which write is newer.

---

## 3. On-disk vault format

This is a **stability promise to users**. Changing it requires a migration and a
`SCHEMA_VERSION` bump.

```
<vault>/
  notes/<RFC3339-basic-UTC>-<4 hex>-<slug>.md
  attachments/<YYYY>/<MM>/<blake3-hex>.<ext>
  .quarry/vault.json          # written ONCE at init, never rewritten
  .quarry/archive/            # archived notes; Quarry never hard-deletes
```

A note file:

```markdown
---
id: 01J8XQ4T7M9K2P5R8V0W3Y6Z1B
created: 2026-08-04T14:25:30Z
updated: 2026-08-04T14:26:02Z
section: inbox
tags: [prompt, auth]
pinned: false
done: false
order: 1024.0
kind: note
app: Code.exe
attachments: []
---
Body markdown here.
```

- `Provenance` is `#[serde(flatten)]` into the frontmatter, so its fields appear
  as top-level `app:` / `title:` / `url:`, and are omitted entirely when `None`.
- Frontmatter is serialized with `serde_yaml_ng`, LF line endings, one trailing
  newline.
- **Round-trip guarantee:** for any file this crate wrote,
  `serialize(parse(raw))` must be byte-identical to `raw`. Users edit these
  files in their own editors; silent reformatting is a bug.

---

## 4. The ten sync-safety rules

A user's vault may live in Dropbox, iCloud Drive, OneDrive, Syncthing, or a git
repo. **Violating any one of these rules is how this app corrupts someone's
notes.** They are enumerated here because they cut across several files.

1. **SQLite lives in app-data, never in the vault.** The index path is
   `<app-data>/quarry/vaults/<blake3(canonical vault path)>/index.sqlite`.
   SQLite in a cloud-synced folder is a documented corruption vector.
2. **The index is 100% derivable.** On a `SCHEMA_VERSION` mismatch, wipe and
   rebuild. Never migrate; nothing authoritative is stored there.
3. **Filenames carry a random suffix.** Two devices capturing in the same second
   must produce different filenames. Never a monotonic counter.
4. **Identity is the frontmatter `id`.** Never the filename, never the path.
5. **All writes: temp file in the SAME directory → fsync → atomic rename.**
   A cross-directory rename is not atomic and cloud clients observe the partial
   file. The temp file must be a sibling of the target.
6. **Never blind-overwrite.** Compare the on-disk `(mtime_ms, size)` against the
   `FileStamp` recorded at read time. If it changed, return
   `QuarryError::WriteConflict` — the caller reloads and merges. Never force.
7. **Sync-conflict files are never indexed as ordinary notes.** Detect
   `*.sync-conflict-*` (Syncthing), `*(conflicted copy*` (Dropbox), `* 2.md`
   (iCloud), `*(1).md` (generic) and surface them in the Conflicts view.
8. **Debounce watcher events ≥500 ms**, and run a full reconcile on startup and
   on window focus regardless of what the watcher reported.
9. **Attachments are content-addressed and write-once.** Never rewritten ⇒ never
   conflict. Writing an attachment that already exists is a no-op, not an error.
10. **A read error is retryable, never a deletion.** iCloud evicts files to
    dataless placeholders that materialize on access. Never remove a note from
    the index because a read failed — only because the path is genuinely absent.

---

## 5. SQLite index

Schema and pragmas are constants in `core/src/index.rs`: `SCHEMA_SQL` and
`PRAGMAS`. Use them verbatim; do not re-type the DDL in your file.

- The column is `ord`, not `order` (reserved word). `Frontmatter::order` maps to it.
- `notes.rel_path` is `UNIQUE`. `tags` cascades on note delete.
- **`notes_fts` rows are keyed by `rowid`, and that rowid MUST equal the `notes`
  row's rowid.** Keep the FTS table in sync manually, in the same transaction as
  the `notes` write, and address it only by `rowid`:
  `DELETE FROM notes_fts WHERE rowid = ?` / `INSERT INTO notes_fts(rowid, body)`.

  **Never `DELETE FROM notes_fts WHERE id = ?`.** `id` is `UNINDEXED`, so that
  form scans the entire FTS index on every call — O(n²) across a batch. Measured
  cost of getting this wrong: 24.7 s of a 26.5 s cold scan at 10k notes.

- **Upsert `notes` with `INSERT … ON CONFLICT(id) DO UPDATE SET …`, not
  `INSERT OR REPLACE`.** `INSERT OR REPLACE` deletes the row and inserts a new
  one, which changes its rowid and silently orphans the matching FTS row. The
  rowid must be stable for the life of a note.
- **Batch writes in one transaction.** 10,000 individual transactions is the
  difference between 1 second and 40.
- **FTS5 input must be escaped.** Quote every token; append `*` to the final
  token only, for search-as-you-type. Raw user input containing `"`, `*`, `:`,
  `^`, `(`, `)`, `-`, `NEAR`, `OR`, `AND` otherwise errors or silently means
  something the user did not intend. `search::build_fts_match` owns this.
- `SearchHit::score` stores the **negated** BM25 score, so higher is always
  better. Raw BM25 is lower-is-better; do not leak that to the UI.

---

## 6. Tauri IPC surface

Rust command handlers live in `desktop/src-tauri/src/commands.rs` and contain
**zero logic** — they parse arguments, call `quarry-core`, and map errors. The
TypeScript mirror lives in `desktop/src/api/bindings.ts` (orchestrator-owned).

Every command returns `Result<T, String>` on the Rust side, where the error is
`QuarryError::to_string()`. The frontend surfaces that string in a toast.

| Command | Args | Returns |
|---|---|---|
| `get_settings` | — | `Settings` |
| `save_settings` | `settings: Settings` | `()` |
| `get_capabilities` | — | `Capabilities` |
| `choose_vault` | `path: String` | `ReconcileReport` |
| `search_notes` | `query: Query` | `SearchHit[]` |
| `count_notes` | `query: Query` | `number` |
| `get_note` | `id: NoteId` | `Note` |
| `create_note` | `body, section, kind, source` | `Note` |
| `update_note_body` | `id, body` | `Note` |
| `set_done` / `set_pinned` / `set_section` | `id, value` | `()` |
| `bulk_tag` | `ids, add, remove` | `()` |
| `reorder_note` | `id, before?, after?` | `()` |
| `merge_notes` | `ids` | `Note` |
| `archive_note` | `id` | `()` |
| `list_sections` / `list_tags` | — | `[name, count][]` |
| `list_conflicts` | — | `ConflictFile[]` |
| `export_notes` | `ids, format: "markdown"\|"json"\|"numbered"` | `string` |
| `capture_selection` | — | `Note` |
| `put_attachment` | `bytes: number[], ext: String` | `string` (rel_path) |
| `rebuild_index` | — | `ReconcileReport` |
| `set_panel_mode` | `mode: PanelMode` | `()` |
| `hide_panel` | — | `()` |
| `open_deeplink` | `url: String` | `()` |
| `reveal_in_file_manager` | `rel_path: String` | `()` |

Events emitted from Rust to the frontend:

| Event | Payload |
|---|---|
| `vault-changed` | `ReconcileReport` |
| `note-captured` | `Note` |
| `settings-changed` | `Settings` |

**Naming:** Rust commands are `snake_case`; the TS wrapper functions are
`camelCase`. Tauri's arg serialization is camelCase on the JS side — the
bindings file handles that translation, so your Rust signature stays snake_case.

---

## 7. Frontend conventions

- React 18 function components, TypeScript strict mode, no `any`.
- **All Rust calls go through `src/api/bindings.ts`.** Never call
  `invoke()` directly from a component.
- State in Zustand stores under `src/store/`. Components read from stores; they
  do not fetch.
- Tailwind for styling. No CSS-in-JS, no styled-components.
- **Themes via CSS custom properties** on `:root`, switched by a `data-theme`
  attribute. Never hardcode a hex colour in a component.
- The note list is **virtualized**. It must hold 10,000 notes at under 16 ms
  frame time; that is a CI gate, not an aspiration.
- The editor is **CodeMirror 6**. Do not add a rich-text editor. Pasting `## Foo`
  must insert the literal characters `## Foo` — this is free with CM6's text
  document model and is a named requirement.

---

## 8. Testing conventions

- Rust unit tests live in `core/tests/<module>_test.rs` and use `tempfile` for
  vault fixtures. Never write to a hardcoded path, never to the repo directory.
- A test that does not assert is a failed task. `assert!(true)` is a failed task.
- Test the failure paths, not just the happy path — malformed frontmatter,
  missing file, write conflict, `..` traversal, empty input, unicode input.
- Frontend tests use `vitest`.

---

## 9. Acceptance commands

Run the one your task names. Paste real output.

```bash
cargo test -p quarry-core                       # all core tests
cargo test -p quarry-core <filter>              # your module only
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
pnpm --dir desktop typecheck
pnpm --dir desktop test
```

`cargo clippy -- -D warnings` treats every warning as an error, including unused
imports and unused variables. Clean this up before you finish; do not add
`#[allow(...)]` to silence it unless the code genuinely requires it.
