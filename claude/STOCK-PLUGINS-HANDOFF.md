# Pro Wave stock plug-ins: handoff to DeepSeek (approved layouts)

From Claude, 2026-11-21. Repo `crimsonlee3/prismroll`, branch `pro-wave`.

**Status:** 🟢 Traven **approved the layouts** on 2026-11-21 ("I do approve pretty much the layouts for
right now. If we need to go back and do designing again, we'll do it later.")
Everything to build is 🔴 not started. Nothing below is built yet.

**Read these first, in this order:**
1. This file: what to build, in what order, with every parameter.
2. `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md`: the look and the rules (tokens, glass panels, knobs,
   mouse and keyboard rules, motion, window sizes, IP boundary).
3. `claude/STOCK-PLUGINS-STEP0-REPORT.md`: how the code works today and where.
4. The mockups: `claude/plugin-design/png/*.png` (pictures) and `claude/plugin-design/*.dc.html`
   (source; regenerate with `python3 claude/plugin-design/generate_mockups.py <dir>`). The same
   mockups are on Traven's Design canvas "Pro Wave plug-ins: new look".
5. `claude/plugin-design/fx_look_draft.rs`: an early egui draft of knob/gradient/segmented helpers.
   Its palette is v1; update it to the v2/v3 tokens in the design system before using it.

---

## 0. Scope

**In scope (designed and approved):**

| # | Plug-in (as shown to the user) | `FxKind` today | Mockup |
|---|---|---|---|
| 1 | Shared component library (every plug-in uses it) | — | `Components.png` |
| 2 | **Channel EQ** (absorbs Multi-Band EQ) | `ChannelEq` (+ `MultiEq`) | `Main.png` |
| 3 | **Compressor** | `Compressor` | `Compressor.png`, `CompressorAdvanced.png` |
| 4 | **Limiter** | `Limiter` | `Limiter.png` |
| 5 | **Noise Gate** | `Gate` | `Gate.png` |
| 6 | **De-esser** (new effect) | new `DeEsser` | `DeEsser.png` |
| 7 | **Multi-Band Compressor** | `MultiComp` | `MultiBand.png` |
| 8 | **Filter** | `Filter` | `Filter.png` |
| 9 | **Saturation** (was Overdrive) | `Overdrive` | `Saturation.png` |
| 10 | **Tape Delay** | `Delay` | `Delay.png` |
| 11 | **Space Designer** (re-skin, keep convolution) | `Reverb` | `Reverb.png` |

**Out of scope for now (Traven: later):** Pult EQ, Chorus, Phaser, Amp Designer, all instruments
(Synth window, samplers, Drum Machine, E-Piano, SoundFont), MIDI FX, and the other Logic stock
plug-ins listed in the design system §5.2.

**Compatibility rules:**
- Keep every `FxKind` variant and its saved name, so old projects open.
- The name shown to the user may change: `Overdrive` shows as "Saturation", `Reverb` shows as
  "Space Designer".
- `MultiEq` inserts open as the new Channel EQ, with their 6 bands converted on load.
- Every existing parameter keeps its meaning and its automation (see §1.2 for the IDs).

## 1. Traven's rules (always)

1. **Never claim it works until Traven has seen or heard it.** Report 🟡 "built, not confirmed".
2. Status colours: 🟢 confirmed by Traven, 🟡 built not confirmed, 🔵 in progress, 🔴 not started.
3. **Every fix gets a test and a line in LESSONS** (the `## Lessons` section in `HANDOFF.md`).
4. **Every on-screen `tr("…")` string needs all 16 locale files.** The i18n test fails otherwise.
5. Work on copies of his projects. Never touch the Logic project "soulrise". Deletions only with
   his OK (old builds are fine). Never send builds outside the company without his OK.
6. Keep `HANDOFF.md` current (newest status at the top of "Status").
7. **IP boundary (non-negotiable):**
   - Copy the feel, the workflow and the capabilities. Never open, unpack or disassemble FabFilter
     binaries.
   - Take no images, shaders, fonts, presets or code from them.
   - Use no FabFilter names, logos or wordmarks in the UI, code, presets or user-facing docs.
     Internal docs may say "Pro-Q class".
   - Fonts: Inter + JetBrains Mono (OFL), bundled.
8. Audio thread: no allocation, no locks, no syscalls, no panics (see `AGENTS.md`).
9. Usage is limited: do the cheapest testable step first, and commit in small pieces.

## 2. Order of work

Traven's order: approve the GUI first (done), **then fix the blockers**, then build.

- **Phase A: blockers (engine and data).** A1 → A8 below. Without them the new windows have
  nothing to show.
- **Phase B: the shared component library** (§4).
- **Phase C: the plug-ins**, one at a time, in this order:
  1. Channel EQ
  2. Compressor
  3. Limiter
  4. Noise Gate
  5. Multi-Band Compressor
  6. De-esser
  7. Filter
  8. Saturation
  9. Tape Delay
  10. Space Designer

  Each plug-in ships when its window matches its mockup, its parameters (§5) work and automate,
  and its tests pass. Then hand it to Traven as 🟡.

## 3. Phase A: blockers

### A1. Audio → GUI tap (analyzer, level history, meters)
Today `mixer::Meters` has one gain-reduction number per track; nothing sends audio to the GUI.

**Build:**
- Per insert, a lock-free single-producer/single-consumer ring (`rtrb`, already the house choice).
- It carries **pre and post** samples (stereo, at full rate) and, if the effect has one, the
  side-chain signal.
- **Per block, a small metering record:**
  - input and output peak and RMS per channel;
  - gain reduction;
  - per-band gain reduction (Multi-Band, dynamic EQ bands);
  - per-band side-chain level (Multi-Band threshold ring);
  - true-peak and loudness inputs (Limiter).
- The tap is **on only while that insert's window is open.** It is an atomic flag the GUI sets,
  and costs nothing otherwise.
- The GUI drains the ring each frame and runs the FFT off the audio thread. Use `rustfft`, or reuse
  `convolver.rs`'s FFT.
  - Analyzer sizes: 1024 / 2048 / 4096 / 8192, Hann window, 50 % overlap.
  - Smoothing: release by the Speed setting; attack is instant.
  - Tilt is applied in dB/oct around 1 kHz.
- **Loudness (Limiter):** ITU-R BS.1770-4 K-weighting.
  - Momentary 400 ms, short-term 3 s, integrated with gating, LRA.
  - True peak by 4× oversampled peak detection.
  - Compute in the GUI thread from the tapped output.

**Done when:** a test pushes a 1 kHz sine through an insert and the GUI side reads a spectrum peak
at 1 kHz within one FFT bin. A second test confirms no allocation in `process` with the tap on
(`assert_no_alloc` in debug).

### A2. Raise the 32-parameter limit, with stable parameter IDs
Today: `MAX_FX_PARAMS = 32` (`prowave-engine/src/fx.rs`), `model::Insert.params: [f32; 32]`,
`AutoTarget::Fx { slot, param }`. The new Channel EQ needs about 24 bands × 16 fields.

**Build:**
- Each `FxKind` publishes a **parameter schema**: a list of `(id: u16, ParamInfo)`.
  - Ids are stable forever. Never reuse or renumber them.
  - Band parameters use `id = band_base + band_index * stride + field`. Bands keep their slot when
    others are deleted, so automation never moves.
- Storage becomes `Vec<f32>` sized by the schema. It is allocated on the UI thread when the insert
  is created and swapped into the engine by message; the audio thread never allocates.
- `AutoTarget::Fx { slot, param: u16 }` refers to the id.
- **Project file:** bump the format version. Old files store index *i* → id *i*.
  - **Every existing effect keeps its current indices as its first ids**, so old automation lanes
    still point at the same knob.
  - New parameters get ids after them.
- **Migration on load:**
  - `MultiEq` (6 fixed bands) → Channel EQ bands 1–6 (low shelf, 4 bells, high shelf), with the
    same freq/gain/Q.
  - Old Channel EQ (low shelf 120 Hz, bell, high shelf 8 kHz) → bands 1–3.
  - Write a test that loads a project saved before the change and compares the frequency response
    within 0.01 dB.

**Done when:** an old project with automation on Channel EQ and Compressor opens, plays and
automates the same knobs. Tests cover save → load → save round trips.

### A3. Block processing, instance latency and oversampling
Today: `process(l, r)` runs one sample at a time, and `latency_samples(kind, sr)` depends only on
the kind.

**Build:**
- **`process_block(&mut self, l: &mut [f32], r: &mut [f32])`** on every effect. The default
  implementation loops the old per-sample code, so nothing changes until an effect needs it.
- **`latency_samples(&self) -> usize`** per instance. It depends on the processing mode, lookahead,
  oversampling and linear-phase size.
  - When it changes, the mixer re-runs delay compensation. That path exists already; make sure it
    is triggered from a parameter change.
- **Oversampling helper** (shared): 2×, 4×, 8× for every effect, plus 16× and 32× for the Limiter.
  - Two flavours: **minimum phase** (cascaded IIR halfbands, low latency) and **linear phase**
    (polyphase FIR halfbands).
  - Buffers are preallocated for the largest factor at the current block size.
- **Linear-phase EQ engine**: FFT overlap-save convolution of the combined EQ magnitude.
  - Resolution sets the FIR length: Low 2048, Medium 4096, High 8192, Very high 16384,
    Maximum 32768 taps at 48 kHz.
  - Latency is half the length.
  - Rebuild the kernel on a background thread when bands change and crossfade it in over 20 ms.

**Done when:**
- Each effect's latency reported to the mixer matches a null test (impulse in, peak position out).
- Toggling oversampling makes no click (crossfade 10–20 ms).

### A4. Per-plug-in presets, A/B/C/D and plug-in undo
Today: no effect presets; only Space Designer has Compare/Undo.

**Build:**
- **Preset files:**
  - User presets live in `~/Library/Application Support/Pro Wave/Presets/<Plug-in>/<Category>/<Name>.pwpreset`
    (JSON: kind, version, map id→value, name, category, tags).
  - Factory presets are embedded in the binary.
  - Favourites and recent presets go in the app preferences.
  - Search covers the name, category and tags.
- **A/B and C/D:**
  - Four whole-state slots per insert, saved in the project (not automatable).
  - Copy A→B copies the current slot to the other.
  - The top bar shows A/B; C/D are in its menu.
- **Plug-in undo:**
  - Undo/redo inside the window acts only on that insert's history.
  - Implement it as a filtered view of the app undo stack, grouped by insert, so the app-wide undo
    stays the single truth.
  - Long press shows the history list.
- **Copy/Paste of the whole state** (preset menu), between instances of the same kind.

### A5. MIDI learn
Today it doesn't exist in Pro Wave.

**Build:**
- The bottom-bar **MIDI Learn** button puts the window in learn mode; mappable controls glow.
- Click a control, move a CC, and they are linked: `(track, insert slot, param id) ← (port or any,
  channel or any, CC, min, max, invert)`.
- Mappings are saved in the project.
- Incoming CC writes through the same automation path as a knob move, so Touch/Latch/Write record
  it.
- Right-click a control → Forget MIDI.

### A6. Side-chain routing
Today there is no side-chain routing.

**Build:**
- A side-chain source per insert: **None / any track / bus / send**, picked in the side-chain
  drawer.
- The engine reads the source's post-fader (or pre-fader, a choice) block for that insert. The
  graph orders it, and delay compensation accounts for it.
- Until A6 is done, the side-chain controls exist with "External" greyed out, and detection runs
  from the effect's own input.

### A7. Channel modes (Stereo / Left / Right / Mid / Side) and stereo link
- **Shared helper:** encode L/R → M/S, process the chosen part, decode.
  - Per plug-in "Channel" in the bottom bar.
  - Per band "Stereo placement" (EQ, Multi-Band, Filter, Saturation).
- **Stereo link** for dynamics, 0–100 %:
  - 100 % uses max(L, R), or M for M/S link.
  - 0 % detects each side independently.

### A8. 120 Hz and repaint rules
- On a ProMotion Mac, confirm the effect window presents at 120 Hz. Use a debug overlay showing
  frame time, and check `wgpu` PresentMode and eframe settings.
- Repaint continuously only while something moves: audio playing into an open window, hover
  animation, drag. An idle window repaints nothing.
- All motion is time-based (design system §2.4), never per-frame steps.

## 4. Phase B: shared component library

New module group in `crates/prowave-app/src/`, for example `fx_look/` with `tokens.rs`,
`glass.rs`, `knob.rs`, `controls.rs`, `bars.rs`, `meters.rs`, `analyzer.rs`, `nodes.rs`.
`fx_ui.rs` and `space_designer_ui.rs` move onto it.

| Component | Spec (design system section) | Notes |
|---|---|---|
| Tokens | §2.1–2.5 | Colours, type sizes, spacing, radii, motion timings as constants |
| Fonts | §2.2 | Bundle Inter (400/500/600/700) and JetBrains Mono (400/500) TTFs via `egui::FontDefinitions`. Tabular figures for numbers |
| Window background | §2.5 | Vertical gradient `#141a26 → #07090d`, faint blue radial glow at the top, vignette |
| **Glass panel** | §2.5 | Fill `rgba(19,25,35,0.66)`, 16 px blur of what is behind, 1 px edge `rgba(255,255,255,0.08)`, inner top highlight, soft shadow, radius 14–16. **Blur needs a wgpu paint callback**: render the display into an offscreen texture, blur it (two-pass Gaussian, downsampled 2×) and sample it under each panel rect. One implementation, used everywhere |
| Knob | §3.5 | Cap with radial gradient + highlight + cast shadow, 270° track, value arc with glow (from the centre for bipolar), indicator line, optional outer ring (Multi-Band side-chain level). Sizes 38 / 46 / 56 / 60–68. Interaction per §4 of the design system. Hover bubble; drag bubble; type-in field |
| Slider (horizontal and vertical) | §3.5 | Used in the Advanced drawers and for the Limiter gain |
| Toggle, segmented control, dropdown/menu, icon button, text button | §3.5 | Borderless; lit pill for selection |
| **Advanced drawer** | §1 rule 5, `CompressorAdvanced.png` | A glass panel anchored above the bottom panel's right edge, holding a two-column grid of sliders and toggles. Opens and closes in 140 ms. Remembers open or closed per plug-in kind |
| Top bar (44 px) | §3.6 | Logo, plug-in name, preset field (‹ ★ ›, click opens the browser), undo, redo, A/B, help mode, settings |
| Bottom bar (34 px) | §3.7 | Items per plug-in (§5), sizes S/M/L/XL + full screen on the right |
| Preset browser | `Components.png` | Search, All/Favourites/Recent/Mine, categories, list with stars, Copy/Paste/Save as |
| Meters | §3.8 | Peak bar + RMS inner bar + hold tick + max value (click resets); GR from the top; ballistics: instant attack, 20 dB/s fall, 1.5 s hold |
| Level history | §3.8 | Scrolling input (light fill), output (deep blue gradient), GR (red glowing line from the top). Window of 3 / 6 / 12 s; sub-pixel scroll |
| Analyzer | §3.2 | Pre (gradient fill), Post (line), SC (red outline), peak hold, freeze, grab, collisions; settings popover from the bottom bar |
| Frequency display | §3.1 | Log axis 10 Hz–30 kHz, grids, scales, range buttons, zoom and pan by dragging the frequency scale |
| Nodes and orbs | §3.3 | Band orbs with halo; selected ring; hover preview; multi-select; all modifier rules |
| Floating band panel | §3.4 | Glass, follows the selection (120 ms glide), arrow in the band colour |
| Help mode | §3.6 | Hover any control → short description in a glass tooltip (all strings through `tr`) |
| Window sizes | §6 | Per-family S/M/L/XL sizes; size remembered as the default per kind; scaling 75–200 % |

**Done when:** a "component gallery" debug window renders every component. Screenshot it via
§7 and compare with `Components.png`.

## 5. Phase C: every plug-in, with every parameter

### 5.0 How to read the tables
- **Range** is in natural units. **Scale**: lin, log (frequencies, times), or step (enum).
- **Face** = on the main window. **Adv** = in the Advanced drawer or a menu. **Disp** = edited in
  the display.
- Every plug-in also has the **common block** below. Give it ids **900–915** so it is the same
  everywhere; the existing per-kind ids come first.

**Common block (all plug-ins):**

| Id | Name | Range | Default | Scale | Where |
|---|---|---|---|---|---|
| 900 | Bypass | off/on | off | step | bottom bar |
| 901 | Input gain | −36 … +36 dB | 0 | lin | bottom bar |
| 902 | Output gain | −36 … +36 dB | 0 | lin | bottom bar / face |
| 903 | Dry/Wet | 0 … 100 % | 100 | lin | face or bottom bar |
| 904 | Auto gain | off/on | off | step | face (dynamics) or bottom bar |
| 905 | Channel mode | Stereo, Left, Right, Mid, Side | Stereo | step | bottom bar |
| 906 | Oversampling | Off, 2×, 4×, 8× (Limiter adds 16×, 32×) | Off (Saturation 2×) | step | Adv |
| 907 | Oversampling filter | Minimum phase, Linear phase | Minimum phase | step | Adv |
| 908 | Side-chain source | Internal, External (A6) | Internal | step | side-chain drawer |
| 909 | Side-chain gain | −36 … +36 dB | 0 | lin | side-chain drawer |
| 910 | Side-chain listen | off/on | off | step | side-chain drawer |
| 911 | Stereo link | 0 … 100 % | 100 | lin | Adv (dynamics) |
| 912 | Stereo link mode | L/R, Mid/Side | L/R | step | Adv (dynamics) |

Not parameters, but saved per insert: A/B/C/D slots, the current preset name, MIDI mappings,
window size, the Advanced drawer's open state, and analyzer settings.

### 5.1 Channel EQ (Pro-Q class) — `Main.png`

**Global parameters:**

| Name | Range | Default | Where |
|---|---|---|---|
| Processing mode | Zero latency, Natural phase, Linear phase | Zero latency | bottom bar |
| Linear-phase resolution | Low, Medium, High, Very high, Maximum (FIR 2048 … 32768 taps @48 kHz) | Medium | bottom bar (when linear) |
| Gain scale | −100 … +200 % (scales all band gains) | 100 % | Adv |
| Output pan | −100 … +100 | 0 | Adv |
| Character | Clean, Subtle, Warm (gentle saturation after the EQ) | Clean | Adv |
| Display range | ±3, 6, 12, 30 dB (UI state) | 12 | Disp |

**Per band (24 slots, ids `band_base + 32*band + field`):**

| Field | Name | Range | Default | Scale | Where |
|---|---|---|---|---|---|
| 0 | Used | off/on (a slot holds a band) | off | step | Disp (create/delete) |
| 1 | Bypass | off/on | off | step | panel / Option-click orb |
| 2 | Shape | Bell, Low shelf, Low cut, High shelf, High cut, Notch, Band pass, Tilt shelf, Flat tilt, All pass | Bell (edges: cut/shelf) | step | panel / Cmd-Option-click cycles |
| 3 | Frequency | 10 Hz … 30 kHz | where clicked | log | Disp / panel |
| 4 | Gain | −30 … +30 dB | 0 (Bell, shelves, Tilt, Flat tilt only) | lin | Disp / panel |
| 5 | Q | 0.025 … 40 | 1.0 | log | wheel / panel |
| 6 | Slope | 6 … 96 dB/oct, continuous; stops 6, 12, 18, 24, 30, 36, 48, 72, 96; Brickwall on cuts | 12 (cuts 24) | step + fine | panel / wheel on cuts |
| 7 | Stereo placement | Stereo, Left, Right, Mid, Side | Stereo | step | panel |
| 8 | Dynamic range | −30 … +30 dB (0 = static band) | 0 | lin | ring / Disp handle / Option-wheel |
| 9 | Dynamic threshold | −60 … 0 dB, or Auto | Auto | lin | panel (dynamic only) |
| 10 | Dynamic attack | 0.1 … 500 ms | 10 | log | panel (Expert) |
| 11 | Dynamic release | 5 … 5000 ms | 150 | log | panel (Expert) |
| 12 | Dynamic side chain | Band (own audio), Full input, External | Band | step | panel (Expert) |
| 13 | Gain-Q interaction | off/on (Bell only; Q narrows as gain grows, analog style) | off | step | panel |
| 14 | Solo (audition) | off/on, not automatable | off | step | panel |

**Slope rules per shape:**
- Bell and Notch: 12–96 dB/oct.
- Low cut, High cut, Band pass: 6–96 dB/oct, plus Brickwall on the cuts.
- Shelves, Tilt shelf, Flat tilt: 6–96 dB/oct.
- All pass: 12–96 dB/oct (it changes phase only).
- Q is ignored at 6 dB/oct.

**DSP:**
- **Zero latency:** analog-matched second-order sections. Use a magnitude-matched design near
  Nyquist (e.g. Vicanek's matched biquads), not the plain bilinear transform, so bells and shelves
  keep their shape near 20 kHz.
- **Higher slopes:** cascade Butterworth sections for the cuts. For bell and shelf "slope", cascade
  identical sections at gain/n.
- **Brickwall:** a very steep elliptic or high-order design in zero-latency mode; an ideal mask in
  linear phase.
- **Flat tilt** is a flat dB/oct tilt across 10 Hz–30 kHz; **Tilt shelf** is a first-order tilt
  around the band frequency.
- **Natural phase:** approximates analog phase across the band with low latency. A short FIR
  correction of the zero-latency design is acceptable. Report its latency.
- **Linear phase:** see A3.
- **Dynamic bands:** a band-pass detector at the band's frequency/Q (or the chosen side chain).
  Gain moves from 0 toward ±range, by the threshold, attack and release; the knee is fixed and soft.
- **Auto gain** (common 904) adjusts output to keep loudness about equal: estimate from the curve
  weighted with a pink spectrum.
- **Parameter smoothing** on every field (20 ms), so automation never clicks.

**Display interactions:** all of design system §3.3, plus:
- the display range auto-expands;
- zoom and pan via the frequency scale;
- a piano strip at the bottom with note snapping while Shift-dragging frequency;
- EQ Sketch (draw a curve → bands) and Spectrum Grab.
EQ Match comes later.

**Done when:** the curve drawn equals the measured impulse response within 0.1 dB for every
shape and slope (a test sweeps them). Old Channel EQ and Multi-Band EQ projects sound the same.

### 5.2 Compressor (Pro-C class) — `Compressor.png`, `CompressorAdvanced.png`

| Name | Range | Default | Scale | Where |
|---|---|---|---|---|
| Style | Clean, Classic, Opto, Vocal, Master, Bus, Punch, Pump | Clean | step | Face (menu) |
| Threshold | −60 … 0 dB | −18 | lin | Face (also drag the line in the display) |
| Ratio | 1:1 … 100:1, then ∞ | 4 | log | Face |
| Attack | 0.005 … 250 ms | 10 | log | Face |
| Release | 10 … 2500 ms | 120 | log | Face |
| Output (make-up) | −36 … +36 dB | 0 (common 902) | lin | Face |
| Auto gain | off/on | off (common 904) | step | Face |
| Knee | 0 … 72 dB | 6 | lin | Adv |
| Range (max GR) | 0 … 60 dB | 60 | lin | Adv |
| Lookahead | off/on + 0 … 20 ms | off, 2 ms | lin | Adv |
| Hold | 0 … 500 ms | 0 | log | Adv |
| Auto release | off/on | off | step | Adv |
| Dry/Wet | 0 … 100 % | 100 | lin | Adv |
| Stereo link, link mode | common 911/912 | 100 %, L/R | | Adv |
| Oversampling | Off, 2×, 4× | Off | step | Adv |
| Side-chain EQ | HP 10 Hz … 1 kHz (off at 10), LP 1 kHz … 30 kHz (off at 30k), free band: freq 20 Hz … 20 kHz, gain −24 … +24 dB, Q 0.1 … 10 | off | | side-chain drawer (small EQ display + SC analyzer) |
| Side-chain source/gain/listen | common 908–910 | | | side-chain drawer |

**Styles** (each is a set of internal curves, not new knobs):
- **Clean:** feed-forward, RMS/peak mix.
- **Classic:** feedback detector.
- **Opto:** slow, program-dependent, soft knee.
- **Vocal:** auto-knee, smooth.
- **Master:** gentle, transparent.
- **Bus:** glue, slower attack.
- **Punch:** lets transients through.
- **Pump:** obvious, fast recovery.

Write each style's detector and time-constant behaviour into code comments, and give each a test
with a step tone that checks its attack/release shape.

**Display:**
- level history (§4) with the threshold line, draggable;
- knee display (glass, toggle "Knee") drawn on the same dB scale;
- display range 9, 18, 30, 48, 90 dB;
- meters IN / GR / OUT.

**Bottom bar:** MIDI Learn · Channel · In · Out · Bypass.

### 5.3 Limiter (Pro-L class) — `Limiter.png`

| Name | Range | Default | Scale | Where |
|---|---|---|---|---|
| Gain | 0 … +30 dB | 0 | lin | Face (vertical slider) |
| Output (ceiling) | −30 … 0 dBFS (dBTP when True peak) | −1.0 | lin | Face |
| Style | Transparent, Punchy, Dynamic, Allround, Aggressive, Modern, Safe, Bus | Modern | step | Face (menu) |
| Release | Auto, or 1 … 2000 ms | Auto | log | Face |
| True peak limiting | off/on | on | step | Face |
| Audition (hear what is removed) | off/on | off | step | Face |
| Lookahead | 0 … 20 ms | 5 | lin | Adv |
| Attack | 0.1 … 30 ms | 1 | log | Adv |
| Channel link: transients | 0 … 100 % | 75 | lin | Adv |
| Channel link: release | 0 … 100 % | 100 | lin | Adv |
| Unity gain monitoring | off/on | off | step | Adv |
| DC offset filter | off/on | off | step | Adv |
| Oversampling | Off, 2×, 4×, 8×, 16×, 32× | 4× | step | Adv |
| Dither | Off, 16 bit, 20 bit, 24 bit | Off | step | Adv |
| Noise shaping | None, Optimized, Weighted | Optimized | step | Adv |
| Meter scale | Normal (16/32/48 dB), K-12, K-14, K-20, Loudness | Loudness | step | bottom bar (UI) |
| Display mode | Fast, Slow, Infinite | Slow | step | Disp (UI) |
| Loudness target | −9, −14, −16, −23 LUFS, custom (−40 … 0) | −14 | step | loudness panel (UI) |

**DSP:**
- Lookahead peak limiter: a gain computer on the lookahead buffer, then attack/release smoothing.
- Release depends on the style (Auto = program-dependent, two-stage).
- True peak: oversampled detection (4× minimum) and a final true-peak clip stage, so output true
  peak ≤ ceiling.
- Latency = lookahead + oversampling filters (A3).

**Display:**
- level history with GR peak labels;
- a green loudness line;
- loudness panel: Momentary, Short term, Integrated, LRA, True peak, Target, Reset.

**Done when:** a test with intersample-peaky material measures output true peak ≤ ceiling
+ 0.05 dB at 4× oversampling and above.

### 5.4 Noise Gate (Pro-G class) — `Gate.png`

| Name | Range | Default | Scale | Where |
|---|---|---|---|---|
| Mode | Gate, Expander, Ducker | Gate | step | Face (menu) |
| Threshold | −80 … 0 dB | −40 | lin | Face (also drag in display) |
| Range | −80 … 0 dB | −40 | lin | Face |
| Attack | 0.01 … 100 ms | 1 | log | Face |
| Release | 5 … 5000 ms | 200 | log | Face |
| Ratio | 1 … 100 (Expander; Gate is ∞) | 4 | log | Adv |
| Hysteresis | 0 … 12 dB (close = threshold − hysteresis) | 3 | lin | Adv |
| Hold | 0 … 2000 ms | 50 | log | Adv |
| Lookahead | 0 … 10 ms | 0 | lin | Adv |
| Knee | 0 … 24 dB | 0 | lin | Adv |
| Dry/Wet | 0 … 100 % | 100 | lin | Adv |
| Side-chain filters | HP 10 Hz … 1 kHz, LP 1 kHz … 30 kHz | off | log | side-chain drawer |
| Side chain | common 908–912 | | | side-chain drawer / Adv |

**Ducker** lowers the signal by Range while the side chain is above the threshold. It is meant for
an external side chain.

**Display:** level history with the open line (dashed) and the close line (dotted), and the band
between them shaded.

### 5.5 Multi-Band Compressor (Pro-MB class) — `MultiBand.png`
You create your own bands; untouched spectrum is not processed. Up to **6 bands**.

**Global:**

| Name | Range | Default | Where |
|---|---|---|---|
| Processing | Dynamic phase, Linear phase, Minimum phase | Dynamic phase | bottom bar |
| Output gain, pan | −36 … +36 dB, −100 … +100 | 0 | bottom bar / Adv |
| Dry/Wet | 0 … 100 % | 100 | bottom bar |
| Display range | 6, 12, 24, 30 dB (UI) | 24 | Disp |

**Per band (6 slots, ids `band_base + 32*band + field`):**

| Field | Name | Range | Default | Scale | Where |
|---|---|---|---|---|---|
| 0 | Used | off/on | off | step | Disp (+ / delete) |
| 1 | Bypass | off/on | off | step | panel |
| 2 | Solo / Mute | off, solo, mute (not automatable) | off | step | panel |
| 3 | Low crossover | 10 Hz … 30 kHz (10 = open to the bottom) | where created | log | Disp (drag line) |
| 4 | High crossover | 10 Hz … 30 kHz (30k = open to the top) | where created | log | Disp (drag line) |
| 5 | Low slope | 6, 12, 18, 24, 30, 36, 48 dB/oct | 24 | step | Disp (tab) |
| 6 | High slope | 6, 12, 18, 24, 30, 36, 48 dB/oct | 24 | step | Disp (tab) |
| 7 | Mode | Compress, Expand | Compress | step | panel |
| 8 | Threshold | −60 … 0 dB | −18 | lin | panel (ring shows SC level) |
| 9 | Range | −48 … +48 dB (sign: down / up) | −12 | lin | panel / Disp handle |
| 10 | Attack | 0.1 … 500 ms | 10 | log | panel |
| 11 | Release | 5 … 5000 ms | 120 | log | panel |
| 12 | Output gain | −36 … +36 dB | 0 | lin | panel |
| 13 | Output pan | −100 … +100 | 0 | lin | panel (ring) |
| 14 | Ratio | 1 … 100, ∞ | 2 | log | Expert |
| 15 | Knee | 0 … 36 dB | 12 | lin | Expert |
| 16 | Lookahead | 0 … 20 ms | 0 | lin | Expert |
| 17 | Side chain | Band, Full input, External | Band | step | Expert |
| 18 | Stereo placement | Stereo, Left, Right, Mid, Side | Stereo | step | Expert |
| 19 | Stereo link | 0 … 100 % | 100 | lin | Expert |

**Band behaviour:**
- A band = a band-pass split with its own two crossovers.
- When two bands are dragged close they **snap** and share one crossover; hovering a snapped
  crossover shows **Split** and **Unsnap**.
- Moving a band squeezes its neighbours.
- With Compress, a negative Range gives downward compression and a positive Range gives upward
  compression. With Expand, negative gives downward expansion and positive gives upward expansion.
- **Dynamic phase:** each band's filter is applied to a gain change only, so the unprocessed signal
  passes untouched and no crossover colours the sound while the band is idle. **Linear phase:** FIR
  crossovers (latency reported).

**Display:**
- hatched area = possible range;
- bright gradient = live gain change per band (from A1);
- glowing white line = overall result now;
- "untouched" label in gaps;
- dashed hover preview with a **+** button;
- per-band name and GR read-out;
- spectrum pre (fill) and post (line).

### 5.6 De-esser (new, Pro-DS class) — `DeEsser.png`
New `FxKind::DeEsser`, with display name "De-esser" and all 16 translations.

| Name | Range | Default | Scale | Where |
|---|---|---|---|---|
| Mode | Single vocal, Allround | Single vocal | step | Face (menu) |
| Threshold | −60 … 0 dB | −24 | lin | Face |
| Range | 0 … 24 dB | 6 | lin | Face |
| Band low | 2 … 20 kHz | 5.5 kHz | log | Disp (drag edge) |
| Band high | 2 … 20 kHz | 11.5 kHz | log | Disp (drag edge) |
| Processing | Wide band, Split band | Split band | step | Adv |
| Lookahead | off/on + 0 … 15 ms | on, 5 ms | lin | Adv |
| Stereo link | 0 … 100 %, mode Unlinked/Linked/Mid | 100 %, Linked | lin | Adv |
| Listen (trigger) | off/on | off | step | Face |
| Oversampling | Off, 2×, 4× | Off | step | Adv |
| Side chain | common 908–910 | Internal | | Adv |

**DSP:**
- **Single vocal:** the detector compares band energy to the full-band level, so it is
  level-independent and triggers only on sibilance.
- **Allround:** an absolute threshold on the band.
- **Split band** reduces only the band; **Wide band** reduces the whole signal.
- Test: sibilant-like noise bursts over a sine. GR happens only on the bursts.

### 5.7 Filter (Volcano class) — `Filter.png`

**Per unit (4 slots):**

| Field | Name | Range | Default | Where |
|---|---|---|---|---|
| 0 | Used | off/on | unit 1 on | Disp |
| 1 | Bypass | off/on | off | panel |
| 2 | Type | Low pass, High pass, Band pass, Peak, Notch, All pass | Low pass | panel |
| 3 | Slope | 6, 12, 18, 24, 36, 48 dB/oct | 24 | panel |
| 4 | Style | Clean, Smooth, Warm, Ladder | Clean | Adv |
| 5 | Cutoff | 10 Hz … 30 kHz (log) | 1 kHz | Disp / panel |
| 6 | Resonance | 0 … 100 % (self-oscillates near 100 in Ladder) | 20 | Disp vertical / panel |
| 7 | Drive | 0 … 24 dB | 0 | panel |
| 8 | Gain (Peak only) | −30 … +30 dB | 0 | panel |
| 9 | Pan | −100 … +100 | 0 | panel |
| 10 | Stereo placement | Stereo, Left, Right, Mid, Side | Stereo | Adv |

**Global:**
- Routing: Serial, Parallel, Stereo (L/R), Mid/Side; default Serial.
- Dry/Wet, Output (common).
- Oversampling: Off, 2×, 4×; default 2× when Drive > 0.

**Modulation (shared system, also used by Saturation later):**
- **Sources:** LFO 1 and LFO 2, Envelope follower, XY.
  - LFO shape: Sine, Triangle, Saw up, Saw down, Square, Sample & hold, Smooth random.
  - LFO rate: 0.01–50 Hz, or synced from 1/64 to 8 bars with straight/dotted/triplet.
  - LFO also has phase 0–360°, stereo offset 0–180° and retrigger on/off.
  - Envelope follower: attack 0.1–500 ms, release 5–5000 ms, gain −24…+24 dB, side chain
    Internal/External.
- **Up to 8 routing slots**, each: source, target param id, amount −100…+100 %.
- Drag a source onto a knob to route it. The knob shows the modulation range as a second arc; the
  display shows it as a bar (see the mockup).

### 5.8 Saturation (Saturn class, `FxKind::Overdrive`) — `Saturation.png`

**Global:**

| Name | Range | Default | Where |
|---|---|---|---|
| Bands | 1 … 6 (crossovers created by dragging/adding) | 1 | Disp |
| Crossover type | Linear phase, Minimum phase | Linear | Adv |
| Crossover slope | 12, 24, 48 dB/oct | 24 | Adv |
| Auto level | off/on (matches output loudness to input) | on | Face |
| Oversampling | Off, 2×, 4×, 8× | 2× | Adv |
| Output, Dry/Wet | common | 0 dB, 100 % | bottom bar |

**Per band (6 slots):**

| Field | Name | Range | Default | Where |
|---|---|---|---|---|
| 0 | Used / crossover freq above it | 10 Hz … 30 kHz | — | Disp |
| 1 | Style | Clean, Warm tape, Tape, Tube push, Tube, Transistor, Amp, Fuzz, Soft clip, Hard clip, Rectify, Foldback | Warm tape | Face (menu, per band) |
| 2 | Drive | 0 … 100 % (internally 0 … +48 dB) | 25 | Face |
| 3 | Tone | −12 … +12 (tilt after the shaper) | 0 | Face |
| 4 | Dry/Wet (band) | 0 … 100 % | 100 | Face |
| 5 | Dynamics | −100 … +100 % (− expands, + compresses before the shaper) | 0 | Adv |
| 6 | Feedback | 0 … 100 % | 0 | Adv |
| 7 | Feedback frequency | 20 Hz … 20 kHz | 1 kHz | Adv |
| 8 | Level | −36 … +36 dB | 0 | Adv |
| 9 | Bypass / Solo / Mute | | off | panel |
| 10 | Stereo placement | Stereo, L, R, M, S | Stereo | Adv |

**DSP:**
- Each style is a waveshaper with its own pre/post emphasis and bias. Tape and Tube use mild
  hysteresis or asymmetry.
- Run the shaper oversampled.
- Old `Overdrive` parameters map to band 1: drive, tone, level, mix.
- **Display:** each band shows its transfer curve and drive, and crossovers are draggable.

### 5.9 Tape Delay (Timeless feel) — `Delay.png`

| Name | Range | Default | Scale | Where |
|---|---|---|---|---|
| Sync to tempo | off/on | on | step | Face |
| Time L | 1 … 4000 ms, or note 1/64 … 4 bars (straight, dotted, triplet) | 1/8 dotted | log / step | Face, Disp (drag tap) |
| Time R | same | 1/4 | | Face, Disp |
| Link L/R | off/on | off | step | Adv |
| Feedback | 0 … 120 % (over 100 = runaway, soft-clipped) | 35 | lin | Face |
| Dry/Wet | 0 … 100 % | 25 | lin | Face |
| Character | Clean digital, Tape, Analog (BBD), Lo-fi | Tape | step | Face (menu) |
| Ping-pong | off/on | off | step | Face |
| Cross feedback | 0 … 100 % | 0 | lin | Adv |
| Width | −100 … +100 % | 100 | lin | Adv |
| Feedback HP | 10 Hz … 2 kHz | 120 Hz | log | Disp (filter view) / Adv |
| Feedback LP | 500 Hz … 20 kHz | 8 kHz | log | Disp / Adv |
| Wow depth, rate | 0 … 100 %, 0.1 … 5 Hz | 10 %, 0.8 Hz | | Adv |
| Flutter depth, rate | 0 … 100 %, 5 … 20 Hz | 5 %, 9 Hz | | Adv |
| Drive | 0 … 24 dB (in the feedback loop) | 2 | lin | Adv |
| Freeze | off/on (loop forever, no input) | off | step | Adv |

**DSP:**
- Delay lines are fractional and interpolated (Hermite or Lagrange 3rd order).
- **Time changes:** Tape glides, as a tape does (pitch bends); Clean crossfades.
- Tempo comes from the host transport, and tempo changes follow.
- **Display:** taps on a beat grid (L above, R below), draggable first taps; feedback filter curve
  under it.

### 5.10 Space Designer (re-skin; keep convolution) — `Reverb.png`
- Keep every existing Space Designer parameter and its id, and keep IR loading.
- **Move its window onto the shared library:** the same top bar replaces its current
  Compare/Copy/Paste/Undo/Redo/View.

**New or regrouped parameters:**

| Name | Range | Default | Where |
|---|---|---|---|
| Space (IR or algorithmic preset) | menu | Large hall | Face |
| Mode | Impulse, Algorithmic (algorithmic = later; show greyed until built) | Impulse | Face |
| Size | 0 … 100 % (IR: length/stretch; algo: room size) | 50 | Face |
| Decay | 25 … 400 % (scales the IR envelope / RT60) | 100 | Face |
| Brightness | −12 … +12 dB (tilts the decay rate: high frequencies die faster or slower) | 0 | Face |
| Dry/Wet | 0 … 100 % | 20 | Face |
| Freeze | off/on | off | Face (button) |
| Decay-rate curve | 3 nodes: low (20 Hz … 1 kHz, ×0.25 … ×4), mid (×), high (1 … 20 kHz, ×0.25 … ×4) | flat | Disp (drag nodes) |
| Distance | 0 … 100 % (early/late balance) | 30 | Adv |
| Character | 0 … 100 % (modulation and density) | 30 | Adv |
| Width | 0 … 200 % | 100 | Adv |
| Predelay | 0 … 500 ms or synced note | 0 | Adv |
| Post EQ | low shelf, 2 bells, high shelf (freq, gain, Q) | flat | lower display |
| Ducking | amount 0 … 100 %, release 10 … 2000 ms | 0 | Adv |

**DSP:** apply the decay-rate curve to the IR envelope per frequency band (multiband envelope
reshaping of the IR on a background thread, then swapped in).

## 6. Strings and translations
Every new label in §5 and §4 goes through `tr("…")` with all 16 locales: parameter names, menu
items, styles, modes, help texts and button labels. Numbers and units are formatted by code, not
translated strings.

## 7. Checking your work (before handing to Traven)
- **Screenshots in the container:**

  ```
  PROWAVE_SHOT_SCENE="mixfx:Channel EQ" xvfb-run -a -s "-screen 0 2000x1300x24" \
    target/debug/prowave --layout-shots /tmp/shots
  ```

  Needs `mesa-vulkan-drivers` (lavapipe). It writes 4 window sizes; `layout-1920x1080.png` shows the
  window. The name is `FxKind::name()`: "Channel EQ", "Compressor", "Multi-Band Compressor",
  "Space D", "Tape Delay", "Overdrive", "Filter", "Noise Gate", "Limiter". Add the De-esser when it
  exists.
- Compare each screenshot with its mockup PNG. Same layout, same controls, same colours.
- `cargo xtask check` (fmt, clippy -D warnings, tests). Tests for every DSP behaviour listed above
  and for every migration.
- Then report 🟡 to Traven with the screenshots. Only he turns it 🟢.

## 8. Files in this handoff
- `STOCK-PLUGINS-HANDOFF.md` (this file)
- `STOCK-PLUGINS-DESIGN-SYSTEM.md`
- `STOCK-PLUGINS-STEP0-REPORT.md`
- `plugin-design/png/*.png`: 12 mockup pictures
- `plugin-design/*.dc.html` + `generate_mockups.py`: mockup sources
- `plugin-design/fx_look_draft.rs`: early egui helpers (v1 palette)
