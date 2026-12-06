# Logic stock plug-ins → Pro Wave: the 1:1 list, and what is still missing

**For:** Claude. **From:** the Pro Wave session, 2026-12-06. **Branch:** `team/slint` (the
Slint front end; the app the user tests from now on). **Status:** the mapped list is built and
tested; the missing list is the work queue for the conversion focus.

## How this list was made

- The units and their **parameters** come from the engine: every `FxKind` in
  `crates/prowave-engine/src/fx.rs` with the `ParamInfo` rows of its `params()`.
- The **Logic names** are matched by `FxKind::from_name`; the table below is the result of
  asking it for each Logic stock name (the importer uses the same function).
- Which Logic plug-ins actually occur in the user's sessions comes from an audit of the whole
  Logic library — 147 projects under `~/Music/Logic`, 123 imported — tallying every insert the
  importer could not match (`the_library_tallies_which_plug_ins_we_cannot_import`, added today).
- The parameter tables in the appendix are printed from the engine
  (`print_plugin_parity_inventory`), so they cannot drift from the running units.

## 1. Mapped: the Logic stock units that land on one of ours

State "proven" means a real Logic state index is decoded and applied; "name only" means the
insert is matched and starts at our defaults (its Logic settings are reported, not applied).

| Logic plug-in | Pro Wave unit | State | Notes |
|---|---|---|---|
| Channel EQ | Channel EQ | proven | 8 Logic bands on our first 8; 4 spare bands off; Master Gain (state 33) → Output trim (−20..+20 dB, clamped with a note); a high cut below 20 kHz is applied |
| Compressor | Compressor | name only | seven circuit types; parameter mapping table in `crates/prowave-app/src/stock_plugin_map.rs`; state indices unproven |
| Multipressor, Multipr | Multi-Band Compressor | name only | three bands, make-up, per-band dynamics |
| Noise Gate | Noise Gate | name only | |
| Limiter, Adaptive Limiter | Limiter | name only | |
| DeEsser 2 | De-esser | name only | split-band, depth/threshold; added 0.5.10 |
| Pitch Correction, PitchCor | Pitch Correction | name only | Claude's real-time tuning, 0.5.16 |
| Stereo Spread, Spreader, Spread | Spreader | name only | two-band placement; added 0.5.11 |
| Flanger | Flanger | proven | Rate is state index 3 |
| Chorus, Ensemble | Chorus | name only | |
| Phaser, Microphaser | Phaser | name only | |
| ChromaVerb | Colour Verb | proven | Decay is state index 6 |
| SilverVerb | Silk Verb | proven | Size is state index 4 |
| Space Designer, Space D, PlatinumVerb, PtVerb, EnVerb | Space D | name only | IR and envelope settings reported |
| Tape Delay, Stereo Delay, Sample Delay, SmpleDly, Delay Designer, Delay D | Tape Delay | name only | Stereo Delay's ping-pong/offset is not carried |
| Overdrive, ClipDist | Overdrive | name only | |
| Amp Designer, Bass Amp, Studio Bass | Amp Designer | name only | mic/amp/cab settings reported |
| Arpeggiator | Arpeggiator (MIDI FX) | name only | |
| Tube EQ (Pultec) | Pult EQ | engine model | delivery-matched, −39.9 dB broadband null |
| Vintage FET / FET 76 | FET 76 | engine model | |
| Vintage Opto / Opto 2A | Opto 2A | engine model | |
| Vintage VCA / Bus VCA | Bus VCA | engine model | |
| dbx 160 / Classic VCA | Classic VCA | engine model | |
| Console 73 / Vintage Console EQ | Console EQ | engine model | |
| Graphic 560 / Vintage Graphic EQ | Graphic EQ | engine model | |

## 2. Still to build (ranked by how often they appear in the user's sessions)

From the 123-project audit, after today's alias fixes (PitchCor ×15, Ensemble ×7, Multipr ×3,
PtVerb ×2, Delay D ×2, Microphaser ×2, SmpleDly ×2, EnVerb ×2, Bass Amp ×1, Studio Bass ×1,
Spread ×1, ClipDist ×1 are now matched):

### Audio effects

| Logic plug-in | Count | What it is | Size | Notes |
|---|---|---|---|---|
| Beat Break | 15 | Beat Breaker: slice a region by transient, replay slices as a pattern | large | Brief: `claude/BEAT-BREAK.md`; needs slice detection, a step pattern and a tempo-locked player |
| Expander | 7 | upward/downward expander | small | A Gate with a ratio and a range; our Gate already has threshold/hold/range — add Ratio and an "upward" mode |
| Tremolo | 6 | LFO amplitude modulation | small | The Chorus/Phaser LFO shape; Rate/Depth/Shape/Phase |
| Bitcrusher | 4 | bit-depth and sample-rate reduction | small | Quantiser + hold; Drive/Tone/Mix |
| PShft | 4 | pitch shift | medium | Same research as Pitch Correction (`claude/PITCH-CORRECTION.md`); the pitch-synchronous shifter in `pitch_correct.rs` can be reused |
| Transposer | 4 | transpose in semitones (audio) | medium | Shares the shifter with PShft |
| Pedalboard | 3 | a chain of stompboxes | large | Could be a chain editor that uses our Overdrive/Amp/Chorus/Delay units |
| Remix FX | 3 | performance filter/gate/stutter FX | medium | Filter + beat-repeat + tape-stop |
| Step FX | 2 | sequenced multi-effect | large | A modulation sequencer driving filter/gate |
| Gain | 2 | utility gain and polarity | tiny | Gain (−96..+24 dB), Phase invert; mostly to stop it being reported as missing |
| ChromaGlow | 1 | saturation/exciter | medium | Tape/tube-style drive with tone; our Overdrive is close but not it |
| Phat FX | 1 | multi-effect (filter/comp/dist) | large | |
| Note Rep | 1 | MIDI note repeater | medium | MIDI FX: repeats held notes at a division |
| BPM Counter | 6 | analysis display, no audio | tiny | Not an effect: either a display-only insert or dropped with a note so it stops being "unmatched" |

### Instruments (not audio effects; these should map to our sampler/instrument path)

| Logic plug-in | Count | Note |
|---|---|---|
| EFM1 | 2 | FM synth; needs an FM engine or a mapping to our synth with a note |
| ES P | 1 | ES P poly synth |
| Strings | 2 | sampled orchestral strings |
| Horns | 1 | sampled brass |
| Mellotron | 1 | Mellotron tapes |

These arrive as "no built-in effect of that name" today. They are **instruments**: the importer
should pick our nearest instrument and say so, not report them as missing effects. The samples
are Logic's own content, so reproduce the part with our Sampler only when the files exist.

## 3. A stock unit's checklist (what "1:1" needs)

1. `crates/prowave-engine/src/<unit>.rs` — `PARAMS` (`ParamInfo`: name, min, max, default,
   unit, log), a state struct with `process(&params, l, r)`, a `reduction_db`-style readout if
   the window shows one.
2. `fx.rs` — an `FxKind`, the `params()`, state arm, process arm, `reset()`, `io_pair()`,
   and the `from_name` aliases (the Logic short names too: "Spread", "Delay D", "PitchCor").
3. `crates/prowave-app/src/fx_presets.rs` — factory presets (3 is the house minimum).
4. `crates/prowave-app/src/fx_ui.rs` — the family/name and the window: hand-drawn board, or
   the standard knob panel (leave it out of the "has its own board" arm).
5. `stock_plugin_state.rs` — a decoder when a state index is proven, else a name-only mapping
   like `DeEsser`/`Spreader` (and the import report says so).
6. `stock_plugin_map.rs` — the Logic control → our parameter contract rows.
7. Tests: DSP (RMS in/out, transparency at neutral), the parameter ranges, the name mapping
   through `StockState::from_insert`, and the 16-locale strings if the UI adds any.

## 4. Import health found by the audit (26 insert names, 62 occurrences aside)

- 123 of 147 projects imported. The 24 failures are:
  - 12 × `Untitled N.logicx` (and `Untitled.logicx`) missing
    `Alternatives/000/MetaData.plist` — these are empty or stub bundles, not real sessions;
  - 9 × "the project has nothing this importer can read yet" (`PR-Test*`, `diff the state
    blobs`, `soulrise`, `Project.logicx`) — test/empty projects.
  Worth a quick check, but they are not user sessions by their names.
- After the alias fixes, the remaining unmatched inserts are the 20 names in §2 — no other
  Logic stock unit shows up in the library.

## Appendix: every stock unit's parameters (printed from the engine)

### Channel EQ — EQ

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Band 1 On | 0..1 | 1 |  |  |
| 1 | Band 1 Type | 0..8 | 1 |  |  |
| 2 | Band 1 Freq (Hz) | 20..20000 | 30 | Hz | yes |
| 3 | Band 1 Gain (dB) | -30..30 | 0 | dB |  |
| 4 | Band 1 Q | 0.1..40 | 1 |  | yes |
| 5 | Band 1 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 6 | Band 1 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 7 | Band 1 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 8 | Band 1 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 9 | Band 1 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 10 | Band 2 On | 0..1 | 1 |  |  |
| 11 | Band 2 Type | 0..8 | 0 |  |  |
| 12 | Band 2 Freq (Hz) | 20..20000 | 60 | Hz | yes |
| 13 | Band 2 Gain (dB) | -30..30 | 0 | dB |  |
| 14 | Band 2 Q | 0.1..40 | 1 |  | yes |
| 15 | Band 2 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 16 | Band 2 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 17 | Band 2 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 18 | Band 2 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 19 | Band 2 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 20 | Band 3 On | 0..1 | 1 |  |  |
| 21 | Band 3 Type | 0..8 | 0 |  |  |
| 22 | Band 3 Freq (Hz) | 20..20000 | 120 | Hz | yes |
| 23 | Band 3 Gain (dB) | -30..30 | 0 | dB |  |
| 24 | Band 3 Q | 0.1..40 | 1 |  | yes |
| 25 | Band 3 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 26 | Band 3 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 27 | Band 3 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 28 | Band 3 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 29 | Band 3 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 30 | Band 4 On | 0..1 | 1 |  |  |
| 31 | Band 4 Type | 0..8 | 0 |  |  |
| 32 | Band 4 Freq (Hz) | 20..20000 | 250 | Hz | yes |
| 33 | Band 4 Gain (dB) | -30..30 | 0 | dB |  |
| 34 | Band 4 Q | 0.1..40 | 1 |  | yes |
| 35 | Band 4 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 36 | Band 4 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 37 | Band 4 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 38 | Band 4 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 39 | Band 4 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 40 | Band 5 On | 0..1 | 1 |  |  |
| 41 | Band 5 Type | 0..8 | 0 |  |  |
| 42 | Band 5 Freq (Hz) | 20..20000 | 500 | Hz | yes |
| 43 | Band 5 Gain (dB) | -30..30 | 0 | dB |  |
| 44 | Band 5 Q | 0.1..40 | 1 |  | yes |
| 45 | Band 5 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 46 | Band 5 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 47 | Band 5 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 48 | Band 5 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 49 | Band 5 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 50 | Band 6 On | 0..1 | 1 |  |  |
| 51 | Band 6 Type | 0..8 | 0 |  |  |
| 52 | Band 6 Freq (Hz) | 20..20000 | 1000 | Hz | yes |
| 53 | Band 6 Gain (dB) | -30..30 | 0 | dB |  |
| 54 | Band 6 Q | 0.1..40 | 1 |  | yes |
| 55 | Band 6 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 56 | Band 6 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 57 | Band 6 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 58 | Band 6 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 59 | Band 6 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 60 | Band 7 On | 0..1 | 1 |  |  |
| 61 | Band 7 Type | 0..8 | 0 |  |  |
| 62 | Band 7 Freq (Hz) | 20..20000 | 2000 | Hz | yes |
| 63 | Band 7 Gain (dB) | -30..30 | 0 | dB |  |
| 64 | Band 7 Q | 0.1..40 | 1 |  | yes |
| 65 | Band 7 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 66 | Band 7 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 67 | Band 7 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 68 | Band 7 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 69 | Band 7 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 70 | Band 8 On | 0..1 | 1 |  |  |
| 71 | Band 8 Type | 0..8 | 0 |  |  |
| 72 | Band 8 Freq (Hz) | 20..20000 | 4000 | Hz | yes |
| 73 | Band 8 Gain (dB) | -30..30 | 0 | dB |  |
| 74 | Band 8 Q | 0.1..40 | 1 |  | yes |
| 75 | Band 8 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 76 | Band 8 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 77 | Band 8 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 78 | Band 8 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 79 | Band 8 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 80 | Band 9 On | 0..1 | 1 |  |  |
| 81 | Band 9 Type | 0..8 | 0 |  |  |
| 82 | Band 9 Freq (Hz) | 20..20000 | 6000 | Hz | yes |
| 83 | Band 9 Gain (dB) | -30..30 | 0 | dB |  |
| 84 | Band 9 Q | 0.1..40 | 1 |  | yes |
| 85 | Band 9 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 86 | Band 9 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 87 | Band 9 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 88 | Band 9 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 89 | Band 9 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 90 | Band 10 On | 0..1 | 1 |  |  |
| 91 | Band 10 Type | 0..8 | 0 |  |  |
| 92 | Band 10 Freq (Hz) | 20..20000 | 8000 | Hz | yes |
| 93 | Band 10 Gain (dB) | -30..30 | 0 | dB |  |
| 94 | Band 10 Q | 0.1..40 | 1 |  | yes |
| 95 | Band 10 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 96 | Band 10 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 97 | Band 10 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 98 | Band 10 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 99 | Band 10 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 100 | Band 11 On | 0..1 | 1 |  |  |
| 101 | Band 11 Type | 0..8 | 0 |  |  |
| 102 | Band 11 Freq (Hz) | 20..20000 | 10000 | Hz | yes |
| 103 | Band 11 Gain (dB) | -30..30 | 0 | dB |  |
| 104 | Band 11 Q | 0.1..40 | 1 |  | yes |
| 105 | Band 11 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 106 | Band 11 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 107 | Band 11 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 108 | Band 11 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 109 | Band 11 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 110 | Band 12 On | 0..1 | 1 |  |  |
| 111 | Band 12 Type | 0..8 | 2 |  |  |
| 112 | Band 12 Freq (Hz) | 20..20000 | 12000 | Hz | yes |
| 113 | Band 12 Gain (dB) | -30..30 | 0 | dB |  |
| 114 | Band 12 Q | 0.1..40 | 1 |  | yes |
| 115 | Band 12 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 116 | Band 12 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 117 | Band 12 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 118 | Band 12 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 119 | Band 12 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 120 | Spectral Resolution | 0..2 | 1 |  |  |
| 121 | Band 1 Spectral | 0..1 | 0 |  |  |
| 122 | Band 2 Spectral | 0..1 | 0 |  |  |
| 123 | Band 3 Spectral | 0..1 | 0 |  |  |
| 124 | Band 4 Spectral | 0..1 | 0 |  |  |
| 125 | Band 5 Spectral | 0..1 | 0 |  |  |
| 126 | Band 6 Spectral | 0..1 | 0 |  |  |
| 127 | Band 7 Spectral | 0..1 | 0 |  |  |
| 128 | Band 8 Spectral | 0..1 | 0 |  |  |
| 129 | Band 9 Spectral | 0..1 | 0 |  |  |
| 130 | Band 10 Spectral | 0..1 | 0 |  |  |
| 131 | Band 11 Spectral | 0..1 | 0 |  |  |
| 132 | Band 12 Spectral | 0..1 | 0 |  |  |
| 133 | Auto Gain | 0..1 | 0 |  |  |
| 134 | Input | -30..30 | 0 | dB |  |
| 135 | Output | -20..20 | 0 | dB |  |
| 136 | Linear Phase | 0..1 | 0 |  |  |

### Compressor — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Threshold | -60..0 | -18 | dB |  |
| 1 | Ratio | 1..20 | 3 | :1 |  |
| 2 | Attack | 0.1..100 | 10 | ms | yes |
| 3 | Release | 10..1000 | 120 | ms | yes |
| 4 | Make-up | 0..24 | 0 | dB |  |
| 5 | Oversampling | 0..4 | 0 |  |  |
| 6 | Auto Gain | 0..1 | 0 |  |  |
| 7 | Input | -30..30 | 0 | dB |  |

### Multi-Band Compressor — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Low Threshold | -60..0 | -18 | dB |  |
| 1 | Low Ratio | 1..20 | 3 | :1 |  |
| 2 | Low Gain | 0..24 | 0 | dB |  |
| 3 | Low/Mid | 50..2000 | 250 | Hz | yes |
| 4 | Mid Threshold | -60..0 | -18 | dB |  |
| 5 | Mid Ratio | 1..20 | 3 | :1 |  |
| 6 | Mid Gain | 0..24 | 0 | dB |  |
| 7 | Mid/High | 1000..12000 | 3000 | Hz | yes |
| 8 | High Threshold | -60..0 | -18 | dB |  |
| 9 | High Ratio | 1..20 | 3 | :1 |  |
| 10 | High Gain | 0..24 | 0 | dB |  |
| 11 | Attack | 0.1..100 | 10 | ms | yes |
| 12 | Release | 10..1000 | 120 | ms | yes |
| 13 | Auto Gain | 0..1 | 0 |  |  |
| 14 | Low Mute | 0..1 | 0 |  |  |
| 15 | Mid Mute | 0..1 | 0 |  |  |
| 16 | High Mute | 0..1 | 0 |  |  |
| 17 | Low Solo | 0..1 | 0 |  |  |
| 18 | Mid Solo | 0..1 | 0 |  |  |
| 19 | High Solo | 0..1 | 0 |  |  |
| 20 | Input | -30..30 | 0 | dB |  |
| 21 | Output | -20..20 | 0 | dB |  |

### Space D — Reverb

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Predelay | 0..500 | 15 | ms |  |
| 1 | Length | 0.1..10 | 4.52 | s | yes |
| 2 | Size | 10..1000 | 100 | % | yes |
| 3 | X-Over | 200..16000 | 710 | Hz | yes |
| 4 | Lo Spread | 0..100 | 100 | % |  |
| 5 | Hi Spread | 0..200 | 100 | % |  |
| 6 | Dry | -96..6 | -12.5 | dB |  |
| 7 | Wet | -96..6 | -7 | dB |  |
| 8 | Input | -96..6 | 0 | dB |  |
| 9 | Init Level | 0..100 | 100 | % |  |
| 10 | Attack | 0..2000 | 122 | ms |  |
| 11 | Decay | 0.01..10 | 4.52 | s | yes |
| 12 | Decay Curve | 0..1 | 0 |  |  |
| 13 | End Level | 0..100 | 18 | % |  |
| 14 | IR Offset | 0..2 | 0 | s |  |
| 15 | Reverse | 0..1 | 0 |  |  |
| 16 | Quality | 0..1 | 1 |  |  |
| 17 | Output EQ | 0..1 | 1 |  |  |
| 18 | Filter Env | 0..1 | 0 |  |  |
| 19 | Volume Env | 0..1 | 1 |  |  |
| 20 | IR Type | 0..2 | 0 |  |  |
| 21 | IR | 0..5 | 0 |  |  |
| 22 | Density | 0..1 | 0.5 |  |  |
| 23 | Diffuse | 0..1 | 0.5 |  |  |
| 24 | Early Reflections | 0..1 | 0.5 |  |  |
| 25 | Filter Start | 100..20000 | 20000 | Hz | yes |
| 26 | Filter End | 100..20000 | 5000 | Hz | yes |
| 27 | Resonance | 0..1 | 0.1 |  |  |
| 28 | Output EQ Low | -12..12 | -2 | dB |  |
| 29 | Output EQ High | -12..12 | -1 | dB |  |
| 30 | Sync | 0..1 | 0 |  |  |
| 31 | Division | 0..13 | 2 |  |  |
| 32 | Input | -30..30 | 0 | dB |  |
| 33 | Output | -20..20 | 0 | dB |  |

### Tape Delay — Delay

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Time | 1..2000 | 375 | ms | yes |
| 1 | Feedback | 0..0.95 | 0.35 |  |  |
| 2 | Tone | 500..16000 | 6000 | Hz | yes |
| 3 | Ping-Pong | 0..1 | 0 |  |  |
| 4 | Mix | 0..1 | 0.3 |  |  |
| 5 | Sync | 0..1 | 0 |  |  |
| 6 | Division | 0..13 | 2 |  |  |
| 7 | Input | -30..30 | 0 | dB |  |
| 8 | Output | -20..20 | 0 | dB |  |

### Chorus — Modulation

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Rate | 0.05..5 | 0.6 | Hz | yes |
| 1 | Depth | 0..8 | 3 | ms |  |
| 2 | Mix | 0..1 | 0.5 |  |  |
| 3 | Sync | 0..1 | 0 |  |  |
| 4 | Division | 0..13 | 2 |  |  |
| 5 | Input | -30..30 | 0 | dB |  |
| 6 | Output | -20..20 | 0 | dB |  |

### Phaser — Modulation

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Rate | 0.05..8 | 0.4 | Hz | yes |
| 1 | Depth | 0..1 | 0.7 |  |  |
| 2 | Feedback | 0..0.9 | 0.4 |  |  |
| 3 | Mix | 0..1 | 0.5 |  |  |
| 4 | Sync | 0..1 | 0 |  |  |
| 5 | Division | 0..13 | 2 |  |  |
| 6 | Input | -30..30 | 0 | dB |  |
| 7 | Output | -20..20 | 0 | dB |  |

### Overdrive — Distortion

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Drive | 0..40 | 6 | dB |  |
| 1 | Tone | 500..16000 | 8000 | Hz | yes |
| 2 | Level | -24..6 | -3 | dB |  |
| 3 | Mix | 0..1 | 1 |  |  |
| 4 | Oversampling | 0..4 | 0 |  |  |
| 5 | Input | -30..30 | 0 | dB |  |
| 6 | Output | -20..20 | 0 | dB |  |

### Filter — Filter

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Cutoff | 20..20000 | 1000 | Hz | yes |
| 1 | Resonance | 0.5..10 | 0.7 |  | yes |
| 2 | Mode | 0..2 | 0 |  |  |
| 3 | Input | -30..30 | 0 | dB |  |
| 4 | Output | -20..20 | 0 | dB |  |

### Noise Gate — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Threshold | -80..0 | -50 | dB |  |
| 1 | Range | -80..0 | -60 | dB |  |
| 2 | Attack | 0.1..50 | 1 | ms | yes |
| 3 | Hold | 0..500 | 50 | ms |  |
| 4 | Release | 5..1000 | 150 | ms | yes |
| 5 | Auto Gain | 0..1 | 0 |  |  |
| 6 | Input | -30..30 | 0 | dB |  |
| 7 | Output | -20..20 | 0 | dB |  |

### Limiter — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Gain | 0..24 | 0 | dB |  |
| 1 | Ceiling | -12..0 | -0.3 | dB |  |
| 2 | Release | 10..1000 | 100 | ms | yes |
| 3 | Auto Gain | 0..1 | 0 |  |  |
| 4 | Output | -20..20 | 0 | dB |  |

### Multi-Band EQ — EQ

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Band 1 On | 0..1 | 1 |  |  |
| 1 | Band 1 Type | 0..8 | 1 |  |  |
| 2 | Band 1 Freq (Hz) | 20..20000 | 30 | Hz | yes |
| 3 | Band 1 Gain (dB) | -30..30 | 0 | dB |  |
| 4 | Band 1 Q | 0.1..40 | 1 |  | yes |
| 5 | Band 1 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 6 | Band 1 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 7 | Band 1 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 8 | Band 1 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 9 | Band 1 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 10 | Band 2 On | 0..1 | 1 |  |  |
| 11 | Band 2 Type | 0..8 | 0 |  |  |
| 12 | Band 2 Freq (Hz) | 20..20000 | 60 | Hz | yes |
| 13 | Band 2 Gain (dB) | -30..30 | 0 | dB |  |
| 14 | Band 2 Q | 0.1..40 | 1 |  | yes |
| 15 | Band 2 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 16 | Band 2 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 17 | Band 2 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 18 | Band 2 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 19 | Band 2 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 20 | Band 3 On | 0..1 | 1 |  |  |
| 21 | Band 3 Type | 0..8 | 0 |  |  |
| 22 | Band 3 Freq (Hz) | 20..20000 | 120 | Hz | yes |
| 23 | Band 3 Gain (dB) | -30..30 | 0 | dB |  |
| 24 | Band 3 Q | 0.1..40 | 1 |  | yes |
| 25 | Band 3 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 26 | Band 3 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 27 | Band 3 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 28 | Band 3 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 29 | Band 3 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 30 | Band 4 On | 0..1 | 1 |  |  |
| 31 | Band 4 Type | 0..8 | 0 |  |  |
| 32 | Band 4 Freq (Hz) | 20..20000 | 250 | Hz | yes |
| 33 | Band 4 Gain (dB) | -30..30 | 0 | dB |  |
| 34 | Band 4 Q | 0.1..40 | 1 |  | yes |
| 35 | Band 4 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 36 | Band 4 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 37 | Band 4 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 38 | Band 4 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 39 | Band 4 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 40 | Band 5 On | 0..1 | 1 |  |  |
| 41 | Band 5 Type | 0..8 | 0 |  |  |
| 42 | Band 5 Freq (Hz) | 20..20000 | 500 | Hz | yes |
| 43 | Band 5 Gain (dB) | -30..30 | 0 | dB |  |
| 44 | Band 5 Q | 0.1..40 | 1 |  | yes |
| 45 | Band 5 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 46 | Band 5 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 47 | Band 5 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 48 | Band 5 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 49 | Band 5 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 50 | Band 6 On | 0..1 | 1 |  |  |
| 51 | Band 6 Type | 0..8 | 0 |  |  |
| 52 | Band 6 Freq (Hz) | 20..20000 | 1000 | Hz | yes |
| 53 | Band 6 Gain (dB) | -30..30 | 0 | dB |  |
| 54 | Band 6 Q | 0.1..40 | 1 |  | yes |
| 55 | Band 6 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 56 | Band 6 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 57 | Band 6 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 58 | Band 6 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 59 | Band 6 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 60 | Band 7 On | 0..1 | 1 |  |  |
| 61 | Band 7 Type | 0..8 | 0 |  |  |
| 62 | Band 7 Freq (Hz) | 20..20000 | 2000 | Hz | yes |
| 63 | Band 7 Gain (dB) | -30..30 | 0 | dB |  |
| 64 | Band 7 Q | 0.1..40 | 1 |  | yes |
| 65 | Band 7 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 66 | Band 7 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 67 | Band 7 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 68 | Band 7 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 69 | Band 7 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 70 | Band 8 On | 0..1 | 1 |  |  |
| 71 | Band 8 Type | 0..8 | 0 |  |  |
| 72 | Band 8 Freq (Hz) | 20..20000 | 4000 | Hz | yes |
| 73 | Band 8 Gain (dB) | -30..30 | 0 | dB |  |
| 74 | Band 8 Q | 0.1..40 | 1 |  | yes |
| 75 | Band 8 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 76 | Band 8 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 77 | Band 8 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 78 | Band 8 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 79 | Band 8 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 80 | Band 9 On | 0..1 | 1 |  |  |
| 81 | Band 9 Type | 0..8 | 0 |  |  |
| 82 | Band 9 Freq (Hz) | 20..20000 | 6000 | Hz | yes |
| 83 | Band 9 Gain (dB) | -30..30 | 0 | dB |  |
| 84 | Band 9 Q | 0.1..40 | 1 |  | yes |
| 85 | Band 9 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 86 | Band 9 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 87 | Band 9 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 88 | Band 9 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 89 | Band 9 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 90 | Band 10 On | 0..1 | 1 |  |  |
| 91 | Band 10 Type | 0..8 | 0 |  |  |
| 92 | Band 10 Freq (Hz) | 20..20000 | 8000 | Hz | yes |
| 93 | Band 10 Gain (dB) | -30..30 | 0 | dB |  |
| 94 | Band 10 Q | 0.1..40 | 1 |  | yes |
| 95 | Band 10 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 96 | Band 10 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 97 | Band 10 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 98 | Band 10 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 99 | Band 10 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 100 | Band 11 On | 0..1 | 1 |  |  |
| 101 | Band 11 Type | 0..8 | 0 |  |  |
| 102 | Band 11 Freq (Hz) | 20..20000 | 10000 | Hz | yes |
| 103 | Band 11 Gain (dB) | -30..30 | 0 | dB |  |
| 104 | Band 11 Q | 0.1..40 | 1 |  | yes |
| 105 | Band 11 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 106 | Band 11 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 107 | Band 11 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 108 | Band 11 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 109 | Band 11 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 110 | Band 12 On | 0..1 | 1 |  |  |
| 111 | Band 12 Type | 0..8 | 2 |  |  |
| 112 | Band 12 Freq (Hz) | 20..20000 | 12000 | Hz | yes |
| 113 | Band 12 Gain (dB) | -30..30 | 0 | dB |  |
| 114 | Band 12 Q | 0.1..40 | 1 |  | yes |
| 115 | Band 12 Slope (dB/oct) | 6..48 | 12 | dB/oct |  |
| 116 | Band 12 Dyn Range (dB) | -30..30 | 0 | dB |  |
| 117 | Band 12 Dyn Thresh (dB) | -60..0 | 0 | dB |  |
| 118 | Band 12 Dyn Attack (ms) | 0.1..500 | 10 | ms | yes |
| 119 | Band 12 Dyn Release (ms) | 5..5000 | 150 | ms | yes |
| 120 | Spectral Resolution | 0..2 | 1 |  |  |
| 121 | Band 1 Spectral | 0..1 | 0 |  |  |
| 122 | Band 2 Spectral | 0..1 | 0 |  |  |
| 123 | Band 3 Spectral | 0..1 | 0 |  |  |
| 124 | Band 4 Spectral | 0..1 | 0 |  |  |
| 125 | Band 5 Spectral | 0..1 | 0 |  |  |
| 126 | Band 6 Spectral | 0..1 | 0 |  |  |
| 127 | Band 7 Spectral | 0..1 | 0 |  |  |
| 128 | Band 8 Spectral | 0..1 | 0 |  |  |
| 129 | Band 9 Spectral | 0..1 | 0 |  |  |
| 130 | Band 10 Spectral | 0..1 | 0 |  |  |
| 131 | Band 11 Spectral | 0..1 | 0 |  |  |
| 132 | Band 12 Spectral | 0..1 | 0 |  |  |
| 133 | Auto Gain | 0..1 | 0 |  |  |
| 134 | Input | -30..30 | 0 | dB |  |
| 135 | Output | -20..20 | 0 | dB |  |
| 136 | Linear Phase | 0..1 | 0 |  |  |

### Amp Designer — Amps and Pedals

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Amp | 0..4 | 0 |  |  |
| 1 | Gain | 0..40 | 12 | dB |  |
| 2 | Bass | -12..12 | 0 | dB |  |
| 3 | Mid | -12..12 | 0 | dB |  |
| 4 | Treble | -12..12 | 0 | dB |  |
| 5 | Presence | 0..10 | 5 |  |  |
| 6 | Master | -24..6 | -6 | dB |  |
| 7 | Cabinet | 0..3 | 0 |  |  |
| 8 | Mic | 0..1 | 0.5 |  |  |
| 9 | Input | -30..30 | 0 | dB |  |
| 10 | Output | -20..20 | 0 | dB |  |

### Tube EQ — EQ

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Mode | 0..3 | 1 |  |  |
| 1 | Input | -12..12 | 0 | dB |  |
| 2 | Low Freq | 0..3 | 3 |  |  |
| 3 | Low Boost | 0..10 | 0 |  |  |
| 4 | Low Atten | 0..10 | 0 |  |  |
| 5 | High Boost | 0..10 | 0 |  |  |
| 6 | High Freq | 0..5 | 3 |  |  |
| 7 | Bandwidth | 0..10 | 5 |  |  |
| 8 | High Atten | 0..10 | 0 |  |  |
| 9 | Atten Freq | 0..2 | 1 |  |  |
| 10 | Drive | 0..10 | 0 |  |  |
| 11 | Output | -12..12 | 0 | dB |  |

### FET 76 — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Input | -30..30 | 0 | dB |  |
| 1 | Output | -20..50 | 0 | dB |  |
| 2 | Attack | 0..6 | 6 |  |  |
| 3 | Release | 0..6 | 3 |  |  |
| 4 | Ratio | 0..4 | 0 |  |  |

### Opto 2A — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Peak Reduction | 0..100 | 50 |  |  |
| 1 | Gain | 0..100 | 50 |  |  |
| 2 | Mode | 0..1 | 0 |  |  |
| 3 | Input | -30..30 | 0 | dB |  |

### Bus VCA — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Threshold | -20..20 | 0 | dB |  |
| 1 | Ratio | 0..2 | 0 |  |  |
| 2 | Attack | 0..5 | 2 |  |  |
| 3 | Release | 0..4 | 2 |  |  |
| 4 | Make-up | 0..15 | 0 | dB |  |
| 5 | SC HPF | 0..1 | 0 |  |  |
| 6 | Input | -30..30 | 0 | dB |  |

### Classic VCA — Dynamics

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Threshold | -40..20 | -10 | dB |  |
| 1 | Compression | 1..20 | 2 | :1 |  |
| 2 | Output | -20..20 | 0 | dB |  |
| 3 | OverEasy | 0..1 | 0 |  |  |
| 4 | Stereo | 0..1 | 1 |  |  |
| 5 | Input | -30..30 | 0 | dB |  |
| 6 | Attack | 0.1..10 | 1 | ms | yes |

### Console EQ — EQ

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Input | -20..20 | 0 | dB |  |
| 1 | Low Freq | 0..4 | 2 |  |  |
| 2 | Low Gain | -16..16 | 0 | dB |  |
| 3 | Mid Freq | 0..5 | 2 |  |  |
| 4 | Mid Gain | -18..18 | 0 | dB |  |
| 5 | High Gain | -16..16 | 0 | dB |  |
| 6 | High Pass | 0..4 | 0 |  |  |
| 7 | EQ In | 0..1 | 1 |  |  |
| 8 | Phase | 0..1 | 0 |  |  |
| 9 | Output | -20..20 | 0 | dB |  |
| 10 | Low Shape | 0..1 | 0 |  |  |
| 11 | Auto Gain | 0..1 | 0 |  |  |

### Graphic EQ — EQ

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | 31 Hz | -12..12 | 0 | dB |  |
| 1 | 63 Hz | -12..12 | 0 | dB |  |
| 2 | 125 Hz | -12..12 | 0 | dB |  |
| 3 | 250 Hz | -12..12 | 0 | dB |  |
| 4 | 500 Hz | -12..12 | 0 | dB |  |
| 5 | 1 kHz | -12..12 | 0 | dB |  |
| 6 | 2 kHz | -12..12 | 0 | dB |  |
| 7 | 4 kHz | -12..12 | 0 | dB |  |
| 8 | 8 kHz | -12..12 | 0 | dB |  |
| 9 | 16 kHz | -12..12 | 0 | dB |  |
| 10 | In | 0..1 | 1 |  |  |
| 11 | Input | -30..30 | 0 | dB |  |
| 12 | Output | -20..20 | 0 | dB |  |
| 13 | Linear Phase | 0..1 | 0 |  |  |

### Colour Verb — Reverb

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Room Type | 0..13 | 0 |  |  |
| 1 | Attack | 0..100 | 30 | % |  |
| 2 | Size | 0..100 | 70 | % |  |
| 3 | Density | 0..100 | 65 | % |  |
| 4 | Distance | 0..100 | 40 | % |  |
| 5 | Predelay | 0..250 | 24 | ms |  |
| 6 | Predelay Sync | 0..1 | 0 |  |  |
| 7 | Decay | 0.1..20 | 2.4 | s | yes |
| 8 | Decay Sync | 0..1 | 0 |  |  |
| 9 | Freeze | 0..1 | 0 |  |  |
| 10 | Dry | 0..100 | 100 | % |  |
| 11 | Wet | 0..100 | 28 | % |  |
| 12 | Damping Low | 0.25..4 | 1.1 |  |  |
| 13 | Damping High | 0.1..2 | 0.7 |  |  |
| 14 | Width | 0..100 | 100 | % |  |
| 15 | Early / Late | 0..100 | 50 | % |  |
| 16 | Mono Maker | 0..1 | 1 |  |  |
| 17 | Mono Maker Freq | 20..500 | 120 | Hz | yes |
| 18 | Quality | 0..2 | 2 |  |  |
| 19 | Mod Rate | 0.05..5 | 0.6 | Hz | yes |
| 20 | Mod Depth | 0..100 | 18 | % |  |
| 21 | EQ 100 Hz | -12..12 | 0 | dB |  |
| 22 | EQ 300 Hz | -12..12 | 0 | dB |  |
| 23 | EQ 900 Hz | -12..12 | 0 | dB |  |
| 24 | EQ 3 kHz | -12..12 | 0 | dB |  |
| 25 | EQ 8 kHz | -12..12 | 0 | dB |  |
| 26 | EQ 14 kHz | -12..12 | 0 | dB |  |
| 27 | Predelay Division | 0..13 | 4 |  |  |
| 28 | Decay Division | 0..13 | 2 |  |  |
| 29 | Input | -30..30 | 0 | dB |  |
| 30 | Output | -20..20 | 0 | dB |  |

### Silk Verb — Reverb

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Predelay | 0..250 | 20 | ms |  |
| 1 | Reflectivity | 0..100 | 70 | % |  |
| 2 | Size | 0..100 | 60 | % |  |
| 3 | Density / Time | 0..100 | 80 | % |  |
| 4 | Low Cut | 20..1000 | 80 | Hz | yes |
| 5 | High Cut | 1000..20000 | 9000 | Hz | yes |
| 6 | Modulation | 0..1 | 1 |  |  |
| 7 | Mod Rate | 0.05..5 | 0.5 | Hz | yes |
| 8 | Mod Phase | 0..180 | 90 | ° |  |
| 9 | Mod Intensity | 0..100 | 30 | % |  |
| 10 | Dry | 0..100 | 100 | % |  |
| 11 | Wet | 0..100 | 24 | % |  |
| 12 | Input | -30..30 | 0 | dB |  |
| 13 | Output | -20..20 | 0 | dB |  |

### Flanger — Modulation

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Sync | 0..1 | 0 |  |  |
| 1 | Rate | 0.05..10 | 0.42 | Hz | yes |
| 2 | Intensity | 0..100 | 62 | % |  |
| 3 | Feedback | -95..95 | 55 | % |  |
| 4 | Mix | 0..100 | 50 | % |  |
| 5 | LFO Shape | 0..2 | 0 |  |  |
| 6 | Delay | 0.1..10 | 1.4 | ms | yes |
| 7 | Stereo | 0..180 | 0 | ° |  |
| 8 | Low Cut | 20..1000 | 20 | Hz | yes |
| 9 | Thru-zero | 0..1 | 0 |  |  |
| 10 | Rate Division | 0..13 | 4 |  |  |
| 11 | Input | -30..30 | 0 | dB |  |
| 12 | Output | -20..20 | 0 | dB |  |

### Pitch Correction — Pitch

| # | parameter | range | default | unit | log |
|---|---|---|---|---|---|
| 0 | Root | 0..11 | 0 |  |  |
| 1 | Scale | 0..12 | 0 |  |  |
| 2 | Voice | 0..3 | 2 |  |  |
| 3 | Response | 0..400 | 20 | ms |  |
| 4 | Detune | -100..100 | 0 | ct |  |
| 5 | Ref. Pitch | -50..50 | 0 | ct |  |
| 6 | Humanize | 0..100 | 0 | % |  |
| 7 | Flex-Tune | 0..100 | 0 | % |  |
| 8 | Transpose | -12..12 | 0 | st |  |
| 9 | Mix | 0..100 | 100 | % |  |
| 10 | Low Latency | 0..1 | 0 |  |  |
| 11 | Bypass Notes | 0..4095 | 0 |  |  |
| 12 | Output | -12..12 | 0 | dB |  |
| 13 | Formant | -6..6 | 0 | st |  |

test plugin_picker::tests::print_plugin_parity_inventory ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1261 filtered out; finished in 0.01s
