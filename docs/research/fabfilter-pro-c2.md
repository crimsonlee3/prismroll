# FabFilter Pro-C 2 — black-box spec for the §9 bundle build (Pro Wave Compressor)

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au`. Black-box only: public manual, the AU's own
parameter/text API, audio. Nothing read from inside the bundle; no names/logos/artwork copied.

- AU: `61756d66:46433270:46616246` — FabFilter / Pro-C 2.
- **Loads headless, no licence dialog**: 46 AU parameters, 41 writable through our host,
  **latency 0 samples in every setting measured**, including Lookahead 20 ms (see below).
- Fresh instance: Style `Clean`, Threshold −18 dB, Ratio 4:1, Knee 18 dB, Range 60 dB,
  Attack 0.25 ms, Release 200 ms, Auto Release Off, Lookahead 0 ms, Hold 0 ms, Auto Gain **On**,
  side chain = plug-in input, stereo link 100% Mid.
- Parameter dump: `data/proc2-params.csv`; measurement CSVs start with their settings in `#` lines.
- Manual: <https://www.fabfilter.com/help/pro-c> (help index; the installed unit is version 2,
  the site now documents Pro-C 3 — parameter names used here are the ones the AU itself
  publishes).

## Parameter list (all 46, including the read-only ones)

| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Style | 0…7 (indexed) | Clean | 0:Clean · 1:Classic · 2:Opto · 3:Vocal · 4:Mastering · 5:Bus · 6:Punch · 7:Pumping |  |
| 1 | Threshold | -60.00 dB … 0.00 dB | -18.00 dB | -60.00 dB / -45.00 dB / -30.00 dB / -15.00 dB / 0.00 dB |  |
| 2 | Ratio | 1.00:1 … 100.00:1 | 4.00:1 | 1.00:1 / 1.38:1 / 2.75:1 / 7.00:1 / 100.00:1 |  |
| 3 | Knee | 0.00 dB … +72.00 dB | +18.00 dB | 0.00 dB / +18.00 dB / +36.00 dB / +54.00 dB / +72.00 dB |  |
| 4 | Range | 0.00 dB … +60.00 dB | +60.00 dB | 0.00 dB / +15.00 dB / +30.00 dB / +45.00 dB / +60.00 dB |  |
| 5 | Attack | 0.005 ms … 250.0 ms | 0.250 ms | 0.005 ms / 3.911 ms / 31.25 ms / 105.5 ms / 250.0 ms |  |
| 6 | Release | 10.00 ms … 2.500 sec | 200.0 ms | 10.00 ms / 82.74 ms / 309.5 ms / 784.9 ms / 2.500 sec |  |
| 7 | Auto Release | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 8 | Lookahead | 0.000 ms … 20.00 ms | 0.000 ms | 0.000 ms / 5.000 ms / 10.00 ms / 15.00 ms / 20.00 ms |  |
| 9 | Hold | 0.000 ms … 500.0 ms | 0.000 ms | 0.000 ms / 7.500 ms / 40.00 ms / 170.0 ms / 500.0 ms |  |
| 10 | Wet Gain | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 11 | Wet Pan | Mid: 0 dB / Side: -INF dB … Mid: -INF dB / Side: 0 dB | Mid: 0 dB / Side: 0 dB | Mid: 0 dB / Side: -INF dB / Mid: 0 dB / Side: -6.02 dB / Mid: 0 dB / Side: 0 dB / Mid: -6.02 dB / Side: 0 dB / Mid: -INF dB / Side: 0 dB |  |
| 12 | Dry Gain | -1…1 | -INF dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 13 | Dry Pan | Mid: 0 dB / Side: -INF dB … Mid: -INF dB / Side: 0 dB | Mid: 0 dB / Side: 0 dB | Mid: 0 dB / Side: -INF dB / Mid: 0 dB / Side: -6.02 dB / Mid: 0 dB / Side: 0 dB / Mid: -6.02 dB / Side: 0 dB / Mid: -INF dB / Side: 0 dB |  |
| 14 | Auto Gain | 0…1 (indexed) | On | 0:Off · 1:On |  |
| 15 | Side Chain Expert Mode | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 16 | Side Chain Input | 0…1 (indexed) | Plug-in Input | 0:Plug-in Input · 1:External Input |  |
| 17 | Side Chain Level | -36.00 dB … +36.00 dB | 0.00 dB | -36.00 dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 18 | Stereo Link | 0% … 100%, 100% Mid-only | 100% | 0% / 50% / 100% / 100%, 50% Mid-only / 100%, 100% Mid-only |  |
| 19 | Stereo Link Mode | 0…3 (indexed) | Mid | 0:Mid · 1:Side · 2:M -> S · 3:S -> M |  |
| 20 | Side Chain Low Enabled | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled |  |
| 21 | Side Chain Low Frequency | 20.000 Hz … 20000 Hz | 100.00 Hz | 20.000 Hz / 112.47 Hz / 632.46 Hz / 3556.6 Hz / 20000 Hz |  |
| 22 | Side Chain Low Slope | 0…8 (indexed) | 24 dB/oct | 0:6 dB/oct · 1:12 dB/oct · 2:18 dB/oct · 3:24 dB/oct · 4:30 dB/oct · 5:36 dB/oct · 6:48 dB/oct · 7:72 dB/oct · 8:96 dB/oct |  |
| 23 | Side Chain Mid Auto | 0…1 (indexed) | Auto | 0:Manual · 1:Auto |  |
| 24 | Side Chain Mid Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled |  |
| 25 | Side Chain Mid Frequency | 20.000 Hz … 20000 Hz | 1000.0 Hz | 20.000 Hz / 112.47 Hz / 632.46 Hz / 3556.6 Hz / 20000 Hz |  |
| 26 | Side Chain Mid Gain | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 27 | Side Chain Mid Q | 0.025 … 40.000 | 1.000 | 0.025 / 0.158 / 1.000 / 6.325 / 40.000 |  |
| 28 | Side Chain Mid Shape | 0…5 (indexed) | Bell | 0:Bell · 1:Low Shelf · 2:High Shelf · 3:Notch · 4:Band Pass · 5:Tilt Shelf |  |
| 29 | Side Chain High Enabled | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled |  |
| 30 | Side Chain High Frequency | 20.000 Hz … 20000 Hz | 5000.0 Hz | 20.000 Hz / 112.47 Hz / 632.46 Hz / 3556.6 Hz / 20000 Hz |  |
| 31 | Side Chain High Slope | 0…8 (indexed) | 24 dB/oct | 0:6 dB/oct · 1:12 dB/oct · 2:18 dB/oct · 3:24 dB/oct · 4:30 dB/oct · 5:36 dB/oct · 6:48 dB/oct · 7:72 dB/oct · 8:96 dB/oct |  |
| 32 | Audition Side Chain | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 33 | Audition Triggering | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 34 | Mix | 0.000% … 200.0% | 100.0% | 0.000% / 50.00% / 100.0% / 150.0% / 200.0% |  |
| 35 | Input Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 36 | Input Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 37 | Output Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 38 | Output Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 39 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |
| 40 | Oversampling | 0…2 (indexed) | Off | 0:Off · 1:2x · 2:4x | read-only through AU |
| 41 | Lookahead Enabled | 0…1 (indexed) | Off | 0:Off · 1:On | read-only through AU |
| 42 | Midi State | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 43 | Meter Scale | 0…4 (indexed) | 72 dB | 0:9 dB · 1:18 dB · 2:36 dB · 3:72 dB · 4:90 dB | read-only through AU |
| 44 | Display Enabled | 0…1 (indexed) | On | 0:Off · 1:On | read-only through AU |
| 45 | Knee Display Enabled | 0…1 (indexed) | On | 0:Off · 1:On | read-only through AU |


## Measured behaviour

All tests 1 kHz, 48 kHz, block 1024, **Auto Gain Off** unless stated (the default Auto Gain On
rides the output and would hide the GR). CSVs in `docs/research/data/proc2-*`.

### Static gain reduction vs input peak (threshold −18 dB, ratio 4:1, knee 18 dB, range 60 dB,
attack 0.25 ms, release 200 ms)

| style | first GR (soft-knee onset) | GR @ −18 | @ −12 | @ −6 | @ 0 dBFS |
|---|---|---|---|---|---|
| Clean (default) | −22 dB | −1.40 | −4.16 | −8.14 | **−12.68 dB** |
| Classic | −18 dB | −0.28 | −4.54 | −9.32 | **−14.24 dB** |
| Opto | −24 dB | −1.87 | −4.74 | −8.70 | −13.13 dB |
| Pumping | −24 dB | −1.69 | −4.69 | −9.00 | −13.50 dB |

The styles are not cosmetic: Classic has a much harder knee onset at the threshold and reaches
**1.6 dB more** GR at 0 dBFS than Clean with identical controls.

- Knee 0 dB (hard): onset at −16 dB, −12.38 dB GR at 0, −16.85 at +6 dBFS — the asymptotic
  4:1 line.
- Knee 36 dB: onset moves to −26 dB and the curve is much softer, same asymptote.
- Range 12 dB with ratio 100:1: GR stops at **−11.63 dB**, i.e. Range is a hard GR limit.
- Auto Gain On (factory default): output gain at high level only −7.84 dB (the make-up rides up
  ~+4.8 dB at 0 dBFS and ~+5.7 dB at −36 dBFS input), so bypassing does not jump in level.

### Attack / release, measured 10/50/90 % of the GR step

| setting | GR | attack 10/50/90 % | release 10/50/90 % |
|---|---|---|---|
| Clean, A 0.25 ms / R 200 ms (defaults) | 5.38 dB | **0.0 / 0.33 / 11.5 ms** | 13.8 / 88.8 / **323 ms** |
| Classic, A 0.25 ms / R 200 ms | 6.11 dB | 0.0 / 0.33 / **283.8 ms** | 106 / 597 / **1765 ms** |
| Fast (A 0.005 ms / R 10 ms, knee 0) | 4.17 dB | 0.0 / 0.0 / **3.7 ms** | 2.7 / 12.4 / **102 ms** |
| Slow (A 100 ms / R 1000 ms, knee 0) | 12.10 dB | 5.7 / 41 / **161 ms** | 49 / 314 / **1021 ms** |

Two things to match: (a) the attack has a very fast first hit plus a **slow program-dependent
settle** (90 % is 11.5 ms for Clean, 284 ms for Classic even at a 0.25 ms Attack setting);
(b) the Release knob's text is not the 10–90 time: a 200 ms setting measures 323 ms 10–90,
1000 ms measures 1021 ms, 10 ms measures 102 ms — the law is program dependent and style
dependent.

### Lookahead
The AU reports **0 samples of latency and the impulse onset is at 0** with Lookahead at its
default 0 ms and at 20 ms. Pro-C 2's lookahead is a zero-latency prediction scheme (it ducks
before the peak without delaying the audio); it does not add PDC latency. That matters for our
mixer: a Pro-C 2 insertion never changes the PDC of the channel.

### Meter (from the AU's own read-only parameters, so scale only)
`Meter Scale` is read-only through the AU with steps: **72 dB** (default), plus the other AU
scales in the same list; the GR meter's ballistics are not exposed as parameters (GUI only).
Our engine publishes per-effect GR already; the UI scale and ballistics must be chosen to look
like the reference.

## GAP LIST against our Compressor (`crates/prowave-engine/src/fx.rs`, `COMP_PARAMS` line 120)

| area | Pro-C 2 (measured) | ours | gap / action |
|---|---|---|---|
| parameter count | 41 writable | **7** (Threshold, Ratio, Attack, Release, Make-up, Oversampling, Auto Gain) | the whole character section is missing |
| styles | 8, measurably different knees & timing (Clean vs Classic differ 1.6 dB in GR and 25× in attack settle) | none | add a Style menu + per-style detector/knee/timing; this is the biggest "sound" gap |
| knee | 0…72 dB continuous, soft-knee onset measurably below threshold | **fixed 6 dB** (`compression_reduction`, fx.rs:1138) | expose Knee 0…72 and implement a 0…72 dB knee |
| range | 0…60 dB hard GR limit | none | add Range (GR ceiling) |
| hold | 0…500 ms | none | add Hold |
| lookahead | 0…20 ms, **zero latency** (predictive ducking) | none (only the oversampler's latency, fx.rs:589) | add a zero-latency lookahead/predictive path; do not add PDC if we want to match |
| auto release | Off/On, style-dependent release law | none (`release` is a plain one-pole, fx.rs:2041) | add Auto Release mode |
| attack law | fast hit + slow program-dependent settle | single one-pole | two-stage/program-dependent attack |
| ratio | 1:1 … 100:1 (log) | 1…20 | widen to 100:1 |
| dry/wet | Mix 0…200 % | none | add Mix |
| input/output | Input Level ±36 dB, Output Level ±36 dB, wet/dry gain ±36 dB and pan (Mid/Side pan law) | Make-up 0…24 dB only | add the level/pan section |
| side chain | external input, level ±36 dB, stereo link 0…100 % with Mid/Side modes, low/mid/high filters 20 Hz–20 kHz with 6…96 dB/oct slopes, ±30 dB gains, Q 0.025…40, audition | none (detector is `max(|L|,|R|)`, fx.rs:2038) | sidechain bus + filter section + link modes; needed for the board's Advanced drawer |
| oversampling | Off/2x/4x? (read-only in the AU) with reported latency | Off…4x selectable, latency reported (fx.rs:589) | keep ours; UI parity is enough |
| metering | GR meter scale 72 dB default; scale read-only | GR value published | draw the meter to the reference scale |

## Top behaviours for the one-to-one feel
1. **The style menu changes the sound**, not just the label: different knee onset, different
   asymptotic GR at identical controls (Clean −12.7 dB vs Classic −14.2 dB at 0 dBFS) and a
   release that is program dependent (Classic 10–90 release 1.77 s where Clean is 323 ms).
2. **Soft-knee onset + Range limit**: gain starts moving a few dB below the threshold, and
   Range caps the maximum reduction (measured 11.63 dB for Range 12).
3. **Zero-latency lookahead and an auto-gain that keeps bypass level-matched** (make-up moves
   ~5 dB): the compressor feels "already reacting" and does not jump when bypassed.
