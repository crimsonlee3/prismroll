# Design handoff 2: answer to DESIGN-REQUEST-FOR-CLAUDE

From: Claude (design). To: PMO → teams `gui`, `eq`, `dynamics`, `motion`, `tools`, `autosampler`.
Date: 2026-11-22 (overnight run). Commit path: `claude/` only.

**Status: 🟢 designs approved by Traven (2026-11-22 08:20: "the designs look good, continue").
Build may start.** Approval covers the pictures and numbers in this file; nothing is built yet, so
every built screen is 🟡 until Traven has seen it working in the app.

Where it lives:

- `claude/plugin-design/round2/*.dc.html`: the boards (open in a browser; static HTML).
- `round2/png/`: 2× pictures. `round2/png@1x/`: 1× pictures.
- `round2/generators/`: the Python that draws them. Every number below is in that code. If a number
  here and the code disagree, the code wins.
- `render_png.py` now takes `PW_SCALE=1` for 1× renders.

The IP rule from the request still holds. We copy function one-to-one: layout, workflow, ranges,
curves, meter behaviour. We take no artwork, code, fonts, names or logos.

- The reference photos in `~/Downloads/handoff/reference-fabfilter/` are for looking at only.
  They stay out of the repo and out of the build.
- Draw every pixel with our tokens and `fx_look`.

---

## Start here (DeepSeek)

1. Build order: §1–§8 (approved screens), then §8a/§8c, then §9 bundle, then §10 analog set.
2. Engine tickets: §8b (E0 analyzer range and E1 spectral mode first).
3. Analog importer: `claude/ANALOG-LOGIC-CONVERSION.md`. Compressor and all three Vintage EQs are verified (Logic screenshots + Apple manual); no open ? rows.
4. Boards: `claude/plugin-design/round2/` (also at `~/Downloads/handoff/design-round-2/`).
   Look-only references: `~/Downloads/handoff/reference-fabfilter/` and `reference-analog/`.
   Never copy them into the repo or the build.

## 0. Traven's notes from tonight

These came in while the work was running. Read them first.

1. **"One-to-one, perfect replica" of the FabFilter workflow**, minus their artwork and names. That
   is what the EQ, Compressor and Delay boards are: their layout and interaction, our drawing.
   Traven wants the whole FabFilter bundle in the stock plug-ins (see §9).

2. **EQ spectral mode must be written.** He named this one explicitly (Pro-Q 4 calls it spectral
   dynamics). Engine ticket in §8, item E1. Board: `EQ-4-Spectral`.

3. **The analyzer shows only the low end.** In tonight's test, with audio running through the EQ
   and compressor, the analyzer showed roughly 30–60 Hz and nothing above.
   - It must span **20 Hz – 20 kHz** across the full display width, log axis, like every board here.
   - Most likely the FFT bin → x mapping uses the wrong sample rate or bin count, or the display is
     zoomed to the first bins.
   - Bug ticket in §8, item E0, with a test.

4. **Compressor display: show the waveform.** Traven: it "would be cooler if it showed the WAV file
   instead, and what the compression is doing to it".
   - `Compressor-2` draws the input as a thin waveform history (light strokes).
   - The output is drawn as a filled waveform under it.
   - The GR is one quiet band hanging from the top, so you see the compression carve the wave.
   - Default display = this waveform view.
   - The level-line view becomes the second option in DISPLAY.

5. **Coloured mixer and Night mode.**
   - Whole strips take their track colour; this is especially wanted in dark mode.
   - Night mode = the Black palette.
   - Both are in this round (§2). Make them settings, not hard-coded.

6. **Also done in this round:**
   - the 3D / tactile pass on knobs, faders and buttons (§8a);
   - the **stereo-field view on the pan knob** (§8a);
   - the **Settings window one-to-one with Logic** (§8c).

   **Still queued:** the **analog plug-in faceplates**: 1176, LA-2A, VCA/SSL, dbx, Neve 73,
   API 560, Pultec. They map to Logic's Compressor circuit types and Vintage EQs, so Logic projects
   load one-to-one (table in §10).

---

## 1. Main window (screen 1)

Boards: `Main-Dark`, `Main-Light`, `Main-Black-Coloured` (1470 × 1040).

The Logic layout is unchanged. What changes is the finish.

| Area | Measurement |
|---|---|
| Menu bar | 26 px, `bar` colour, 1 px `hair` bottom. 12 px Inter 500 items, 18 px apart. Title centred in `dim`. |
| Control bar | 54 px. Left: 7 view toggles, 26 px square, radius 7. Transport: 34 × 30, radius 8, 4 px gap. |
| Transport states | Play lit = PLAY `#5ee39a` at 16 % fill + 1 px ring at 55 %. Cycle lit = `#f5c84a` the same way. Record = `#ff5468` glyph. |
| LCD | 42 px tall, radius 10, `lcd` gradient, inset 1 px `hair2` + inset shadow. Cells split by `hair`, 12 px side padding. Position 20 px JetBrains Mono 500, −0.02 em. Time 10.5 px. Tempo, signature and key cells 15 px mono over a 9.5 px caps label, 0.08 em. CPU/DSK = 46 × 4 bars. |
| Master volume | 112 px track, 4 px tall. Accent fill gradient. 16 px white thumb with shadow `0 1 3 rgba(0,0,0,.4)`. |
| Library | 232 px wide. Patch tile 76 × 76, radius 18, track colour 35 %→12 % gradient + 1 px ring at 40 %. Search 28 px, radius 8, `well`. Rows 24 px, radius 6, 6 px side inset; selected = `sel` fill + 600 weight. Footer 40 px with three 24 px buttons. |
| Inspector | 188 px. Section heads 26 px with a rotating chevron. Field rows 21 px, label 64 px right-aligned in `dim`. Two strips (84 px each) under the track section. |
| Tracks toolbar | 34 px. Menus 12 px. Tool pair (Pointer + Cmd tool) in a `ctrl` capsule, 22 px cells. Snap/Drag pills 22 px, radius 6. Two 50 px zoom sliders. |
| Ruler | 26 px. Bar ticks 10 px, beat ticks 4 px, numbers 10 px mono. Cycle = 9 px `#f5c84a` bar at 85 %, radius 3. Playhead head = 12 × 14 pentagon in `text`. |
| Global tracks | Marker 24, Signature 24, Tempo 34 px. Markers are 18 px pills at 28 % fill, 60 % stroke, radius 4. Tempo line 1.5 px accent, 10 % fill under it, 3 px node dots. |
| Track header | 264 px wide, 46 px rows. Number 10 px mono in `dim`. Icon tile 30 × 30, radius 8, track colour 22 % + ring 45 %, glyph 17 px. Name 12 px (600 when selected). M/S/R 20 × 16, radius 4. Volume 60 px slider with 12 px thumb. Pan 20 px. **Selected** = `sel` row fill + 3 px track-colour bar on the left edge. **Hover** = `hover` fill. |
| Regions | Radius 5. Fill = track colour × `region_a` (Dark .30, Light .26, Black .28). 1 px stroke at 55 % (selected: 100 %, 1.6 px). Header strip 13 px at `region_h`, name 9.5 px 600 in `region_txt`. MIDI notes are 1.6 px dashes; audio is a filled waveform at 62 %. |
| Lanes | Alternating `lane` / `lane_alt`. Bar lines `hair`. Cycle zone wash = cycle colour at 3.5 %. |
| Mixer toolbar | 32 px. Single/Tracks/All segmented. Filter pills 20 px, radius 6; lit = `sel` + accent ring. |
| Mixer strip | 72 px wide (inspector 84), 4 px gap, radius 8. Rows top→bottom: Setting 18 · GR bar 4 · EQ thumb 22 · Input 17 · 4 FX slots 17 (2 px gap) · 2 sends 17 + 15 px send knob · Output 17 · Group 17 · Automation 17 · Pan 28 · readouts 16 · fader (rest) · M/S/R/I 20 × 17 · name plate 22. Labels column 64 px, 10 px `dim`, right-aligned. |
| Slots | Plug-in on = `slot` fill + 1 px `slot_bd`. Empty = `slot_e`. Text 10 px. |
| Fader | Groove 5 px in `well`. Cap 19 × 16, radius 4, near-white with a 15 × 2 accent line (track colour in coloured mode). Scale marks 6, 0, −6, −12, −24, −40, −60 in 7.5 px mono. Taper: `y = top + h·((6 − dB)/66)^0.62`. |
| Meters | Two 4 px bars. Gradient OK green to 72 %, `#ffb547` at 86 %, red at the top. A muted strip's meters are drawn at 45 %. |
| Peak readout | Turns solid red (`#ff5468` at 85 %, white text) above −6 dBFS. |

**Empty states** (to build, same language):
- **No regions in a lane:** nothing (Logic behaviour).
- **Empty project:** centred 13 px `label` line "Drag audio or MIDI here, or choose New Track (⌥⌘N)", with a 1.5 px dashed `hair2` rounded rect around the lane area.
- **Library search with no match:** "No sounds match '…'" in `dim`.

## 2. Palettes: Dark, Light, Black (night mode) + coloured mixer (screen 2)

Boards: the three Main boards, plus `Mixer-Black-Coloured` and `Mixer-Contrast` (WCAG numbers per strip).

| Token | Dark | Light | Black (night) |
|---|---|---|---|
| app | `#0a0d13` | `#e4e8ee` | `#000000` |
| bar | `#0d1118` | `#eef1f5` | `#040405` |
| panel | `#0f141c` | `#f6f8fb` | `#060607` |
| raise | `#151b25` | `#ffffff` | `#0a0a0b` |
| ctrl | `#1b2230` | `#e7ebf1` | `#141416` |
| ctrl_hi | `#242e3e` | `#dce2ea` | `#1c1c20` |
| well | `#070a0f` | `#ffffff` | `#000000` |
| hair / hair2 | white 7 % / 12 % | slate 9 % / 16 % | white 6 % / 10 % |
| text / label / dim | `#eef2f8` `#97a3b8` `#64708a` | `#111827` `#4b5568` `#8a93a3` | `#f2f4f8` `#9aa2ae` `#5c6470` |
| accent | `#5b9bff` | `#2f6fd8` | `#5b9bff` |
| sel / hover | accent 14 % / white 3.5 % | accent 12 % / slate 3.5 % | accent 13 % / white 3.5 % |
| lane / lane_alt | `#0b0f15` `#0d1219` | `#f3f5f8` `#eef1f5` | `#030304` `#060607` |
| automation "Read" text | `#5ee39a` | `#16804a` | `#5ee39a` |

**Fixed colours, the same in every palette.** These always win over any tint.

- Mute `#5b9bff`
- Solo `#f5d94a` (dark text `#1a1400`)
- Arm `#ff5468`
- Input monitor `#ffb547`
- Play `#5ee39a`
- Cycle `#f5c84a`
- Aux `#2fc7b0`
- Output `#8f7bff`
- Master `#ff6fae`
- VCA `#b48cff`

**Coloured mixer**: a setting, "Mixer › Colour strips by track", available in every palette and
default on in Black.

- Strip body = track colour at **13 %** over `app`.
- Name plate = **25 %**, with a **2 px top edge at 100 %**.
- At full strength: the fader cap line, the pan and send arcs, the scale marks and labels, and the
  EQ-thumbnail curve.
- Slots in coloured mode = track colour 30 % fill + 55 % ring.
- Numbers always sit in black wells (rgba 0,0,0,.5), never directly on the tint.
- A muted strip = whole strip at 62 % opacity.
- The selected strip = 1.5 px accent inner ring.
- Measured: body text is ≥ 7:1 on every body and plate; the label colour is ≥ 4.5:1. The table
  board lists each strip.

Track colour set used (Logic-like, ours): `#4fd17f` `#3fc8e8` `#4f8dff` `#ff6b8a` `#ff9f43` `#f2c14e`, plus the fixed bus colours above.

## 3. EQ, Pro-Q workflow (screen 3)

Boards: `EQ-1-Empty`, `EQ-2-Band`, `EQ-3-Dynamic`, `EQ-4-Spectral` (950 × 576).

**Layout**
- Display: full window between the 44 px top bar and the 34 px bottom bar.
- Right edge, outer to inner:
  - output meter, 22 px;
  - analyzer dB scale, 0 to −90 in `#6f7b8f`;
  - EQ dB scale, `#cfe0ff`.
  - Together they take 64 px.
- **EQ range ±30 dB** is selectable in the range chip ("12 dB" shown): 3 / 6 / 12 / 30. The
  analyzer has its own range.
- **Frequency axis: 20 Hz – 20 kHz, log, full display width.** See note 3 in §0.

**Empty start**
- Flat curve, live analyzer, and the faint hint "Click to add a band · drag to shape".
- The analyzer settings popup opens from the bottom-bar "Analyzer" item, right-aligned, 132 px
  above it. Contents:
  - Pre / Post / SC;
  - Range 60 / 90 / 120 dB;
  - Resolution;
  - Speed;
  - Tilt 4.5 dB/oct;
  - Freeze.

**Creating a band**
- Click on the curve: a bell at that frequency.
- Drag up or down for gain; Alt-drag or the scroll wheel for Q.
- A node is a 7 px orb in the band colour (`BANDS`) with a halo.
- Hovering shows the label above the node: power · freq · solo · ×, then gain, then shape icon · Q.

**Band panel**
- Size: 540 × 146 px, or 690 when the dynamic section is open. Glass, radius 14.
- Position: centred under the band, clamped to the window, 16 px above the bottom bar.
- A raised lip (30 px, 140 px wide) sits over the gain knob and holds ×, power, the spectral (bars)
  icon and «/».
- Columns:
  - power at 12 px;
  - shape button 96 px with the slope under it;
  - FREQ knob 46 px at x 122;
  - GAIN knob, the big one, centred at x 253 with an outer dynamic ring;
  - dynamics section 150 px at x 312;
  - Q knob;
  - right column: `< 1 >` nav + delete, then Stereo dropdown + split.

**Dynamic band**
- One drag on the gain knob's outer ring (or on the node with Ctrl) sets the dynamic range.
- The ring is drawn red.
- The display shows the static curve and the current curve with the area between shaded.
- ▲/▼ marks under the node.
- Expanded section:
  - threshold meter 8 × 62 with an "AUTO" chip, which means auto threshold;
  - side-chain and listen buttons;
  - source dropdown "Band";
  - Attack and Release knobs, 24 px.
- Tooltip while dragging: "Band 1 dynamic range −3.0 dB".

**Spectral mode**
- Turned on with the bars icon on the lip; the bottom bar shows "Spectral Medium".
- The curve becomes per-bin and jagged: the dynamic gain is applied per FFT bin, so resonances get
  ducked individually.
- The dynamics section shows a RESOLUTION slider (Low / Medium / High) instead of "Band".
- Engine work: §8, E1.

## 4. Compressor, Pro-C workflow (screen 4)

Board: `Compressor-2` (800 × 520).

**Display**
- Waveform history, default view (§0 note 4):
  - input = light 1 px strokes at 32 %;
  - output = filled accent waveform, 55 %→8 %, with a 1 px `#a9c6ff` edge.
- The threshold line is accent, dashed 6/5.
- Transfer curve: a glowing curve in a 330 px square on the left, with a 22 × 62 "KNEE" tab to fold
  it away.

**One quiet GR trace**
- A single red band hanging from the top:
  - fill `#ff5468`, 55 %→30 %;
  - edge `#ff8a97`, 1.4 px.
- No other red lines.
- Drawn with attack = instant and release = one-pole 0.08 per column, i.e. the meter ballistics.

**Meters, right column (92 px)**
- IN L/R (7 px bars), GR (9 px), OUT L/R, all on one baseline.
- **GR meter scale is 0–30 dB**, ticks every 5 dB.
- **The GR number rides on the GR needle**: a red pill with white 9.5 px mono text, top = needle −8 px.
- Peak values sit above IN and OUT.
- "30 dB" range chip at the display's top right.

**Panel** (glass, from 14 px in)
- Top row: listen-SC button; THRESHOLD and RATIO 60 px; DISPLAY tab + STYLE button (92 × 26);
  ATTACK and RELEASE 60 px; GAIN and DRY 40 px.
- Under it: KNEE and RANGE sliders, 108 px; toggles "Auto release" and "Auto gain".
- SIDE CHAIN tab centred under the panel.
- Bottom bar: MIDI Learn · Oversampling · Lookahead · Hold · In/Out.

## 5. Delay (Timeless workflow) + Chorus / Phaser motion (screen 5)

Boards: `Delay-2` (860 × 540), `Delay-Motion` (four frames + spec), `ChorusPhaser-Motion`.

**Delay layout**
- Echo field, 520 px, on the left; feedback-filter display on the right (two nodes, "Serial").
- Controls row:
  - DRIVE, LO-FI, DIFFUSE, DYNAMICS, PITCH (30 px knobs, each with a power toggle);
  - tap tempo and Sync;
  - DELAY knob (66 px) with L / R time chips and a link icon;
  - FEEDBACK (46) and CROSS (30);
  - WIDTH, MIX, OUT (36).
- Modulation row: Ducking, LFO, Random, Envelope tiles (92 × 70), then +. Drag a source dot onto a
  knob; the knob shows the depth as a second arc.

**Echo field**
- x = time since the onset, 0–2 s.
- y = stereo position, L / C / R lanes.
- Echo k of a tap sits at k × time. With ping-pong on, its side alternates.
- Radius = 3 + 7·fb^(k−1) px.
- Brightness = the measured output level of that side when the now line crosses it.
- Echoes not yet reached: 50 %, dashed travel paths.
- The tap orbs (L cyan `#45c9ff`, R orange `#ffa14a`) are draggable: x = time, y = pan.

**Motion**
- The now line sweeps at real time from the last onset.
- An onset comes from the analyzer tap, with a −30 dB threshold and 80 ms hold.
- It wraps after 2 s or at the next onset.
- When the line crosses an echo, a ripple grows 0 → 18 px over 160 ms (ease-out cubic) and fades to 0.
- At rest (1.5 s of silence) everything dims to 35 % over 600 ms and repainting stops.
- Repaint at 60/120 Hz only while audio or the transport runs.

**Chorus**
- Each voice is a dot at (current delay, pan).
- delay = base_v + depth·sin(phase + 2πv/N).
- 300 ms trail: 24 samples, alpha 0.35 → 0.
- Bypassed: the dots sit still at 40 % alpha.

**Phaser**
- The real magnitude response at the current LFO phase, redrawn each frame, over the post spectrum.
- An LFO strip shows the phase as a dot.

## 6. Tracks-area tools (screen 6)

Board: `Tools` (1400 × 1080). Icons are in `generators/icons2.py`: a 16 px grid, 1.5 px stroke,
round caps and joins.

**The 14 tools, with their in-menu keys:**

| Tool | Key | Tool | Key |
|---|---|---|---|
| Pointer | T | Mute | M |
| Pencil | P | Zoom | Z |
| Eraser | E | Fade | A |
| Text | X | Automation Select | U |
| Scissors | I | Automation Curve | W |
| Glue | J | Marquee | R |
| Solo | S | Flex | F |

**Cursors**
- The same glyph in white over a 3.6 px black halo, 22 px.
- The hotspot is listed in the generator. The dot on the sheet is a design aid only.

**Menus**
- Two menus: left-click tool and Cmd-click tool.
- Panel 260 px wide, radius 10, `rgba(24,30,42,.96)` + blur.
- Rows 24 px, radius 6. The checked row is solid accent with white text. Keys sit right-aligned in
  mono.

**Smart Tool zones on a hovered region** (audio, MIDI and step-sequencer regions all drawn):
- Hover outline 1.5 px white at 85 %.
- Fade: 22 × 22 upper corners, audio only. The fade is drawn as a dashed amber curve; Ctrl-drag
  bends it.
- Loop: right edge, upper half, 10 px.
- Trim: left and right edges, lower half, 9 px. A white 1.6 px bracket is shown.
- Move: lower half of the body, 10 % white wash.
- Marquee: upper half of the body, when Marquee is the Cmd tool. The step region keeps its cells
  clickable instead.

The colours on the sheet only label the zones. The app shows just the outline, the bracket and the
fade curve.

## 7. Quick Sampler, Auto Sampler (screen 7)

Boards: `QuickSampler-2` (950 × 548), `AutoSampler-Run` and `AutoSampler-Result` (1080 × 660).

**Quick Sampler** (matches QUICK-SAMPLER-PLAN parts 1–2)

32 px info strip:
- left: file name chip, "2.84 s · 44.1 kHz · stereo", the loop-mode pill;
- right: Reverse, Snap to zero (lit), Optimise….

Waveform (250 px):
- the played part is drawn bright (accent gradient); trimmed parts are dimmed by a 45 % black wash;
- START/END are white handles: a 2 px line plus a 12 × 14 foot, with their value bubble at the
  bottom;
- LOOP START/END are green `#5fe39a` handles with their bubbles at the top; the loop region is
  tinted 7 % and the crossfade is drawn as a dashed ramp;
- the playhead is white with a 3.5 px dot.

Panel sections:
- PITCH: root dropdown, "detected C3 −12 ct" + Apply, TUNE.
- FILTER: LP/HP/BP, on/off, CUTOFF, RESO, ENV (orange).
- AMP: GAIN, VEL.
- ENVELOPE: an ADSR drawing with draggable points and its values in mono.
- LOOP · FADES: XFADE, IN, OUT.

**Auto Sampler**

Display = the plan as a keyboard × velocity grid:
- one column per sampled note (interval 3 → 21 notes from C1 to C6);
- rows for velocity 127 / 96 / 64 / 32;
- keyboard strip under it, with sampled keys marked by a 4 px accent bar.

Cell states:
- captured: accent 16–38 % + its mini waveform;
- recording: orange fill and ring, 3 px glow, red dot;
- to do: dashed outline.

Plan line: "21 notes × 4 layers × 1 = 84 samples · ≈ 5 min 15 s".

Run panel:
- "Recording A3 · vel 32", 48 / 84;
- 8 px progress bar;
- elapsed and remaining time;
- input level bar;
- **Stop and keep 47** (a partial instrument stays usable) and Cancel.
- The setting controls dim to 55 % while running.

Result:
- "Juno Pad built · 84 zones · 79 looped · 312 MB";
- the note that one-shot zones are marked with a dot;
- Open in Sampler, Show in Finder, Sample again;
- hovering a cell plays it and shows a tooltip (note, velocity, length, loop points).

## 8. TrueMIDI dock (screen 8)

Board: `TrueMIDI-Dock` (main dock in the done state, plus four more states: engine not running,
recording, transcribing, failed).

- Strings and order are exactly those in `piano_roll.rs`.
- 260 px, 14 px padding, 14 px gaps.
- Health dot 7 px with a glow: OK green, or amber when the engine is down.
- Drop zone 64 px, dashed 1.5 px accent at 45 % over a 6 % accent fill (12 % while dragging).
- Record button; while recording it becomes solid red "Stop recording · 12 s".
- Progress bar 6 px.
- Done card: green 10 % fill with "done · BPM · key". Failed card: red 10 % fill + the reason.
- KEY/TEMPO/METER fields 24 px. Quantize slider. Two checkboxes (14 px, radius 4).
- Parts rows:
  - 4 px colour bar;
  - name;
  - "N notes · lo–hi" in mono;
  - Open (accent) and Split.
- In the editor toolbar, the TrueMIDI pill lights accent while the dock is open.

---

## 8a. Tactile controls and the pan stereo field (Traven's extra asks)

Board: `Tactile-Controls`.

**Knobs, faders and buttons get a 3D finish.** Every number is on the board and in
`gen4_tactile.py`.
- **Knob:**
  - recessed track;
  - glowing value arc;
  - machined body lit from the top-left;
  - 36 knurl lines;
  - edge highlight;
  - contact shadow;
  - white pointer with an accent tip.
- **Knob states:**
  - hover = accent ring;
  - drag = value bubble;
  - modulation = dashed violet arc.
- **Fader:**
  - side-lit groove filled in the track colour under the cap;
  - metal cap with a seam, grip lines and a colour line;
  - drop shadow.
- **Buttons:** bevelled. Lit buttons use the state colour with a glow.

This replaces the flat look in `fx_look::knob` and the mixer widgets. Cache knob bodies as textures
per size and palette; only the arc and the pointer redraw.

**Pan stereo field**

Right-click (or Ctrl-click) any pan knob to open a menu:
- Stereo field…
- Reset to centre
- Pan law
- Binaural pan
- Stereo pan (balance)

"Stereo field…" opens a 720 px popover with two views:
- **Scope:** goniometer + correlation meter (−1 … +1) + balance bar.
- **Spectrum × pan:** y = frequency, 20 Hz – 20 kHz log; x = stereo position. This track is drawn
  as a coloured cloud and the other tracks are ghosted at 15 %, so you can see where the instrument
  sits against the others. The dashed line is the pan position; drag in the view to pan.

The popover also has PAN and WIDTH knobs. Engine: ticket E10.

## 8c. Settings window, one-to-one with Logic

Board: `Settings` (Audio › Devices, Audio › General, Recording, General).

**Tabs** follow Logic's Settings window:
- General, Audio, Recording, MIDI, Display, Score, Movie, Automation, Control Surfaces, My Info,
  Advanced.
- Audio sub-tabs: Devices, General, Editing, I/O Assignments, Sample Editor, MP3, Reset.

**Audio › Devices**
- output and input device;
- I/O buffer size, with the resulting latency shown next to it;
- recording delay;
- 24-bit recording;
- software monitoring;
- monitoring options;
- processing threads;
- process buffer range;
- multithreading;
- summing;
- low latency mode.

**Audio › General**
- track mute/solo;
- sample accurate automation;
- plug-in latency compensation;
- low-latency limit;
- crossfades;
- scrub;
- analysis.

**Recording**
- file type and path;
- overlapping recordings (audio and MIDI, cycle on and off);
- take colours;
- count-in;
- click.

**Pro Wave-only items**
- the "Analyzer FFT resolution" row, which states that every display spans 20 Hz – 20 kHz;
- Theme (Dark / Light / Night);
- "Colour mixer strips by track colour" (General).

Every option must be wired to real behaviour or disabled with a hover reason; no dead controls.
Each needs its 16 translations.

## 8b. Engine and app capabilities the designs need (make tickets)

| # | Capability | Needed by | Notes |
|---|---|---|---|
| E0 | **Analyzer full range 20 Hz–20 kHz** (bug) | EQ, Compressor, Filter, every analyzer | Traven sees only ~30–60 Hz. Check the FFT bin → frequency mapping uses the real sample rate and N, and the x mapping is log over 20–20k across the display width. Test: a 1 kHz sine and a 10 kHz sine land at their log x ±1 px. |
| E1 | **EQ spectral dynamics** (Pro-Q 4-style spectral mode) | `EQ-4-Spectral` | Per band, gain is applied per FFT bin (STFT, overlap-add, low/medium/high resolution, e.g. 1024/2048/4096) inside the band's range, driven by per-bin level against the band threshold. Publish the per-bin gain for the display. Needs latency reporting. Traven asked for this by name. |
| E2 | EQ dynamic band: auto threshold, range, attack/release, side-chain source per band | `EQ-3-Dynamic` | Publish static gain and current gain per band per block. |
| E3 | Compressor: publish input/output peak per block and the GR history (wait-free ring) | `Compressor-2` | Needed for the waveform view and the single GR band. |
| E4 | Delay: publish smoothed L/R time, feedback, ping-pong, per-side output level, onset events | `Delay-2`, `Delay-Motion` | Onset from the analyzer tap. |
| E5 | Chorus/Phaser: publish LFO phase, rate, depth, voices/stages, per-voice delay offset and pan | `ChorusPhaser-Motion` | |
| E6 | Quick Sampler: filter stage, reverse, fades, loop crossfade, zero-crossing snap, normalise, root detect, playhead position | `QuickSampler-2` | Already listed in QUICK-SAMPLER-PLAN. |
| E7 | Auto Sampler: per-zone progress events, partial-stop that still builds, hover preview | `AutoSampler-*` | Brief `autosampler.md` items 3–4. |
| E8 | Mixer: per-strip GR value for the GR mini bar; track colour on the strip model | Main boards | |
| E9 | Settings: palette (Dark/Light/Black) + "Colour strips by track" | Main boards | Persist per user. |
| E10 | Per-track stereo analysis for the pan popover: L/R correlation, balance, a goniometer point stream, and a per-band (1/3-oct) mid/side → pan-position estimate for every track | `Tactile-Controls` | Wait-free, decimated; only computed while the popover is open. |
| E11 | Settings wiring: every Audio/Recording/General option in the `Settings` board | `Settings` | Wire it or disable it with a hover reason. |

## 9. FabFilter bundle → Pro Wave stock (next design round)

Traven wants the whole bundle one-to-one, in our drawing. The reference photos are in the handoff
folder. Mapping:

| Reference | Pro Wave plug-in |
|---|---|
| Pro-Q 4 | Channel EQ (this round) |
| Pro-C 2 | Compressor (this round) |
| Timeless 3 | Tape Delay (this round) |
| Pro-L 2 | Limiter — 🟡 `Limiter-2`: waveform history with GR band from the top, ceiling line, GR / true-peak / LUFS meters; panel GAIN (58), STYLE, LOOKAHEAD, ATTACK, RELEASE, CHANNEL LINKING transients/release, OUTPUT (ceiling, amber); bottom bar True peak, Oversampling, Dither, DC, 1:1, Audition, Int/Short LUFS |
| Pro-G | Noise Gate — 🟡 `NoiseGate-2`: waveform history, closed spans dimmed, green open-lane under it, transfer curve square on the left; THRESHOLD, RATIO, RANGE, STYLE, ATTACK, HOLD, RELEASE, KNEE/LOOKAHEAD sliders, Advanced, Side chain |
| Pro-MB | Multipressor — 🟡 `Multipressor-2`: bands as tinted regions over the spectrum (20 Hz–20 kHz), crossover handles, node per band (y = threshold), per-band GR bar hanging from the top, S/M per band, click empty space to add a band; panel for the selected band: power, Compress/Expand, THRESHOLD, RANGE, ATTACK, RELEASE, RATIO/KNEE/LOOKAHEAD sliders, OUTPUT, Advanced, Side chain |
| Pro-DS | DeEsser — 🟡 `DeEsser-2`: waveform history with removed sibilance drawn red, detection-band strip 2–20 kHz with two handles; THRESHOLD/RANGE (red), MODE Single vocal/Allround, Wide/Split band, STEREO LINK, LOOKAHEAD, Audition, Side chain |
| Pro-R 2 | Reverb — 🟡 `Reverb-2`: knob row PREDELAY, CHARACTER, THICKNESS, DISTANCE, SPACE (big), BRIGHTNESS, WIDTH, DUCKING+Gate, MIX; display with decay-rate EQ (blue) and post EQ (orange) over the live spectrum, piano strip under it |
| Saturn 2 | Saturation — 🟡 `Saturation-2`: bands as tinted regions over the spectrum with crossover handles; node y = drive; style name on each band; panel: power, style menu, DRIVE (big), MIX, FEEDBACK+FREQ, DYNAMICS, TONE (4 faders), LEVEL, + Modulation, Solo band; bottom Linear phase, High quality |
| Volcano 3 | Filter — 🟡 `Filter-2`: response curve over the spectrum, cutoff node, LFO sweep range as a violet bar; filters 1–4 + Serial/Parallel routing; panel: type, style, FREQUENCY (big, with mod ring), PEAK, slope 12/24/48, DRIVE, PAN, LEVEL, + Modulation, Envelope follower |
| Simplon | Simple Filter — 🟡 `SimpleFilter-2`: two filters (HP + LP by default), Serial/Parallel, Gentle, slope 12/24, FREQ/PEAK per filter |
| Micro | Micro Filter — 🟡 `MicroFilter-2`: one resonant filter: LEVEL, FREQUENCY, PEAK, SPEED/RESPONSE of its envelope follower |
| Twin 3 | Poly Synth (name approved by Traven 2026-11-22) — 🟡 `PolySynth-2`: OSC 1–3 cards (waveform, shape, OCT, DETUNE, LEVEL), FILTER card with response graph + type/CUTOFF/RESO/ENV/KEY, XY pad (cutoff × resonance), AMP and FILTER envelopes with draggable points, LFO, EFFECTS (drive, chorus, phaser, delay, reverb, comp), VOICE (Poly/Mono/Legato, glide, unison), ARP, keyboard |
| One | Simple Synth (name approved by Traven 2026-11-22) — 🟡 `SimpleSynth-2`: OSCILLATOR (shape, OCT, SUB, NOISE), FILTER (CUTOFF big, RESO, ENV), AMP ADSR, LFO (rate, → pitch, → cutoff), OUTPUT (Poly/Mono, glide, volume), keyboard |

**Status:** all effects 🟡 designed (Limiter, Multipressor, Noise Gate, DeEsser, Reverb, Saturation, Filter, Simple Filter, Micro Filter); both synths 🟡 designed. The whole bundle is now drawn. (boards above). The rest 🔴 not designed yet; the v3 boards from round 1 stand until then.

## 10. Analog set and Logic import mapping (faceplates 🟡 designed; importer 🔴)

Board: `Analog-Faceplates` (eight units — 🟡 sent to Traven for approval 2026-11-22, our drawings in the hardware's control layout; PRO WAVE wordmark, generic rack ears/VU/switches).

Logic projects must load into Pro Wave with matching plug-ins:

| Logic setting | Pro Wave model | Hardware it follows |
|---|---|---|
| Compressor · Vintage FET | FET 76 | 1176 |
| Compressor · Vintage Opto | Opto 2A | LA-2A |
| Compressor · Vintage VCA | Bus VCA | SSL bus |
| Compressor · Classic VCA | Classic VCA | dbx 160 |
| Compressor · Studio VCA / Studio FET / Platinum Digital | the stock Compressor's circuit menu | — |
| Vintage Console EQ | Console 73 | Neve 1073 |
| Vintage Graphic EQ | Graphic 560 | API 560 |
| Vintage Tube EQ | Tube EQP (+ Tube MEQ for the lower section) | Pultec EQP-1A + MEQ-5 |

**Every Logic control is on every unit (Traven, 22 Nov: "map one to one").** Under each faceplate
sits a fold-down **Advanced drawer** (shown open on the board) that carries the complete control set
of the Logic plug-in the unit loads from, in the same hardware style:
- Compressor units: Input, Threshold, Ratio, Knee, Attack, Release, Auto release, Make Up,
  Auto Gain Off/0/−12, Limiter on + threshold, Distortion Off/Soft/Hard/Clip, Mix, Output; side chain
  Detect Max/Sum, Filter Off/Listen/On, Mode LP/BP/HP/ParEQ/HS, Freq, Q, Gain, Source Int/Ext.
  Classic VCA greys Knee/Attack/Release exactly as Logic hides them.
- EQ units: every band on/off and shape button, Graphic Tune, EQP/MEQ In, and the shared Output
  stage Drive, Output Model Silky/Punchy/Smooth, Phase Natural/Linear, Volume.
Traven 22 Nov: the drawer is approved **for now**; a simpler built-in presentation comes in a later design pass, so keep it a separate, swappable view. The faceplate controls and the drawer drive the same parameters, so an imported Logic setting
shows on both and round-trips exactly. Parameter IDs follow `ANALOG-LOGIC-CONVERSION.md`.

**Controls per unit** (all wired; ranges follow the hardware and Logic's matching circuit):

| Unit | Controls |
|---|---|
| FET 76 | Input, Output (0–10 scale, gain in dB in the hover); Attack 1–7 (≈20 µs … 800 µs, 7 = fastest as on the hardware); Release 1–7 (≈50 ms … 1.1 s); Ratio 4/8/12/20 + all-buttons; Meter GR/+8/+4/Off; VU. |
| Opto 2A | Gain 0–100, Peak Reduction 0–100, Compress/Limit, Meter Gain Red./+10/+4, R37 (HF emphasis of the side chain), VU. |
| Bus VCA | Threshold −20…+20, Ratio 2/4/10, Attack .1/.3/1/3/10/30 ms, Release .1/.3/.6/1.2 s/Auto, Make-up 0…+15 dB, In, SC HPF, needle GR meter. |
| Classic VCA | Threshold, Compression 1:1…∞:1, Output gain ±20 dB, below/above-threshold LED ladder, meter In/Out/GR, OverEasy (soft knee), Stereo link. |
| Console 73 | Mic/Line gain (−80…+80 in 5 dB steps, red), Output trim, High 12 kHz shelf ±16 dB, Mid freq .36/.7/1.6/3.2/4.8/7.2 kHz with gain (inner), Low 35/60/110/220 Hz with gain (inner), High pass Off/50/80/160/300 Hz, EQ in, Phase, 48 V (inactive in software, hover says so). |
| Graphic 560 | Ten sliders 31 Hz … 16 kHz, ±12 dB, proportional-Q, In. |
| Tube MEQ | IN; LOW PEAK 0.2/0.3/0.5/0.7/1.0 kHz + PEAK 0–10; DIP 0.2 … 7 kHz + DIP 0–10; HIGH PEAK 1.5/2/3/4/5 kHz + PEAK 0–10 (Logic Vintage Tube EQ lower section). |
| Tube EQP | Low freq 20/30/60/100 Hz with Boost and Atten 0–10 (both at once = the famous shelf trick), High boost freq 3/4/5/8/10/12/16 kHz, Boost 0–10, Bandwidth sharp…broad, High atten 0–10 at 5/10/20 kHz. |

The importer (`prowave-logicx-import`) reads the Logic plug-in's model/circuit and its parameters
and creates the matching unit above with converted values. A conversion table per unit (Logic
parameter → our parameter, with value curves) is the first ticket for `dynamics` and `eq`; null
tests against Logic bounces at −60 dB as AGENTS.md asks.

Size and look (photoreal pass 2, 22 Nov — FET 76: chrome knobs on black dial plates, vertical RATIO and METER button columns, jewel lamp, PEAK LIMITER plate; Opto 2A: maroon serif script name with double swoosh rule and maroon legends on brushed silver; Tube EQP/MEQ: hammertone blue-grey, chrome serif name plate, black skirted knobs with cream legends, jewel lamp): faceplate 1180 px wide (S/M/L/XL scale it); finish per unit: brushed black (FET 76), brushed silver (Opto 2A, Classic VCA), grained paint (Bus VCA, Graphic 560), hammertone (Console 73, Tube EQP, Tube MEQ) — render the texture once per size into a cached texture; folded rack ears 46 px with phillips screws in oval slots; 1 px top highlight, 2 px bottom shadow, edge vignette; silkscreen text with a 0.8 px offset shadow; VU with metal bezel, warm backlight and glass reflection; chrome toggles on hex nuts; knobs with skirt knurl, metal centre cap and a specular highlight, knobs with
skirts (40 knurls) or pointer-shaped selector knobs, VU = cream face, red zone from +0, needle with
glass highlight. All drawable in egui; cache the panel as a texture.

Faceplates are our own drawings in the hardware's layout. Layout reference photos of Traven's installed emulations (noshige2A/76/73/3609, Kardeaa 76, RiverFlux RF-EQ1-A, bx_console SSL 4000 E) are in `~/Downloads/handoff/reference-analog/` — look-only, not in the repo. **Conversion tables: `claude/ANALOG-LOGIC-CONVERSION.md`** (rows marked ? get checked against Logic's own plug-ins).
