# FabFilter Pro-MB — black-box spec for the §9 bundle build (Pro Wave Multipressor)

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au`. Black-box only: public manual, the AU's own
parameter/text API, audio. Nothing read from inside the bundle; no names/logos/artwork copied.

- AU: `61756d66:46504d62:46616246` — FabFilter / Pro-MB.
- **Loads headless, no licence dialog**: 151 AU parameters, 148 writable, **latency 960 samples
  (20.00 ms at 48 kHz)**, reported by the AU and confirmed by the impulse onset. Identical when
  every band's Lookahead is changed from 1 ms to 10 ms — the latency is the unit's fixed
  processing buffer (Dynamic Phase mode), not the Lookahead controls.
- Fresh instance: all 6 bands `Unused`; per-band defaults: crossovers 30 Hz/30 kHz, 24 dB/oct,
  Threshold −18 dB, Range 0 dB, Ratio 4:1, Attack 20 %, Release 20 %, Knee 24 dB, Lookahead 1 ms,
  Level 0 dB; Processing Mode `Dynamic Phase` (read-only), Mix 100 %.
- Parameter dump: `data/promb-params.csv`; measurement CSVs: `data/promb-*`.
- Manual: <https://www.fabfilter.com/help/pro-mb> (help index).

## Parameter list

The AU publishes **6 identical 22-parameter band blocks** (band *b* starts at AU index
`(b-1)*22`) plus 19 global parameters.

### One band block (band 1 shown; bands 2…6 are the same shifted by 22)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Band 1 State | 0…2 (indexed) | Unused | 0:Disabled · 1:Enabled · 2:Unused |  |
| 1 | Band 1 Low Crossover | 30.000 Hz … 30000 Hz | 30.000 Hz | 30.000 Hz / 168.70 Hz / 948.68 Hz / 5334.8 Hz / 30000 Hz |  |
| 2 | Band 1 Low Slope | 6.0 dB/oct … 48.0 dB/oct | 24.0 dB/oct | 6.0 dB/oct / 12.0 dB/oct / 24.0 dB/oct / 36.0 dB/oct / 48.0 dB/oct |  |
| 3 | Band 1 High Crossover | 30.000 Hz … 30000 Hz | 30000 Hz | 30.000 Hz / 168.70 Hz / 948.68 Hz / 5334.8 Hz / 30000 Hz |  |
| 4 | Band 1 High Slope | 6.0 dB/oct … 48.0 dB/oct | 24.0 dB/oct | 6.0 dB/oct / 12.0 dB/oct / 24.0 dB/oct / 36.0 dB/oct / 48.0 dB/oct |  |
| 5 | Band 1 Dynamics Mode | 0…1 (indexed) | Compression | 0:Compression · 1:Expansion |  |
| 6 | Band 1 Threshold | -90.00 dB … 0.00 dB | -18.00 dB | -90.00 dB / -45.00 dB / -30.00 dB / -15.00 dB / 0.00 dB |  |
| 7 | Band 1 Range | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 8 | Band 1 Ratio | 1.00:1 … 100.00:1 | 4.00:1 | 1.00:1 / 1.38:1 / 2.75:1 / 7.00:1 / 100.00:1 |  |
| 9 | Band 1 Attack | 0.0% … 100.0% | 20.0% | 0.0% / 25.0% / 50.0% / 75.0% / 100.0% |  |
| 10 | Band 1 Release | 0.0% … 100.0% | 20.0% | 0.0% / 25.0% / 50.0% / 75.0% / 100.0% |  |
| 11 | Band 1 Knee | 0.00 dB … 48.00 dB | 24.00 dB | 0.00 dB / 12.00 dB / 24.00 dB / 36.00 dB / 48.00 dB |  |
| 12 | Band 1 Lookahead | 0.000 ms … 20.00 ms | 1.000 ms | 0.000 ms / 5.000 ms / 10.00 ms / 15.00 ms / 20.00 ms |  |
| 13 | Band 1 Level | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 14 | Band 1 Pan | Mid: 0 dB / Side: -INF dB … Mid: -INF dB / Side: 0 dB | Mid: 0 dB / Side: 0 dB | Mid: 0 dB / Side: -INF dB / Mid: 0 dB / Side: -6.02 dB / Mid: 0 dB / Side: 0 dB / Mid: -6.02 dB / Side: 0 dB / Mid: -INF dB / Side: 0 dB |  |
| 15 | Band 1 Side Chain Filtering | 0…1 (indexed) | Band | 0:Band · 1:Free |  |
| 16 | Band 1 Side Chain Low Frequency | 30.000 Hz … 30000 Hz | 30.000 Hz | 30.000 Hz / 168.70 Hz / 948.68 Hz / 5334.8 Hz / 30000 Hz |  |
| 17 | Band 1 Side Chain High Frequency | 30.000 Hz … 30000 Hz | 30000 Hz | 30.000 Hz / 168.70 Hz / 948.68 Hz / 5334.8 Hz / 30000 Hz |  |
| 18 | Band 1 Side Chain Input | 0…1 (indexed) | Plug-in Input | 0:Plug-in Input · 1:External Input |  |
| 19 | Band 1 Stereo Link | 0% … 100%, 100% Mid-only | 100% | 0% / 50% / 100% / 100%, 50% Mid-only / 100%, 100% Mid-only |  |
| 20 | Band 1 Stereo Link Mode | 0…1 (indexed) | Mid | 0:Mid · 1:Side |  |
| 21 | Band 1 Solo/Mute State | 0…3 (indexed) | Normal | 0:Normal · 1:Solo · 2:Mute · 3:Solo (Mute) |  |


`State`: Disabled / Enabled / **Unused** (a fresh instance has all six Unused). The crossover
parameters are log-mapped 30 Hz … 30 kHz, and each band still owns both of its crossover edges
(the GUI links neighbouring edges). `Low/High Slope`: 6 … 48 dB/oct continuous (text interpolates
between the rungs; default 24). `Dynamics Mode`: Compression or **Expansion**. `Attack` and
`Release` are **percentages** (0…100 %, 20 % default), not ms. `Lookahead` is 0…20 ms per band.
`Level/Pan` are the band's output trim/pan. `Side Chain Filtering`: Band (use the band's own
range) or Free (custom low/high cut). `Stereo Link` 0…100 % with Mid/Side modes. `Solo/Mute`:
Normal / Solo / Mute / Solo(Mute).

### Globals (AU 132…150)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 132 | Audition Side Chain | 0…6 (indexed) | Off | 0:Off · 1:Band 1 · 2:Band 2 · 3:Band 3 · 4:Band 4 · 5:Band 5 · 6:Band 6 |  |
| 133 | Mix | 0.000% … 200.0% | 100.0% | 0.000% / 50.00% / 100.0% / 150.0% / 200.0% |  |
| 134 | Input Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 135 | Input Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 136 | Output Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 137 | Output Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 138 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |
| 139 | Processing Mode | 0…2 (indexed) | Dynamic Phase | 0:Linear Phase · 1:Dynamic Phase · 2:Minimum Phase | read-only through AU |
| 140 | Oversampling | 0…2 (indexed) | Off | 0:Off · 1:2x · 2:4x | read-only through AU |
| 141 | Lookahead Enabled | 0…1 (indexed) | On | 0:Off · 1:On | read-only through AU |
| 142 | Expert Mode | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled |  |
| 143 | Midi State | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 144 | Display Range | 0…3 (indexed) | 12 dB | 0:3 dB · 1:6 dB · 2:12 dB · 3:30 dB |  |
| 145 | Analyzer | 0…3 (indexed) | Pre+Post | 0:Off · 1:Pre · 2:Post · 3:Pre+Post |  |
| 146 | Analyzer Resolution | 0…3 (indexed) | Medium | 0:Low · 1:Medium · 2:High · 3:Maximum |  |
| 147 | Analyzer Speed | 0…4 (indexed) | Medium | 0:Very Slow · 1:Slow · 2:Medium · 3:Fast · 4:Very Fast |  |
| 148 | Analyzer Tilt | 0…4 (indexed) | 4.5 dB/octave | 0:0 dB/octave · 1:1.5 dB/octave · 2:3 dB/octave · 3:4.5 dB/octave · 4:6 dB/octave |  |
| 149 | Analyzer Freeze | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 150 | Analyzer Side Chain | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled |  |


`Processing Mode` (Dynamic Phase / Linear Phase / Minimum Phase) and `Oversampling` are
read-only through the AU, so the default Dynamic Phase is the only mode measured here.

## Measured behaviour

### Crossovers and band response (3 bands: 30–200, 200–2000, 2000–30k; no dynamics, Range 0)
CSV: `data/promb-response-*.csv` (1/24-octave impulse response, 20 Hz–20 kHz).

| test | measurement |
|---|---|
| all three bands enabled (normal) | **sum is flat ±0.00 dB** 20 Hz–20 kHz — the crossovers are complementary (no comb/level error) |
| band 1 soloed (low pass at 200 Hz, 24 dB/oct) | −0.54 dB @100 Hz, **−6.16 @200**, −31.65 @500 (≈24 dB/oct slope) |
| band 2 soloed (band pass 200–2000) | −5.89 @200, −0.26 @500, −0.51 @1k, −5.79 @2k, −32.91 @5k (−6 dB at both crossovers) |
| band 3 soloed (high pass at 2 kHz) | −25.18 @1k, −6.25 @2k, −0.20 @5k |
| band 2 soloed with all four edges at **48 dB/oct** | −47.65 @100, −5.75 @200, −0.01 @500, −5.57 @2k, −65.44 @5k — the slope setting really changes the crossover order |

Note especially: **−6 dB exactly at the crossover** and flat when summed. That is the
Linkwitz-Riley-style crossover behaviour the display's handles must imply.

### Per-band dynamics selectivity (Band 2, Threshold −20 dB, Range −12 dB, Ratio 4:1, Knee 0,
Attack/Release 0 %)
- **1 kHz** static sweep: first GR at −18 dBFS, GR −1.03 @−18, −5.14 @−12, −8.45 @−6,
  **−10.19 @0 dBFS** (Range −12 not quite reached at 0 dBFS because Ratio 4:1 limits the curve).
- **100 Hz and 6 kHz**: 0.00 dB GR at every level — the compressor only moves its own band.
- 1/3-octave multitone with the same band settings: GR ≈ **−9.7 dB plateaus at 640–1016 Hz**,
  −7.9 @320/@1280 Hz, −5.8 @1613, −3.6 @2032 Hz, −1.9 @160 Hz, −0.9 @127 — a band-limited GR
  "hump" around the crossover-defined band, exactly what the display's tinted band regions and
  per-band GR bars show.

## GAP LIST against our Multi-Band Compressor (`crates/prowave-engine/src/fx.rs`, `MULTICOMP_PARAMS` line 131)

| area | Pro-MB (measured) | ours | gap |
|---|---|---|---|
| bands | **6** freely-placed bands, State Disabled/Enabled/Unused | 3 fixed bands (low/mid/high) | 6 bands + add/remove/enable states |
| crossovers | both edges per band, 30 Hz…30 kHz, 6…48 dB/oct continuous, **−6 dB at the crossover, sum flat** | two fixed LR4 splits, 50–2000 / 1000–12000 (fx.rs:131-146), 24 dB/oct only | free placement, slope choice per edge; our LR4 is right in principle but fixed |
| crossover behaviour | measured flat sum and −6 dB points; adjustable order | LR4, flat sum (fx.rs:1117-1134) | keep, but add slope control (6…48) and per-edge placement |
| dynamics | per band: Mode Compression/**Expansion**, Threshold −90…0, Range ±30, Ratio 1…100, Knee 0…48, Lookahead 0…20 ms, Level/Pan | per band: Threshold, Ratio, Make-up only; one fixed 6 dB knee (`compression_reduction`, fx.rs:1138); shared attack/release | per-band Knee/Range/Lookahead/Expansion/Level/Pan, per-band attack/release |
| timing | attack/release **per band, in %**; lookahead per band | one shared attack/release in ms for all bands | per-band timing |
| side chain | per-band external/free-filtered side chain, level ±36, L/R mix | none (band signal is the detector) | sidechain filters per band |
| stereo | per-band stereo link 0…100 % + Mid/Side link mode, pan | both channels share one detection `max(|L|,|R|)` (fx.rs:2086) | link controls + per-band pan |
| output | per-band Solo/Mute, Level ±30, Pan, global Mix 0…200 %, input/output level/pan | make-up per band + Auto Gain | solo/mute + mix/level section |
| latency / modes | **960 samples (20 ms) fixed**, Dynamic Phase (also Linear/Minimum Phase, oversampling, read-only) | 0 latency | the Pro-MB board's PDC line and the phase-mode promise need latency reporting (we can stay zero-latency, but the UI must not claim Pro-MB behaviour it does not do) |
| display data | band regions + crossover handles + per-band threshold node (y) + GR bars + S/M, click empty space to add a band | per-band GR values exist (`MultiCompState.reduction`) | publish per-band GR + region edges for the §9 Multipressor-2 board |
| metering | Analyzer Pre+Post, resolution/speed/tilt, display range | no analyzer | analyzer for the spectrum-tinting board |

## Top behaviours for the one-to-one feel
1. **Transparent, freely-placed crossovers**: the summed response is flat and each edge is
   −6 dB at the handle — the display's tinted regions and the audio line up.
2. **Per-band dynamics with its own mode, knee, range and lookahead**, so a band can compress or
   expand independently (measured: only the 1 kHz band moves on a 1 kHz sweep; 100 Hz/6 kHz stay
   at 0.00 dB).
3. **The band-over-spectrum editing model**: bands as regions, node per band (y = threshold),
   GR bar hanging from the top, click empty space to add a band, per-band panel — the workflow
   is the feature.
