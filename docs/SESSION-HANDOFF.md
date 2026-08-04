# Session handoff — Copper theme rewrite

Written 2026-08-04. Branch **`copper-theme`**, 9 commits ahead of `main`, working tree clean.

Paste the "Continuation prompt" section below into a new session to pick this up.

---

## Where things stand

The visual rewrite to match shadcn's Copper app is **complete and committed, but deliberately
unreleased** — the user paused the release.

**The gap that matters:** users are on **v0.1.3**, which still has the old zinc/copper-brown theme.
None of this has shipped. The installed app is at `D:\dev\Quarry\quarry-desktop.exe`.

### Done

| Area | State |
|---|---|
| `docs/COPPER-THEME.md` | The authoritative measured design contract. Read it before touching anything visual. |
| Tokens | Rewritten as RGB triplets so Tailwind opacity modifiers work. Light + dark. |
| Font | Inter v4.66 variable bundled at `desktop/public/fonts/` with `OFL.txt`. |
| Accent | Read live from the Windows accent colour; falls back to `#007AFF`. |
| Shell | Restructured to Copper's IA: search pill + `···` menu, inline section headers, cards, ghost composer. |
| Window | 360×640, transparent, undecorated, 32px CSS corners. |
| Components | All migrated. `ContextMenu`, `Toast`, `OverflowMenu` are new. |
| Right-click | Copy / Copy as List / Mark as Done / Expand (disabled) / Edit / Merge / Send to Claude / Send to Cursor. |
| Tests | 210 workspace, 16 frontend. Clippy, tsc and the CI style guards all clean. |

### Removed from the shell

`SectionSwitcher`, `TagBar`, `PromptButtons`, `SelectionToolbar` are no longer mounted — Copper has no
equivalent. **The files still exist on disk and still use the old, deleted token names.** They are
dead code. Either delete them or migrate them if anything ever remounts them.

Sections and tags moved to the `···` menu; bulk actions moved to right-click; the Ctrl+K palette still
reaches everything.

---

## Next steps, in order

1. **Verify the release build.** This is the only thing standing between here and shipping, and it is
   genuinely unverified. The release build **embeds** the frontend rather than loading the Vite dev
   server — a different code path, and exactly where the v0.1.0 updater bug hid. Build the installer,
   run it, and confirm the theme actually renders before publishing anything.
2. **Verify light mode properly.** It was eyeballed once from a user screenshot. The OS was in dark
   mode for most of the session.
3. **Decide on the dead components** listed above.
4. **Then release** — bump the four version files, tag, and follow the existing release workflow.
   Check `latest.json`, the `.sig` and the installer assets before publishing, as previous releases did.

---

## Hard-won knowledge — do not re-derive

### `tsc` cannot see theme bugs
Tailwind class names are just strings. A stale or wrong design token compiles perfectly and renders
wrong. **Every serious defect this session was found by running the app or from a user screenshot —
never by a test, lint or typecheck.** Budget verification time accordingly.

### 32px smooth corners and a translucent backdrop are mutually incompatible on Windows
- `SetWindowRgn` clips the DWM backdrop, but a GDI region is a 1-bit mask with no anti-aliasing, so
  its curve is a visible stair-step.
- CSS `border-radius` is anti-aliased but cannot clip the acrylic, which DWM paints across the whole
  window rect underneath the webview — it leaks past the curve as a light crescent.
- Whichever binds defines the visible edge, so no pairing of radii reconciles them.
- Windows' own rounding is smooth but fixed at 8px; Microsoft states arbitrary radii are unsupported.

Corners won. `set_backdrop` and `set_rounded_region` stay implemented in `platform/` behind
`#[allow(dead_code)]` if this is ever revisited. Full reasoning in `docs/COPPER-THEME.md` §7.

### Other measured facts
- **`WS_EX_LAYERED` defeats an acrylic backdrop.** Windows behind become legible and *sharp*, while
  `DwmGetWindowAttribute(38)` still returns `3`. The readback proves a call succeeded, never that an
  effect renders.
- **`shadow: true` on a transparent window draws a RECTANGULAR shadow**, which appears as a grey box
  around the rounded panel. This is why Electron disables shadows on transparent windows. It also adds
  non-client insets, which broke the window-region geometry. Left off; the panel has no drop shadow,
  which is a known divergence from the reference.
- **`Graphics.CopyFromScreen` does not reflect DWM's composited output** for a region-clipped window.
  Use `PtInRegion` for shape, a real screenshot for appearance.

---

## Continuation prompt

> Continuing work on Quarry, a Tauri 2 + React capture app at `D:\dev\Apps\New folder`.
>
> Read `docs/SESSION-HANDOFF.md` first, then `docs/COPPER-THEME.md` — the latter is the authoritative
> design contract and its values were measured, not designed. Do not change a colour, radius or
> spacing value without checking it there.
>
> State: the Copper theme rewrite is complete and committed on branch `copper-theme`, deliberately
> unreleased. Users are still on v0.1.3 with the old theme.
>
> **Constraint: all repo code must be written by delegated DeepSeek subagents** (the
> `deepseek-delegate` agent type, DeepSeek V4 Flash Latest via OpenRouter). I do contracts, API
> research inlined into prompts, running the gates, reading diffs, and verification — not the
> implementation. Delegates see none of the conversation, so put everything they need in the prompt.
>
> Next task: verify the release build. It embeds the frontend instead of using the Vite dev server, so
> it is a different code path from everything verified so far, and it is where a previous updater bug
> hid. Build the installer, run it, confirm the theme renders, then report before publishing anything.
>
> Note that `tsc` cannot catch theme bugs — Tailwind class names are strings, so a wrong token
> compiles cleanly and renders wrong. Verify by running the app, not by the gates passing.

---

## Running it during development

```powershell
# 1. Vite must be running — the debug build loads devUrl, not the embedded bundle
cd "D:\dev\Apps\New folder\desktop"; npx vite --port 5173 --strictPort

# 2. Build and launch
cd "D:\dev\Apps\New folder\desktop\src-tauri"; cargo build
Remove-Item "$env:APPDATA\quarry\.shown-once" -Force -ErrorAction SilentlyContinue  # forces the panel to show
Start-Process "D:\dev\Apps\New folder\desktop\src-tauri\target\debug\quarry-desktop.exe"

# 3. Screenshot it
cd "D:\dev\Apps\New folder"; .\scripts\ui\shot.ps1 -Out shot.png -Window <pid> -RequireTitle Quarry
```

Gotchas: the window is `visible: false` by default, hence the marker deletion. Stop the running app
before `cargo build` or the linker fails on a locked exe. If the linker reports `LNK1318`, delete
`target/debug/deps/quarry_desktop.pdb` and `target/debug/incremental`.

**Never delete `%APPDATA%\quarry\settings.json`** — it holds the user's `vault_path`
(`C:\Users\A S U S\OneDrive\Documents\Quarry`) and has been lost once already.

---

## Still unverified anywhere

- The release build (see above)
- Light mode, beyond one screenshot
- The `WH_KEYBOARD_LL` double-Shift hook — never run
- macOS and Linux — no platform layer exists (GitHub issues #1 and #2)
- Windows 10 — no machine available; this box is build 26200 / 25H2
