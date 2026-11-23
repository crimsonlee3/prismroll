# DESIGN-HANDOFF-3: our versions of the Logic stock effects with no equivalent

For DeepSeek. Build order: DSP crate first (already written + tested), then the four screens.
Status: designs 🟡 (made, Traven has not approved), DSP 🟡 (19 unit tests pass, **not heard by ear**), engine wiring 🔴, GUI 🔴.
Rules unchanged from DESIGN-HANDOFF-2: our own artwork and names, tokens from `plugin-design/round2` (accent #5b9bff, Inter + JetBrains Mono, glass panels, lit knobs), every `tr()` string needs 16 translations, never claim it works until Traven has seen/heard it.

## Logic project conversion (the point of these four)
Today the importer finds Logic's stock plug-ins **by name only** (`GAME` anchor, LOGICX-FORMAT-SPEC Shape 2); it does **not** read their settings. So a converted project currently gets the right unit **on default settings**. To carry the settings across, DeepSeek must decode the stock plug-in state blob. That is ticket X2 and it needs real data: Traven makes a **copy** of a project (never "soulrise"), puts one of each plug-in on a track with known, distinct values, saves, and the blobs are diffed against the known values. Until that is done, status stays 🔴 for "settings carried over".

Every Logic control has a place in our units (verified against Apple's manual pages; ranges are not published for most, so the numbers on the boards are ours until checked in Logic's own window):

| Logic plug-in | Logic controls | Ours | Extras of ours (neutral on import) |
|---|---|---|---|
| **ChromaVerb** | Room Type (14: Room, Chamber, Concert Hall, Synth Hall, Digital, Dark Room, Vocal Hall, Bloomy, Theatre, Dense Room, Smooth Space, Reflective Hall, Strange Room, Airy), Attack, Size, Density, Predelay + Sync, Decay + Sync, Freeze, Distance, Dry, Wet · Damping EQ overlay · Details: Width, Mono Maker + freq, Quality, Early/Late, Modulation, six-band Output EQ | **Colour Verb** (`ColourVerb.dc.html` main, `ColourVerb-Details.dc.html`) | none |
| **SilverVerb** | Predelay, Reflectivity, Size, Density/Time, Low Cut, High Cut, Modulation On/Off, Rate, Phase, Intensity, Dry, Wet | **Silk Verb** | none |
| **Flanger** | Sync, Rate, Intensity, Feedback (negative inverts), Mix | **Flanger** | Delay, Stereo phase, Low cut, LFO shape, Through-zero (Advanced; defaults: stereo 0°, low cut 20 Hz, through-zero off) |
| **Arpeggiator** | Rate (1/4, 1/8, 1/16, 1/32 + triplet/dotted), Direction (Up, Down, Up/Down [repeats top and bottom], Outside-in, Random, As played), Lock, Variation (4), Oct Range / Inversions switch (4 positions each), Options: Note Length, Length Rnd, Velocity Base/Range, Swing · Grid (Live/Grid, Capture) · Latch · Keyboard + Controller parameters | **Arpeggiator** | 32-step grid lanes, Chord order |

Not yet verified (check in Logic's window, do not guess): ChromaVerb Details ranges, Quality steps, six Output-EQ band types, Damping-EQ band count; Arpeggiator Variation types, exact Octave-Range/Inversion behaviour for positions 2–4, Keyboard and Controller parameter lists; all numeric ranges and defaults.

## Our names (Logic names are working names for the import map only)
Colour Verb (ChromaVerb), Silk Verb (SilverVerb), Flanger, Arpeggiator.

## Files
- Boards: `plugin-design/round3/*.dc.html`, PNGs `png/` (2×) and `png@1x/`, generator `generators/gen4_logicfx.py` (+ gen3.py helpers).
- DSP: `claude/round3-dsp/` standalone crate, no deps: `flanger.rs`, `arp.rs`, `verb.rs` (shared 8-line FDN, `Verb` and `SilkVerb`). `cargo test` there = 19 green. Move the files into `prowave-engine` and hang them off the `FxKind` registry in `fx.rs`; the Arpeggiator is a MIDI effect, so it goes where MIDI FX run, not in the audio chain.

## 1. Colour Verb (main 900×584, details 900×584)
Main: polar tail display (angle = frequency, radius = time, spoke colour warm→cool), envelope with draggable Attack handle, Damping EQ curve with draggable points; Room Type menu; Attack, Size, Density, Distance, Predelay (+Sync), Decay (+Sync), Freeze, Dry, Wet. Details: six-band Output EQ, Width, Early/Late, Mono Maker + frequency, Quality, modulation rate/depth.
Engine (`verb.rs`): decay, size, predelay, damping ratios, attack swell, mod, freeze, dry/wet, wet low/high cut, mono maker, early/late, distance, 14 room names. **Not written:** per-room character (size/density/ER pattern per type, R3), Density control (R1), real multi-band Damping EQ and six-band Output EQ (reuse `eq.rs` biquads, R2), Quality modes, Decay/Predelay sync (`beats × 60/bpm`).
GUI feed per block: per-band decay (8–16 values), attack envelope, time since onset, level. If not ready, draw the static tail from the parameters.

## 2. Silk Verb (860×500)
Impulse-response display; Predelay, Reflectivity, Size, Density/Time, Low Cut, High Cut, Modulation On/Off, Rate, Phase, Intensity, Dry, Wet. Engine: `SilkParams::to_core()` maps Logic's controls onto the shared core (our curves). Needs listening comparison against Logic's SilverVerb to tune the curves (X3).

## 3. Flanger (860×548)
Live comb response at the current LFO position over the analyzer spectrum, LFO strip. Logic's five controls up front; ours under Advanced. Engine (`flanger.rs`): complete, `FlangerParams::from_logic(rate, intensity, feedback, mix)` keeps imports neutral; `sync_rate_hz(bpm, beats)` for Sync. Through-zero adds ≤ 10 ms dry-path latency; report to PDC.

## 4. Arpeggiator (900×580)
Direction, Lock, Rate + Triplet/Dotted, Oct Range/Inversions + position, Variation, Note Length, Length Rnd, Velocity Base/Range, Swing, Live/Grid + Capture, Latch; our step grid with Velocity/Gate/Pitch lanes; held vs generated notes on the keyboard.
Engine (`arp.rs`): Up, Down, Up/Down (Logic's, repeats the ends), Outside-in, Random, As played, Latch, octaves, tie, swing, per-step velocity, sample-accurate. **Not written:** Lock, Variation, Inversions, Length Rnd, Velocity Base/Range, Gate/Pitch lanes, transport restart, Keyboard/Controller parameters (A1–A4). Octave positions 2–4 are approximated by stacking octaves until Logic's behaviour is checked.

## Tickets
- R1 Density, R2 Damping EQ + six-band Output EQ (reuse `eq.rs`), R3 per-room character + Quality modes, R4 Decay/Predelay sync.
- F1 Flanger Sync wiring (helper exists). A1 Lock, Variation, Inversions, Length Rnd, Velocity Base/Range. A2 Gate/Pitch lanes. A3 transport restart + sync reset. A4 Keyboard/Controller parameters once Logic's lists are read.
- X1 every parameter through the param/automation system, 16-language `tr()`.
- **X2 import of settings.** Decode the four stock plug-ins' state blobs from a test copy (see top); then map to `SilkParams`, `VerbParams`, `FlangerParams::from_logic`, `ArpParams`. Until then conversion gives the right unit on defaults.
- X3 **Listen test** against Logic's own plug-ins on the same material; tune the mapping curves. Nothing here has been heard. Status 🟡.

## Measurements
Use the same spacing as round 2: 14 px outer margin, 16 px panel radius, knob sizes 40–76 px as drawn, 34 px bottom bar, 44 px top bar. Read exact positions from the `.dc.html` files.
