# UI verification

Everything through Wave 2 was verifiable with `cargo test`. From Wave 3 on, the
requirements that matter most are not:

> *"the panel appears without stealing my typing focus"*

is a fact about the window manager and the clock, not about a return value. This
document describes how those get verified mechanically instead of by eyeballing.

## The core insight

**The properties that matter most in Quarry are invisible in a screenshot.**
"Always-on-top", "never takes focus", "hidden from Alt-Tab" are facts about
window state, not pixels. So verification has two channels:

| Channel | Tool | Answers |
|---|---|---|
| Window state | `scripts/ui/probe.ps1` | Does it BEHAVE right? |
| Pixels | `scripts/ui/shot.ps1` | Does it LOOK right? |

`probe.ps1` reads the extended window styles straight off the HWND:

| Style | Requirement |
|---|---|
| `WS_EX_TOPMOST` | F23 — pinned HUD floats above everything |
| `WS_EX_NOACTIVATE` | F23 — pinned HUD can never take focus |
| `WS_EX_TOOLWINDOW` | F24 / R2 — hidden from Alt-Tab and the taskbar |
| `WS_EX_LAYERED` | pinned-HUD opacity slider |

It also reports the **foreground window**, which is how "did the panel steal
focus?" becomes a mechanical assertion rather than a judgement call.

## Running a scenario

```powershell
./scripts/ui/verify.ps1 -Scenario _selftest -OutDir $env:TEMP/quarry-ui
./scripts/ui/verify.ps1 -Scenario pinned-hud-does-not-steal-focus -OutDir $env:TEMP/quarry-ui
```

Scenarios are JSON in `scripts/ui/scenarios/`, so new ones need no PowerShell.
The runner writes `report.json` (machine-readable pass/fail) plus PNGs, and
exits non-zero on failure, so it drops straight into CI or a gate.

Steps: `launch` · `waitwindow` · `focus` · `hotkey` · `type` · `wait` · `shot` ·
`probe` · `assert` · `kill`.

## Run the self-test first

`_selftest` launches two fixture windows whose extended styles we set
ourselves — one topmost/toolwindow/noactivate, one plain — and asserts the probe
reads back exactly those flags.

**Run it after touching the harness.** It is what lets you conclude that a
failing app scenario is the *app's* fault and not the harness's.

## Hard-won constraints

Every one of these cost a debugging cycle. They are recorded because each
produces a *confident-looking false result* rather than an obvious error.

1. **Never address a window by name for a write operation.** `focus`, `type`,
   and `kill` take only a handle from a `launch` in the same scenario. An early
   version resolved every step by title substring, bound to a pre-existing user
   window that merely matched, and typed into someone's unsaved document. A
   name-based `kill` would have terminated it. `kill` by process name is now
   refused outright.

2. **`Process.MainWindowHandle` cannot see the windows we care about.** .NET
   reports no "main window" for a `WS_EX_TOOLWINDOW` window — which is exactly
   tray-only and pinned-HUD mode. Use `EnumWindows` (`_winfind.ps1`).

3. **Do not filter out owned windows.** Tempting, since owned windows are
   usually tooltips — but "hidden from the taskbar" is *implemented* as an owned
   window. Filtering on `GW_OWNER` discards precisely the panels under test.
   Rank instead: visible, then titled, then largest.

4. **Windows 11 reroutes the obvious scratch apps.** Notepad is single-instance
   (the launched PID gets no window; the request goes to the user's existing
   one) and `cmd.exe` is hosted by Windows Terminal. Neither can be PID-scoped.
   Use the fixture window.

5. **`Start-Process -ArgumentList` does not quote.** This repo lives under a
   path containing a space, so an unquoted argument silently splits and the
   child exits before showing a window.

6. **Splat hashtables, not arrays.** An array splat is passed positionally, so
   `-Window` lands in the next positional parameter.

7. **A `WS_EX_NOACTIVATE` window needs `ShowWithoutActivation`.** Otherwise the
   framework tries to activate it on show, the request is refused, and the
   window never appears at all — with no error. The real app will hit this same
   trap in pinned-HUD mode.

8. **Poll for the window; never sleep a guess.** `waitwindow` polls until a
   visible window exists. Startup cost varies by seconds, and a short sleep
   yields assertions about whatever placeholder window existed at that instant.

## What this does not cover

Component-level visual regression (layout, theming, virtualized list at 10k
rows) is better done against the Vite dev server with a mocked IPC layer than
against the packaged app — it needs no Rust build and is deterministic. That
harness is Wave 4 work, when there is UI to point it at.
