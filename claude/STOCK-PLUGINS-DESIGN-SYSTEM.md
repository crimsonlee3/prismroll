# Pro Wave stock plug-ins: design system (Step 1, draft for approval)

Status: 🟡 **draft v2, waiting for Traven's approval** (v1 look replaced after his feedback). Nothing below is built yet. The look is shown in the
mockups (Design canvas "Pro Wave plug-ins: new look"); this file is the written rulebook that
DeepSeek and Claude build from.

Inputs: FabFilter's public online manuals (Pro-Q 4, Pro-C 2/3, Pro-L 2, Pro-MB, Pro-R 2, Twin 3,
Micro), public reviews, and the Step 0 report (`STOCK-PLUGINS-STEP0-REPORT.md`). Installed on
Traven's Mac (names only, read from the plug-in folder): Pro-Q 4/3/2, Pro-C 2, Pro-L 2/1, Pro-G,
Pro-MB, Pro-DS, Pro-R 2/1, Saturn 2/1, Timeless 3/2, Volcano 3/2, Twin 3/2, One, Simplon, Micro.

## 0. IP boundary (non-negotiable)

- We copy **feel, layout ideas, workflow and capabilities**: how a band is added, which modifier
  does what, what the analyzer offers. Behaviour is not protected; artwork and code are.
- We never open, unpack or disassemble FabFilter binaries, and never take images, shaders, fonts,
  presets or code from them. Measurements are black box only: audio in, audio out, screenshots of
  the running UI for reference, the public manual.
- No FabFilter names, logos or wordmarks anywhere in our UI, code, docs shown to users, or presets.
  In code and internal docs we may say "Pro-Q class" to describe a target; the shipped UI never does.
- All artwork is drawn by our own code (egui shapes on wgpu/Metal). Fonts are OFL-licensed and
  bundled: **Inter** (UI) and **JetBrains Mono** (numbers). Our own wordmark: "PRO WAVE" plus the
  plug-in's own name.
- Where our look gets close, we differ on purpose: our accent is Pro Wave blue (not yellow), our
  knobs are a lit cap inside a glowing outer arc with a short line indicator, our window has a
  single translucent top bar carrying the name and presets, and our band nodes are glowing orbs.

## 1. Principles

1. **The display is the plug-in.** One large interactive display does the work; knobs are for
   precision, not for the main job.
2. **Nothing jumps.** Every visual change is either instant (direct manipulation) or animated at the
   display's refresh rate (60/120 Hz). No stepped meters, no popping panels.
3. **Same hands everywhere.** Every control in every plug-in obeys the same mouse and keyboard
   rules (section 4), so learning one teaches all.
4. **Show the sound.** Wherever audio is changed, the window shows the before and after: spectrum,
   level history, gain reduction, decay.
5. **Quiet until touched.** Labels and grids are low contrast; hover brings things forward with a
   glow; the selected thing is the brightest thing on screen.

## 2. Tokens

### 2.1 Colour (dark theme; the only theme at first)

| Token | Hex | Use |
|---|---|---|
| `bg.top` → `bg.bottom` | `#222a38` → `#131821` | window background gradient |
| `bar` | `#151a23` | top and bottom bars |
| `display.top` → `display.bottom` | `#0e131b` → `#080b10` | the big display |
| `grid` / `grid.strong` | `#1b2330` / `#2a3547` | grid lines; 0 dB and decade lines |
| `edge` | `#2c3647` | panel and control outlines |
| `text` / `label` / `faint` | `#e3eaf4` / `#8c9ab0` / `#566377` | values / names / disabled and scale numbers |
| `accent` | `#4f8cff` (glow `#2f6fd8`, Pro Wave blue) | master curve glow, focus ring, selected tab, toggles on |
| `curve` | `#f2f6ff` | the summed EQ curve, output spectrum line |
| `level` | `#5b6e8c` | input level history / pre spectrum fill |
| `reduction` | `#ff4d5e` | gain reduction everywhere |
| `warn` / `clip` | `#ffb020` / `#ff3b3b` | near clip / clip |
| `ok` | `#5ce08a` | true-peak OK, loudness on target |
| `band.1…6` (repeat) | `#ff5e7e #ff9f43 #f4d53c #5ce08a #3cc8ff #a782ff` | EQ bands, multiband bands, filter units |

Alpha rules: fills under curves 18–28 %, hover glow 35 %, disabled 40 %.

### 2.2 Type

- Inter: 11 px labels (`label`, caps off, +2 % tracking), 12 px controls, 13 px values, 15 px plug-in
  name (semibold). JetBrains Mono: numbers that change (read-outs, meters, scales), 11–12 px,
  tabular figures so digits don't wobble.
- All sizes scale with the window size and the user's scaling setting (section 6).

### 2.3 Spacing, radius, strokes

- 4 px grid. Panel padding 12 px; control gap 8 px; bar height 32 px (top) and 28 px (bottom).
- Radius: panels 8 px, buttons 5 px, segmented controls 5 px, floating panel 10 px.
- Strokes: grid 1 px, curves 2 px (selected band 2.5 px), master curve 2.5 px + 6 px glow at 30 %.

### 2.4 Motion (all frame-rate independent: values move by time, not by frame)

| What | Timing |
|---|---|
| hover glow in / out | 90 ms / 160 ms, ease-out |
| floating panel appear / move to new band | 140 ms slide + fade / 120 ms glide |
| dropdown / menu open | 110 ms, scale 0.97 → 1 + fade |
| window size change | instant (host resizes); content re-lays out the same frame |
| analyzer | see 3.2 (release set by Speed) |
| peak meters | instant attack; release 20 dB/s; peak hold 1.5 s then fall |
| GR meter | follows the engine's GR exactly (no extra smoothing) |
| level history | scrolls continuously, sub-pixel, at a fixed time per screen (3 / 6 / 12 s choices) |
| loudness numbers | refresh 10×/s (momentary 400 ms window, short-term 3 s) |

Rule: repaint only while something moves (hover animation, audio playing, drag). Idle windows cost
nothing.

### 2.5 Surfaces (v2, after Traven's "more modern, more high quality" note)
- **The display is the whole window.** Top bar (44 px) and bottom bar (34 px) are translucent and
  sit over it; everything else floats on it.
- **Glass panels** for every floating thing (band panel, knob rows, meters, knee, loudness):
  fill `rgba(19,25,35,0.66)`, 16 px background blur, 1 px `rgba(255,255,255,0.08)` edge, 1 px
  inner top highlight, soft drop shadow, radius 14–16 px. In egui this needs one blur pass on wgpu
  (draw the display to a texture, blur it under each panel's rect, then draw the panel): a small
  custom paint callback, done once in the shared library.
- **Light**: curves get a two-layer bloom (wide soft + narrow) under a crisp 2.4 px core; spectra
  and band fills use vertical gradients (strong near the curve, fading to nothing); a faint blue
  radial glow at the top of the window; a soft vignette at the edges.
- **Knobs**: dark radial-gradient cap with a top-left highlight and a cast shadow, thin track,
  value arc with glow, 2.4 px light indicator line. Sizes 38 / 46 / 56 / 60 px.
- **Band nodes**: orbs (white-hot centre into the band colour) with a halo; selected adds a ring.
- Controls are borderless (soft fill, accent fill + inner ring when on); segmented controls sit in
  a sunken track with a lit, glowing pill for the chosen item.

## 3. Components (one shared library, `fx_look.rs` + friends; GPU-drawn through egui/wgpu → Metal)

### 3.1 Big display
Fills the window above the controls. Frequency axis 10 Hz–30 kHz (log), gain axis set by a range
button (±3 / 6 / 12 / 30 dB for EQ; 9–90 dB for dynamics). Drag the frequency scale up/down to zoom
around that point, sideways to pan, double-click it to reset. Range auto-expands while a node is
dragged past it.

### 3.2 Analyzer
- Sources: **Pre** (filled, `level`), **Post** (2 px `curve` line, no fill), **SC/External** (1.5 px
  red outline). Each can be on or off.
- FFT size: Low 1024 / Medium 2048 / High 4096 / Max 8192 (higher = finer lows, slower update).
- Range 60 / 90 (default) / 120 dB. Tilt 0, 1.5, 3, **4.5 (default)**, 6 dB/oct around 1 kHz.
- Speed (release): Very fast / Fast / **Medium** / Slow / Very slow.
- Freeze: holds the maximum; a blue line on the Analyzer button shows it is on; press-and-hold
  freezes only while held.
- Peak hold line (our addition): a faint line at the recent max per bin, falls after 2 s.
- Spectrum grab: hover still over the post spectrum for 1.5 s → bands dim, drag a peak to make a band.
- Collisions (when an external spectrum is chosen): red glow where both are loud.
- Needs from the engine: an audio→GUI tap (blocker #1).

### 3.3 Nodes (EQ bands, multiband crossovers, filter units)
- A ring 11 px across in the band colour; selected = filled ring + soft glow + its curve drawn
  brighter with its fill.
- Hover anywhere on the display: a faint preview of the band a click would make (bell in the middle,
  shelf near the left/right edge, cut at the far edges, notch near the bottom).
- Click empty display: add the previewed band (if a band is selected, a click deselects instead;
  double-click or Cmd-click always adds). Option-click adds a dynamic band.
- Drag: frequency + gain. Wheel over a selected band or while dragging: Q (on cuts: slope steps;
  Shift for fractions). Shift = fine. Option-drag = lock to the first axis moved. Cmd-drag vertical
  = Q. Option-click node = bypass. Double-click node = type freq/gain/Q (Tab moves). Right-click =
  band menu (shape, slope, stereo place, copy, paste, delete). Backspace/Delete deletes the selection.
- Multi-select: drag a box on the background; Cmd-click adds; Shift-click adds a range. Dragging
  moves all, gains scale together.
- Value labels follow the node (freq, gain, Q), and can themselves be dragged or wheeled.

### 3.4 Floating parameter panel
Appears under the selected node(s), at the bottom of the display, glides to follow selection.
Contents (EQ): bypass, shape, slope, Freq / Gain / Q knobs, dynamic range ring, prev/next band with
the band number, stereo placement (Stereo / L / R / M / S), split, delete. Dynamics plug-ins reuse
it for the selected band or the side-chain filter.

### 3.5 Controls
- **Knob**: flat face, 270° track arc, value arc from minimum (or from centre for bipolar), arc
  glows on hover. Drag up/down, speed-sensitive; Shift = fine; wheel; double-click = type a value;
  Cmd-click (or Option-click, Logic habit) = default. Hover shows name and value in a bubble.
  Type-in accepts `2k`, `A4`, `C#2+13`, `50%`, `2x` (gain ×2 = +6 dB), `-3`.
- **Linked knobs** (e.g. in/out gain): Option-drag one moves the other opposite.
- **Slider** (vertical/horizontal): same rules; click on the track jumps only with Cmd held.
- **Toggle**: pill, `accent` when on, 90 ms slide.
- **Segmented control**: for styles/modes (e.g. compressor Style); the lit item is `accent`.
- **Dropdown**: our own menu, Inter 12 px, keyboard-navigable, type-to-search when > 12 items.
- Every control: automation dot (blue = automated, as today), MIDI-learn highlight when learning,
  help text in Help mode.

### 3.6 Top bar (same in every plug-in)
Left → right: plug-in name (wordmark), **preset field** (click = browser with search, favourites
star, categories, recent; ‹ › step through presets), undo / redo (with a history list on long
press), **A/B** (and **C/D** in the menu) with Copy A→B, help mode (?), settings (gear: scaling,
default size, "accessible colours").

### 3.7 Bottom bar (same in every plug-in; items hide when they don't apply)
MIDI learn · processing mode / latency read-out (Zero latency / Natural / Linear + resolution) ·
oversampling (Off / 2× / 4× / 8×) · channel mode (Stereo / L / R / Mid / Side) · Analyzer button
(opens 3.2 settings on hover) · Auto gain · In gain · Out gain · Mix (wet/dry) · Bypass ·
size button (S / M / L / XL / Full screen).

### 3.8 Meters
- Level meters: peak bar + RMS/loudness bar inside, peak-hold tick, numeric max on top (click to
  reset), scales −60…0 dB with linear precision near 0, or K-12/14/20, or Loudness.
- GR meter: red, grows downward from 0.
- Loudness panel (limiter, and optional elsewhere): momentary, short-term, integrated, LRA, true
  peak, target (−14 streaming, −16, −23 EBU, custom), reset.
- Level history (dynamics): input (light, filled), output (darker filled), GR (red line from the
  top), loudness (thin line), peaks labelled.

## 4. One set of mouse and keyboard rules (all plug-ins)

| Action | Rule |
|---|---|
| Adjust | drag up/down (speed-sensitive) or wheel |
| Fine | hold Shift |
| Default | double-click is type-in; **Cmd-click or Option-click resets** |
| Type a value | double-click; Enter accepts, Esc cancels, Tab next field |
| Axis lock (nodes) | Option-drag |
| Add band | click / double-click / Cmd-click empty display; Option-click = dynamic |
| Select many | box drag, Cmd-click, Shift-click |
| Delete | Backspace/Delete, or the × in the panel |
| Undo / redo | Cmd-Z / Shift-Cmd-Z inside the plug-in window (plug-in history, not the project's) |
| Compare | A/B button; Cmd-C / Cmd-V in the preset menu copy the whole state |
| Full screen | size button; Esc leaves |

Drag speed values to be measured on the Mac against a reference (section 7) and written back here.

## 5. Per plug-in layouts

| Ours | Display | Panel / controls | Extras |
|---|---|---|---|
| **Channel EQ** (merges Multi-Band EQ) | full EQ display, up to 24 bands, analyzer | floating band panel | shapes: bell, low/high shelf, low/high cut, notch, band pass, tilt shelf, flat tilt, all pass; slopes 6–96 dB/oct (+ brickwall on cuts); dynamic bands; M/S/L/R per band; Zero / Natural / Linear phase; piano strip on the frequency axis; EQ match later |
| **Compressor** | level history + knee display (left), in/GR/out meters (right) | knob row: Threshold, Ratio, Knee, Range, Attack, Release, Lookahead, Hold, Mix, Gain | Styles (our names: Clean, Classic, Opto, Vocal, Master, Bus, Punch, Pump); side-chain drawer with its own small EQ display + SC analyzer; stereo link; auto gain; auto release |
| **Limiter** | level history (in, out, GR, loudness line) with peak GR labels | Gain slider (big, left), Output, Attack, Release, Lookahead, Channel link | styles (Transparent, Punchy, Dynamic, Allround, Aggressive, Modern, Safe, Bus); true peak limiting; loudness panel; dither; display modes (Fast/Slow/Infinite) |
| **Noise Gate** | level history with threshold + GR | Threshold, Ratio, Range, Attack, Hold, Release, Lookahead | modes Gate / Expander / Ducker; side-chain drawer |
| **Multi-Band Compressor** | EQ-style display: bands as coloured regions with crossovers you drag; per-band GR drawn as moving curves | floating band panel (the compressor knobs for the selected band) | up to 6 bands; dynamic phase / linear phase crossovers; expand mode; solo/bypass per band |
| **De-esser** (new) | level history of the detection band + GR | Threshold, Range, Freq band (drag in display), Lookahead, Stereo link | Single vocal / Allround modes; listen to the trigger |
| **Space Designer** (Pro-R feel) | decay display (decay time by frequency, editable curve), post EQ display | Space, Decay, Distance, Brightness, Character, Stereo width, Mix | keeps its IR loading; Predelay sync |
| **Overdrive / Saturation** (+ Amp Designer stays) | multiband display (bands like Multi-Band) with drive per band | Drive, Style, Tone, Dynamics, Feedback, Mix per band | styles (Tube, Tape, Transistor, Amp, Fuzz, Warm); modulation slots later |
| **Tape Delay** (Timeless feel) | two delay lines shown as taps on a time axis, filter display below | Time L/R (sync), Feedback, Cross, Width, Filter, Wow/Flutter, Drive, Mix | tempo sync, ping-pong, modulation sources later |
| **Filter** (Volcano feel) | up to 4 filter units as nodes on one display | per unit: type, slope, cutoff, resonance, drive, pan | routing (serial/parallel), envelope follower and LFO later |
| **Pult EQ, Chorus, Phaser, samplers, Drum Machine, E-Piano, SoundFont** | family style: same bars, knobs, colours; a small display where it tells you something (Chorus/Phaser: LFO + spectrum; Pult: curve) | | |
| **Synth** (Twin feel; no window today) | oscillator + filter display, envelope editor, mod matrix with drag-and-drop slots | | later phase |

## 6. Window sizes and scaling
Sizes S / M / L / XL plus Full screen; the chosen size becomes the default for new instances of
that plug-in. Scaling 75 / 100 / 125 / 150 / 175 / 200 % on top of the system's Retina scale;
remembered separately for normal and full screen. Base sizes (logical pixels at 100 %):

| | S | M (default) | L | XL |
|---|---|---|---|---|
| EQ / Multi-Band / Filter / Saturation | 720×420 | 900×520 | 1140×660 | 1440×840 |
| Compressor / Gate / De-esser / Limiter | 640×400 | 780×480 | 980×600 | 1240×760 |
| Reverb / Delay | 720×440 | 880×540 | 1100×680 | 1400×860 |

Everything is vector-drawn, so it is sharp on Retina at every size.

## 7. Black-box measurements still to take on the Mac (🔴 not done yet)
Done before each plug-in is built, against the reference plug-in loaded in a host (Pro Wave or a
copy of a Logic project, never "soulrise", never while another session uses Logic):
1. **Analyzer**: sine sweeps and pink noise → update rate per FFT size, release per Speed, how tilt
   is applied; screen captures at 120 Hz to time the ballistics.
2. **Filter shapes**: null-test our curve against the reference with an impulse per shape and slope
   (bell, shelves at Q 0.7/1/4, cuts at 12/24/48/96, brickwall).
3. **Knob feel**: pixels per full turn at slow/fast drag, Shift ratio, wheel step size.
4. **Animations**: panel and hover timings from a screen recording.
5. **Dynamics**: attack/release curves per style (step tones), knee shape, GR meter ballistics.
6. **Limiter**: true peak overshoot, loudness numbers against a reference file.

## 8. What needs approval
1. The look (mockups): colours, knob, bars, layouts per plug-in.
2. Names of styles and the fonts (Inter + JetBrains Mono).
3. The rule set in section 4 (especially Cmd-click **and** Option-click both reset).
4. The order: foundations → EQ → Compressor/Limiter/Gate → Multi-Band/Filter/Saturation/Delay →
   Space Designer/De-esser/Chorus/Phaser → instruments; then the blockers in the Step 0 report
   (Traven: approve the plug-ins and GUI first, then fix the blockers).
