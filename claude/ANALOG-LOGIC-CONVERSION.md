# Logic → Pro Wave conversion tables: analog set

**For:** `logicx` (importer), `dynamics`, `eq`.
**From:** Claude (design). **Date:** 2026-11-22.
**Status:** 🟡 draft. The Logic check (§3) is deferred by Traven (2026-11-22): build against these
values, and treat every **?** range as provisional until the check is done.

The rows marked **✓** were read off Logic's own plug-in windows. The rows marked **?** come from
the manual or experience and must be checked in Logic before code depends on them; a check
screenshot is listed for each.

Goal: a Logic project that uses the stock Compressor (vintage circuits) or the Vintage EQ collection
loads into Pro Wave with the matching analog unit and the same sound settings. The faceplates are
on the `Analog-Faceplates` board in `plugin-design/round2/`. Layout reference photos are in
`~/Downloads/handoff/reference-analog/`. Those photos are for looking at only: don't add them to
the repo.

## 0. Rules for every table

1. Convert **values, not knob positions.** Store dB, ms or Hz on both sides. A knob's taper is a
   drawing detail.
2. Logic parameters that we can't express are mapped as closely as possible. Each one is listed
   in the "Lost on import" column, and the importer writes them to the import report. It never
   drops them silently.
3. Stepped controls (ratio buttons, frequency selectors) round to the nearest step. The importer
   reports the rounding when it is more than 5 % off.
4. Null test, per AGENTS.md: render the Logic bounce and the Pro Wave render of the same settings
   on the test stems. The difference must be ≤ −60 dB for the clean models.
   - For saturating models (FET 76, Opto 2A, Tube EQP) the target is the gain-reduction curve
     matching within 0.5 dB and the harmonic profile matching within 3 dB up to the 5th harmonic.
   - A sample-exact null is not expected there, because the nonlinear models differ.

## 1. Logic Compressor → circuit types

**Finding from Logic itself (2026-11-22, screenshots `reference-analog/10…15`).** In Logic, the
vintage circuit types are the *same* Compressor with a different sound and skin. Vintage FET and
Vintage Opto still have a continuous Threshold, Ratio 1–30, Attack in ms, Release in ms and Knee.
Classic VCA hides Knee, Attack and Release.

So our analog units must hold Logic's full parameter set, or an import loses settings. Rule:
every analog unit carries the **Logic-compatible values in its Advanced panel**. These are
threshold, continuous ratio, attack and release in ms, knee, mix and the limiter. The hardware
faceplate shows the classic controls (INPUT/OUTPUT, the 1–7 dials, PEAK REDUCTION, …), and those
drive the same values. An imported project therefore sounds exactly as set in Logic, and the
faceplate shows the nearest classic position. The "Lost" rows below apply only when a user later
moves a faceplate control.

Logic's Compressor has seven circuit types. Four of them load an analog unit; the other three stay
on our stock Compressor with the matching "Style".

| Logic circuit type | Pro Wave plug-in | Style / model |
|---|---|---|
| Platinum Digital | Compressor (stock) | Clean |
| Studio VCA | Compressor (stock) | Studio VCA |
| Studio FET | Compressor (stock) | Studio FET |
| Classic VCA | **Classic VCA** (dbx 160 layout) | — |
| Vintage VCA | **Bus VCA** (SSL bus layout) | — |
| Vintage FET | **FET 76** (1176 layout) | — |
| Vintage Opto | **Opto 2A** (LA-2A layout) | — |

### 1a. Parameters common to every circuit type (read from Logic: ✓)

| Logic parameter | Logic range | ✓/? | Pro Wave target | Notes |
|---|---|---|---|---|
| Threshold | −50 … 0 dB | ✓ | Threshold (dB) | FET 76 and Opto 2A have no threshold. See their tables. |
| Ratio | 1.0 : 1 … 30 : 1 | ✓ | Ratio | Stepped on Bus VCA (2/4/10) and FET 76 (4/8/12/20/All). |
| Knee | 0 … 1.0 (not on Classic VCA) | ✓ | Knee (dB) = 0 … 12 dB, linear | Classic VCA: OverEasy on if knee > 0.5. |
| Attack | 0 … 200 ms (not on Classic VCA) | ✓ | Attack (ms) | Stepped on Bus VCA (.1/.3/1/3/10/30). |
| Release | 5 ms … 5 s (not on Classic VCA) | ✓ | Release (ms) | Bus VCA: .1/.3/.6/1.2 s or Auto. |
| Auto Release | on/off (AUTO button) | ✓ | Auto release / Bus VCA "A" | |
| Make Up | **−20 … +50 dB** | ✓ | Output / Make-up | |
| Auto Gain | Off / 0 dB / −12 dB (default −12 dB) | ✓ | Auto gain (Off / 0 / −12) | Add −12 dB mode to our stock Compressor. |
| Input Gain (every type) | −30 … +30 dB | ✓ | Input | FET 76 uses this as INPUT. |
| Limiter on, Limiter Threshold | on/off, **−10 … 0 dB** | ✓ | Stock Compressor › Advanced › Limiter | Analog units have no limiter. Insert a Limiter after the unit and report it. |
| Distortion | Off / Soft / Hard / Clip | ✓ | Output stage clip mode | |
| Mix | Input (dry) … 1:1 … Output (wet) | ✓ | Mix / Dry | Opto 2A and FET 76 get the hidden MIX in Advanced. |
| Output Gain | −30 … +30 dB | ✓ | Output | |
| Side chain: Detection | Max / Sum | ✓ | Stereo link: Max → linked by loudest, Sum → linked by sum | |
| Side chain filter | Off / Listen / On; modes LP, BP, HP, ParEQ, HS; frequency (dial marked 32 Hz … 8 kHz); Q 0.5 … 5; gain ±24 dB (ParEQ/HS) | ✓ | Side-chain EQ (one band) | Bus VCA: only the HPF maps. Other filter types are lost and reported. |
| External side chain | Side Chain menu: Internal or an input/bus | ✓ | Side-chain source | |

### 1b. Vintage FET → FET 76

| Logic | Pro Wave FET 76 | Conversion |
|---|---|---|
| Input Gain | INPUT | dB → INPUT gain dB. The 0–10 dial is only the drawing. |
| Make Up / Output | OUTPUT | dB → dB |
| Ratio | RATIO 4/8/12/20/All | < 6 → 4; < 10 → 8; < 16 → 12; < 25 → 20; ≥ 25 → All (report) |
| Attack | ATTACK 1–7 | 1 = 0.8 ms … 7 = 0.02 ms, log mapping. 7 is the fastest, as on the hardware. |
| Release | RELEASE 1–7 | 1 = 1.1 s … 7 = 50 ms, log mapping |
| Threshold | — | Lost. The FET has a fixed threshold, so the importer adds the difference to INPUT and subtracts it at OUTPUT, keeping GR equal. Reported. |
| Mix | MIX (Advanced) | % → % |

### 1c. Vintage Opto → Opto 2A

| Logic | Pro Wave Opto 2A | Conversion |
|---|---|---|
| Threshold | PEAK REDUCTION | Peak Reduction = 100 × (0 − threshold) / 50, clamped to 0–100 |
| Ratio | Compress/Limit | ≤ 4 → Compress; > 4 → Limit |
| Make Up | GAIN | Our definition: GAIN 0–100 = 0 … +40 dB, linear in dB (GAIN = make-up dB × 2.5). Make Up below 0 or above +40 is clamped and reported. |
| Attack / Release | — | Lost: the opto cell sets its own timing (10 ms attack; 60 ms then 1–15 s two-stage release). Reported. |
| Side chain HS filter | R37 (HF emphasis) | High-shelf gain → R37 amount |
| Mix | MIX (Advanced) | % → % |

### 1d. Vintage VCA → Bus VCA

| Logic | Pro Wave Bus VCA | Conversion |
|---|---|---|
| Threshold | THRESHOLD −20 … +20 | Value in dBFS + 20 → dial position. Clamp and report. |
| Ratio | RATIO 2/4/10 | < 3 → 2; < 7 → 4; else 10 |
| Attack | ATTACK .1/.3/1/3/10/30 ms | nearest |
| Release | RELEASE .1/.3/.6/1.2 s/Auto | nearest; Auto Release → A |
| Make Up | MAKE-UP 0 … +15 | Clamp and report |
| Side chain HP | SC HPF on, at 100 Hz | HP filter on → on |

### 1e. Classic VCA → Classic VCA

| Logic | Pro Wave Classic VCA | Conversion |
|---|---|---|
| Threshold | THRESHOLD | dB → dB |
| Ratio | COMPRESSION 1 … ∞ | ratio → ratio, with ≥ 30 → ∞ |
| Knee | OverEasy | knee > 0.5 → on |
| Make Up / Output | OUTPUT GAIN ±20 | Clamp and report |
| Attack / Release | — | Program-dependent on the 160. Reported. |

## 2. Logic Vintage EQ collection

### 2a. Vintage Console EQ → Console 73

| Logic | ✓/? | Pro Wave Console 73 | Conversion |
|---|---|---|---|
| Output › Drive (0 … 11 dial) | ✓ | MIC/LINE gain | drive → gain, nearest 5 dB step (curve to be measured) |
| Low Cut 50/80/160/300 Hz (on/off button above) | ✓ | HIGH PASS | step → step |
| Low freq 35/60/110/220 Hz; shape button shelf/peak | ✓ | LOW FREQ | step → step |
| Low gain ±16 dB (shelf; Apple manual) | ✓ | LOW gain (inner) | dB → dB |
| Mid freq 0.36/0.7/1.6/3.2/4.8/7.2 kHz | ✓ | MID FREQ | step → step |
| Mid gain ±18 dB (Apple manual) | ✓ | MID gain (inner) | dB → dB |
| High gain ±16 dB, shelf fixed at 12 kHz (Apple manual) | ✓ | HIGH 12 kHz | dB → dB |
| Phase: Natural / Linear (not polarity) | ✓ | Advanced › Phase | Console 73 PHASE button stays polarity |
| Output Model (Smooth / Punchy / Silky), Volume dB, IN | ✓ | Advanced › Model; OUTPUT trim; EQ in | value → value |

### 2b. Vintage Graphic EQ → Graphic 560

| Logic | ✓/? | Pro Wave Graphic 560 | Conversion |
|---|---|---|---|
| 10 bands 31/63/125/250/500/1k/2k/4k/8k/16k Hz, ±12 dB; Tune (shifts all band frequencies, default 0); IN | ✓ | 10 sliders | dB → dB per band |
| Output: Drive 0 … 11, Output Model, Phase, Volume dB | ✓ | Advanced › Drive, Model, Phase, Volume; add Tune to Advanced | value → value |

### 2c. Vintage Tube EQ → Tube EQP

Logic's Tube EQ has two sections, in the EQP-1A and MEQ-5 layouts. The importer creates the
**Tube EQP** for the EQP section. When any MEQ-5 band is active, it also creates a second unit,
**Tube MEQ** (faceplate on the `Analog-Faceplates` board: IN, LOW PEAK 0.2/0.3/0.5/0.7/1.0 kHz + PEAK 0–10, DIP 0.2 … 7 kHz + DIP 0–10, HIGH PEAK 1.5/2/3/4/5 kHz + PEAK 0–10; the MEQ rows above map one-to-one).

| Logic | ✓/? | Pro Wave | Conversion |
|---|---|---|---|
| Low freq 20/30/60/100 Hz | ✓ | LOW FREQUENCY | step → step |
| Low boost 0 … 10 | ✓ | LOW BOOST | value → value |
| Low atten 0 … 10 | ✓ | LOW ATTEN | value → value |
| High boost freq: dial 1 … 16 kHz (marks 1, 2, 3, 4, 5, 6, 8, 10, 12, 14, 16) | ✓ | HIGH FREQUENCY | step → step |
| High boost 0 … 10 | ✓ | HIGH BOOST | value → value |
| High bandwidth 0 … 10 | ✓ | BANDWIDTH | value → value |
| High atten sel 5/10/20 kHz | ✓ | ATTEN SEL | step → step |
| High atten 0 … 10 | ✓ | HIGH ATTEN | value → value |
| MEQ section: IN; low freq 0.2/0.3/0.5/0.7/1.0 kHz + low peak 0–10; dip freq 0.2 … 7 kHz + dip 0–10; high freq 1.5/2/3/4/5 kHz + high peak 0–10 | ✓ | Tube MEQ (second unit) | see the line above |
| Output: Drive 0 … 11, Output Model Silky / Punchy, Phase Natural / Linear, Volume dB; EQP section IN toggle | ✓ | Advanced › Drive, Model, Phase, Volume | value → value |

## 3. Check list (fills the ? marks)

Done 2026-11-22: Compressor (all types + side chain) and Vintage Tube EQ (`reference-analog/10…16`). Vintage Console EQ and Vintage Graphic EQ done too (`17`, `18`). Console EQ gain ranges taken from Apple's manual (low ±16, mid ±18, high ±16 dB at 12 kHz). Tube EQ maxima from the manual: low boost 13.5 dB, low atten 17.5 dB, high boost 18 dB, high atten 16 dB, MEQ high peak 8 dB.

Do these in a **new, unsaved** Logic project (never `soulrise`). For each, take one screenshot of
the plug-in and read the ranges by dragging each control to its ends.

1. Compressor in all 7 circuit types, main view plus the Side Chain and Output views.
2. Vintage Console EQ, Vintage Graphic EQ, Vintage Tube EQ.
3. The Controls view (the list of sliders and values) for each of the above. This gives the exact
   parameter names the `.logicx` plug-in state uses, which is what the importer needs.

When the check is done, replace each **?** with **✓** and correct the ranges.


## Reverb, Flanger, Arpeggiator (round 3)
| Logic plug-in | Pro Wave unit | Control parity | Settings import |
|---|---|---|---|
| ChromaVerb | Colour Verb | all main + details controls placed (ranges unverified) | 🔴 name only until the state blob is decoded |
| SilverVerb | Silk Verb | all 12 controls | 🔴 same |
| Flanger | Flanger | all 5 controls + our Advanced | 🔴 same |
| Arpeggiator | Arpeggiator | direction/rate/octave/options/grid placed; Variation, Keyboard, Controller lists unverified | 🔴 same |
Details: `DESIGN-HANDOFF-3.md`.
