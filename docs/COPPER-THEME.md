# Copper theme — the measured design contract

**This file is authoritative.** Every value here was measured from primary sources, not designed.
If your task needs a token, radius, or colour that is not defined here, **stop and report it — do not
invent one.**

ORCHESTRATOR-OWNED. Implementation agents read this file; they never edit it.

---

## 0. Where these numbers come from

Six screenshots of the real macOS app plus the only public screen recording
(`https://shadcn.com/copper.mp4`). Scale factors were derived per-image (1.281×, 1.544×, 1.814×,
1.165×) and anchored on three independent constants that agree to 1.3%: macOS menu font cap-height at
13pt, card line-height 18px, and menu item pitch 24pt.

**All values below are CSS px at 1×.** Absolute scale carries ±2%; ratios between values are good to
±0.3px. Where a value is inferred rather than measured it is labelled **[INFERRED]** — those are the
ones to flag if they look wrong in practice.

---

## 1. Tokens

Never write a raw colour in a component. CI greps `src/components`, `src/store` and `src/editor` for
`#[0-9a-fA-F]{6}` and for `dark:`, and fails the build on either. All raw values live in
`desktop/src/styles/tailwind.css`.

Colour tokens are stored as **space-separated RGB triplets** so Tailwind's opacity modifiers work:

```css
--q-card-rgb: 255 255 255;      /* then bg-card/75 → rgb(255 255 255 / 0.75) */
```

### Semantic names

| Token | Tailwind utility | Light | Dark | Note |
|---|---|---|---|---|
| `--q-panel-rgb` | `bg-panel` | `236 236 238` | `31 31 31` | the window material base |
| `--q-card-rgb` | `bg-card` | `248 248 248` | `42 42 42` | **solid — apply no alpha modifier.** See the note below |
| `--q-card-hover-rgb` | `bg-card-hover` | `255 255 255` | `51 51 51` | hover state |
| `--q-field-rgb` | `bg-field` | `245 246 248` | `34 34 34` | search + composer; darker and cooler than a card |
| `--q-text-rgb` | `text-text` | `10 10 10` | `232 232 232` | |
| `--q-text-2-rgb` | `text-secondary` | `90 92 94` | `166 166 166` | section headers, subtitles. Dark is the measured `#A6A6A6`, i.e. white at 60% already composited over the panel — so components use `text-secondary` at full alpha in BOTH themes |
| `--q-placeholder-rgb` | `text-placeholder` | `102 105 106` | `176 176 176` | |
| `--q-rule-rgb` | `border-rule` | `204 206 208` | `63 63 63` | 1px section-header rule |
| `--q-field-border-rgb` | `border-field` | `245 246 248` | `63 63 63` | Light mode has no *visible* field border, but the token is still defined (as the field colour) so components can apply `border-field` unconditionally. An undefined triplet emits `rgb( / 1)`, which is invalid CSS and drops the declaration silently |
| `--q-check-rgb` | `border-check` | `95 96 96` | `132 132 132` [INFERRED] | unchecked circle stroke |
| `--q-accent-rgb` | `bg-accent` | OS accent, fallback `0 122 255` | same | see §6 |
| `--q-toast-bg-rgb` | `bg-toast` | `242 242 242` | `48 48 48` [INFERRED] | |
| `--q-toast-fg-rgb` | `text-toast` | `28 28 30` | `232 232 232` [INFERRED] | |
| `--q-keycap-rgb` | `bg-keycap` | `228 228 230` [INFERRED] | `60 60 60` | |
| `--q-danger-rgb` | `text-danger` | `220 38 38` | `248 113 113` | carried over; not in the reference |

**Dark card fill is [INFERRED]**, not measured — the only dark screenshot is the empty state, so no
card, selected card, section header, rule or toast is observable in dark mode. Derived by inverting
the light relationship: `rgb(255 255 255 / 0.06)` over the `#1F1F1F` panel → ≈`#2A2A2A`.

### Why the card token is solid, and not white-at-75%

The reference card measures as `rgba(255,255,255,0.75)` over the panel. Expressing that literally —
one white token plus a `/75` modifier in components — **breaks dark mode**, because the same white
token at 75% over a near-black panel yields a near-white card. That shipped and was caught by looking
at the running app; no test or typecheck can see it, since Tailwind class names are just strings.

So the token stores the **composited result** per theme (`#F8F8F8` light, `#2A2A2A` dark) and
components write a bare `bg-card`. The measured light appearance is preserved exactly, dark is
sane, and the panel keeps carrying the translucency. **Never write `bg-card/<number>`.**

### Radii

| Token | Value | Applies to |
|---|---|---|
| `rounded-panel` | 32px | the window itself |
| `rounded-card` | 15px | note cards |
| `rounded-composer` | 16px | the composer |
| `rounded-menu` | 13px | context menu, overflow menu |
| `rounded-toast` | 13px | **not a pill** — a pill was excluded by contour fit, it fails by 5px |
| `rounded-keycap` | 7px | shortcut keycaps |
| `rounded-full` | pill | the search field only (r = height/2 = 15) |

### Shadows

```
shadow-panel : 0 10px 30px rgb(0 0 0 / 0.28), 0 2px 6px rgb(0 0 0 / 0.14)
shadow-menu  : 0 4px 12px rgb(0 0 0 / 0.18), 0 0 1px rgb(0 0 0 / 0.25)
```

Offsets and blurs carry ±50%; the edge alpha (~0.30) and the ~15px reach are the trustworthy parts.

**Cards, the search field and the toast have NO shadow.** This was measured explicitly: the 22px gap
between two cards is flat to within noise, and the pixels immediately below a card's bottom edge are
the panel background exactly. Do not add one.

---

## 2. Typography

Bundled **Inter v4 variable** (SIL OFL 1.1) at `desktop/public/fonts/`. Never `Segoe UI`, never
`system-ui` — the reference is a macOS system font and Inter is the closest redistributable match.

```css
body { font-size: 13px; line-height: 18px; letter-spacing: -0.006em; }
```

The negative tracking is deliberate: Apple applies −6/1000 em to 13pt SF Text from OS-side tables.

| Role | Size | Weight | Line-height | Tracking | Colour |
|---|---|---|---|---|---|
| Card body | 13 | 400 | 18 | −0.006em | `text-text` |
| Card body, bold lead-in | 13 | 600 | 18 | −0.006em | `text-text` (same colour, heavier stem only) |
| Section header | 10 | 600 | 16 | **+0.08em**, `uppercase` | `text-secondary` |
| Search placeholder | 13 | 400 | — | — | `text-placeholder` |
| Composer placeholder | 13 | 400 | 18 | — | `text-placeholder` |
| Empty-state title | 14 | 600 | 18 | — | `text-text` |
| Empty-state subtitle | 12 | 400 | 16 | — | `text-secondary` |
| Shortcut row label | 13 | 400 | 30 (row pitch) | — | `text-text` |
| Keycap | 11 | 400 | — | — | `text-text`, `font-mono` |
| Menu item | 13 | 400 | 24 (item pitch) | — | `text-text` |
| Toast | 12 | 600 | — | — | `text-toast` |

Text renders **grayscale-antialiased** (R=G=B in every neutral sample in the reference). Set
`-webkit-font-smoothing: antialiased` globally.

---

## 3. Geometry

```
Panel    360 × 640 · radius 32 · shadow-panel
         padding: 14 top, 14 bottom, 14 sides (search row), 15 sides (card list)

Search   294 × 30 · rounded-full · bg-field
         magnifier icon left edge at 11 · placeholder text starts at 34
         gap 8 to the ··· button · ··· button is a 30×30 circle, same fill

Card     332 wide · radius 15 · bg-card at 75% · NO border · NO shadow
         padding 12 left/right, 8 top/bottom
         gap 12 between cards
         circle Ø16, stroke 1.5, at x=12 y=10 from the card's top-left
         circle → text gap 12  (text left inset from card edge = 34)

Header   16 space · 16 row · 16 space   → 48 total between two cards
         rule 1px, starts 10 after the text ends
         rule is vertically centred on the header text

Composer 64 min-height · radius 16 · bg-field · text TOP-aligned, not centred
         same 12/8 padding and same Ø16 leading circle as a card

Menu     217.5 wide · radius 13 · shadow-menu
         item height 24 · label gutter 36 from the menu's left edge
         highlight inset 5 left / 4.7 right, fills the full item height
         separator: 1px line inside a 10.7 block
         shortcut hints right-aligned, right edge 13 inside the highlight

Toast    137 × 31 · radius 13 · horizontally centred on the panel
         bottom edge 19 above the composer's top edge

Keycap   height 19 · radius 7 · horizontal padding 8 · content-sized
```

### Three alignment invariants — these are exact, encode them as such

1. **Section-header text left = card left + card padding** (15 + 12 = 27)
2. **Section-header rule right end = card right − card padding** (333)
3. **The circle is vertically centred on the FIRST LINE BOX**, not on the card. On a three-line card
   it sits near the top, not in the middle.

---

## 4. States

| State | Spec |
|---|---|
| Default card | `bg-card/75`, radius 15, no border, no shadow |
| Hover | **Not observable in any reference image.** Use `bg-card/85`. [INFERRED] |
| Selected | **2px** accent ring drawn OUTSIDE the fill edge (outer radius ≈17). Fill unchanged. |
| Focused / editing | Same accent, **half the ink** — either 1px solid or 2px at ~50% alpha; measurement cannot separate them. Use **2px at 50%**. No outer glow. Faint inner halo only. |
| Done / checked | Circle becomes a filled Ø16 accent disc with a white checkmark. Body text drops to **68% alpha**. Strikethrough 1px, same colour as the text, positioned 3.6px above the baseline (≈57% of x-height). |
| Disabled menu item | Label at **30% alpha**. |

The caret is **accent-tinted**, not text-coloured. This is easy to miss and very visible when wrong.

---

## 5. Elevation is carried by fill contrast alone

Card `#F8F8F8` on panel `#E6E8EA` is a luminance difference of only **ΔL ≈ 18**, with no border and
no shadow doing any work. Get that contrast wrong by 5 and the cards visually disappear. Do not
"improve" it.

---

## 6. The accent colour follows the OS

The reference app uses the system accent: the light screenshots sample `#007AFF` (macOS systemBlue),
and the dark screenshot's ring solves to `≈#B255B5`, matching the macOS accent-picker Purple
`#A550A7` rather than systemPurple `#AF52DE`. The caret follows it too.

Quarry reads the **Windows** accent colour and applies it to exactly four things:

- the selection ring
- the checked-circle fill
- the composer focus ring
- the text caret

Nothing else is accent-coloured. It arrives from Rust as `#RRGGBB` via `getAccentColor()` and is
written to `--q-accent-rgb` at runtime. Fallback `#007AFF` when unreadable.

---

## 7. The window is translucent

`transparent: true`, `shadow: false`, with the 32px radius and the drop shadow drawn in CSS —
Windows cannot round a window past 8px and Microsoft states arbitrary radii are unsupported.

- `html`, `body` and `#root` must all be `background: transparent`. A single opaque ancestor produces
  square corners with a dark ring, which is the most commonly reported symptom of getting this wrong.
- The panel element carries the radius, the shadow, and `bg-panel/85`.
- The **0.85 alpha is load-bearing**: DWM acrylic silently falls back to a flat colour whenever the
  window is inactive, transparency is disabled system-wide, or battery saver is on. At 0.85 the panel
  still reads correctly in that fallback instead of turning into a clear pane.
- An **Opaque window** setting forces `bg-panel` to full alpha for the ~5% of GPUs that render
  transparent windows fully black.

### MEASURED: smooth 32px corners and a DWM backdrop are incompatible

Three facts, established on the real window:

1. `SetWindowRgn` **can** clip the window — including the system-drawn backdrop — to a rounded rect,
   and `PtInRegion` confirms an exact 32px radius. But a GDI region is a **1-bit mask with no
   anti-aliasing**, so its curve is a visible stair-step. That is what "sharp corners" looks like.
2. CSS `border-radius` **is** anti-aliased, but it cannot clip the acrylic backdrop, which DWM paints
   across the whole window rect underneath the webview. The backdrop then leaks past the CSS curve as
   a light crescent in each corner.
3. Whichever of the two is more restrictive defines the visible edge, so there is no radius pairing
   that reconciles them.

Windows' own rounding is anti-aliased but fixed at 8px, and Microsoft states arbitrary radii are
unsupported. So: **32px smooth corners, or a translucent backdrop. Not both.**

Quarry takes the corners. The panel is opaque `bg-panel`, shaped by CSS alone, with no region and no
backdrop. `set_backdrop` and `set_rounded_region` stay implemented in `platform/` for whenever this
is revisited.

A note on verifying any of this: `Graphics.CopyFromScreen` does **not** reflect DWM's composited
output for a region-clipped window — it reported corner pixels as opaque while `PtInRegion` proved
they were clipped. Use `PtInRegion` for shape questions, and a real screenshot tool for appearance.

### MEASURED: `WS_EX_LAYERED` defeats the acrylic backdrop

Microsoft documents nothing about this and no public tracker reports it either way, so it was
measured on the real window (build 26200, acrylic confirmed applied):

| State | Result |
|---|---|
| acrylic only | panel is opaque and readable; nothing behind shows through |
| acrylic + `WS_EX_LAYERED` @ alpha 200 | windows behind are **legible and SHARP** — the blur is gone |
| `DwmGetWindowAttribute(38)` in both states | returns `3` either way |

The layered alpha composites the window against the raw desktop and the material stops contributing.
**The attribute readback is worthless as a check** — it reports what was *set*, never what renders.
Anything asserting on it is asserting that a call succeeded, not that an effect exists.

Consequence: the panel-opacity slider and the translucent backdrop are mutually exclusive. Ship them
that way and say so in the UI, rather than offering a slider that silently destroys the material.
