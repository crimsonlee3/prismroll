# Analog port — state, tooling, and what is left

Traven's instruction: *"get the new code added to our stock plugins so they sound better"* — his
delivered NullLab plug-in set (7 units, AU + VST3 + CLAP, validated) ported into the in-app stock
units, **same faceplates, new sound**. He QCs by listening in the DAW.

## Where it stands

| Unit (`FxKind`) | Engine file | Source | State |
|---|---|---|---|
| `Fet76` | `analog.rs` | `audio/plugins/fet_76/FET76Dsp.h` | **ported, verified** (`d25c960`) |
| `ClassicVca` | `analog.rs` | `audio/plugins/classic_vca/PluginProcessor.cpp` | **ported, verified** (`7611e7c`) |
| `BusVca` | `analog.rs` | `audio/plugins/bus_comp/PluginProcessor.cpp` | **ported, verified** (`b8e2ce0`) |
| `Opto2a` | `analog.rs` | `audio/plugins/opto_2a/Opto2aDsp.h` | **ported, verified** (`5ac2030`) |
| `ConsoleEq` | `analog.rs` | `audio/plugins/console_preamp/PluginProcessor.cpp` (+`.h`) | **ported, verified at his defaults** (`03af76e`) |
| `GraphicEq` | `eq.rs` | `audio/plugins/graphic_eq/GraphicEQDSP.h` | **ported, verified** (`33ec2a9`) |
| `PultEq` | `pult_eq.rs` | `audio/plugins/tube_eq/EqDsp.h` + `PluginProcessor.cpp` | **ported, verified** (`1ef2d73`) |
| `PultEq` | `pult_eq.rs` | `audio/plugins/tube_eq/EqDsp.h` + `PluginProcessor.cpp` | not started |

All five `analog.rs` units are ported. Measured with `analog_ab --ref <unit>` against the
reference renders in `audio/stock/analog-ref/` (one plug-in instance reused across the
signals, as `render_ref.py` does):

| Unit | GR delta per step | H3 delta | H2/H4/H5 delta | Level delta |
|---|---|---|---|---|
| FET 76 | ≤ 0.01 dB | 0.02 dB @ −12, 0.08 @ −3 | ≤ 0.29 dB | 0.12 dB |
| Classic VCA | 0.00 dB | 0.01 / 0.06 dB | at the floor | 0.01 dB |
| Bus VCA | 0.00 dB | 0.01 / 0.02 dB | at the floor | 0.01 dB |
| Opto 2A | 0.00 dB | 0.00 / 0.00 dB | ≤ 0.04 dB | 0.01 dB |
| Console Pre | ≤ 0.01 dB | at the floor | at the floor | 0.01 dB |

"At the floor" means both sides below −120 dB re the fundamental (the numerical floor of a
clean unit); the harness judges those as both absent rather than comparing two rounding
errors. The Console Pre's saturator is not covered by his reference (rendered at his
defaults, where the unit is transparent): at +18 dB input gain our unit gives H3 −21.9 dB and
H5 −42.7 dB re the fundamental, reported but not yet diffed — a `render_ref.py` run with the
input gain up would close that.

Known differences from his plug-ins, all deliberate and all outside the frozen indices:

- **Latency.** His units report 61 (FET), 5 (Opto), 6 (Console) samples; ours report the real
  delay of our own half-band design — 42 samples at 48 kHz, 70 at 44.1 kHz — because the two
  oversamplers are different filters. PDC gets the true value, so our own projects stay in
  time; matching his constants exactly would need his filter design or a compensating delay
  (impossible at 44.1 kHz, where ours is already longer than his).
- **Controls our faceplates have and his do not** (kept as our own, indices frozen):
  Classic VCA's OVER-EASY soft knee and STEREO free/linked switch; Bus VCA's 100 Hz sidechain
  HPF switch (his is off/60/120); Console 73's EQ IN, PHASE, LOW SHAPE and stepped
  low/high-pass corners. **Controls his plug-ins have and ours do not**: Bus Comp's Mix and
  Link (fixed at his defaults: 100 % each). Adding any of these appends a parameter; none is
  moved.
- **His controls ours were missing are now there** (Traven's call, 2026-11-27), each appended
  after the Q27 trims so no saved index moves and the defaults are his:
  - **Classic VCA — ATTACK** (parameter 6, 0.1 to 10 ms, log knob with 1 ms at the centre,
    default 1 ms, the fixed value it had). It is the gain-reduction envelope's time constant,
    exactly his `attackCoefficient`.
  - **Console 73 — AUTO GAIN** (parameter 11, off by default, his default). His
    `AutoGainStage`: dry and wet mean squares over a 512-sample block smoothed over 200 ms,
    the gain `sqrt(dry/wet)` clamped 0.03 to 4 and smoothed a further 50 ms, applied between
    the DC servo and the EQ. With +18 dB input it brings a −12 dBFS tone back to its input
    level (measured in `console_auto_gain_keeps_the_level_when_the_input_drives_the_preamp`).
- **Tube EQ's High Freq selector is his six** (3, 5, 8, 10, 12, 16 kHz). The port had
  offered a seventh position, 4 kHz, which his plug-in does not have, which put every position
  above it one place out. Files from before carry `format_version` 4; their selector value and
  its automation lane are moved onto the six (`PULT_HIGH_FREQ_VERSION`, 4 kHz becomes 5 kHz).
- **Opto 2A's GAIN** now maps 0..100 to 0..30 dB (his mapping; the conversion table's first
  guess was +40 dB), and the PERCENT read-out no longer claims a threshold in dB.

FET 76 against his plug-in, same signals, measured by one piece of code
(`cargo run -p prowave-engine --example analog_ab -- --ref fet_76`):

```
h3 @ −12 dBFS   ref −51.49   ours −51.47   delta 0.02
h5 @ −12 dBFS   ref −68.26   ours −68.21   delta 0.05
sine −3 dBFS    ref out −20.26 (GR 14.25)  ours −20.25 (GR 14.24)
step            ref out −24.21 (GR 13.51)  ours −24.20 (GR 13.50)
→ inside the contract (GR 0.5 dB per step, harmonics 3 dB to the 5th)
```

Graphic 560 against his plug-in, twenty band settings (+12/-12 dB on each of the ten
bands, identical multi-sine through his VST3 and through `--example graphic_probe`):

```
band centre gain     ref +12.000/-12.000   ours +12.000/-12.000   delta 0.000 dB
max |deviation|      all 20 settings: 5.4e-10 dB (the same f64 maths, float I/O)
-3 dB bandwidth      1 kHz +12: ref 380.9 Hz, ours 380.9 Hz       delta 0.0 Hz
sample-for-sample    --set 5=12/5=-12/1=12/9=-12: null -193 .. -240 dB
latency              0 (his, and ours); no oversampling
```

The port is `crate::eq::graphic::GraphicEq` (f64 RBJ peaking sections, Q 1.4, 25 ms dB
smoothing in 8-sample chunks, 1e-4 dB zero snap). The output trim stays the generic Q27/Q34
path, so it is not applied twice. The block-level all-flat fade is not ported (this crate has a
per-sample effect API and a slot bypass); at 0 dB the f64 cascade is bit-identical, pinned by
`graphic_eq_is_bit_identical_at_flat_settings`. The EQ curve drawing reads
`eq::graphic::filters_f32`, so it uses the ported Q and centre frequencies; the IN-off case
delegates to the existing `analog::graphic_filters` (flat there either way), so `analog.rs`
did not need a change.

## Tooling (this is the part that makes the rest quick)

1. **`audio/stock/render_ref.py`** — hosts each installed NullLab VST3 in `pedalboard` and renders
   reference signals (a 1 kHz level stepper, two sine drives, noise) plus `measurements.json`
   (gain reduction per step, harmonic profile). Output already in `audio/stock/analog-ref/<unit>/`
   for all seven. Needs `.venv/bin/python`.
2. **`analog_ab --ref <unit>`** — renders the same four signals through **our** unit and diffs them
   against that reference, field by field, with the contract's tolerances. This is the merge gate.
3. **`analog_ab --raw-in/--raw-out [--set IDX=VALUE]`** — renders arbitrary audio through one unit,
   interleaved f32. For the sample-for-sample comparison.
4. **`audio/stock/compare_units.py`** — the strict version: feeds identical audio to his plug-in
   (pedalboard) and to our unit (raw mode), then measures both with the same code and reports the
   worst GR delta, harmonic deltas and the null depth. Slower than `--ref`, but it cannot be fooled
   by two different generators. Run:
   `.venv/bin/python stock/compare_units.py --unit fet_76 --bin <target/debug/examples/analog_ab>`

## Rules (violating one of these corrupts saved projects)

- **Parameter indices are frozen.** Q27/Q34 appended Input and Output *after* each unit's existing
  parameters; automation lanes reference indices. New controls append; nothing moves. If a port
  needs a control our unit lacks, stop and ask — do not reorder.
- **Latency must match his**: FET 76 **61** samples, Opto 2A **5**, Console Pre **6**, Tube EQ **6**
  (`set_latency_samples`, so PDC sees it). Bus Comp, Classic VCA and Graphic EQ are 0.
- **4× oversampling** where his has it: FET 76, Opto 2A, Console Pre, Tube EQ. None for Bus Comp,
  Classic VCA, Graphic EQ.
- **No allocation, no locks, no syscalls** inside `process()`.
- **The bypassed golden test stays byte-identical**; per-unit tests change only where the sound
  deliberately changed, and the report says which and why.

## Classic VCA — the algorithm, already extracted (port this next; it is the smallest)

From `audio/plugins/classic_vca/PluginProcessor.{h,cpp}`, all constants confirmed:

- **Detector**: one-pole RMS on **power** with a **1 ms** window (`1 − exp(−1/(0.001·sr))`), then
  `sqrt`; level = `20·log10(max(rmsL, rmsR))` **+ 3.0103 dB** (a sine reads its peak); channels fully
  linked.
- **Static curve**: `gr = max(0, level − threshold) × slope` where `slope = compression / 100`
  (hard knee, no soft knee anywhere). Threshold −40…0 dB.
- **Program-dependent release**: `sustain` charges with a **350 ms** one-pole while `targetGr > 0.1`,
  and forgets with a **100 ms** one-pole only when `gainReduction < 0.05`. `weight = sustain²`;
  `release = 0.050 + (1.000 − 0.050) × weight` seconds — blended on the **time constant**, not on
  the coefficient (blending coefficients compresses the useful range).
- **Envelope**: one-pole toward `targetGr` with the **attack** coefficient when rising
  (attack 0.1…10 ms) and the release coefficient when falling.
- **Output**: `10^(−gr/20)` per sample, then optional **colour**: `tanh(y·0.5)/0.5` (unity
  small-signal gain; ≈ −0.7 dB at 0 dBFS, ≈ −45 dB H3 at −6 dBFS), then a smoothed output gain
  (JUCE `SmoothedValue`).
- **Latency 0**, no oversampling.

Measurement to expect from his at defaults (from `analog-ref/classic_vca/measurements.json`):
out **−24.02 dBFS for −15.01 in** at 1 kHz −12 dBFS (≈ 9 dB of GR) and **−18.99 for −6.01** at
−3 dBFS. If a port lands near 0 dB GR it is not doing what his does.

## The rest, in the order that is safest

1. **Classic VCA** — algorithm above; `analog.rs`; smallest.
2. **Bus VCA** — `bus_comp` is the clean/soft-knee/fixed-release design (contrast unit).
3. **Opto 2A** — two-stage opto release; the hardest timing, do it with the harness open.
4. **Console Pre** — transparent at defaults, so verify the drive path at high input (its saturation
   only appears when pushed), and the 4× oversampling.
5. **Graphic EQ** / **Tube EQ** — render references at **non-zero** band settings first (the defaults
   are unity and tell you nothing); the Tube EQ must keep harmonics even at unity settings
   (H3 ≈ −43 dB at −12 dBFS) and must show the reciprocal boost/dip interaction.

## Q26 — linear phase

Landed for the Channel EQ, Multi-Band EQ and the Graphic EQ: a per-instance switch appended after
the Q27 trims, a 4096-tap symmetric FIR designed from the same magnitude, 2048 samples of
reported latency. Design, measurements and the CPU cost are in
`docs/logic-import/LINEAR-PHASE.md`.
