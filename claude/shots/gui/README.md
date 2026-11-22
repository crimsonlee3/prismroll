# GUI: fonts, type scale and the polish pass — team `gui` evidence

Branch `team/gui` rebased on `delivery/main` (533d09a). Seven commits:

| Commit | What |
|---|---|
| `dfa496b` | Fonts: bundle Inter + JetBrains Mono (OFL) and install them app-wide |
| `ca15812` | Type scale 11/12/13/15 and tabular numbers in every read-out that changes |
| `811127a` | Main window: inspector reads the palette, names ellide with a tooltip, hairlines from tokens |
| `66a4ff0` | Mixer: hover on every slot, wider dB/peak read-outs |
| `69f3a52` | Mixer: plug-in and send slots legible in the Light palette |
| `d146296` | Plug-in windows: the Light theme's washes and edges follow the theme |
| `8a16584` | Shared tokens: 4 px grid and the 5 px control radius |

## Fonts

The design system specifies **Inter** (words) and **JetBrains Mono** (numbers) but neither was
bundled, so everything drew in egui's default Ubuntu and the numbers in Hack.

`crates/prowave-app/assets/fonts/`:

| File | Version | Licence |
|---|---|---|
| `Inter-Regular.ttf`, `Inter-Medium.ttf`, `Inter-SemiBold.ttf` | Inter 4.001 (`Version 4.001;git-9221beed3`, the 4.1 release) | `Inter-OFL.txt` |
| `JetBrainsMonoNL-Regular.ttf`, `JetBrainsMonoNL-Medium.ttf` | JetBrains Mono 2.304, NL (no-ligature) cut | `JetBrainsMono-OFL.txt` |

TTF only, no release archives kept. `crates/prowave-app/src/fonts.rs` includes them with
`include_bytes!` (the licence files with `include_str!`, so a build fails if one is lost) and
puts them in front of egui's own families as fallbacks: **Inter** = proportional, **JetBrains
Mono** = monospace, app-wide. Medium/SemiBold are separate named families because egui has no
font weights. eframe's `system_fonts` provider still serves Chinese/Japanese/Hindi, so the i18n
glyph tests stay green. Tests in `fonts.rs`: Latin/Cyrillic/Ukrainian glyph coverage, tabular
digit widths (all "0123456789" equal width in JetBrains Mono), and "install really replaces the
default face".

## Type scale

`fonts::LABEL/CONTROL/VALUE/TITLE` = **11/12/13/15 px**; the global styles are Small 11, Body 12,
Button 12, Monospace 12, Heading 15 semibold. Applied (not just defined):

- labels 11: inspector field labels, piano-roll panel labels, track numbers/ruler (mono 11)
- controls 12: egui text styles, inspector popups, header names, Snap/Drag
- values 13: inspector section names, track header name when selected, piano-roll region name
- titles 15 semibold: window/plug-in names; TrueMIDI dock title
- changing numbers are JetBrains Mono everywhere: transport position/time/tempo/signature
  (already mono, now real JBMono), mixer dB + peak-hold + fader/meter scale, piano roll
  Strength/Swing/Velocity and TrueMIDI KEY/TEMPO/METER cards, inspector value fields, ruler bar
  numbers, Tempo/Signature track values, Automation lane bars, track numbers.

`fonts::fit_size` shrinks a read-out instead of cutting it: Inter is wider than the old face, so
the mixer dB slots (`-27.2` at 9 px), slot names and header names must not clip.

## Polish, window by window

All pictures are the real app at **1024×700 points** (the acceptance size; the app zooms to fit),
captured with `PROWAVE_SHOT_SIZE=1024x700 … --layout-shots`, inspected with Pillow at 1:1 and 2–4×.

- `before/` — `delivery/main` as delivered (the old egui fonts, no design pass):
  `main|mixer|pianoroll|plugin-{dark,light}-1024x700.png`.
- `after/` — the branch: the same four windows in Dark/Light, plus `main-black`,
  `main-classic` (all four palettes) and `plugin-light` (plug-in family's Light theme).
- `fonts/` — after the fonts commit only (main, mixer, piano roll, plug-in), the font change
  alone.
- `inspected/` — before/after crops used for the inspection below.

| Window | Problems found and fixed | Evidence |
|---|---|---|
| Main | Inspector kept dark-theme greys (`0x30` field, `0xb0` labels, `0x2a` rule): in Light the fields were dark boxes with dark text and labels light grey on light. All now palette tokens; fields/sections get quiet hover; drag fields show the resize cursor. Track header names hard-clipped mid-word ("Classic Electric") — now ellipsis + hover tooltip, names on 12/13. Ruler rule from hairline token; automation chips from palette fills. | `inspected/main-inspector-light-before-after.png` (field fill 48,48,48 → 255,255,255), `inspected/main-headers-before-after.png` |
| Mixer | Meter scale numbers were drawn *before* the meter well, which covered half of every number — now drawn after it, in JetBrains Mono in the fader/meter gap. dB/peak read-outs clipped after the font change (`-1…`) — now mono, fitted, 2 px more room (`-27.2` fits at 9 px). Every clickable slot (Setting, Output, Group, Automation, Sends, EQ/Compressor thumb, instrument, input, Pan, fader) gets hover wash/ring/cursor. Light palette: white ink on pale-blue slots made "Tape Delay", "Channel EQ", "Bus 1" and M/S unreadable — slot ink follows the palette. | `inspected/mixer-readouts-before-after.png`, `after/mixer-light` |
| Piano roll | Strength/Swing/Velocity values were proportional (digits wobble) — mono, labels 11. Sliders had no hover — lit groove, accent knob ring, pointing hand. Elided hint sentence gets the full text on hover; elided region name too. TrueMIDI dock title at 15 semibold. | `inspected/pianoroll-panel-before-after.png` |
| Plug-in (Channel EQ) | The stock windows' raised/hover washes, glass highlight and window ring were fixed white alphas — invisible on the Light theme's pale chrome. New `tokens::wash()` (white on dark, ink on light) in `fx_look`; dark theme unchanged. Values/metrics draw in JetBrains Mono through `fx_look::mono_text`. | `after/plugin-dark`, `after/plugin-light`, `inspected/plugin-light-wash-before-after.png` |
| Shared | Generic widget gap 6/4 → **8/4** (4 px grid) and control radius 6 → **5** (design: buttons 5, panels 8, floating 10). Settings/menus checked at 1024×700 both palettes: nothing clips. | `8a16584` |

## Tests

`cargo test -p prowave-app --offline`: **852 passed, 0 failed, 4 ignored** on the final branch
(also green after each step). New `fonts::tests`: bundled fonts draw the interface (Latin,
Cyrillic incl. Ukrainian, digits, all tabular), install replaces egui's face; `i18n`'s
Latin/Cyrillic glyph test now installs the bundled fonts first.

## Left for `fx_ui.rs` (not touched: an integration is in flight there)

- The EQ/filter display's frequency and dB scale labels (drawn in `fx_ui.rs`) use
  `FontId::monospace(9.5)` already — with the bundled JetBrains Mono they are fine; the *ink*
  (`faint()`) is low contrast in the Light theme (3.0:1) and would read better at the design's
  `label` colour there.
- The stock windows' title (plug-in name) is drawn in `fx_ui.rs`; the design system wants 15 px
  semibold and it is not on the scale yet.
- The plug-in window's preset/undo/redo/macros row and bottom bar are `fx_ui.rs`; their radii
  and hover could take the new `RADIUS_BUTTON`/`tokens::wash()` but were left alone.
