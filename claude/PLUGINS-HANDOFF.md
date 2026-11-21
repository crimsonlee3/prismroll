# Stock plug-ins: handoff to the plug-ins department

Written at commit `48335f0` (build 37 installed, 748 app tests green). Everything below is
either **done and verified**, or **open with an acceptance test** — nothing is "probably fine".

Read in this order: this file → `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` (the look) →
`claude/STOCK-PLUGINS-STEP0-REPORT.md` (the gap inventory) → `claude/TEAM-PLAN.md` (ownership
rules). The mockups are the visual contract: `claude/plugin-design/*.dc.html`.

---

## 1. What exists now

### The windows are one shared design system, built to the mockups
`crates/prowave-app/src/fx_look.rs` — tokens taken from the mockups' own CSS/SVG: accent
`#5b9bff`, window `#141a26→#07090d` with the radial blue wash, 44 px top bar / 34 px bottom
bar, glass panels `rgba(19,25,35,.66)` with a white-8 % border, and the 80 px house knob
(r34 track, 3.2 px round-capped arc 7→5 o'clock, 5 px glow, r27 lit cap, 2.4 px indicator,
tracked caps label, mono value) with drag / Shift-fine / double-click / wheel / hover ring /
automated dot. Two real themes (dark = the mockups' numbers, light balanced independently),
persisted to `fx-theme.txt`. Window sizes S/M/L/XL scale the whole layer 0.82/1.00/1.16/1.34,
so M is pixel-identical to the mockup.

`crates/prowave-app/src/fx_ui.rs` — every built-in effect window recomposed on it: one top bar
(logo, name, preset field, undo/reset, redo, A/B/C/D, help, settings, close), a full-bleed
display, the glass control panel, the bottom bar. Per effect: EQ curve with numbered band orbs
and the floating band panel (real Shape/Slope menus, DYN RANGE, prev/next, value bubble);
dynamics get a dB grid, a knee/transfer panel and an IN/GR/OUT meter panel; modulation effects
get a generic display; Amp keeps its faceplate.

### The display is alive (this was the keystone)
`crates/prowave-engine/src/analyzer.rs` — 512-point FFT spectrum published at 50 Hz plus 2 s of
input peak / RMS / output level / gain reduction and level + GR traces. The audio side
preallocates everything and only writes fixed arrays; publication is through the existing
triple buffer, so the GUI skips frames and never blocks the writer. Measured **15.5 µs per
analysis, 2.07 µs amortised per 128-frame block (0.08 % of budget)**; a disabled tap costs one
relaxed atomic load. API: `AnalyzerTap` (audio side), `Analyzer`/`Spectrum`/`History` (GUI),
`Engine::analyzer(track)`, `watch_slot(n)` vs `watch_chain()`. Wired in `main.rs` for whichever
effect window is open.

### EQ is Pro-Q class
`crates/prowave-engine/src/eq.rs` — Channel EQ and MultiEq are ONE 12-band engine, 120
parameters, `index = band*10 + field`: On, Type (Bell, Low/High Shelf, Low/High Cut, Notch,
Band Pass, Tilt, All Pass), Freq (20–20 k, log), Gain (±18 dB), Q (0.1–40, log), Slope
(6/12/18/24/48 dB/oct), Dyn Range (−30…+30, sign = down/up), Dyn Threshold, Dyn Attack, Dyn
Release. `MAX_FX_PARAMS` is 128. Shapes match analytic responses within **0.1 dB** at
44.1/48/96 kHz; dynamic bands use a per-band detector and soft-knee gain computer; EQ latency 0.
UI: draggable nodes, click-empty-to-add a genuinely new band, wheel/Cmd for Q, real solo and
on/off, **Sketch** (draws a target curve, fits all 12 bands by least squares against the
engine's own `response_db`, one undoable edit, honest RMS caption), working range pills.

### Oversampling, measured
`crates/prowave-engine/src/oversample.rs` — Kaiser half-band FIR, 2×/4× (4× = two stages), on
Overdrive and Compressor, latency reported and **compensated** (`FxKind::latency_samples_with`,
`engine_sync::latency_of`), dry path delayed to match, 1× bypasses entirely. Alias floor on a
7 kHz hot sine at 48 kHz: **+0.1 dB off, −8.6 dB at 2×, −19.6 dB at 4×**. Latency 36/42 samples
(0.75/0.875 ms).

### Presets, A/B, MIDI Learn — saved with the project
`fx_presets.rs`: factory presets as data for every stock effect, user presets as one sanitised
JSON each under `<config>/prowave/fx-presets/`, per-insert preset name, four A/B/C/D snapshots,
persisted favourites. `midi_learn.rs`: CC+channel → (track, slot, param), one-shot learn,
applied through the same automation calls a knob uses (Touch/Latch/Write record). Project
format **version 2** with migration: old 5-param Channel EQ and 16-param MultiEq map onto bands
0–2 and 0–5 and **null-test within 1e-6**; automation lanes are rewritten by index *and*
normalised value so they drive the same band at the same Hz/dB; MIDI-learn indices and snapshots
migrate; v2 files are never migrated; an old build refuses a v2 file cleanly.

### Proof that nothing else moved
`the_effects_that_were_not_extended_sound_exactly_as_before` pins FNV-1a checksums from the
previous build for Compressor, MultiComp, Reverb, Delay, Chorus, Phaser, Overdrive, Filter,
Gate, Limiter, Amp and PultEq. Keep that test alive; extend it for every new effect.

---

## 2. Open work, with acceptance criteria

### A. Per-band stereo placement (smallest real gap)
The band panel's `↔` control is disabled because the 12-band layout has no pan/width field.
**Do:** add per-band placement (stereo / L / R / M / S) to the engine (a field per band, or a
single field where the shape permits), keep the layout rule (`band*10 + field`, so append a new
field and bump `FIELDS`, or add a second block after 120), migrate v2 files (v3), then enable
the control.
**Accept:** a band placed on M does not affect the side signal (measure); a band on L leaves
the right channel untouched; old files load and null-test identical; the panel control is live.

### B. Limiter oversampling (deliberately unfinished)
Left at 1× because its 2 ms look-ahead at the oversampled rate lands on a **fractional
base-sample latency**. **Do:** restructure the look-ahead as an integer delay at the base rate
(or accept an integer-rounded look-ahead), then reuse the existing oversampler and report
latency.
**Accept:** alias-floor table for the limiter like the drive's; PDC compensates exactly; a
ceiling test holds at 0 dBTP with 4× on.

### C. Localised parameter names
Band and parameter names come from `ParamInfo` and are English. **Do:** expose translatable
names from the engine (an id per parameter) and translate in the UI, rather than a second name
table in the window.
**Accept:** the i18n gate covers them; no duplicated name list in `fx_ui.rs`.

### D. The rest of the Pro-class map (from the Step 0 gap list)
In rough value order, each with its own acceptance target:
1. **Multi-Band Compressor → Pro-MB** — draggable bands/crossovers on a spectrum, per-band
   GR in the display, up to 6 bands, per-band attack/release/knee/range.
2. **Gate → Pro-G** — level history with a draggable threshold line, expander and ducking
   modes, ratio/knee/lookahead.
3. **Limiter → Pro-L** — scrolling waveform with GR overlaid, LUFS short-term/integrated and
   true-peak meters, styles, dither, unity-gain monitoring.
4. **Compressor → Pro-C** — knee display with draggable threshold, sidechain display, styles,
   auto gain/release, wet/dry.
5. **De-esser** — missing entirely; new DSP + window.
6. **Synth window** — the DSP has a subtractive voice and an organ but **no editor at all**;
   mirror the mockup family and expose the mod matrix.
7. **Tape Delay / Chorus / Phaser / Overdrive / Filter** — tap display with draggable times,
   LFO animation, Saturn-class drive with multiband, Volcano-class filter with routing.
8. **Space Designer** — re-skin to the family; optional algorithmic mode.
9. **Sampler family** — Quick Sampler already has its window; Electric Piano and SoundFont need
   windows, and the sampler has no filter stage yet (engine DSP, not a knob).

---

## 3. How to work here

### Build and test
```bash
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
cargo test -p prowave-app --offline      # ~45 s; the gate for every change
cargo test -p prowave-engine --offline   # ~2 min; ignore ONLY flex::tests::huge_edits_are_cut_to_a_size_that_finishes (flaky under load)
cargo check --workspace --offline        # must stay clean
```

### Look at what you built
```bash
PROWAVE_SHOT_SCENE=mixeq ./target/debug/prowave --layout-shots /tmp/shots
PROWAVE_SHOT_SCENE=mixfx ./target/debug/prowave --layout-shots /tmp/fx
PROWAVE_FX_THEME=light PROWAVE_FX_SHOT_SKETCH=fit PROWAVE_SHOT_SCENE=mixeq ./target/debug/prowave --layout-shots /tmp/light
```
Crop with Pillow at
`/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/bin/python3`
and **inspect the PNG**. Then compare it against the matching `claude/plugin-design/*.dc.html`
mockup side by side. Rule: no visual claim without a picture.

### Non-negotiables
- **Audio thread**: no allocation, no locks, no file I/O, no formatting. Preallocate; use rtrb
  or the existing triple buffer. `assert_no_alloc` guards exist — use them.
- **Ownership by file.** Two agents in one file is how the design gets destroyed. `fx_look.rs`
  and `fx_ui.rs` are one owner's; the engine is another's; `project_io.rs` another's.
- **Format changes are migrations.** Every project-file change: additive `#[serde(default)]`,
  a migration test proving an old file loads and **null-tests identical**, and a version bump
  that old builds refuse cleanly.
- **No dead controls.** A control is either live or visibly disabled with the reason on hover.
  "Draw it and wire it later" is not allowed — it was the single most-reported problem.
- **Null tests for untouched effects.** If you did not mean to change a sound, prove you did not.

---

## 4. Traps we already hit (so you do not repeat them)

1. **A name is not a meter.** Reading a hosted plug-in's "GR" parameter by name painted full
   reduction at idle: it was a switch. Meters must be read from the plug-in itself
   (`Instance::read_param`) and only trusted once they move.
2. **Block size decides GPU.** noshigeSound's GPU path engages only at 1024-sample host blocks.
   `PLUGIN_BLOCK` is 1024 for that reason; keep it, and keep `MaximumFramesPerSlice` generous.
3. **In-process plug-ins had no editor at all** — `open_editor` was a no-op for `Kind::Local`.
   If a window "does not appear", check the host call, not the plug-in.
4. **A closed window must be forgotten.** The red button never tells the host; ask the window
   whether it is visible rather than trusting a record.
5. **Scripted text edits corrupt code.** A sweep that added a field matched `-> Note {` and
   broke four files' braces. If you script an edit, compile after each file, not at the end.
6. **Downloads can be stale.** After a CI publish, a raw GitHub download can serve the previous
   build for minutes: compare the binary hash before installing.
7. **The flaky test is flaky.** `flex::tests::huge_edits_are_cut_to_a_size_that_finishes` fails
   under parallel load and passes alone; do not "fix" it as part of unrelated work.
