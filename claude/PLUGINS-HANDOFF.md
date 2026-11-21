# Stock plug-ins: the single handoff (canonical)

This file **replaces** `claude/STOCK-PLUGINS-HANDOFF.md`, `claude/STOCK-PLUGINS-PLAN-2-HANDOFF.md`
and the earlier `claude/PLUGINS-HANDOFF.md`. Nothing from them was dropped: their full text is in
the appendices below, unchanged. Read Part 1 first; use Parts 2 and 3 for the detail they carry.

> **OWNERSHIP (2026-11-21): the PMO & Special Projects Office owns this checkout.** Delivery
> (the other session) works the tickets below, only in the files those tickets name, and reports
> evidence; the PMO sequences the work, owns `claude/**` and the branch state, and decides what is
> built, installed and announced. Two sessions never write one file at once — check `git status`
> and `claude/COMMS/` first.
>
> **Original note, kept for context:** this checkout has two sessions. The PMO & Special Projects Office (this checkout's other session) owns the programme —
> sequencing, audits, this document, and the daily update. The plug-in delivery session owns the
> code.** Work the tickets below; report progress and questions in `claude/COMMS/`. Nothing should
> be started in two sessions at once: check `git status` and the mailbox before writing. The sections below remain the authoritative state; what follows in this banner
> is the hand-over note.

## Hand-over note: what is in flight and what is uncommitted

Two agents were stopped mid-flight when ownership moved. Their work is in the shared working tree,
**uncommitted**, and must be reviewed before it is trusted:

| Area | Owner when stopped | State to verify first |
|---|---|---|
| Engine: per-band stereo placement, limiter oversampling, stable parameter ids | `engine-eq2` | Part 1 tickets A/B/C. Check `cargo test -p prowave-engine --offline` and whether a format v3 migration exists yet. |
| Space Designer re-skinned onto the family | `space-ui` | `crates/prowave-app/src/space_designer_ui.rs` and the locale files. Check `cargo test -p prowave-app --offline` including i18n. |

Also uncommitted and **not** produced by the stopped agents: changes to `crates/prowave-app/src/mixer.rs`
and `crates/prowave-app/src/main.rs`, and a new `crates/prowave-app/src/auto_sampler.rs` — those came
from the other session, which owns them.

The last state this session verified green: **748 app tests** at `48335f0`; later commits
(`e3f0a72`, `e4040d5`, `5996311`, `2693ef4`) are from both sessions and should be re-verified by the
new owner with `cargo test -p prowave-app --offline` before any further work.

---

**Read in this order:** Part 1 → `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` (the look) →
`claude/STOCK-PLUGINS-STEP0-REPORT.md` (gap inventory) → `claude/TEAM-PLAN.md` (ownership).
Visual contract: the mockups in `claude/plugin-design/*.dc.html`.

---

## For the QC team: what to audit, and how

Audit the claims below against the code, not against this text. Each line is checkable.

| Claim | How to check it |
|---|---|
| The audio side of the analyzer never allocates | `cargo test -p prowave-engine --offline analyzer` — `the_audio_side_never_allocates`, plus the integration test that runs `assert_no_alloc` around `process` |
| Analyzer cost is ~2 µs per 128-frame block | `cargo run -p prowave-engine --release --offline --example analyzer_bench` |
| EQ shapes match analytic responses within 0.1 dB | `cargo test -p prowave-engine --offline every_shape_matches_its_analytic_response_at_every_rate` |
| Old projects survive the 12-band migration bit-identically | `cargo test -p prowave-engine --offline sounds_identical` and the app's `an_old_eq_project_loads_onto_the_twelve_bands_and_sounds_the_same` |
| Automation lanes still drive the same band after migration | `cargo test -p prowave-app --offline an_old_eq_automation_lane_still_moves_the_same_band` |
| Oversampling lowers the alias floor | `cargo test -p prowave-engine --offline oversampling_lowers_the_alias_floor_of_the_drive`; the measured table is in Part 1 |
| Oversampling latency is actually compensated | `cargo test -p prowave-app --offline oversampling_a_drive_grows_the_strip_latency_by_its_filter_delay` and the engine's null test |
| Effects that were not extended are unchanged | `cargo test -p prowave-engine --offline the_effects_that_were_not_extended_sound_exactly_as_before` (FNV checksums from the previous build) |
| Every drawn control does something | Open each effect window and read the code path for each control; anything inert is a bug, anything disabled must state its reason on hover |
| The look matches the mockups | Render with the shot scenes, crop with Pillow, compare against `claude/plugin-design/*.dc.html` element by element (heights, radii, colours, type sizes) |
| No dead controls, no English-only strings | `cargo test -p prowave-app --offline i18n` and a grep for user-facing literals outside `tr`/`trf` |

Known, accepted limitations (do not report these as defects; report anything *else*): per-band
stereo placement, limiter oversampling, localised parameter names — each has an open ticket in
Part 1. Also accepted: no bundled Inter/JetBrains Mono and no backdrop blur in egui.

**Report format:** a list of findings, each with file:line, the claim it contradicts, and the
measured or observed evidence. No prose verdicts — the numbers are the verdict.

---

# Part 1 — the measured state and the open tickets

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


---

# Part 2 — appendix: previous plug-in handoff (unchanged)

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


---

# Part 3 — appendix: plan 2 handoff (unchanged)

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


---

# Part 4 — hand-over notes from the two stopped agents

These are the working notes of the agents that were stopped when ownership moved. Their code
changes were limited to two scratch measurement tests, which have been removed; the measured
values are preserved below so the new owner does not re-derive them. Treat everything here as
**design already reasoned through**, not as implemented work.

## 4.1 Engine tickets (stopped agent `engine-eq2`)

**Ticket A — per-band placement. Use a SECOND BLOCK, not `FIELDS = 11`.**
`index(band, field) = band*FIELDS + field`, so raising `FIELDS` to 11 shifts every existing flat
index and would break every v2 automation lane, MIDI-learn mapping, preset and snapshot.
Instead: `PLACEMENT_BASE = BANDS*FIELDS = 120`, `placement_index(band) = 120 + band`,
`PARAMS = 132`, and `MAX_FX_PARAMS` goes **128 → 132** (nothing asserts 128). 12 new `ParamInfo`s
named `Band N Placement`, range 0..4, default 0 = Stereo; `Placement { Stereo, Left, Right, Mid,
Side }` with `PLACEMENT_NAMES` and a `placement_of` helper. This is what lets the window enable its
disabled `↔` control (`fx_ui.rs:3378`).
DSP: keep the chain input as today (`mono = 0.5*(l+r)`) so the default Stereo path stays
bit-identical; per placement choose the detector source (Stereo→mono, Left→l, Right→r,
Mid→0.5*(l+r), Side→0.5*(l-r)) and for M/S sum/difference around **that band only**, not the chain.
Migration: `FORMAT_VERSION` 2→3; v2 files already load correctly because `EQ_LAYOUT_VERSION = 2`
keeps `legacy = false`, `inserts_from_fx_docs` starts from `kind.defaults()` and zips saved
values, so the 12 new params default to Stereo; saving writes 132 automatically; old builds refuse
v3 through the existing version check. Test modelled on
`an_old_eq_project_loads_onto_the_twelve_bands_and_sounds_the_same`.
Acceptance: a Mid band changes the side signal by < −80 dBFS; a Left band leaves the right
channel **bit-identical**; a default-Stereo checksum pin proves nothing moved. Pre-change FNV-1a
checksum of the stereo path (12 bands, GAIN 6, FREQ 100*(band+1), Q 1.2, band0 low shelf, band1
dyn range 9 / threshold −30, 9600 samples at 48 kHz): **0x145020b44de302c8**, last samples
`-0.3155036 0.29972625`. Turn that into the permanent pin.

**Ticket B — limiter oversampling.** Append `Oversampling` (0..2, default 0) as a 4th
`LIMIT_PARAMS` entry (additive, so v2 limiter inserts load at 0), then run the whole limiter inside
`Oversampler::process` like drive/compressor. Look-ahead delay is `(n-1)*factor` high-rate samples
= **integer n−1 base frames**, so reported latency = `os.latency(sr) + limiter_len(sr) - 1`.
**1x must call the current tick body directly** so the GOLDEN checksum
`FxKind::Limiter = 0xe0709838_72219d4a` stays bit-identical. Preallocate rings for 4x at
construction; `set_mode` reconfigures in place.
Measured half-band round-trip residual: **≤1.1e-7 absolute at amplitude 1e-3** (~1e-4 relative),
latency 2x = 36, 4x = 42 base samples. Consequence: a < 1e-6 null through 2x/4x is only achievable
at ≤ −60 dBFS input unless a transparent clip-difference architecture is added
(`process_difference` returning `down(clip(up(x)) − up(x))` applied to a base-rate delayed dry
path). Decide that explicitly before writing the PDC test; otherwise assert alignment plus a
low-level absolute null and report the residual honestly. Add a final base-rate
`.clamp(-ceiling, ceiling)` so the sample-peak guarantee holds; measure the re-upsampled true peak
before fixing a tolerance. Alias table: reuse `alias_floor_at`/`tone_amp_at`, 7.013 kHz hot sine,
Gain 12 dB, Ceiling 0 dB, and assert 1x > 2x > 4x.

**Ticket C — parameter ids.** Do NOT add a field to `ParamInfo`: `fx_ui.rs:5083` builds one with a
literal in another owner's file, so a new field breaks their build. Use method/table form in
`eq.rs` instead: `PARAM_IDS: [&str; PARAMS]` (`"eq.band1.on" … "eq.band12.placement"`),
`param_id(flat)`, `param_index_of_id(id)`, `value_names(flat)` (on/off, kind, placement) so the UI
translates with no second table; keep `name` as the English fallback and pin the existing names.
The GUI-side translation test must live in `project_io.rs` tests (the only app file that agent
owned): resolve `"eq.band3.type"` to `Band 3 Type`, and prove the path with a key that already
exists in German (`de.txt` has `Bell = Glocke`). The `Band N …` names need locale entries added by
the window owner.

## 4.2 Space Designer re-skin (stopped agent `space-ui`)

No code was written — reconnaissance and a complete plan only.

1. **Reverb has no family window yet**: `fx_ui::show` (`fx_ui.rs:153-167`) special-cases
   `FxKind::Reverb` and hands the whole window to `space_designer_ui::window(...)`, which draws its
   own light-grey window with orange controls. The re-skin is a rewrite of that file's chrome on
   `fx_look` primitives; `fx_ui.rs` must not be touched. `fx_look`'s public surface is enough
   (`paint_bar`, `logo`, `window_chrome`, `window_frame`/`finish_window`, `glass`, `panel`,
   `section_label`, `tracked_text`/`mono_text`, `icon_button`, `button_sized`, `toggle`,
   `segmented`, `KnobSpec`/`knob`, `tokens`, `theme`, `help_mode`/`help_hover`); `fx_ui`'s
   top_bar/bottom_bar/menu_style are private and must be re-implemented in the space file.
2. Design contract: `claude/plugin-design/png/Reverb.png` (920×560) and
   `png/CompressorAdvanced.png` for the Advanced drawer.
3. Family scale factors `[0.82, 1.0, 1.16, 1.34]` via `ctx.set_transform_layer`; old View percent
   maps 75/100/125/150 → S/M/L/XL (it is egui temp data, not persisted).
4. Engine params: `prowave_engine::convolver::sd` (30 params), `IR_PARAMS[23]`, `IR_NAMES[6]`,
   `FxKind::Reverb.params()`, helpers `ir_preview_with`, `volume_env`, `ir_seconds`. **There is no
   Brightness or Freeze parameter**, so those mockup controls must not be faked; real candidates
   for the face are SIZE, LENGTH, DECAY, DRY, WET, with PREDELAY/IR OFFSET/INPUT/X-OVER/SPREAD/
   DENSITY/DIFFUSE/EARLY/QUALITY/REVERSE in Advanced. The output EQ is a real 100 Hz low shelf and
   10 kHz high shelf.
5. Preserve: IR loading (`ir_files`, `choose_ir_file`, `ir_file_error`), 6 built-in IRs, 3
   mastering presets, Compare (→ A/B), Copy/Paste (→ settings menu), plug-in undo/redo, Sampled vs
   Synthesized tabs, the volume/filter envelope views with draggable handles, quality/IR offset/
   reverse/output EQ/synth controls, View size.
6. i18n gate: `i18n::tests::interface_texts()` scans `src/*.rs` for literal `tr("…")`/`trf("…")`
   outside `#[cfg(test)]` and requires all 16 locales to have the line AND flags unused keys — so
   removing old controls means deleting their lines from all 16 files. `tr(IR_NAMES[i])` style
   calls are invisible to the gate, so preset proper names can stay as untranslated data.
7. Screenshots: `PROWAVE_SHOT_SCENE` is only read with `--layout-shots <dir>`; the scene is
   `mixspace` (Reverb on the Electric Bass track, window open). To photograph the plug-in's own
   S/M/L/XL, `space_designer_ui` must read `PROWAVE_FX_SIZE` itself, because Reverb never reaches
   `FxView`. Old-window baselines were rendered at `/tmp/sdshots_before/`, family references at
   `/tmp/fx_ref/` and `/tmp/fx_xl/` (ephemeral — regenerate).

**Inherited state:** nothing of either agent is non-green. Engine suite before their scratch tests:
315 passed, 1 failed (the known flaky flex timing test), 1 ignored. The app suite was not run by
either agent. Two scratch tests they added were removed during this hand-over, and their measured
values are recorded above.
