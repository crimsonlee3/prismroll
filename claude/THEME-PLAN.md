# Ticket F: one theme for the whole DAW (dark default, light available)

Traven, 2026-11-21: "I want a dark mode for the whole daw."

The plug-in windows already have a real two-palette theme (`fx_look::theme`, persisted to
`fx-theme.txt`). The rest of the app does not: it is 752 `Color32::from_…` literals spread across
the panels, with the chrome incidentally dark. "Dark mode for the whole DAW" therefore means
**one theme system the entire application reads**, not a second colour set bolted onto the windows.

## Measured size of the job (from the tree today)

| File | Hardcoded colours |
|---|---|
| `fx_look.rs` | 96 (already tokenised — the model to copy) |
| `tracks_area.rs` | 89 |
| `piano_roll.rs` | 87 |
| `space_designer_ui.rs` | 60 |
| `mixer.rs` | 59 |
| `transport.rs` | 40 |
| `fx_ui.rs` | 39 |
| `track_dialogs.rs` | 33 |
| `model.rs` | 22 (track colours — data, not chrome: **excluded**) |
| `event_list.rs` | 21 |
| `fx_blocks.rs`, `quick_sampler_ui.rs` | 20, 18 |
| everything else | the rest |
| **total** | **752** |

`crates/prowave-app/src/theme.rs` exists and is the place this lands. Track and region **colours**
are project data and stay as they are; only chrome, text, panels, meters and states are themed.

## What "themed" means

1. **One palette module** (`theme.rs`) with dark and light sets covering: window/panel backgrounds,
   bars and headers, text (primary / secondary / faint), separators and outlines, selection and
   focus, meters and gain reduction, warnings and clips, and the grid.
2. **Every panel reads it.** No `Color32::from_rgb(…)` left in panel code; a lint-level test greps
   for literals outside `theme.rs` and `fx_look.rs` and fails the build when one appears (allow a
   short explicit exception list, kept in the test).
3. **One setting, whole app.** The existing plug-in theme preference becomes the application theme;
   plug-in windows, the tracks area, mixer, inspector, piano roll, dialogs and docks all follow it,
   and it persists. No window keeps a private preference.
4. **Dark is the default** and must stay usable under stage lighting: contrast ratios stated, not
   eyeballed — body text at least 4.5:1, secondary at least 3:1, on every panel background it sits
   on. State the measured ratios in the report.
5. **Light is a real palette**, balanced independently (never an inversion): it must be legible at
   Retina scale with no hairlines vanishing and no pure-white glare.


## Traven's direction (2026-11-21, second pass): black palette, coloured mixer

"**I want like a black palette with a coloured mixer.**" That settles the look, and it is not what
the current chrome does (blue-grey `#141a26 → #07090d`). Concretely:

### The base palette is black, not grey
- Window and panel backgrounds: near-black, `#000000` through `#0a0a0b`. Panels separate by a
  hairline (`rgba(255,255,255,.06–.08)`) and a 1–2 step luminance shift, **not** by hue.
- Text keeps the family's scale but is calibrated against pure black: primary `#f2f4f8`,
  secondary `#9aa2ae`, faint `#5c6470` — and the contrast test runs against `#000000`, the worst
  case, not against a grey.
- Selection, focus and active states use the accent (`#5b9bff` family) because on black the accent
  is the only thing that should glow.
- Dark is the **default**; the light palette stays as specified (independently balanced, not an
  inversion).

### The mixer is coloured
The mixer is where colour carries meaning, so it is the one place that is not black-on-black:

| Element | Colour source |
|---|---|
| Strip body | the track's own colour at **10–16 %** over black — a tint you feel, not a colour block |
| Strip header / track name row | the track colour at **22–28 %**, with the name at full-contrast text |
| Fader cap, knob arcs, meter scale | the track colour at **full strength** |
| Selection | the track colour at 100 % on the strip's outline plus the accent on focus |
| Grouped / VCA members | a shared group colour band along the strip's edge, so a group reads at a glance |
| Aux, Bus, Master | fixed, distinct colours — never the track colour — so the output path is unmistakable |
| Muted / soloed / record-armed | the existing state colours stay dominant over the tint; a muted strip must never read as "coloured and fine" |

Rules that keep it honest:
- **Contrast survives the tint.** Every label on a tinted strip is measured against that strip's own
  background, not against black — 4.5:1 body, 3:1 secondary.
- **Colour is data.** It comes from the track's colour (which the user can change), never from a
  hash of the track name, and it never affects the sound.
- **The tracks area and mixer agree**: the same track is the same colour in both, and the tint
  percentage is the only difference.
- **No colour without meaning**: a strip that is not selected, not grouped and not special stays
  black with a hairline. The mixer gets its colour from the material, not from decoration.

## Acceptance

- A toggle exists in Preferences (and the plug-in settings menu keeps working), persisted across
  launches, and it changes **every** window without restart.
- The literal-grep test is in place and green: one colour source for chrome.
- Measured contrast table in the report for both themes.
- The base chrome is black (`#000`–`#0a0a0b`) and the mixer is coloured by track colour at the
  tint percentages above, with measured contrast on the tinted strips.
- Screenshots, both themes, of: tracks area + inspector, mixer, piano roll, a plug-in window, the
  Project Settings dialog, and a modal. Inspected, not just rendered. Held in `docs/theme-shots/`.
- No region or track colour changes; a project opened in either theme looks identical in its data.
- `cargo test -p prowave-app --offline` green, including the i18n test for any new labels.


## "This is an option for the UI" — the theme is a list, not a single look

Traven, 2026-11-21, third pass. The black palette with the coloured mixer is **one option among
several**, not a replacement. So `theme.rs` is not two constants; it is a **named palette set** the
user picks from, and every palette answers the same questions so the app can switch without any
panel knowing which one is active.

### The palettes to ship

| Palette | Base chrome | Mixer | Notes |
|---|---|---|---|
| **Black** (new) | `#000000`–`#0a0a0b`, hairline separation | **coloured** by track colour (10–16 % body, 22–28 % header, full-strength caps/meters) | the one Traven asked for |
| **Dark** (current) | blue-grey `#141a26 → #07090d` | tinted subtly | what ships today; keep it as a choice, do not delete it |
| **Light** | off-white, independently balanced | tinted subtly | the existing light palette |

A palette is a complete answer to: window/panel background, bars, hairlines, text (3 levels),
selection and focus, meters and gain reduction, warnings and clips, plus **two mixer-specific
values** — `mixer_tint_body` and `mixer_tint_header`, and whether the mixer is "coloured" at all.
That way a future palette (say a much darker black, or a Logic-grey) is data, not code.

### Rules

1. **One switch, list of palettes**, in Preferences, persisted, applied without restart, and the
   plug-in windows follow it too (their dark/light maps onto the selected palette rather than a
   second private setting).
2. **The default stays Dark** until Traven says otherwise — nobody's existing look changes under
   them because we added a palette.
3. **Every palette passes the same contrast test**: body 4.5:1, secondary 3:1, measured against
   what is actually behind the text — on the coloured mixer that means against the **tinted strip**,
   not against black.
4. **The grep test still holds**: panels read tokens; only `theme.rs` (and `fx_look.rs` while it
   keeps its own palettes) may name a colour.
5. **A palette may not change behaviour**: same control sizes, same hit areas, same motion. A theme
   changes colours and tints only.

### Acceptance, updated

- Preferences offers the palette list; switching applies instantly to **every** window.
- Screenshots of the tracks area, mixer, piano roll and a plug-in window in **each** palette
  (Black, Dark, Light), inspected, in `docs/theme-shots/`.
- The contrast table covers every palette, including the coloured mixer's tinted strips.
- Adding a fourth palette later is a data change with no panel edits — prove it by adding a
  throwaway palette in a test and asserting it renders.

## Order of work (each its own commit)

1. `theme.rs`: both palettes, the preference, persistence, and the literal-grep test (with the
   existing exception list so it starts red on purpose and counts down per panel).
2. `transport.rs`, `tracks_area.rs` — the window a user sees first.
3. `mixer.rs`, `inspector.rs`.
4. `piano_roll.rs`, `event_list.rs`, the editors and docks.
5. Dialogs and secondary windows.
6. Screenshots and the contrast table; then the exception list shrinks to `theme.rs` + `fx_look.rs`.

## PMO notes

- Ticket **F**, after **D** (GUI audit), because D's findings will rewrite some of the same panels —
  no point theming a control that the audit is about to delete.
- `model.rs` colour literals are **data** (default track colours) and excluded; say so in the report
  rather than "theming" project data.
- Keep `fx_look`'s palettes as the reference for how a theme module should look and test.
