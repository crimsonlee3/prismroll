# Round-3 shots

Pictures of the five round-3 windows — Colour Verb main, Colour Verb Details, Silk Verb,
Flanger and the Arpeggiator — in Dark and Light, ten files named `<window>-<theme>.png`.
Every crop is the whole window at 1:1 points (the app's layout pictures are 2 px per point, so a
window is twice its point size in the file), including the design system's top bar with the power
switch and the bottom bar.

The screens are built to `claude/plugin-design/round3/*.dc.html` (measurements in
`generators/gen4_logicfx.py`): board coordinates are window coordinates, and the two bars are the
design system's own 44 px and 34 px bars.

## How the pictures were taken

From the worktree, after `cargo build -p prowave-app` (debug):

    python3 claude/shots/round3/take_shots.py

The script runs, per window and theme,

    PROWAVE_SHOT_SCENE="<scene>" PROWAVE_FX_THEME=dark|light \
    PROWAVE_SHOT_SIZE=1600x1000 PROWAVE_SHOT_FX_POS=20,20 \
    ./target/debug/prowave --layout-shots <folder>

and crops the window at the known position (`take_shots.py` prints the crop size and the dark/
light colour means). Scenes: `mixfx:Colour Verb`, `mixfxdetails:Colour Verb` (the Details page),
`mixfx:Silk Verb`, `mixfx:Flanger` (with `PROWAVE_FX_SHOT_ANALYZER=1` for the measured spectrum
fill behind the comb response) and `arp` (the Arpeggiator MIDI FX window). The shots put the
boards' own example settings on the units so the read-outs and displays are photographed at the
design's values; the fixture is never read by the app itself.

## What Pillow measured

| window | point size | file size | chrome mean dark | chrome mean light | body mean dark | body mean light |
|---|---|---|---|---|---|---|
| Colour Verb — main | 900×584 | 1800×1168 | (13, 16, 24) | (204, 207, 212) | (22, 31, 47) | (209, 219, 235) |
| Colour Verb — Details | 900×584 | 1800×1168 | (13, 16, 24) | (204, 207, 212) | (19, 23, 33) | (230, 234, 241) |
| Silk Verb | 860×500 | 1720×1000 | (13, 16, 24) | (204, 206, 211) | (22, 28, 40) | (225, 229, 235) |
| Flanger | 860×548 | 1720×1096 | (13, 16, 24) | (204, 206, 211) | (33, 49, 78) | (197, 212, 241) |
| Arpeggiator (MIDI FX window) | 900×580 | 1800×1160 | (13, 16, 23) | (223, 225, 228) | (42, 55, 77) | (196, 208, 227) |

Checks made on the files with Pillow
(`/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/bin/python3`):

- **The chrome follows the theme.** The top-bar strip is near-black in Dark
  (about (14, 17, 24)) and near-white in Light (about (225, 227, 231)) for every window.
- **Each file is the board's own size × the app's 2 px per point**: 1800×1168 for Colour Verb,
  1720×1000 for Silk Verb, 1720×1096 for Flanger, 1800×1160 for the Arpeggiator.
- **The displays are drawn, not placeholders.** The Colour Verb tail has 120 frequency spokes
  (warm at the low end, cool at the high end) and the six Output-EQ handles sit at 100 Hz,
  300 Hz, 900 Hz, 3 kHz, 8 kHz and 14 kHz on the Details page; the Flanger's comb has its
  notches where the parameters put them (delay 0.89 ms at the shot's LFO phase); the
  Arpeggiator's 16 step lanes and its keyboard (blue = the track's held notes, green = the
  arpeggio's notes) are filled from the scene's pattern.

# What these pictures are not

- The reverb tail and impulse-response displays are drawn from the parameters the engine is
  running (the handoff allows this while the per-block display feed is a ticket). The Flanger's
  comb response does use the engine's published LFO phase when a window is open on a running
  engine; the layout pictures use the static phase fixture because no audio device is opened in
  a measuring run.
- The capture button on the Arpeggiator is drawn disabled (its hover text says why): writing
  the arpeggio to a region is ticket A2 and is not built.
