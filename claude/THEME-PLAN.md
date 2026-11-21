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

## Acceptance

- A toggle exists in Preferences (and the plug-in settings menu keeps working), persisted across
  launches, and it changes **every** window without restart.
- The literal-grep test is in place and green: one colour source for chrome.
- Measured contrast table in the report for both themes.
- Screenshots, both themes, of: tracks area + inspector, mixer, piano roll, a plug-in window, the
  Project Settings dialog, and a modal. Inspected, not just rendered. Held in `docs/theme-shots/`.
- No region or track colour changes; a project opened in either theme looks identical in its data.
- `cargo test -p prowave-app --offline` green, including the i18n test for any new labels.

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
