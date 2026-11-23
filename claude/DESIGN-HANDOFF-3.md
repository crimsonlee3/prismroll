# DESIGN-HANDOFF-3: our versions of the Logic stock effects with no equivalent

For DeepSeek. Build order: DSP crate first (already written + tested), then the four screens.
Status: designs 🟡 (made, Traven has not approved), DSP 🟡 (14 unit tests pass, **not heard by ear**), engine wiring 🔴, GUI 🔴.
Rules unchanged from DESIGN-HANDOFF-2: our own artwork and names, tokens from `plugin-design/round2` (accent #5b9bff, Inter + JetBrains Mono, glass panels, lit knobs), every `tr()` string needs 16 translations, never claim it works until Traven has seen/heard it.

## Our names (Logic names are working names for the import map only)
| Ours | Logic's | Type |
|---|---|---|
| Colour Verb | ChromaVerb | reverb, full control set |
| Silk Verb | SilverVerb | reverb, simple |
| Flanger | Flanger | modulation |
| Arpeggiator | Arpeggiator | MIDI effect |
Add the four to the `.logicx` import map in `ANALOG-LOGIC-CONVERSION.md` (Logic name → ours). Parameter-by-parameter mapping must be checked against Logic's own UI when Traven opens one (not yet verified, names below are by design intent).

## Files
- Boards: `plugin-design/round3/*.dc.html`, PNGs `png/` (2×) and `png@1x/`, generator `generators/gen4_logicfx.py` (+ gen3.py helpers).
- DSP: `claude/round3-dsp/` standalone crate, no deps: `flanger.rs`, `arp.rs`, `verb.rs` (shared 8-line FDN, `Verb` and `SilkVerb`). `cargo test` there = 14 green. Move the files into `prowave-engine` and hang them off the `FxKind` registry in `fx.rs`; the Arpeggiator is a MIDI effect, so it goes where MIDI FX run, not in the audio chain.

## 1. Colour Verb (900×640)
Display (left): polar plot, angle = frequency (60 Hz–16 kHz log over 300°), radius = time (0–3 s). Each of 120 spokes is one frequency: faint bar to where it has decayed, lit part to "now", colour warm→cool with frequency. Dashed ring = now. Centre shows decay time. Right: envelope (attack → decay, draggable A handle) and damping-by-frequency (two draggable points = low/high damp).
Controls: Room dropdown (Room, Stage, Hall, Cathedral, Plate…) + Dark/Neutral/Bright; Attack, Density, Size, Decay, Pre-delay, Distort, Stereo, Dry, Wet, Out; sliders Low cut, High cut, Low damp, High damp, Rate, Depth; Freeze, Reverse.
Engine: `Verb` covers decay, size, pre-delay, damping (low/high ratio + crossover), attack swell, distortion, mod, freeze, mix. **Not written yet:** density control, Reverse, low/high cut filters, stereo width beyond `spread`, room presets (set size/density/ER pattern). Tickets R1–R3 below.
Publish to GUI wait-free each block: per-band decay (8–16 values), current attack envelope, "now" time since last onset, output level. If publishing is not ready, draw the static tail from the parameters (it is a function of them).

## 2. Silk Verb (860×480)
Display: impulse response (early reflections as orange spikes, tail as a filled envelope). Controls: Pre-delay, Reverb time (large), Crossover, Low ratio, High ratio, Mix; sliders Early level, Room size, Density, Spread; Low cut / High cut toggles. Engine: `SilkVerb`. Same unwritten items as above for density and the cuts.

## 3. Flanger (860×520)
Display: live comb-filter response at the current LFO position over the post-analyzer spectrum, five fading ghost trails; LFO strip below with the playhead. Controls: wave Sine/Triangle/Random, Sync to tempo, Through-zero, Rate, Depth, Delay, Feedback (bipolar), Stereo phase, Low cut, Mix, Out.
Engine: `Flanger` complete (feedback high-pass, stereo phase, through-zero with delayed dry, random glide). Publish `gui_phase` and `gui_delay_ms` per block; the GUI computes the comb curve from them (formula in `board_flanger`). **Not written:** tempo sync (rate from note value: Hz = bpm/60/beats). Ticket F1.
Note: through-zero adds latency equal to the centre delay (≤ 10 ms) on the dry path; report it to PDC or document it.

## 4. Arpeggiator (900×560)
Step grid (16, up to 32): per-step velocity bar, on/off dot, tie, bar colour = pitch position. Switch the lane view Velocity / Gate / Pitch. Held notes (blue) and generated notes (green) on a 4-octave keyboard. Order Up, Down, Up/Down, Down/Up, Random, As played, Chord; Latch, Sync reset; Rate + Trip/Dot; Octaves, Gate, Swing, Velocity, Note length; Steps 1–32 Fixed/Free; Pattern menu with Random/Clear.
Engine: `Arp` complete for order, octaves, rate, gate, swing, latch, tie, per-step on/off and velocity, sample-accurate offsets (tested). **Not written:** triplet/dotted multiplier UI mapping (`rate_beats × 2/3` or `× 1.5`), Gate/Pitch lane values (only velocity is in `Step`; add `gate: f32, pitch: i8`), sync reset on note-on, host-transport restart (pass the block's beat position and realign `pos_beats`). Tickets A1–A3.

## Tickets
- R1 density (scale number of active diffusers/lines), R2 low/high cut (one-pole HP/LP on the wet), R3 room presets + Reverse (render the tail into a buffer and play it backwards).
- F1 Flanger tempo sync. A1 gate/pitch lanes. A2 sync reset + transport restart. A3 rate multipliers.
- X1 every parameter mapped through the existing param/automation system, 16-language `tr()` strings.
- X2 import: map Logic's four plug-ins to these units (names above), only once Traven has confirmed the parameter order from Logic's own windows.
- X3 **Listen test.** The DSP passes numeric tests (stable at max feedback, RT60 within range, comb null at the expected frequency, arp order and sample-accurate rate) but nobody has heard it. Traven decides if it sounds right; status stays 🟡 until then.

## Measurements
Use the same spacing as round 2: 14 px outer margin, 16 px panel radius, knob sizes 40–76 px as drawn, 34 px bottom bar, 44 px top bar. Read exact positions from the `.dc.html` files.
