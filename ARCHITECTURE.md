# Architecture

For the interface spec see [`CONTRACTS.md`](CONTRACTS.md). This document explains
the *reasoning* — why the pieces are shaped the way they are, and which decisions
are load-bearing enough that changing them means rethinking the app.

```
┌──────────────────────── Quarry (single process) ─────────────────────────┐
│  Webview: WebView2 (Win) / WKWebView (mac) / WebKitGTK (Linux)            │
│  React 18 + TS + Tailwind + Zustand · CodeMirror 6 · virtualized list     │
├──────────────────────── @tauri-apps/api invoke ──────────────────────────┤
│  desktop/src-tauri  — thin. IPC handlers with no logic.                   │
│    platform/  hotkeys · window modes · tray · foreground-app detection    │
│    capture/   clipboard round-trip · image ingest · deep links            │
├──────────────────────────────────────────────────────────────────────────┤
│  core/  — pure Rust, NO tauri dependency, fully unit-testable             │
│    types · error · ids · frontmatter · vault · index · search             │
│    reconcile · watcher · ops · config                                     │
└──────────────────────────────────────────────────────────────────────────┘
        │ reads/writes                        │ owns
        ▼                                     ▼
  VAULT (user-chosen, syncable)         APP-DATA (never synced)
  notes/*.md · attachments/**           index.sqlite(+wal) · settings.json
  .quarry/vault.json · .quarry/archive/
```

## Why `core/` has no GUI dependency

Everything in `core/` is testable with `cargo test` alone. That is not a purity
preference — it is what makes the code verifiable when individual files are
implemented in isolation, and it is enforced by a CI job that fails if
`cargo tree -p quarry-core` ever mentions tauri.

It is also the only real hedge for a future mobile companion: `core/` compiles
for iOS and Android targets unchanged. The desktop *shell* — global hotkeys,
tray, always-on-top panels — has no mobile equivalent under any framework, so
portability of the shell was never available to design for.

## Why files are the source of truth and SQLite is disposable

A user's vault may sit in Dropbox, iCloud Drive, OneDrive, Syncthing, or a git
repo. Putting a SQLite database there is a documented corruption vector: cloud
clients copy files mid-transaction, they sync `.db`, `-wal`, and `-shm` at
different moments, and they do not honor file locks.

So: **markdown files in the vault, SQLite in app-data, keyed by a hash of the
canonical vault path.** The index holds nothing authoritative. Delete it and
everything is still there. A schema-version mismatch wipes and rebuilds rather
than migrating, because there is nothing worth migrating.

The ten rules that follow from this are enumerated in `CONTRACTS.md` §4. The two
most easily violated:

- **Never blind-overwrite.** Compare the on-disk `(mtime, size)` against what was
  recorded at read time; a mismatch is a `WriteConflict`, not a write.
- **Reordering rewrites exactly one file.** `order` is a fractional index, so
  inserting between two notes takes their midpoint. An integer index would
  rewrite every note after the insertion point — in a synced vault, a conflict
  storm.

## Why CodeMirror 6 and not a rich-text editor

CM6's document model *is* the markdown string. Pasting `## Foo` inserts the
literal characters `## Foo` because there is no AST to convert into. A named
complaint about the app we are replacing becomes structurally impossible rather
than a bug to fix, and file round-trips stay byte-identical.

An AST editor (TipTap, Lexical) would make every save a lossy serialization and
require fighting the framework's paste rules.

## Window modes are two features, not one

Conflating them is why "always on top" is broken in most apps.

| Mode | Behaviour | APIs |
|---|---|---|
| `Normal` | Appears on hotkey, **takes** focus so you can type, restores the previously-foreground window on dismiss | Record `GetForegroundWindow` / `NSWorkspace.frontmostApplication` *before* showing |
| `PinnedHud` | Floats above everything and can **never** take focus | `WS_EX_NOACTIVATE` (Win), non-activating `NSPanel` (mac), layer-shell (Wayland) |

Two consequences visible in the config: the panel window is created
`visible: false` and pre-warmed at startup, so the hotkey path is `show()` +
`set_focus()` rather than a cold start — that is what buys the sub-100 ms
target. And `alwaysOnTop` / `skipTaskbar` / `focusable` are applied
**programmatically**, not from `tauri.conf.json`, because the config-file form
of `focus: false` has a known Windows startup bug upstream.

## Honesty about platform limits

`Capabilities` reports what the current OS and session actually support. The UI
reads it and **hides or annotates** controls it cannot honor.

This exists for GNOME Wayland specifically, where there is no client-controllable
always-on-top, no key grabbing without a portal, and no way to identify the
active window. The alternative — shipping settings that silently do nothing — is
worse than saying so.

The same principle governs permissions: window-title provenance degrades to
`null` on macOS rather than prompting for Screen Recording, and clipboard-paste
images ship before built-in screen capture so first run never shows a permission
dialog for a feature the user has not asked for.
