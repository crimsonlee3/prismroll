# Stock plug-ins overhaul — Step 0 report (take stock first)

2026-11-21, for Traven. Nothing has been changed yet.
Status: 🟢 done · 🟡 partly / in progress · 🔴 missing.

**Goal (Traven's brief):** overhaul the GUI of every stock plug-in so it looks, feels and works almost
exactly like the FabFilter line, with the same depth of features. It must stay smooth, at the
display's full refresh rate.

**IP boundary, agreed:**
- Copy the feel, the layout ideas, the workflow and the capabilities.
- Take nothing out of FabFilter's files: no images, shaders, code or fonts.
- Use none of their names or logos. Our own artwork, fonts and branding.

## 1. How Pro Wave's stock plug-ins work today

| Part | Where | How it works |
|---|---|---|
| Effects (DSP) | `crates/prowave-engine/src/fx.rs` (+ `pult_eq.rs`, `convolver.rs`) | One `FxKind` enum with 14 effects. Each has a fixed table of settings (`ParamInfo`: name, min, max, default, unit, log scale), **at most 32 settings** (`MAX_FX_PARAMS`). Processing is **one sample at a time** (`process(l, r)`), lock-free, on the audio thread. |
| Effect windows (GUI) | `crates/prowave-app/src/fx_ui.rs` (2,000 lines); Space Designer in `space_designer_ui.rs` (2,050) | **egui**, immediate mode: the whole window is redrawn from the settings each frame. One fixed-size window per effect: name bar, a small display (150 px), a row of knobs. |
| Drawing path | eframe + **wgpu** | On macOS wgpu draws through **Metal**. Shapes are tessellated on the CPU and drawn on the GPU; text is sharp at any scale. Repaints are on demand, every frame while playing. **Not checked yet:** whether we present at 120 Hz on ProMotion screens. |
| Settings and automation | `model::Insert.params[32]`; `AutoTarget::Fx { slot, param }`; `automation::moved / released` | Every setting is automatable. A window collects `Edit`s and `finish()` writes them through the automation path, so Touch, Latch and Write record knob moves. A played lane locks its knob. |
| Meters into the GUI | `mixer::Meters` | Per track: post-fader peaks, **one gain-reduction number** (dB) and one input level. **No spectrum, no level history, no sidechain level.** |
| Presets | — | **No preset system for effects.** Space Designer has its own IR and mastering presets. There are instrument patches, plus Reset in each window. |
| Compare / undo inside a plug-in | `space_designer_ui.rs` only | Space Designer already has a top bar with Compare, Copy, Paste, Undo, Redo and View (size). The other effects have only Bypass and Reset. The app-wide Undo covers every setting change. |
| Instruments | `crates/prowave-engine/src/synth.rs`, `sampler.rs`, `drum_machine.rs`, `epiano.rs`, `soundfont.rs`, `sf2.rs` | Instrument UIs: **Drum Machine** (`drum_machine_ui.rs`), **Quick Sampler** (`quick_sampler_ui.rs`). **The Synth has no editing window at all**; it is played from patches only. Electric Piano and SoundFont have no window either. |
| FFT | `convolver.rs` has its own FFT (for Space Designer) | It can be reused for an analyzer. No analyzer exists yet. |

**What this means for the overhaul:**
- egui on wgpu/Metal is fast enough for FabFilter-style displays. The bottlenecks are data, not drawing:
  1. Spectrum and level history need a **lock-free tap** from the audio thread to the GUI. Nothing sends audio to the GUI today.
  2. A Pro-Q-style EQ with up to 24 bands needs about 5 settings a band, which is more than the **32-setting limit**. Raising the limit changes the project file and the automation targets.
  3. **Per-sample processing** limits oversampling, linear phase and lookahead modes. Those need block processing inside the effect, with its latency reported. Pro Wave already compensates plug-in latency.

## 2. Every stock plug-in and its FabFilter counterpart

| Pro Wave plug-in | Closest FabFilter | Notes |
|---|---|---|
| **Channel EQ** (3 bands: low shelf 120 Hz, bell, high shelf 8 kHz) | Pro-Q | Should become our Pro-Q-class EQ |
| **Multi-Band EQ** (6 bands: shelf, 4 bells, shelf) | Pro-Q | Merge with Channel EQ into one EQ |
| **Pult EQ** (Pultec-style) | none (vintage) | Family style, keep the vintage controls |
| **Compressor** | Pro-C | |
| **Multi-Band Compressor** (3 bands) | Pro-MB | |
| **Noise Gate** | Pro-G | |
| **Limiter** | Pro-L | |
| **Space D / Space Designer** (convolution reverb) | Pro-R (algorithmic) | Space Designer has its own large window; restyle it, keep convolution |
| **Tape Delay** | Timeless | |
| **Chorus** | none (Timeless-style) | Family style |
| **Phaser** | none | Family style |
| **Overdrive** | Saturn | Should become our Saturn-class saturation |
| **Amp Designer** | Saturn (amp styles) | Its faceplate is skeuomorphic on purpose; re-skin in the family style or keep as a "vintage" exception (your call) |
| **Filter** (LP/HP/BP, 2-pole) | Volcano | |
| **De-esser** | Pro-DS | **🔴 We have none.** New plug-in needed |
| **Synth** (subtractive + drawbar organ) | Twin | **🔴 No window at all** |
| **Sampler / Quick Sampler** | none | Family style (Quick Sampler window exists) |
| **Drum Machine** | none | Family style (window exists) |
| **Electric Piano, SoundFont player** | none | Family style; no window today |
| MIDI FX (Scripter, Modulator, …) | none | Family style, lower priority |

## 3. Gap lists (what FabFilter does that ours doesn't yet)

### Shared across every plug-in

| Feature | Status |
|---|---|
| Large interactive display taking most of the window | 🔴 (150 px picture, mostly read-only) |
| Real-time analyzer (pre / post / sidechain, FFT size, tilt, freeze, peak hold) | 🔴 (no audio-to-GUI tap) |
| Draggable nodes: click to add, drag, wheel for Q, modifiers for fine moves and single-axis | 🔴 |
| Floating panel next to the selected band | 🔴 |
| Knobs: hover glow, value pop-up, **type-in entry**, double-click reset, Shift fine, wheel | 🟡 (drag + double-click only) |
| Sliders, toggles, dropdowns in the family style | 🔴 |
| Top bar: presets (search, favourites), undo/redo history, A/B (+ C/D) with copy, help mode, settings | 🟡 (Space Designer has Compare/Copy/Paste/Undo/Redo; others: Bypass + Reset) |
| Bottom bar: MIDI learn, quality/latency mode, oversampling, channel mode (stereo/L/R/M/S), in/out gain, auto gain, wet/dry | 🔴 (MIDI learn doesn't exist anywhere in Pro Wave) |
| Resizable window S/M/L/XL/fullscreen, sharp on Retina | 🟡 (Space Designer has View size; egui is sharp at any scale) |
| Level, gain-reduction and loudness meters with proper ballistics | 🔴 (one GR number per track) |
| 120 Hz on ProMotion | 🟡 to verify |
| Effect presets (factory + user, saved with the project and as files) | 🔴 |
| Mid/side and per-channel processing | 🔴 |
| Sidechain input | 🔴 (no sidechain routing in Pro Wave yet) |

### Per plug-in

**EQ (Channel EQ + Multi-Band EQ → Pro-Q class)**
- UI 🔴:
  - Curve editor with draggable bands (today, only dots drawn).
  - Per-band panel; band solo; band on/off.
  - Pre/post analyzer and spectrum grab.
  - Collision display.
  - Piano display and note snapping.
  - EQ match.
- DSP 🔴:
  - Up to 24 bands, with free choice of type per band (bell, shelves, cuts, notch, band pass, tilt, flat tilt).
  - Slopes from 6 to 96 dB/oct and a brickwall.
  - Zero-latency (analog-matched), natural phase and linear phase modes.
  - Dynamic EQ per band, per-band stereo placement (L/R/M/S), auto gain.
  - 🟢 Bell and shelves exist.

**Pult EQ**
- UI 🟡: knobs, plus the curve.
- DSP 🟢: the modelled EQ exists.
- Gap 🔴: family-style re-skin; oversampling.

**Compressor (→ Pro-C class)**
- UI 🔴:
  - Scrolling level / gain-reduction history.
  - Knee display with a draggable threshold.
  - Sidechain EQ display.
  - Meters with ballistics.
- DSP:
  - 🟢 threshold, ratio, attack, release, make-up.
  - 🔴 knee, range, hold, lookahead, styles (clean, classic, opto, vocal, mastering, bus, punch, pumping), sidechain input and sidechain EQ, M/S, oversampling, auto gain, auto release, wet/dry.

**Multi-Band Compressor (→ Pro-MB class)**
- UI 🔴:
  - Draggable bands and crossovers on a spectrum.
  - Per-band panels.
  - Per-band GR in the display.
- DSP:
  - 🟢 3 bands with fixed crossovers (adjustable) and threshold/ratio/gain.
  - 🔴 up to 6 bands, compress or expand, dynamic phase / linear phase, per-band attack/release/knee/range, sidechain, M/S.

**Noise Gate (→ Pro-G class)**
- UI 🔴: level history with the threshold line, the threshold drag, meters.
- DSP:
  - 🟢 threshold, range, attack, hold, release.
  - 🔴 expander and ducking modes, ratio, knee, lookahead, sidechain + filters, styles.

**Limiter (→ Pro-L class)**
- UI 🔴: scrolling waveform with the GR overlaid, loudness meters (LUFS short-term/integrated, true peak).
- DSP:
  - 🟢 gain, ceiling, release, 2 ms lookahead.
  - 🔴 styles, true-peak limiting, oversampling, dither, unity-gain monitoring, loudness targets.

**Space Designer (→ Pro-R feel)**
- UI 🟡: big custom window with envelopes. Needs the family re-skin.
- DSP 🟢: convolution.
- Gap 🔴:
  - Decay-rate EQ display ("decay vs frequency").
  - An algorithmic reverb mode, if you want true Pro-R behaviour.

**Tape Delay (→ Timeless class)**
- UI 🔴: tap / echo display with draggable times, filter display, modulation sources.
- DSP:
  - 🟢 time, feedback, tone, ping-pong, mix.
  - 🔴 tempo sync, dual delay lines, filters in the feedback, drive, modulation (LFO/envelope/XY with drag-and-drop routing).

**Chorus / Phaser**
- UI 🔴: animated LFO displays.
- DSP:
  - 🟢 basic.
  - 🔴 tempo sync, stereo width, voices, a modulation matrix in the family style.

**Overdrive (→ Saturn class)**
- UI 🔴: multiband display with draggable crossovers, distortion-style picker, a shape graph.
- DSP:
  - 🟢 drive, tone, level, mix.
  - 🔴 many styles (tube, tape, amp, …), multiband, oversampling, feedback, dynamics, modulation.

**Amp Designer**
- UI 🟢: faceplate (Logic-style).
- DSP 🟢: amps, cabinets, mic, oversampling.
- 🔴 Decide whether it joins the family style.

**Filter (→ Volcano class)**
- UI 🔴: draggable cutoff/resonance node on the response curve, filter routing, modulation display.
- DSP:
  - 🟢 1 filter, LP/HP/BP, 12 dB/oct.
  - 🔴 up to 4 filters, slopes, styles, routing (serial/parallel/stereo/M/S), modulation (LFO, envelope, XY), drive.

**De-esser (→ Pro-DS)**
- 🔴 Missing entirely: new DSP and UI.

**Synth (→ Twin class)**
- 🔴 No editor window.
- The DSP has a subtractive voice and an organ.
- 🔴 Modulation drag-and-drop, oscillator, filter and envelope displays, the patch browser in the family style.

**Sampler, Quick Sampler, Drum Machine, Electric Piano, SoundFont**
- 🟡 Two have windows.
- 🔴 Family re-skin; windows for Electric Piano and SoundFont.

## 4. Suggested order (for after the design system is approved)
1. **Foundations**, shared by every plug-in:
   - the family look (colours, type, knobs, sliders, toggles, dropdowns, type-in, help mode);
   - the top bar: presets, undo/redo, A/B/C/D, help, size;
   - the bottom bar: wet/dry, in/out gain, channel mode, quality;
   - the meters, and a lock-free audio→GUI tap feeding the analyzer and level history;
   - a 120 Hz check on ProMotion.
2. **EQ to Pro-Q class**: the flagship, and it exercises nodes, the analyzer and floating panels. Raise the 32-setting limit first. That is a project file format change, so automation lanes and old projects must migrate.
3. **Compressor → Limiter → Gate**: the shared dynamics display and meters.
4. **Multi-Band Compressor, Filter, Overdrive/Saturation, Delay**.
5. **Space Designer** re-skin, **De-esser** (new), Chorus/Phaser.
6. **Instruments**: a Synth window first, then the sampler family.

## 5. Step 1: research
Studying the FabFilter plug-ins you have installed needs your **Mac online**: Craft Anything runs there, and so do the plug-ins.

**Approach:**
1. Open each plug-in in a host and take screenshots.
2. Send in sweeps, noise and steps, and measure the analyzer's speed and decay, the filter shapes, the drag speeds, the animation timings and the meter fall-back.
3. Read FabFilter's public manuals for the full interaction lists.

Nothing will be extracted from their files; this is black-box behaviour only.

**The output** is a design system document for your approval before building:
- colours, gradients, type, spacing, corner radius, line weights, glow and shadow;
- the meters;
- every interaction, with every modifier key.

**Draft already in hand (uncommitted):** a first pass of the shared look (`fx_look.rs`: slate gradient, glowing-arc knobs, display frame, value bubbles), and a screenshot mode that photographs any effect window (`PROWAVE_SHOT_SCENE=mixfx:<name>`). Both are on hold until the design system is approved.
