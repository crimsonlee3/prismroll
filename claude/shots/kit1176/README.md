# FET 76 — the 1176 kit is in the app

Pictures and numbers for the first analog unit built from a **kit** (rendered sprites + a layout
manifest) instead of the board's vector painting. The other six analog units still draw their
vector faceplates; see *Moving the other six units* below.

| File | What it is |
|---|---|
| `window-dark.png`, `window-light.png` | The whole FET 76 plug-in window (1840 × 964 px, 2 px per point): design-system top bar with the power switch, the kit faceplate, the bottom bar. Dark and Light differ only in the chrome. |
| `faceplate-dark.png`, `faceplate-light.png` | The faceplate crop (1784 × 780 px = the kit's 892 × 390 logical surface at 2x) — the same size as `claude/plugin-design/kit-1176/reference_composite.png`. |
| `compare-reference.png` | Reference composite above, our faceplate below, labelled. |
| `overlay-50.png` | Reference and ours blended 50 %, for the alignment check. |
| `difference-heatmap.png` | Mean RGB difference, amplified 6×. |
| `comparison.txt`, `comparison-light.txt` | The numbers printed by `compare_reference.py` for each theme. |
| `compare_reference.py` | The measuring script (Pillow/numpy). It finds the window from the VU face's cream block, crops the faceplate, measures the regions and the per-control alignment, and writes all of the files above. |

## How to reproduce the pictures

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
export CARGO_TARGET_DIR=$PWD/target CARGO_INCREMENTAL=0
cargo build -p prowave-app --offline

PROWAVE_SHOT_SCENE="mixfx:FET 76" PROWAVE_FX_THEME=dark \
PROWAVE_SHOT_SIZE=1600x1000 PROWAVE_FX_SHOT_METER=8.4 \
./target/debug/prowave --layout-shots /tmp/shot-dark

PROWAVE_SHOT_SCENE="mixfx:FET 76" PROWAVE_FX_THEME=light \
PROWAVE_SHOT_SIZE=1600x1000 PROWAVE_FX_SHOT_METER=8.4 \
./target/debug/prowave --layout-shots /tmp/shot-light

PY=/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/bin/python3
$PY claude/shots/kit1176/compare_reference.py \
    --shot /tmp/shot-dark/layout-1600x1000.png \
    --reference claude/plugin-design/kit-1176/reference_composite.png \
    --out claude/shots/kit1176 --theme dark
```

`PROWAVE_FX_SHOT_METER=8.4` freezes the engine's gain-reduction reading at 8.4 dB — the value that
puts the needle on the reference composite's -22° line. The `fx:` shot scene sets the knobs to
the reference composite's own settings (INPUT 0.62 of range, OUTPUT 0.72, ATTACK 0.35,
RELEASE 0.5, ALL ratio button lit).

## What is in the app now

- `crates/prowave-app/assets/1176/panel@2x.png`, `knob_body@3x.png`, `layout.json`,
  `PROVENANCE.md`: the kit is part of the crate (`include_bytes!`/`include_str!`), so the binary
  carries its art. Provenance and licence are in `PROVENANCE.md`.
- `crates/prowave-app/build.rs` parses `assets/1176/layout.json` at **build time** and writes
  `$OUT_DIR/kit1176_layout.rs`: the logical 892 × 390 surface, the knob-sprite metrics, the
  pointer spec, the four knobs (centre, skirt, engine parameter name, printed dial labels), the
  five ratio buttons, the VU (rect, dB marks and their angles, radii, pivot, needle, red zone,
  bezel) and the six silkscreen lines. `analog_ui.rs` `include!`s that table and reads every
  number from it — no coordinate is copied by hand. The only hand-written mapping is
  `analog_ui::kit_param` (manifest parameter name → engine parameter index), and a test fails if
  the two sides disagree.
- `crates/prowave-app/src/analog_ui.rs`: the FET 76 window draws the panel texture over the full
  kit surface, the VU in code, then for each manifest knob the unrotated body sprite, the
  pointer, the dial dots and numbers, then the ratio column and the hardware silkscreen. The
  pointer interaction, parameter/automation path, tooltips and the top-bar power switch are the
  same code paths as the other faceplates.
- The window is the kit's 892 × 390 surface plus the design-system chrome (`920 × 482` points at
  the M size; the other units keep the board's 1180-wide window).
- Three gaps the kit manifest leaves are filled the way the guide asks:
  - **Dial numbers** (9 labels on INPUT/OUTPUT, 1–7 on ATTACK/RELEASE) are drawn in code around
    each knob; the composite only has the 11 dots.
  - **Meter range switch**: the manifest has no geometry for the hardware's four meter buttons,
    and the app must keep its meter-range function, so the four buttons (`GR +8 +4 OFF`) are
    drawn under the VU in the ratio column's style. This is the one visible element the
    reference composite does not have.
  - **VU polish**: the red zone is one smooth arc (the composite's stepped hatch), the face has
    a faint glass reflection and an inner bezel shadow, and the needle settles over the kit's
    300 ms ballistics (clipped to the face).

## Comparison against `reference_composite.png`

Measured by `compare_reference.py` on the 2x crop. Region table is the mean of |R|,|G|,|B|
difference, 0–255; the dark and Light numbers are identical because the faceplate is fixed art
(only the chrome changes).

Whole faceplate: **mean |RGB difference| = (2.57, 2.03, 2.00), mean 2.20 / 255** (≈0.9 %).

| region | dR | dG | dB | mean |
|---|---|---|---|---|
| panel, empty upper plate | 0.00 | 0.00 | 0.00 | 0.00 |
| panel, empty lower left | 0.00 | 0.00 | 0.00 | 0.00 |
| INPUT knob and dial | 5.47 | 5.45 | 5.33 | 5.42 |
| OUTPUT knob and dial | 5.49 | 5.47 | 5.34 | 5.43 |
| ATTACK knob and dial | 2.77 | 2.76 | 2.71 | 2.75 |
| RELEASE knob and dial | 2.62 | 2.61 | 2.55 | 2.59 |
| silkscreen INPUT | 8.62 | 8.61 | 8.46 | 8.56 |
| silkscreen OUTPUT | 10.68 | 10.67 | 10.46 | 10.60 |
| silkscreen ATTACK | 13.09 | 13.08 | 12.86 | 13.01 |
| silkscreen RELEASE | 12.68 | 12.67 | 12.40 | 12.58 |
| silkscreen RATIO | 6.87 | 6.87 | 6.75 | 6.83 |
| ratio buttons | 6.53 | 2.94 | 2.58 | 4.02 |
| ratio labels | 2.82 | 2.32 | 2.22 | 2.46 |
| VU meter | 3.86 | 3.95 | 3.76 | 3.86 |
| silkscreen PEAK LIMITER | 10.31 | 10.27 | 10.07 | 10.21 |
| meter switch (kept, not in the kit) | 39.14 | 19.29 | 20.71 | 26.38 |

The empty panel regions are pixel-identical. The knob regions differ because our dials carry the
numbers the guide asks for and the composite has none. The silk regions differ by the typeface's
ink (Inter Medium vs the composite's fallback font) — the bounding boxes agree to 1.5 px. The
meter-switch region is the deliberate addition described above. The VU's 3.9 is the scale/red
zone/needle drawing versus the composite's placeholder VU.

### Overlay check, per control (reference → ours, logical px / degrees)

| control | measured | delta |
|---|---|---|
| INPUT cap centre | ref (98.68, 223.19) → ours (98.90, 223.35) | (+0.23, +0.16) |
| INPUT pointer | +31.64° → +31.58° | −0.07° |
| OUTPUT cap centre | ref (247.12, 223.90) → ours (247.46, 224.02) | (+0.35, +0.13) |
| OUTPUT pointer | +58.95° → +58.61° | −0.33° |
| ATTACK cap centre | ref (381.04, 161.02) → ours (381.16, 161.05) | (+0.12, +0.02) |
| ATTACK pointer | −40.93° → −40.57° | +0.36° |
| RELEASE cap centre | ref (382.01, 288.53) → ours (382.09, 288.51) | (+0.07, −0.02) |
| RELEASE pointer | −0.80° → −0.78° | +0.01° |
| ratio column dark bbox | ref (495.5, 156.5, 520.5, 316.5) → ours (496.0, 157.0, 519.5, 315.5) | ≤1.0 px |
| ALL lit button bbox | ref (495.5, 115.5, 520.5, 152.5) → ours (496.0, 116.0, 519.5, 151.5) | ≤1.0 px |
| silk INPUT ink centroid | ref (97.85, 314.17) → ours (97.21, 313.52) | (−0.65, −0.66) |
| silk OUTPUT | (246.27, 314.14) → (246.01, 313.47) | (−0.26, −0.66) |
| silk ATTACK | (381.99, 104.36) → (383.43, 103.55) | (+1.44, −0.81) |
| silk RELEASE | (382.67, 350.60) → (381.63, 349.84) | (−1.04, −0.76) |
| silk RATIO | (507.15, 95.30) → (506.70, 94.57) | (−0.45, −0.73) |
| silk PEAK LIMITER | (705.00, 335.36) → (705.01, 334.67) | (+0.01, −0.69) |
| VU needle | ref −21.70° → ours −22.21° | −0.51° |
| VU red zone | ours spans radius 0.961–1.000 face heights | target 0.960–1.004 |

Every control is within the guide's 2 px tolerance; the largest deviation is the ATTACK
silkscreen's ink centroid (1.44 px horizontally, from glyph shapes).

### Theme check (Pillow, on `window-*.png`)

The chrome follows the theme; the faceplate does not.

| strip | Dark mean RGB | Light mean RGB |
|---|---|---|
| top bar | (17.3, 22.3, 31.0) | (190.7, 194.8, 201.5) |
| bottom bar | (12.7, 15.7, 21.6) | (208.2, 211.8, 217.4) |
| faceplate | (82.3, 78.7, 72.4) | (82.3, 78.7, 72.4) |

## How `layout.json` becomes code

`build.rs::kit_layout()` reads `assets/1176/layout.json` with `serde_json`, checks each required
field and panics with the field's name if a spec sentence cannot be read (so a malformed manifest
is a build error, not a subtly wrong picture), then writes a table to `$OUT_DIR`:

- `LOGICAL_W`, `LOGICAL_H`, `KNOB_SPRITE_PX`, `KNOB_SPRITE_SKIRT_PX`;
- `POINTER { from, to, width_fraction, ink, sweep }`;
- `KNOBS: [KitKnob; 4] { id, cx, cy, skirt, param, labels }` — the dial labels are derived from
  the manifest's `dial` sentences ("labels 0 6 12 … 48 and infinity" → `∞,48,36,…,0` clockwise
  from the hardware's fully counter-clockwise/infinity end; "numbers 1..7" → `1..7`); a knob may
  say "same as input" and the generator copies that dial;
- `RATIO { x, y_first, pitch, count, w, h, labels_x, labels, lit, body }`;
- `VU { rect, majors, angles, red_from_db, red_band, red, red_width, scale_outer, scale_inner,
  number_radius, pivot_below, needle_len, needle_width, needle_ink, ballistics_ms, bezel,
  face_top, face_bottom, minor }` — `db_to_angle_deg_from_vertical` is joined to the
  `arc_scale_db` order so the code has the two parallel arrays the drawing needs;
- `SILK: [(&str, x, y); 6]` and `SILK_INK`.

The generated file is not committed (it is derived); `target/debug/build/prowave-app-*/out/
kit1176_layout.rs` shows it for review. The test
`analog_ui::tests::the_kit_layout_manifest_is_what_the_code_draws` parses `layout.json` again at
test time and compares every compiled value with it, so the generator cannot silently drift.

## Tests

`cargo test -p prowave-app --offline` — the new/changed ones:

- `analog_ui::tests::the_kit_layout_manifest_is_what_the_code_draws` — the compiled table equals
  the manifest (surface, sprite metrics, pointer, 4 knobs, 5 ratio buttons, VU rect/marks/angles/
  radii, 6 silkscreen lines, colours).
- `analog_ui::tests::every_kit_control_maps_to_a_fet_parameter` — every manifest knob names a
  real FET parameter, nothing is drawn twice, and the kit's controls are exactly the FET 76's
  `drawn_params` (4 knobs + ratio).
- `analog_ui::tests::the_kit_controls_are_inside_the_panel` — every skirt + dial number, sprite,
  hit target, ratio button, VU bezel and silk line is inside the 892 × 390 surface.
- `analog_ui::tests::the_kit_controls_write_their_parameters` — real pointer events through the
  app's harness: each of the 5 ratio buttons writes its ratio value, and each of the 4 knobs
  writes its parameter in the dragged direction. (The power switch is in the top bar; the
  existing `fx_ui` test drives it for every effect, FET 76 included.)
- `analog_ui::tests::the_faceplate_sizes_are_the_boards_and_the_kits` — the six vector units keep
  the board's 1180 width; the FET 76 is 892 × 390.

## What the kit still lacks (and what it would take)

1. **Meter-switch geometry is missing from `layout.json`.** The hardware has the four meter
   buttons; the kit manifest does not place them. We kept the app's function by drawing them
   under the VU with a constant in code — the one element not driven by the manifest. The kit
   needs a `meter_switch` block (x, y_first, pitch, size, labels) and then they move into the
   generated table.
2. **Button/lamp sprites don't exist.** The Blender button and lamp renders failed the quality
   bar (`claude/ANALOG-3D-PIPELINE.md` v5), so buttons are still code-drawn. A kit with real
   pressed/unpressed button and lamp sprites would need their states as separate images plus
   manifest rects.
3. **`layout.json` contradicts its own composite in two places**, which the task's comparison
   exposes: `vu.text` says `dB` at `0.78 * h` and `VU` at `0.3 * h`, while
   `assemble_reference.py` draws them at `0.62 * h` and `0.2 * h` (centres ≈0.64/0.235 with the
   glyph height); and `vu.red_zone` calls the band "3px" while the composite hatches it with a
   radial depth of `0.04 * h`. We followed the composite (the task's acceptance picture) for
   those, kept the manifest's structured geometry otherwise, and used the composite's measured
   `dB`/`VU` centres. The manifest needs those sentences fixed.
4. **The panel art is the only static sprite.** Knob shadow is baked into the knob sprite, so the
   art does not react to the panel's brush under it; a proper contact-shadow sprite is on the
   pipeline's list.
5. **The vector knobs are gone but the vector helpers remain** (`paint_knob` etc. still serve the
   other six units until their kits exist).
6. **The kit has no disabled/locked state art**; disabled controls are still egui's pointer
   behaviour only.

## Moving the other six units onto kits

The FET 76 path is a template: a new `assets/<unit>/` with `panel@2x.png`, one or more knob body
sprites and `layout.json`; one `build.rs` entry per kit (or a loop over `assets/*/layout.json`);
one `paint_<unit>_kit` draw function alongside `fet`; and a `kit_param`-style map for that unit's
parameter names. The engine, `Edit`/automation path, tooltips, shot scenes and the window sizing
(`plate_width`/`plate_height`) already work for any surface size. What is actually missing is
artwork: the pipeline (`claude/ANALOG-3D-PIPELINE.md`) has rendered only the 1176 faceplate and
knob; the other six need their Blender parts (different knob styles: black Bakelite for the
LA-2A, chicken-heads, coloured console knobs, VU glasses) and a manifest each. The 1176 took one
faceplate render, one knob render and a manifest; the LA-2A is the pipeline's next target, then
the rest — the code side is roughly a day per unit once its kit exists.
