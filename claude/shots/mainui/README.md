# Main window & palettes — team `mainui` evidence

Design handoff 2 §1–§2 and §8b E8/E9, built in `pw-main` (branch `team/main`).

## Pictures

All at the app's 2880 × 1676 window (2×), inspected. Taken with the measuring run
`prowave --screenshot <file>`; palettes previewed with `PROWAVE_PALETTE=dark|light|black`.

| File | Shows |
|---|---|
| `before/main-window.png` | The window before this round (today's grey Logic look) |
| `main-dark.png` | Dark palette after the finish: control bar 54 px, 7 view toggles, 34 × 30 transport, 42 px LCD cells, 112 px master volume, 264 × 46 track headers, tinted regions at radius 5, mixer strips at 72 px |
| `main-light.png` | Light palette, same layout |
| `main-black.png` | Black (night mode) with the coloured mixer on by default: strip body = track colour 13 % over `app`, name plate 25 % + 2 px full-strength edge, selected strip ring, GR mini bars, 4 px meters |
| `settings-dark.png` | Settings > General: Appearance (Theme Dark/Light/Black, Colour Mixer Strips by Track, Language) and Display (Analyzer FFT Resolution, "20 Hz – 20 kHz") |

## Palette tokens

The three palettes are the handoff's §2 table, token for token, in
`crates/prowave-app/src/palette.rs` (`DARK`, `LIGHT`, `BLACK`); the fixed colours
(Play `#5ee39a`, Cycle `#f5c84a`, Record `#ff5468`, Mute/Solo/Arm/Monitor,
Aux/Output/Master/VCA) are the same in every palette and win over a track tint.
The setting is saved in `<config>/prowave/appearance.txt`, read by the whole chrome
every frame; on is the default for the coloured mixer in Black.

## Contrast on the tinted strips (WCAG 2.1, measured)

From `palette::tests::coloured_strips_keep_their_text_readable`, over all six track
colours plus Aux/Output/Master/VCA, per palette (body = track colour 13 % over
`app`, plate = 25 %):

| Palette | text / body | text / plate | label / body |
|---|---|---|---|
| Dark | 13.8 – 15.0 : 1 | 10.0 – 12.2 : 1 | 6.1 – 6.6 : 1 |
| Light | 12.8 – 13.8 : 1 | 11.5 – 13.3 : 1 | 5.4 – 5.8 : 1 |
| Black | 15.9 – 17.0 : 1 | 11.7 – 14.2 : 1 | 6.8 – 7.3 : 1 |

The handoff's claims are ≥ 7:1 for body/plate text and ≥ 4.5:1 for the label; all
strip colours clear both by a wide margin. Numbers in the coloured mixer sit in
black wells (rgba 0,0,0,.5), and a muted strip is the whole strip at 62 % opacity.

## Not in this round

- The in-window 26 px menu bar is drawn on Windows/Linux; on macOS the menu bar is the
  system's (the native menu), so the pictures here show no menu row.
- Global tracks (Marker / Signature / Tempo) keep their existing modules' finishes.
- The plug-in windows' internals are other teams'; picking a theme also sets their
  Dark/Light theme so the windows match the app.
