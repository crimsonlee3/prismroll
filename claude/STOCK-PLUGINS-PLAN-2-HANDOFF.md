# Pro Wave stock plug-ins, plan 2: every other Logic plug-in (handoff to DeepSeek)

From Claude, 2026-11-21. Repo `crimsonlee3/prismroll`, branch `pro-wave`.

**Status:** 🔴 **plan only.** Nothing here is designed or approved yet.
- Plan 1 (`STOCK-PLUGINS-HANDOFF.md`, the 10 approved plug-ins) comes **first**.
- This plan covers **everything else Logic Pro ships**: effects, instruments and MIDI effects. It
  says what each one is, its main controls, its parameters, the order, and how each gets designed
  and approved before it is built.
- Traven's direction: "Every stock plugin Logic has, we need to figure out a way to get it over here
  for a Pro Wave version", in the same simple, FabFilter-feel family style.

**Source of truth for Logic's behaviour and exact parameters:**
- Apple's public guides: the *Logic Pro Effects* and *Logic Pro Instruments* user guides
  (`support.apple.com/guide/logicpro`, and the PDFs on apple.com).
- Use them for what each control does and its range. They are public manuals (behaviour only).
- Logic 11.1 added the Quantec Room Simulator. Traven runs Logic 11.0.1, so check his plug-in menu
  for anything newer.

---

## 0. Before you start
1. **Plan 1 Phases A and B must be done**: stable parameter ids beyond 32, audio→GUI tap, block
   processing, oversampling, presets, A/B, MIDI learn, side chain, M/S, and the shared component
   library. Everything here is built on them.
2. **Rules:** all of Plan 1 §1 applies:
   - Traven confirms, never us.
   - Status colours.
   - A test and a LESSONS line for each fix.
   - 16 translations for every `tr()`.
   - Audio-thread rules.
   - The IP boundary.
3. **Names (decide before shipping):**
   - Logic's plug-in names belong to Apple, so this plan uses them only as **working names** to say
     which Logic plug-in we match.
   - Every row has a **suggested Pro Wave name**. Traven picks the final names.
   - We never copy Apple's artwork, faceplates, samples, impulse responses or presets. Faceplate
     ideas ("a vintage console look") are fine in our own drawing.
   - Sampled instruments need **our own recordings** or properly licensed libraries. **Never extract
     samples from Logic.**
4. **Simple first:** each window shows only 2–5 main controls; the rest sits behind Advanced or in
   menus (design system §1 rule 5).

## 1. How each plug-in goes from idea to done
For every row below:
1. **Design.** Make its mockup with the generator:
   - `claude/plugin-design/generate_mockups.py`: copy a board function as a template; the helpers
     are `glass`, `knob`, `seg`, `dd`, `toggle`, `hslider`, `adv_btn`, `meter`, `history_svg`,
     `freq_grid`, `orb`, `glow_curve`, `top_bar`, `bottom_bar`.
   - Render it with `python3 claude/plugin-design/render_png.py <dir with .dc.html> <out dir>`
     (headless Chrome, Inter + JetBrains Mono from npm, 2× PNG).
2. **Approval.** Put the PNGs in `~/Downloads/handoffs/<batch>/` and ask Traven. Batch them by
   wave, about 5–8 windows at a time. Claude can also put them on his Design canvas.
   **Do not build a window he hasn't approved.**
3. **Build:** DSP + parameters (schema with stable ids), then the window on the shared library.
4. **Check:**
   - a `mixfx:<name>` screenshot compared with the mockup;
   - DSP tests (§6);
   - `cargo xtask check`.
5. **Hand over** as 🟡 with screenshots and a short "how to try it".

## 2. New shared building blocks this plan needs
Add these to the component library (Plan 1 §4) when the first plug-in needing them is built.

| Block | Used by | Spec |
|---|---|---|
| Tempo-sync value picker | delays, LFOs, Tremolo, Step FX, arps | Notes 1/128 … 8 bars, straight / dotted / triplet; free ms or Hz when sync is off |
| **Modulation system** (from Filter, Plan 1 §5.7) | Filter, Saturation, Phat FX, Remix FX, Step FX, synths | LFOs, envelope follower, XY; up to 8 routes; drag a source onto a knob; a second arc shows the depth |
| Envelope editor | instruments, Enveloper, Tremolo | Draggable ADSR (+ hold, curve) on a small display; values on hover |
| Step sequencer row | Step FX, Ultrabeat-class drums, arpeggiator | 1–32 steps, per-step value, length, tie; play cursor |
| XY pad | Remix FX, Phat FX, Vocal Transformer, synths | Two parameters, glow trail, hold |
| Keyboard strip | instruments, Tuner, Pitch Correction | 88 keys, shows held notes, click to play |
| Waveform / sample view | samplers, Auto Sampler, Quick Sampler | Zoomable waveform, start/end/loop/fade markers, drag to edit |
| Oscillator / wave display | synths | Animated waveform per oscillator; wavetable position |
| Vector / mod matrix | ES2-class, Alchemy-class | Rows of source → target → amount, plus drag-and-drop |
| Pedal / rack chassis | Pedalboard, Amp / Bass Amp | Our own drawn pedals in a row, drag to reorder, splitter/mixer lanes |
| Goniometer, correlation, spectrum meter | MultiMeter, Correlation Meter, Stereo Spread | GPU-drawn, 60/120 Hz |
| Tuner display | Tuner, Pitch Correction | Cents needle, note name, reference pitch |
| Vocoder band display | EVOC-class | 5–20 bands, synthesis/analysis frequency mapping |

## 3. Already in Pro Wave, needing the family re-skin (Wave 1)
These exist and work; they need the new look, the simple face, and any missing Logic features.

| # | Logic (working name) | Ours today | Suggested Pro Wave name | Face (main) | Advanced / menus | Missing vs Logic | Effort |
|---|---|---|---|---|---|---|---|
| 1 | Vintage Tube EQ (Vintage EQ Collection) | Pult EQ (`PultEq`) | **Tube EQ** | Low Boost, Low Atten, Low Freq (20/30/60/100 Hz), High Boost, High Atten, High Freq, Bandwidth | Output, oversampling, mid-section (Logic's Tube EQ has the mid "MEQ" section) | Mid section; family face (a vintage-style faceplate drawn by us) | M |
| 2 | Chorus | `Chorus` | **Chorus** | Rate, Depth, Dry/Wet | Voices 1–4, Spread, Delay, Feedback, HP/LP, sync | Sync, voices, stereo spread | S |
| 3 | Phaser | `Phaser` | **Phaser** | Rate, Depth, Feedback, Dry/Wet | Stages 4–12, Center, Spread, sync, envelope follower | Sync, stages, envelope follower | S |
| 4 | Amp Designer | `Amp` | **Amp Room** | Amp model menu, Gain, Bass, Mid, Treble, Presence, Master | Cabinet, mic type and position, reverb, tremolo/vibrato, EQ type | Traven to decide: our own drawn amp faceplates (no Apple art) or the family style | L |
| 5 | Arpeggiator, Chord Trigger, Modulator, Note Repeater, Randomizer, Scripter, Transposer, Velocity Processor (+ our Scale) | MIDI FX in `midi_fx.rs` / `scripter.rs` | same names | each: its 2–4 main controls | rest | family re-skin only | M (all) |
| 6 | Modifier (MIDI) | ⬜ missing | **CC Remap** | Remap CC from → to, Scale, Add | Learn, channel filter, thru | new | S |
| 7 | Our Synth (no window today) | `synth.rs` | **PW Synth** | Osc wave, Cutoff, Resonance, Env Amount, Attack, Release | Full ADSR ×2, LFO, glide, unison, organ mode drawbars | **Needs a window** (first instrument UI) | M |
| 8 | Vintage Electric Piano | `epiano.rs` (no window) | **Electric Piano** | Model, Tone, Drive, Tremolo/Chorus, Dry/Wet | Bell, damper, velocity curve, stretch tuning | window | M |
| 9 | (SoundFont player) | `soundfont.rs` (no window) | **SoundFont** | Bank/preset browser, Volume, Attack, Release, Filter | Reverb/chorus send, tuning | window | S |
| 10 | Quick Sampler | `quick_sampler_ui.rs` | **Quick Sampler** | Waveform, Mode (Classic/One shot/Slice/Recorder), Pitch, Filter, Amp env | Loop, crossfade, flex, slice settings, mod | Logic's full window (waveform, start/end, envelope, filter) | M |
| 11 | Drum Machine Designer | `drum_machine_ui.rs` | **Drum Machine** | Pad grid, per-pad Tune, Decay, Level, Pan | Choke groups, per-pad effects, outputs | re-skin; per-pad effects | M |
| 12 | Sampler | `sampler.rs` | **Sampler** | Zone map, Filter, Amp env, Glide | Groups, mod matrix, round robin, articulations | full window (zones/groups editor) | L |

## 4. Missing effects (Wave 2, mixing essentials first, in this order)

**How to read the rows:**
- "Face" lists the 2–5 big controls with their ranges. "Advanced" lists the rest.
- All plug-ins also carry the common block (Plan 1 §5.0, ids 900–912).
- Defaults in **bold**.
- Ranges are our proposal. **Check each against Apple's guide page for that plug-in** (Logic
  parity, AGENTS.md rule 4) and use Logic's range where it differs.

### 4.1 EQ
| # | Logic | Suggested name | Face | Advanced | Display | DSP / notes | Effort |
|---|---|---|---|---|---|---|---|
| 13 | Linear Phase EQ | (no new plug-in) | — | — | — | **Covered by Channel EQ's Linear phase mode.** Add a menu entry "Linear Phase EQ" that inserts Channel EQ in that mode | XS |
| 14 | Single-Band EQ | **One Band EQ** | Shape (all Channel EQ shapes), Freq 10 Hz–30 kHz, Gain ±30 dB, Q 0.025–40 | Slope 6–96 | small EQ display | Reuses the Channel EQ band engine with 1 band | XS |
| 15 | Match EQ | **Match EQ** | Learn Reference, Learn Current, Match, Apply % 0–200 (**100**) | Smoothing 0–100 %, Resolution (FFT 4k–32k), Phase linear/minimum, L/R or M/S, Hide/edit curve | Reference, current and filter curves; editable curve | Averaged long-term spectrum (FFT) → difference → smoothed → linear-phase FIR (or minimum-phase) | M |
| 16 | Vintage Console EQ | **Console EQ** | High shelf (gain ±16 dB, 10/12/16 kHz), Mid bell (gain ±18, 0.36–7.2 kHz), Low shelf (gain ±16, 35/60/110/220 Hz), High-pass (off/50/80/160/300 Hz) | Output, phase invert, oversampling | curve | British console-style EQ with interacting stepped frequencies; mild saturation | M |
| 17 | Vintage Graphic EQ | **Graphic EQ** | 10 band sliders ±12 dB (31.5 Hz … 16 kHz) or 31-band mode | Q constant/proportional, output | slider bank + curve | Graphic EQ; proportional-Q bells | S |

### 4.2 Dynamics
| # | Logic | Suggested name | Face | Advanced | Display | DSP / notes | Effort |
|---|---|---|---|---|---|---|---|
| 18 | Adaptive Limiter | **Loud Limiter** | Gain 0–24 dB (**0**), Out Ceiling −20–0 dB (**−0.1**), Mode Optimal Lookahead / Low Latency | True peak detection, Remove DC | level history (reuse Limiter) | Soft, "analog-feel" limiter: program-dependent soft clipping + lookahead | S |
| 19 | Expander | (Noise Gate, Expander mode) | — | — | — | **Covered by Noise Gate mode = Expander.** Menu alias | XS |
| 20 | Enveloper | **Transient Shaper** | Attack gain ±100 % (**0**), Release gain ±100 % (**0**), Output | Threshold −100–0 dB, Attack time 0–200 ms, Release time 0–10 s, Lookahead 0–30 ms, side-chain filter | level history with attack and release regions coloured | Envelope-follower transient designer: fast vs slow envelope difference drives gain | S |
| 21 | Multipressor | (Multi-Band Compressor) | — | — | — | **Covered by Multi-Band Compressor** (Plan 1). Menu alias "Multipressor" | XS |
| 22 | DeEsser 2 | (De-esser) | — | — | — | **Covered by De-esser** (Plan 1) | XS |
| 23 | Surround Compressor | later | | | | Needs surround tracks (not in Pro Wave yet) | — |

### 4.3 Delay
| # | Logic | Suggested name | Face | Advanced | Display | DSP / notes | Effort |
|---|---|---|---|---|---|---|---|
| 24 | Stereo Delay | **Stereo Delay** | Time L, Time R (sync or 1–4000 ms), Feedback L/R 0–120 %, Dry/Wet | Crossfeed, LP/HP per side, Stereo phase, Beat sync | taps L/R (reuse Tape Delay display) | Two clean delays with crossfeed; = Tape Delay with Character "Clean digital" plus independent feedback | S |
| 25 | Echo | **Echo** | Time (sync), Repeat 0–100 %, Color −100–100, Dry/Wet | — | small | Simple delay with tone tilt | XS |
| 26 | Sample Delay | **Sample Delay** | Delay L/R 0–10,000 samples, Link | Units: samples/ms/meters | — | Integer + fractional delay for phase alignment | XS |
| 27 | Delay Designer | **Tap Designer** | Taps display (up to 26 taps, drag time/level), Feedback, Dry/Wet | Per tap: level, pan, filter (HP/LP, Q), pitch transpose, flip L/R; sync grid; tap-in from a pad | taps on a time line, editable like nodes | Multi-tap delay with per-tap filter and pitch shift (granular or delay-line pitch shift) | L |

### 4.4 Reverb
| # | Logic | Suggested name | Face | Advanced | Display | DSP / notes | Effort |
|---|---|---|---|---|---|---|---|
| 28 | ChromaVerb | **Prism Verb** | Room type menu (14 types: Room, Chamber, Hall, Plate, Vocal hall, Smooth, …), Decay 0.1–100 s, Size, Brightness/Damping, Dry/Wet | Predelay (sync), Attack, Density, Distance, Width, Mod speed/depth, damping EQ (6-band), output EQ, Freeze | animated decay-by-frequency display + damping EQ curve (reuse Space Designer display) | Algorithmic reverb: FDN (16-line Hadamard/Householder) with per-band damping, early reflections per room type, modulation. **The algorithmic engine is also Space Designer's "Algorithmic" mode** (Plan 1 §5.10) | L |
| 29 | SilverVerb | **Simple Verb** | Reverb time, Spread, Dry/Wet | HP/LP cut, Mod rate/depth, Predelay | — | Light algorithmic reverb (reuse the engine, fewer lines) | S |
| 30 | EnVerb | **Shape Verb** | Envelope (Attack, Hold, Decay), Density, Dry/Wet | Predelay, Spread, HP/LP, Crossover low/high | envelope drawing | Reverb with a drawn amplitude envelope | M |
| 31 | Quantec Room Simulator (11.1+) | later / maybe | | | | Apple-specific model; skip unless Traven asks. Our algorithmic engine covers the use | — |

### 4.5 Distortion and colour
| # | Logic | Suggested name | Face | Advanced | Display | DSP / notes | Effort |
|---|---|---|---|---|---|---|---|
| 32 | ChromaGlow | **Glow** | Model menu (5 analog colours: Tube, Tape, Console, Transformer, Warm), Drive 0–100 %, Saturation tone, Dry/Wet | Input/Output, Filter (HP/LP), oversampling | small drive curve | Use the Saturation engine (Plan 1 §5.8) with 5 tuned single-band presets and a nicer face | S |
| 33 | Distortion | **Distortion** | Drive 0–50 dB, Tone, Output | — | transfer curve | Reuse the Saturation engine, style "Hard clip" | XS |
| 34 | Distortion II | **Classic Dist** | Pre-boost, Drive, Tone, Type (Growl/Bity/Nasty) | — | — | 3 waveshapers | XS |
| 35 | Overdrive | (Saturation) | — | — | — | Covered (the old Overdrive is now Saturation) | XS |
| 36 | Bitcrusher | **Crusher** | Resolution 1–24 bit, Downsampling 1–50×, Drive, Dry/Wet | Mode (Folded, Clip, Wrap), Clip level | waveform before/after | Quantize + sample-and-hold decimation (no anti-alias on purpose) | S |
| 37 | Clip Distortion | **Clipper** | Drive, Tone, Symmetry, Dry/Wet | HP/LP before and after | transfer curve | Asymmetric soft clipper with pre/post filters | S |
| 38 | Phase Distortion | **Phase Dist** | Cutoff, Resonance, Intensity, Mix | Mono, Phase, Max modulation | — | Delay line modulated by its own LP-filtered signal | S |
| 39 | Exciter | **Exciter** | Frequency 1–12 kHz, Harmonics 0–100 %, Dry/Wet | Colour 1/2 | — | HP band → saturation → added back | XS |
| 40 | SubBass | **Sub Gen** | Mode (Octave −1, −2, both), Amount, Low freq, Dry/Wet | Center/bandwidth per octave | — | Octave divider (zero-cross) + LP, or pitch-tracked sine | S |

### 4.6 Modulation
| # | Logic | Suggested name | Face | Advanced | DSP | Effort |
|---|---|---|---|---|---|---|
| 41 | Flanger | **Flanger** | Rate (sync), Depth, Feedback ±100 %, Dry/Wet | Delay 0.1–10 ms, Stereo phase, HP/LP, Through-zero | Modulated short delay | S |
| 42 | Ensemble | **Ensemble** | Voices 2–8, Rate, Depth, Dry/Wet | Spread, Phase, LFO2 + random | Multiple modulated delays | S |
| 43 | Microphaser | **Micro Phaser** | Rate, Depth, Feedback | — | 4-stage phaser, low CPU | XS |
| 44 | Modulation Delay | **Mod Delay** | Delay, Rate, Depth, Feedback, Dry/Wet | Flanger/Chorus mode, Stereo, LFO shape, sync | Generic modulated delay (covers chorus/flange/vibrato) | S |
| 45 | Ringshifter | **Ring Shift** | Mode (Ring mod / Freq shift), Frequency ±5 kHz, Dry/Wet | Oscillator wave, Side chain, Envelope follower, LFO, Delay/Feedback | Hilbert-transform frequency shifter + ring modulator | M |
| 46 | Rotor Cabinet | **Rotary** | Speed (Chorale/Tremolo/Brake), Acceleration, Horn/Drum balance | Mic angle and distance, cabinet type | Leslie-style: doppler delay + AM per rotor, separate horn/drum rates | M |
| 47 | Scanner Vibrato | **Scan Vibrato** | Type V1/V2/V3/C1/C2/C3, Dry/Wet | Rate, Stereo phase | Organ scanner vibrato (delay-line bank) | S |
| 48 | Spreader | **Spreader** | Intensity, Speed, Channel delay | Mode | Stereo widening by modulated delay offset | XS |
| 49 | Tremolo | **Tremolo** | Rate (sync), Depth, Shape (sine→square), Dry/Wet | Stereo phase, Symmetry, Smoothing, Offset | LFO amplitude modulation | XS |

### 4.7 Filter, pitch, spectral, multi-FX
| # | Logic | Suggested name | Face | Advanced | DSP | Effort |
|---|---|---|---|---|---|---|
| 50 | AutoFilter | (Filter + modulation) | — | — | **Covered by Filter** (Plan 1 §5.7) with an "Auto Filter" preset bank (LFO + envelope follower on cutoff) | XS |
| 51 | Fuzz-Wah | **Wah Fuzz** | Wah Mode (Auto, Pedal), Wah Freq, Q, Fuzz Gain, Fuzz on/off | Wah model, Comp, Envelope sens | Wah (peak filter) + compressor + fuzz | S |
| 52 | Spectral Gate | **Spectral Gate** | Threshold, Center freq, Bandwidth, Dry/Wet | Super/Sub band processing (gain, resolution, LFO) | Gate inside a band; out-of-band processing | M |
| 53 | EVOC 20 Filterbank | **Formant Bank** | 20-band formant filter: Shift, Resolution, Bands 5–20 | Formant LFO, Stretch | Bandpass bank with movable formants | M |
| 54 | EVOC 20 TrackOscillator | **Track Vocoder** | Analysis in (side chain), Synthesis source (osc/noise/input), Formant shift | Bands, Q, sibilance, release | Channel vocoder (envelope followers → carrier bands) + pitch tracker | L |
| 55 | Pitch Shifter | **Pitch Shifter** | Semitones ±24, Cents ±100, Dry/Wet | Timing (Auto, Manual), Delay, Crossfade, stereo link | Granular / PSOLA pitch shift | M |
| 56 | Pitch Correction | **Pitch Fix** | Key/scale menu, Response 0–100 (speed), Detune ±100 cents | Exclude notes on a keyboard strip, Ref pitch, Formant | Pitch detection (YIN) + PSOLA correction toward scale notes. Graphical pitch editing is Flex Pitch (separate, not a plug-in) | L |
| 57 | Vocal Transformer | **Voice Shaper** | Pitch ±24, Formant ±24, Dry/Wet | Robotize, Mono, Grain size | PSOLA with independent formant shift | M |
| 58 | Phat FX | **Fat FX** | Module chain (Filter, Distortion, Compressor, EQ, Bit crusher, Mod), per-module 2–3 knobs | Mod sources (LFO, env follower, step) | Serial chain on the modulation system | M |
| 59 | Step FX | **Step FX** | Step sequences for Cutoff, Volume, Pan (+ effects), XY pad, Dry/Wet | Per-lane rate/length, glide, effects | Step-modulated filter, amp and pan + simple FX | M |
| 60 | Remix FX | **Remix FX** | XY pads: Filter, Wobble, Orbit, Repeater, Reverse, Scratch, Tape stop, Gate, Downsample | Sync, quantize | Performance FX on buffers, tempo-synced | M |

### 4.8 Imaging, utility, metering
| # | Logic | Suggested name | Face | Advanced | DSP | Effort |
|---|---|---|---|---|---|---|
| 61 | Stereo Spread | **Stereo Spread** | Order (bands 4–12), Intensity, Lower/Upper freq | — | Alternates frequency bands left/right | XS |
| 62 | Direction Mixer | **Stereo Tool** | Input (LR / MS), Spread 0–2, Direction ±180° | Swap L/R, mono | M/S width and rotation | XS |
| 63 | Gain | **Gain** | Gain ±50 dB, Phase invert L/R, Mono, Swap | Balance | Trivial | XS |
| 64 | Test Oscillator | **Test Tone** | Waveform (sine, square, saw, noise white/pink), Freq, Level | Sweep (start, end, time), Phase | Oscillator generator | XS |
| 65 | I/O | **I/O** | Output (to hardware), Input (from hardware), Latency detect | Volume, Mono | Hardware insert with round-trip latency measure | M |
| 66 | Loudness Meter | **Loudness** | M, S, I, LRA, True peak, Target | Scale EBU/K-14 | BS.1770-4 (Plan 1 A1 code) | S |
| 67 | MultiMeter | **Analyzer** | Spectrum (1/3 oct or FFT), Goniometer, Correlation, Level | Peak hold, ballistics | GPU meters | M |
| 68 | Level Meter | **Level Meter** | Peak + RMS bars | Hold, scale | | XS |
| 69 | Correlation Meter | **Correlation** | −1…+1 bar | — | | XS |
| 70 | Tuner | **Tuner** | Note + cents, Reference 415–465 Hz (**440**) | Mute output, temperament | Pitch detection (YIN) | S |
| 71 | BPM Counter | **BPM Counter** | Detected BPM | — | Onset detection + autocorrelation | S |
| 72 | Down Mixer, Multichannel Gain, Spatial Audio Monitoring, Binaural Post-Processing, Surround MultiMeter | later | | | Need surround / immersive support first | — |
| 73 | Auto Sampler | later | | | Plays a MIDI instrument and records it into a Sampler instrument; needs Sampler done | — |

### 4.9 Amps and pedals
| # | Logic | Suggested name | Notes | Effort |
|---|---|---|---|---|
| 74 | Bass Amp Designer | **Bass Room** | Same engine as Amp Room with bass amps, a DI/amp blend, compressor, graphic EQ and parametric EQ | L |
| 75 | Pedalboard | **Pedal Rack** | A rack of our own drawn pedals, drag to order, with Splitter and Mixer lanes. Logic has about 35 stompboxes; ours re-use engines above, see the table below | L |

**Pedal Rack pedals (ours, by type; each a small face of 2–4 knobs):**
- **Distortion (12):** use the Saturation styles:
  - **Fuzz:** Candy Fuzz, Happy Face Fuzz, Monster Fuzz, Octafuzz, Fuzz Machine;
  - **Drive:** Hi-Drive, Vintage Drive, Grit;
  - **Distortion:** Double Dragon, Grinder, Rawk!, Tube Burner.
  Our own names, e.g. "Sugar Fuzz", "Grin Drive".
- **Pitch:** Octave (Dr Octave), Whammy-style (Wham).
- **Modulation (12):** reuse §4.6 engines:
  - chorus ×2, flanger ×2, phaser ×3, ring mod, rotary/vibe ×2, tremolo ×2.
- **Delay:** Blue Echo, Spring Box (spring reverb), Tie Dye, Tru-Tape: reuse Echo / Tape Delay /
  spring reverb (new, small: a dispersive allpass chain).
- **Filter:** Auto-Funk (envelope filter), Classic Wah, Modern Wah, Graphic EQ.
- **Dynamics:** Squash Compressor.
- **Utility:** Mixer, Splitter.

## 5. Missing instruments (Wave 3)
Each needs our own sounds. Sampled ones need recordings we own or license; budget for it.

| # | Logic | Suggested name | What it is | Face (main) | Effort |
|---|---|---|---|---|---|
| 76 | Retro Synth | **Retro** | 4 engines: Analog, Sync, Table, FM | Engine, Osc shape, Cutoff, Reso, Env, Glide | M |
| 77 | ES2 | **Synth 2** | 3 oscillators (+ digiwave), 2 filters, vector envelope, 10-slot mod router | Osc mix (triangle), Cutoff 1/2, Reso, Drive, Env | L |
| 78 | ES1 | **Synth 1** | 1 osc + sub, multimode filter | Wave, Sub, Cutoff, Reso, ADSR | S |
| 79 | ES E / ES M / ES P | **Ensemble Synth / Mono Synth / Poly Synth** | Small analog-style synths | 3–5 knobs each | S each |
| 80 | EFM1 | **FM 1** | 2-operator FM | Harmonic, FM depth, Env, Sub | S |
| 81 | Alchemy | **Alchemy-class "Alloy"** | Additive / spectral / granular / sampler / VA sources ×4, morphing, huge mod matrix, arpeggiator, effects | Performance face: 8 macro knobs + XY pads; full edit view behind Advanced | XL |
| 82 | Sculpture | **Sculpt** | Physical modelling of a string with exciters and objects | Material pad (XY), Object 1–3, Pickups, Body EQ | XL |
| 83 | Vintage B3 | **Tonewheel Organ** | Drawbars ×9, percussion, vibrato/chorus, rotary | Drawbars, Perc, Vibrato type, Rotary speed | M (our `synth.rs` organ is a start) |
| 84 | Vintage Clav | **Clav** | Plucked-string model | Model, Pickups, Damper, Wah | M |
| 85 | Vintage Mellotron | **Tape Keys** | Tape-replay sampler | Sound, Tone, Speed | M (needs recordings) |
| 86 | Studio Piano | **Studio Piano** | Multi-mic sampled piano | Mic mix (3), Pedal noise, Key noise, Release, Resonance | L (needs recordings) |
| 87 | Studio Bass | **Studio Bass** | 6 sampled basses | Model, Tone, Pickup, Amp | L (needs recordings) |
| 88 | Studio Strings / Studio Horns | **Studio Strings / Horns** | Articulation-switching sections | Articulation, Expression, Vibrato, Release | L each (recordings) |
| 89 | Drum Kit Designer | **Drum Kit** | Sampled acoustic kits with a kit view | Click a drum: Tune, Damp, Gain; kit pieces menu | L (recordings) |
| 90 | Drum Synth | **Drum Synth** | Synthesized drums per pad | Model, Tone, Decay, Click | M |
| 91 | Ultrabeat | **Beat Synth** | 25-voice drum synth + step sequencer | Pad, Osc 1/2, Noise, Filter, Env, Step grid | L |
| 92 | Klopfgeist | **Click** | Metronome synth | Tune, Damp, Level | XS |
| 93 | EVOC 20 PolySynth | **Vocoder Synth** | Vocoder with a built-in synth | Formant shift, Bands, Synth wave | L |
| 94 | External Instrument | **External Instrument** | Routing (MIDI out + audio in) | MIDI port/channel, Input, Latency | S |

## 6. Testing rules for every plug-in in this plan
- **Null and response tests:** for every filter shape and every EQ/filter plug-in, the response
  drawn = the response measured within 0.1 dB.
- **No NaN/Inf:** process 1 second each of silence, full-scale noise and a full-scale sine at
  20 Hz and 20 kHz. Check for NaN/Inf and for output above +24 dBFS (AGENTS.md §7).
- **No allocation** in `process_block` (`assert_no_alloc`).
- **Automation:** sweep every parameter 0→1 over 1 second; no clicks (max sample-to-sample jump
  bounded).
- **Latency:** the reported latency equals the measured impulse delay.
- **Preset round trip:** save, load, compare all ids.
- **Tempo sync:** at 60/120/174 BPM the measured period equals the note value within 1 sample.
- **Pitch tools:** a sine at A3 shifted +12 measures A4 ± 2 cents.
- **Instruments:** 32-voice polyphony stress test with no dropouts at 128-sample buffers on
  Traven's M1 (report the CPU %), plus release tails, pitch bend and sustain pedal.

## 7. Suggested order (after Plan 1)
1. **Wave 1, re-skins** (§3): the Synth window first, then Tube EQ, Chorus, Phaser, the MIDI FX,
   Quick Sampler, Drum Machine, E-Piano, SoundFont. Amp Room once Traven decides the faceplate
   question.
2. **Wave 2a, quick wins** (XS/S, mostly reuse):
   - menu aliases 13, 19, 21, 22, 35, 50;
   - Gain, Test Tone, Level Meter, Correlation, Tremolo, Echo, Sample Delay, Stereo Tool,
     Stereo Spread, Spreader, Distortion, Classic Dist, Exciter, One Band EQ, Glow, Loudness,
     Tuner.
3. **Wave 2b, mixing tools:** Prism Verb (the algorithmic engine also unlocks Space Designer's
   Algorithmic mode), Stereo Delay, Transient Shaper, Loud Limiter, Graphic EQ, Console EQ,
   Match EQ, Flanger, Ensemble, Mod Delay, Crusher, Clipper, Sub Gen, Analyzer.
4. **Wave 2c, bigger ones:** Tap Designer, Pitch Shifter, Voice Shaper, Pitch Fix, Ring Shift,
   Rotary, Scan Vibrato, Wah Fuzz, Spectral Gate, Formant Bank, Track Vocoder, Fat FX, Step FX,
   Remix FX, Simple Verb, Shape Verb, Phase Dist, Micro Phaser, BPM Counter, I/O.
5. **Wave 2d, amps and pedals:** Bass Room, Pedal Rack.
6. **Wave 3, instruments:** Retro, Synth 1, small synths, FM 1, Tonewheel Organ, Clav, Drum
   Synth, Click, Beat Synth, Synth 2; then the sampled ones (once recordings exist), then Alloy and
   Sculpt.
7. **Later:** surround and immersive tools, Auto Sampler, Quantec-style reverb.

## 8. What to send Traven at each step
- A short list per batch: 🔴/🔵/🟡 per plug-in, one PNG per window.
- One question at a time when a decision is his: final names, the Amp Room faceplates, buying vs
  recording samples.
