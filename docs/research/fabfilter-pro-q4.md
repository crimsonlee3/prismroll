# FabFilter Pro-Q 4 — black-box spec for the §9 bundle build

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au` (our host plus a second un-rendered probe
instance for the AU's own parameter metadata and value text). Black-box only: public manual,
parameter API, audio. Nothing was read from inside the bundle; no names/logos/artwork are used
in our product.

- AU: `61756d66:46513470:46616246` — FabFilter / Pro-Q 4.
- **Loads headless, no licence dialog**: 600 AU parameters, 512 writable through our host,
  **latency 0 samples** (measured impulse onset 0 too) in the default Zero Latency mode.
- Fresh instance: **all 24 bands are `Unused`**, so the fresh response is digital flat
  (±0.00 dB from 20 Hz to 20 kHz, phase ±0°) and the output is bit-transparent apart from
  processing-mode character.
- Parameter dumps: `data/proq4-params.csv`; every CSV below starts with its settings in `#` lines.

Manual pages read: [band controls](https://www.fabfilter.com/help/pro-q/using/bandcontrols),
[dynamic EQ](https://www.fabfilter.com/help/pro-q/using/dynamic-eq),
[processing mode](https://www.fabfilter.com/help/pro-q/using/processingmode),
[help index](https://www.fabfilter.com/help/pro-q).

## Parameter list

The AU publishes **24 identical 23-parameter band blocks** (band *b* starts at AU index
`(b-1)*23`) plus a 48-parameter global tail. 88 parameters are read-only through the AU API —
notably `Processing Mode`, `Processing Resolution`, `Character`, `Solo`, `Spectral Enabled`,
`Side Chain Audition` and every analyzer setting. Those can only be changed from the plug-in
window (or by loading a saved state); we cannot automate them.

### One band block (band 1 shown; bands 2…24 are the same shifted by 23)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Band 1 Used | 0…1 (indexed) | Unused | 0:Unused · 1:Used |  |
| 1 | Band 1 Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled |  |
| 2 | Band 1 Frequency | 10.000 Hz … 30000 Hz | 1000.0 Hz | 10.000 Hz / 74.008 Hz / 547.72 Hz / 4053.6 Hz / 30000 Hz |  |
| 3 | Band 1 Gain | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 4 | Band 1 Q | 0.025 … 40.00 | 1.000 | 0.025 / 0.158 / 1.000 / 6.325 / 40.00 |  |
| 5 | Band 1 Shape | 0…9 (indexed) | Bell | 0:Bell · 1:Low Shelf · 2:Low Cut · 3:High Shelf · 4:High Cut · 5:Notch · 6:Band Pass · 7:Tilt Shelf · 8:Flat Tilt · 9:All Pass |  |
| 6 | Band 1 Slope | 0…10 | 12 dB/oct | 0 dB/oct / 15.0 dB/oct / 30 dB/oct / 60 dB/oct / Brickwall |  |
| 7 | Band 1 Stereo Placement | 0…4 (indexed) | Stereo | 0:Left · 1:Right · 2:Stereo · 3:Mid · 4:Side |  |
| 8 | Band 1 Speakers | 0…14 (indexed) | All (excl. LFE) | 0:All Speakers · 1:All (excl. LFE) · 2:LFE · 3:Center · 4:L/R (Front) · 5:Lc/Rc (Front Center) · 6:Lss/Rss (Surround Side) · 7:Ls/Rs (Surround) · 8:Lsr/Rsr (Surround Rear) · 9:Cs or S (Center Surround) · 10:Lts/Rts (Top Surround) · 11:L/C/R (Front + Center) · 12:Lw/Rw (Wide) · 13:Ltf/Rtf (Top Surround Front) · 14:Ltr/Rtr (Top Surround Rear) |  |
| 9 | Band 1 Dynamic Range | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 10 | Band 1 Dynamics Enabled | 0…1 (indexed) | Dynamics Enabled | 0:Dynamics Disabled · 1:Dynamics Enabled |  |
| 11 | Band 1 Dynamics Auto | 0…1 (indexed) | Dynamics Manual | 0:Dynamics Auto · 1:Dynamics Manual |  |
| 12 | Band 1 Threshold | 0…1 | -20.0 dB | -90.0 dB / -45.0 dB / -30.0 dB / -15.0 dB / Auto |  |
| 13 | Band 1 Attack | 0.00% … 100% | 50.0% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 14 | Band 1 Release | 0.00% … 100% | 50.0% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 15 | Band 1 External Side Chain | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 16 | Band 1 Side Chain Filtering | 0…1 (indexed) | Band | 0:Band · 1:Free |  |
| 17 | Band 1 Side Chain Low Frequency | 10.000 Hz … 20000 Hz | 10.000 Hz | 10.000 Hz / 66.874 Hz / 447.21 Hz / 2990.7 Hz / 20000 Hz |  |
| 18 | Band 1 Side Chain High Frequency | 10.000 Hz … 20000 Hz | 20000 Hz | 10.000 Hz / 66.874 Hz / 447.21 Hz / 2990.7 Hz / 20000 Hz |  |
| 19 | Band 1 Side Chain Audition | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled | read-only through AU |
| 20 | Band 1 Spectral Enabled | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled | read-only through AU |
| 21 | Band 1 Spectral Density | 0.00% … 100% | 50.0% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 22 | Band 1 Solo | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled | read-only through AU |


Every band's `Frequency` is a log value in the AU (`3.32193…14.87267` = **10 Hz … 30 kHz**; bands
1–24 all have the full range). `Q` is log-mapped **0.025 … 40**. `Slope` is 0…10 in raw steps
with the unit's own text: `0 dB/oct` (cuts/band-pass only), then 6, 12, 18, 24, 30, 36, 48, 72,
96 dB/oct and **Brickwall** at the top; intermediate/fractional slope values are accepted (the
text interpolates, e.g. `15.0 dB/oct` between the 12 and 18 rungs). The manual says fractional
slopes are a Pro-Q 4 feature. `Dynamic Range` is ±30 dB and only Bell/Shelf/Flat Tilt bands can
be dynamic. `Threshold` text runs **−90 dB … 0 dB with Auto at the top stop**.

### Global tail
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 552 | Processing Mode | 0…2 (indexed) | Zero Latency | 0:Zero Latency · 1:Natural Phase · 2:Linear Phase | read-only through AU |
| 553 | Processing Resolution | 0…4 (indexed) | Medium | 0:Low · 1:Medium · 2:High · 3:Very High · 4:Maximum | read-only through AU |
| 554 | Character | 0…2 (indexed) | Clean | 0:Clean · 1:Subtle · 2:Warm | read-only through AU |
| 555 | Gain Scale | 0.000% … 200.0% | 100.0% | 0.000% / 50.00% / 100.0% / 150.0% / 200.0% |  |
| 556 | Output Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 557 | Output Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 558 | Output Pan Mode | 0…1 (indexed) | Left/Right | 0:Left/Right · 1:Mid/Side |  |
| 559 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |
| 560 | Output Invert Phase | 0…1 (indexed) | Normal | 0:Normal · 1:Inverted |  |
| 561 | Auto Gain | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 562 | Analyzer Show Pre-Processing | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 563 | Analyzer Show Post-Processing | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 564 | Analyzer Show External Spectrum | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled | read-only through AU |
| 565 | Analyzer External Spectrum | -1…65536 (indexed) | -1 | -1 / 16383 / 32767 / 49151 / 65536 | read-only through AU |
| 566 | Analyzer Range | 0…2 (indexed) | 90 dB | 0:60 dB · 1:90 dB · 2:120 dB | read-only through AU |
| 567 | Analyzer Resolution | 0…3 (indexed) | High | 0:Low · 1:Medium · 2:High · 3:Maximum | read-only through AU |
| 568 | Analyzer Speed | 0…4 (indexed) | Medium | 0:Very Slow · 1:Slow · 2:Medium · 3:Fast · 4:Very Fast | read-only through AU |
| 569 | Analyzer Tilt | 0…4 (indexed) | 4.5 dB/oct | 0:0 dB/oct · 1:1.5 dB/oct · 2:3 dB/oct · 3:4.5 dB/oct · 4:6 dB/oct | read-only through AU |
| 570 | Analyzer Freeze | 0…1 (indexed) | Off | 0:Off · 1:On | read-only through AU |
| 571 | Analyzer Show Collisions | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 572 | Spectrum Grab | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 573 | Display Range | 0…3 (indexed) | 12 dB | 0:3 dB · 1:6 dB · 2:12 dB · 3:30 dB | read-only through AU |
| 574 | Receive Midi | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 575 | Solo Gain | -20.000 … 20.000 | 0.000 | -20.000 / -10.000 / 0.000 / 10.000 / 20.000 | read-only through AU |


`Gain Scale` scales every band's gain (measured: bell +12 dB with Gain Scale 50% = +6.00 dB).
`Auto Gain` is the standard Pro-Wave-style make-up switch. The remainder of the tail is the
24 appended `Spectral Tilt` switches (AU 576…599) and the read-only analyzer/display parameters
(display range 3/6/12/30 dB, analyzer pre/post, resolution Low…Maximum, speed, tilt 0…6 dB/oct,
freeze, collisions, spectrum grab).

## Measured behaviour

All CSVs are in `docs/research/data/`.

### Static shapes (fresh instance, one band, impulse response → 1/24-octave DFT)

| test | measurement |
|---|---|
| default instance | 0.00 dB at every frequency, 0°; IR onset 0 |
| Bell +12 dB @1 kHz, Q=1 | **+11.99 dB @ 987 Hz** (grid point nearest 1 kHz); −3 dB re peak **697.9–1436.8 Hz = 1.042 oct**; +5.58 dB @ 500 Hz, +5.80 @ 2 kHz |
| Bell +6 dB @1 kHz, Q=1 | −3 dB re peak **522.9–1917.8 Hz = 1.875 oct** |
| Bell +12 dB, Q=0.5 / 2 / 4 | 1.958 / 0.500 / 0.208 oct (half-gain width) |
| Bell −18 dB @1 kHz, Q=1 | −17.99 dB at 1 kHz |
| gain scaling | exact: +12.00 dB requested ⇒ +11.99 measured; Gain Scale 50% halves it |
| Low Shelf +12 dB @200 Hz Q=1 | +12.00 @20 Hz, +11.08 @100, +5.92 @200, +0.41 @500 |
| High Shelf +12 dB @4 kHz Q=1 | +0.06 @1k, +5.87 @4k, +11.61 @10k, +11.98 @20k |
| Low Cut @1 kHz, slope 12 / 24 / 48 | **−3.13 / −3.24 / −3.49 dB at the 1 kHz corner**, then exactly 12.03 / 24.08 / 48.72 dB/oct measured between 100 and 200 Hz |
| Low Cut @1 kHz, slope 96 | −4.01 dB at 1 kHz, −98.15 dB by 500 Hz, −151 dB (measurement floor) below 200 Hz — behaves as a deep brickwall |
| Low Cut @1 kHz, slope 0 | perfectly flat (0.00 dB everywhere): raw 0 dB/oct disables the cut; valid only for cuts/band pass per the manual |
| High Cut @4 kHz, 24 dB/oct | −8.28 @5k, −31.83 @10k, −57.86 @20k |
| Notch @1 kHz, Q=4 | −22.65 dB at the 1 kHz grid point, −0.25 @2 kHz (very narrow, far below the 1/24-oct grid) |
| Band Pass @1 kHz, Q=1 | −0.00 @1k, −3.37 @500, −3.18 @2k, −10.9 @200/5k (6 dB/oct skirts) |
| Tilt Shelf +12 dB @1 kHz | −12.00 @20 Hz … −0.20 @1k … +12.00 @20 kHz (a ±gain/2 tilt) |
| Flat Tilt +12 dB @1 kHz | −13.51 @20 Hz … −0.10 @1k … +10.50 @20 kHz (different law from Tilt Shelf) |
| All Pass @1 kHz Q=1 | magnitude flat (0.00 dB), phase-only |

**Q convention is not the RBJ one.** The manual says "we have chosen the value 1 to correspond to
the default bandwidth". Fitting our engine's RBJ constant-Q bell against the measurement:
Pro-Q Q=1 (+12 dB) behaves like RBJ Q≈0.72; Q=2 like RBJ 1.53; Q=4 like RBJ 3.7. At +6 dB,
Q=1 has 1.875 oct half-gain width (1.383 oct for our Q=1), so a displayed-Q map is needed:
`Q_rbj ≈ 0.72 × Q_proq` over the musical range (and the gain also widens/narrows the half-gain
points exactly like the cookbook filter does).

### Dynamic EQ (Bell @1 kHz, Q=1, Gain 0, 1 kHz static sweep, GR vs input peak)

The AU publishes `Dynamics Auto` raw 0/1. **Its value text is swapped against the behaviour**
(this is measured, repeatedly, with reads back from the audio instance):

- raw **0** (`Dynamics Auto` text) = **custom threshold**: the Threshold slider is effective.
  Range −6 dB: first gain move **1 dB below the threshold**, full range **6 dB above it**
  (threshold −20: −21 → −14 dBFS; threshold −30: −31 → −24). Positive range mirrors it.
  The knee is soft over those ~7 dB.
- raw **1** (`Dynamics Manual` text, the default) = **auto threshold**: the threshold slider is
  ignored; for a steady 1 kHz sine the move starts at **−47 dBFS** and reaches the full −6 dB at
  **−40 dBFS** (i.e. auto threshold tracks the program, not the slider).
- Attack/Release are **percentages, not times**: 50% is "auto" per the manual, 0%/100% the
  extremes. Measured 10–90 % of a −12 dB dynamic move: attack **2.7 ms** (0%), **8.0 ms** (50%),
  **87.5 ms** (100%). The measured release completes in ~2 ms in all three settings — on this
  test signal the release is dominated by the program-dependent auto law, so we cannot quote a
  simple release law from a static step.
- Spectral selectivity: a Q=2 dynamic bell at 1 kHz with range −12 dB on a 1/3-oct multitone
  field reduced 1016 Hz by **−11.0 dB**, 806 Hz −8.0, 1280 Hz −7.4, 640 Hz −4.5, 1613 Hz −4.1 —
  i.e. the dynamics are bound to the band's own frequency range.
- Spectral/dynamic latency: 0 samples in Zero Latency. Linear-phase latencies from the manual:
  3072 / 5120 / 9216 / 17408 / 66560 samples at 44.1 kHz for the five resolutions.

## Interaction model (from the manual, for the Channel EQ board)
- Bands are edited as **nodes on the live analyzer**; a floating band panel appears under the
  selection. Gain and Q are one gesture on the node (vertical = gain, horizontal = Q), with an
  optional **Gain-Q interaction** switch that narrows Q as gain rises (Bell only).
- The **shape button** cycles Bell → Low Shelf → Low Cut → High Shelf → High Cut → Notch →
  Band Pass → Tilt Shelf → Flat Tilt → All Pass; the **slope button** offers the fixed rungs and
  fractional values (Shift-drag), with different minimum slopes per shape.
- The **dynamic range ring** turns a band dynamic (negative = compress, positive = expand). The
  collapsed state is the auto behaviour (auto threshold, auto attack/release); the expand state
  exposes threshold slider (whose track shows the live trigger level), side-chain (external,
  Band/Free filtering), and attack/release. Automatic threshold is at the threshold slider's top
  stop. A soft knee starts pulling a little below the threshold.
- **Spectral** is per band: it turns the band into per-FFT-bin dynamics inside the band's range
  (with a spectral-density control and per-band spectral tilt); it runs linear phase.
- Processing mode: **Zero Latency / Natural Phase / Linear Phase** (5 resolutions), Character:
  **Clean / Subtle / Warm**, output: gain scale, output level/pan, L/R or M/S, phase invert,
  auto gain. Spectrum Grab freezes the analyzer and lets you pull bands out of it.
- Per-band stereo placement (L/R/Stereo/Mid/Side) and a surround speaker matrix are part of the
  band block; Solo is a click on the node / band panel.

## GAP LIST against our Channel EQ / Multi-Band EQ (`crates/prowave-engine/src/eq.rs`)

| area | Pro-Q 4 (measured/AU) | ours (`eq.rs`) | gap |
|---|---|---|---|
| bands | **24** band blocks | 12 (`BANDS`, eq.rs:57) | 12 more bands needed for one-to-one; add appended params (format migration) |
| frequency range | 10 Hz … 30 kHz | 20 Hz … 20 kHz (eq.rs:415) | low/high ends; 10 Hz shelf/cut behaviour missing |
| Q range | 0.025 … 40, **Q=1 is not RBJ Q=1** | 0.1 … 40, RBJ (`design`, eq.rs:782) | range and *calibration*: map displayed Q → 0.72×RBJ at low/mid Q |
| shapes | 10 incl. **Tilt Shelf and Flat Tilt separately** | 9: Bell, shelves, cuts, notch, band pass, Tilt, All Pass (eq.rs:141-151) | add Flat Tilt; our Tilt is a first-order ±gain/2 tilt, Pro-Q's Tilt Shelf measured −12…+12 around the corner; All Pass exists |
| slopes | fractional 0–96 dB/oct **+ Brickwall**, per shape minimum (cuts 0, others 6, bell/notch 12) | 5 rungs 6/12/18/24/48 (eq.rs:167, `slope_of` snaps) | fractional slopes and 96/Brickwall; our 48 is the steepest |
| dynamic range | ±30 dB, works on Bell/Shelf/Flat Tilt | ±30 dB (eq.rs:97) | ✓ range; add Flat Tilt |
| dynamic threshold | −90…0 dB with **Auto at the top**, 1 dB soft-knee onset below the setting, full range 6 dB above | −60…0 with Auto at top, fixed soft-knee law `dynamic_change` (eq.rs:939) | threshold range and knee width; our auto threshold is a fixed 2 dB offset + 300/1500 ms tracking (eq.rs:108-125) vs Pro-Q's program-dependent auto |
| dynamic attack/release | **percentages** 0–100 with 50% = auto, measured 2.7 / 8.0 / 87.5 ms (10–90) | ms, 0.1–500 / 5–5000 (eq.rs:47-48, default 10/150) | parameter semantics + auto mode; map % to ms and implement the "auto" centre |
| per-band stereo | Left/Right/Stereo/Mid/Side + speaker matrix | none (all bands process both channels) | per-band channel targeting, needed for the stereo options screen |
| side chain | per-band external side chain + Band/Free filter | none | sidechain infrastructure (engine + UI) |
| spectral | 5 resolutions, per-band Spectral Density + Spectral Tilt, linear phase | global resolution (1024/2048/4096), per-band mode flag (eq.rs:63-68) | resolution count/labels, Density, Tilt, auto linear phase latency reporting (ours reports size−1 samples only) |
| processing mode | Zero Latency / Natural Phase / Linear Phase ×5 | zero-latency IIR only | Natural Phase (analog phase matching) and linear phase modes are a large DSP ticket; at minimum expose the mode + latency so the board is not lying |
| character | Clean / Subtle / Warm (adds analog saturation/phase) | none | Character DSP + selector |
| output | Gain Scale, out level, pan L/R or **M/S**, phase invert, auto gain | Auto Gain only (fx.rs:116) | gain scale, output section, M/S pan mode |
| solo | per-band Solo + Solo Gain | none | band solo publish + UI |
| display data | analyzer pre/post/frozen, per-band static+dynamic gain for drawing | analyzer + per-band spectral trace exists (`SpectralTrace`) | needs per-band dynamic-gain publish, Spectrum Grab (freeze + drag to bands) |
| auto gain | ✓ | ✓ shared `AutoGain` (fx.rs:1397) | ✓ |

## Top behaviours we must match for the one-to-one feel
1. **Node-based band editing on the live curve/analyzer** (drag = gain/Q, click empty space to
   add, shape/slope buttons, band panel under the selection, per-band stereo/solo, spectrum
   grab). This is the Pro-Q feel; the DSP behind it is the easier half.
2. **The Q/slope/shape library**: fractional slopes that read as a curve (a 24 dB/oct cut at
   1 kHz is −3.2 dB at its corner; a Q=1 bell is ~1 octave at half gain, i.e. a *wider* default
   bandwidth than a cookbook Q=1). Getting the displayed curve and the audio to agree is what
   makes it feel like the same EQ.
3. **Dynamic EQ that moves with the band-limited level**: soft-knee threshold, auto threshold
   tracking, percentage attack/release with a neutral "auto" centre, and gain moves bound to
   the band's own frequency range (measured −11 dB inside a Q=2 band vs −4 dB two thirds of an
   octave away).
