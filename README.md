# Quarry

**Capture prompts, snippets, and follow-ups while you work with AI — on Windows, macOS, and Linux.**

Quarry is a local-first capture app for AI-assisted work. Select something worth
keeping in any app, hit a key, and it's saved. Type your next three prompts into
it while the AI is still generating, then fire them one at a time and check them
off as you go.

Everything is plain markdown in a folder you choose. No account, no cloud, no
telemetry, no paid tier.

> **Status: pre-alpha.** Under active construction. Nothing is shippable yet.

## Why

The best tool in this category ([Copper](https://shadcn.com/copper)) is macOS
only, closed source, and $39. The replies to its launch were overwhelmingly
"Windows please", "Linux please", "open source please", "images please",
"tags please". Quarry is the answer to those.

| | Copper | Quarry |
|---|---|---|
| Platforms | macOS 14+ | Windows, macOS, Linux |
| License | Proprietary, $39–49 | MIT, free |
| Storage | "a file on your Mac" | Markdown + YAML frontmatter in a folder you pick |
| Multi-device | None by design | Point it at iCloud/Dropbox/Syncthing/git — it just works |
| Organization | One active section | Sections, tags, color tags, pins, manual order, saved views |
| Images | Yes | Yes |
| Provenance | — | Records the app, window, and AI-session link a capture came from |

## Design commitments

These are promises, not preferences.

- **Your notes are files.** Readable markdown, in your folder, openable in any
  editor. If Quarry disappears tomorrow, you lose nothing.
- **Nothing leaves your machine.** No accounts, no analytics, no crash reports.
  The only network call is an update check, and you can turn it off.
- **The database is disposable.** Delete the index and everything is still there;
  it rebuilds from your files.
- **No paid tier, ever.** MIT, and it stays MIT.
- **Honesty about platform limits.** Where the OS genuinely cannot do something
  (Wayland global hotkeys, macOS window titles without Screen Recording), the app
  says so instead of offering a setting that silently does nothing.

## Building

```bash
cargo test -p quarry-core                                  # core test suite
cargo clippy --workspace --all-targets -- -D warnings      # lints
```

Requires Rust 1.82+. The desktop app additionally needs Node 20+ and pnpm.

## Architecture

`core/` is a pure Rust crate with no GUI dependency — vault I/O, the SQLite
index, search, and reconciliation. `desktop/` is a thin Tauri v2 shell over it.
See [`ARCHITECTURE.md`](ARCHITECTURE.md) for the full picture and
[`CONTRACTS.md`](CONTRACTS.md) for the interface spec.

The markdown vault format is documented in [`docs/`](docs/) and is a stability
promise — changing it requires a migration.

## License

MIT. See [LICENSE](LICENSE).
