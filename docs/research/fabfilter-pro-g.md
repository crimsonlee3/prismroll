# FabFilter Pro-G — black-box spec for the §9 bundle build (Pro Wave Noise Gate)

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au`. Black-box only: public manual, the AU's own
parameter/text API, audio. Nothing read from inside the bundle; no names/logos/artwork copied.

- AU: `61756d66:46504772:46616246` — FabFilter / Pro-G.
- **Loads headless, no licence dialog**: 34 AU parameters, 31 writable, **latency 0 samples**
  (also with Lookahead 10 ms: Pro-G's lookahead is a zero-latency prediction, like Pro-C 2).
- Fresh instance: Style `Classic`, Threshold −18 dB, Ratio 8:1, Range 100 dB, Attack 0.1 ms,
  Hold 20 ms, Release 150 ms, Knee 0 dB, Lookahead 0 ms (enabled, read-only), side chain =
  normal input, Channel Mode L/R.
- Parameter dump: `data/prog-params.csv`; measurement CSVs: `data/prog-*`.
- Manual: <https://www.fabfilter.com/help/pro-g> (help index).

## Parameter list (all 34, including read-only)

| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Threshold | -60.00 dB … 0.00 dB | -18.00 dB | -60.00 dB / -45.00 dB / -30.00 dB / -15.00 dB / 0.00 dB |  |
| 1 | Threshold (Upward) | -30.00 dB … 0.00 dB | -6.00 dB | -30.00 dB / -22.50 dB / -15.00 dB / -7.50 dB / 0.00 dB |  |
| 2 | Ratio | 1.00:1 … 100.00:1 | 8.00:1 | 1.00:1 / 1.38:1 / 2.75:1 / 7.00:1 / 100.00:1 |  |
| 3 | Ratio (Upward) | 1.00:1 … 3.00:1 | 1.50:1 | 1.00:1 / 1.50:1 / 2.00:1 / 2.50:1 / 3.00:1 |  |
| 4 | Range | 0.00 dB … 100.00 dB | 100.00 dB | 0.00 dB / 5.00 dB / 16.00 dB / 49.75 dB / 100.00 dB |  |
| 5 | Style | 0…5 (indexed) | Classic | 0:Classic · 1:Clean · 2:Vocal · 3:Guitar · 4:Upward · 5:Ducking |  |
| 6 | Attack | 0.000 ms … 1.000 sec | 0.100 ms | 0.000 ms / 3.906 ms / 62.50 ms / 316.4 ms / 1.000 sec |  |
| 7 | Release | 0.000 ms … 5.000 sec | 150.0 ms | 0.000 ms / 53.58 ms / 428.7 ms / 1.447 sec / 5.000 sec |  |
| 8 | Hold | 0.000 ms … 250.0 ms | 20.00 ms | 0.000 ms / 12.50 ms / 40.00 ms / 124.4 ms / 250.0 ms |  |
| 9 | Knee | 0.00 dB … 30.00 dB | 0.00 dB | 0.00 dB / 7.50 dB / 15.00 dB / 22.50 dB / 30.00 dB |  |
| 10 | Lookahead | 0.000 ms … 10.00 ms | 0.000 ms | 0.000 ms / 0.500 ms / 1.600 ms / 4.975 ms / 10.00 ms |  |
| 11 | Lookahead Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 12 | Left Side Chain Level | -36.00 dB … +36.00 dB | 0.00 dB | -36.00 dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 13 | Left Side Chain Mix | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 14 | Right Side Chain Level | -36.00 dB … +36.00 dB | 0.00 dB | -36.00 dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 15 | Right Side Chain Mix | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 16 | Side Chain Input Signal | 0…1 (indexed) | Normal input | 0:Normal input · 1:Side chain input |  |
| 17 | Low Pass Frequency | 5.000 Hz … 30000 Hz | 30000 Hz | 5.000 Hz / 44.006 Hz / 387.30 Hz / 3408.7 Hz / 30000 Hz |  |
| 18 | High Pass Frequency | 5.000 Hz … 30000 Hz | 5.000 Hz | 5.000 Hz / 44.006 Hz / 387.30 Hz / 3408.7 Hz / 30000 Hz |  |
| 19 | Audition Side Chain | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 20 | Wet Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 21 | Wet Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 22 | Dry Level | -1…1 | -INF dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 23 | Dry Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 24 | Midi State | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 25 | Oversampling | 0…2 (indexed) | Off | 0:Off · 1:2x · 2:4x | read-only through AU |
| 26 | Expert Mode | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 27 | Channel Mode | 0…1 (indexed) | Left/Right | 0:Left/Right · 1:Mid/Side |  |
| 28 | Input Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 29 | Input Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 30 | Output Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 31 | Output Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 32 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |
| 33 | Interface: Show Display | 0…1 (indexed) | Show Display | 0:Hide Display · 1:Show Display | read-only through AU |


`Style`: Classic, Clean, Vocal, Guitar, **Upward**, **Ducking**. Upward and Ducking are the
expander/ducker modes (Upward = expander on quiet material, Ducking = inverse gate). `Expert
Mode` reveals the side-chain filter section; `Channel Mode` switches L/R ↔ Mid/Side.
`Oversampling` and `Lookahead Enabled` are read-only through the AU.

## Measured behaviour

### Static transfer (1 kHz sine held 1 s per level, ascending unless stated; gain relative to input)
Default Classic (threshold −18, ratio 8:1, range 100 dB):

| input (dBFS) | −60 | −48 | −36 | −24 | −18 | −12 | 0 |
|---|---|---|---|---|---|---|---|
| out−in (dB) | −49.7 | −49.7 | −49.7 | −49.7 | 0.0 | 0.0 | 0.0 |

The gate is a hard switch between the Range floor (measured −49.7 to −50 dB for Range 100 dB —
the unit's attenuation saturates at ~−50 dB, not −100) and unity. Descending sweep gives the
same threshold, no measurable hysteresis at 2 dB steps.

| variant | transfer |
|---|---|
| Style Clean | closed −49.7 dB; opens between −24 and −18 dB (same as Classic) |
| Style Ducking | **inverse**: open (0 dB) below −18 dB, **−50 dB** above −12 dB |
| Style Upward | closed −50 dB up to −36 dB, −46.95 dB at −24, 0 dB at −18 (a gradual upward expansion towards the threshold) |
| Knee 20 dB | closed through −36 dB, −10.45 at −24 dB, open at −18 — the knee softens the transition over ~20 dB |
| Range 20 dB | closed level is **−20.0 dB** exactly (Range sets the attenuation) |
| Ratio 1:1 | flat 0 dB everywhere (gate never closes — 1:1 disables gating) |

### Side-chain filter (Expert Mode)
- 100 Hz tone, HPF at the default 5 Hz: gate opens above −16 dBFS (threshold −18).
- 100 Hz tone, **HPF = 1 kHz, Expert Mode On**: output stays at −50 dB even at −4 dBFS input —
  the detector is high-passed, so a 100 Hz tone never opens the gate while the audio path is
  untouched. With Expert Mode Off the same filter setting has **no effect** (side-chain filters
  belong to the Expert panel).

### Attack / hold / release (1 kHz burst −70 → −6 dBFS; numbers are gain-envelope 10–90 %)
| setting | opening 10→90 % | closing 10→90 % (after burst end) |
|---|---|---|
| default (Attack 0.1 ms, Hold 20 ms, Release 150 ms) | **0.17 → 9.8 ms** | 28 → 194 ms |
| fast (Attack 0, Hold 0, Release 1 ms) | 0 → 0 ms (instant) | 14 → 116 ms |
| slow (Attack 100 ms, Hold 250 ms, Release 1 s) | **4.3 → 100 ms** | 222 → 1318 ms |

Opening is slowed past the Attack setting (0.1 ms at the default still takes ~10 ms to 90 %),
i.e. Pro-G uses a deliberately soft, program-dependent opening; the Hold knob measurably delays
closing (250 ms Hold shows as the first 222 ms before the envelope starts down).

## GAP LIST against our Noise Gate (`crates/prowave-engine/src/fx.rs`, `GATE_PARAMS` line 215)

| area | Pro-G (measured) | ours | gap |
|---|---|---|---|
| controls | 31 writable: + Ratio, Knee, Lookahead, Expert Mode, Channel Mode, dry/wet level+pan, side-chain section | **6**: Threshold, Range, Attack, Hold, Release, Auto Gain | most of the control set is missing |
| ratio | 1:1…100:1 (8:1 default) for the downward gate + a separate **Upward** threshold/ratio | hard gate only (`open` switch, fx.rs:2290) | ratio-controlled gate/expander curve |
| knee | 0…30 dB soft knee (measured: onset spreads over ~20 dB with Knee 20) | none (fixed 3 dB hysteresis 0.708, fx.rs:2293) | Knee parameter + soft transition |
| styles | Classic/Clean/Vocal/Guitar/Upward/Ducking (Ducking is an inverse gate, measured) | none | style menu incl. ducking and upward modes |
| side chain | external input, L/R level ±36 dB, L/R mix, low/high-pass filters (5 Hz…30 kHz), audition; **only active in Expert Mode** (measured) | none (detector is `max(|L|,|R|)`) | sidechain bus + Expert filter section |
| channel mode | L/R or Mid/Side | none | M/S gating |
| dry/wet | Wet Level/Pan, Dry Level/Pan | none | mix section |
| lookahead | 0…10 ms control, **zero latency** (prediction) | none | zero-latency lookahead |
| range floor | Range 100 dB measured as ~50 dB of attenuation (saturating) | Range −80…0 dB, applied literally (fx.rs:2303) | match the measured saturation law |
| hold/attack | measured soft, program-dependent opening (0.17→9.8 ms at default) and Hold in ms | single one-pole attack/release (fx.rs:2305) | program-dependent envelope |
| metering | waveform history + closed spans dimmed + green open lane + transfer curve | no gate metering publish | display data: open/closed spans, transfer curve, current GR |

## Top behaviours for the one-to-one feel
1. **The visible transfer curve** (square threshold/ratio/knee shape drawn live with the
   waveform history and dimmed closed spans) — the gate is sold as much on what it shows as on
   what it does.
2. **Styles and Knee that change the shape of the opening**, especially Ducking (inverse) and
   Upward (expander) which are separate behaviours, not labels.
3. **A detector side chain you can filter** (Expert Mode high/low pass) so the gate reacts to
   the part of the signal you choose, with a soft, program-dependent opening.
