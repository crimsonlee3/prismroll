# Capture X2B — every Logic stock plug-in setting, in ~110 preset saves

For Traven. Ticket X2 (`DESIGN-HANDOFF-3.md`), the phase's item 1. Everything else in the import
phase is in progress; this is the one thing only you can produce.

**Why presets and not a project:** `Save As…` in a stock plug-in's settings menu writes a `.pst`
that holds the plug-in's whole parameter vector — the same `GAMETSPP` envelope the `.logicx` stores.
Measured today on a preset you already have (`DeEsser 2/Kardea VX .pst`: 68 bytes, version 1,
flags 0x123, 11 parameters, decoded clean). So a preset per control gives the same data as a track
per control, without touching a project, without a copy, and without the ~20 s AU load.

Nothing to copy or send me: Logic writes presets to
`~/Music/Audio Music Apps/Plug-In Settings/<Plug-in name>/` and I read that folder directly from the
repo. Every name starts with `X2B` so you can delete the batch later in one go.

## The one rule

For each row: **insert the plug-in fresh, change exactly what the row says, `Save As…` with the
exact name in the table, then next row.** Nothing else in the window. If a value I name is already
the default, use a nearby unusual value instead and add `-alt<value>` to the name
(`X2B 03 size-alt89`) — that tells me the table row moved, which is all I need.

Two notes that make my life much easier:

- **Folders count as data.** If saving a Compressor circuit type, or a ChromaVerb room, drops the
  preset into a subfolder, leave it there — where Logic files it is itself an answer.
- **Stepped dials:** where Logic shows 1–7 instead of a number (Vintage FET attack/release), use
  the position I name and note the readout in the preset name if it differs.

## Tier 0 — the baselines (21 saves, ~10 min)

Insert, touch nothing, `Save As… `X2B 00 default``. Every later row is diffed against these, so
this tier is not optional.

| # | Plug-in | Type / note | Name |
|---|---|---|---|
| 00 | ChromaVerb | insert only | `X2B 00 default` |
| 00 | SilverVerb | insert only | `X2B 00 default` |
| 00 | Flanger | insert only | `X2B 00 default` |
| 00 | Arpeggiator | insert only | `X2B 00 default` |
| 00 | Channel EQ | insert only | `X2B 00 default` |
| 00 | Compressor | Platinum Digital | `X2B 00 default` |
| 00 | Compressor | Studio VCA | `X2B 00 studio-vca` |
| 00 | Compressor | Studio FET | `X2B 00 studio-fet` |
| 00 | Compressor | Classic VCA | `X2B 00 classic-vca` |
| 00 | Compressor | Vintage VCA | `X2B 00 vintage-vca` |
| 00 | Compressor | Vintage FET | `X2B 00 vintage-fet` |
| 00 | Compressor | Vintage Opto | `X2B 00 vintage-opto` |
| 00 | Vintage Console EQ | insert only | `X2B 00 default` |
| 00 | Vintage Graphic EQ | insert only | `X2B 00 default` |
| 00 | Vintage Tube EQ | insert only | `X2B 00 default` |
| 00 | Space Designer | insert only | `X2B 00 default` |
| 00 | Tape Delay | insert only | `X2B 00 default` |
| 00 | Chorus | insert only | `X2B 00 default` |
| 00 | Phaser | insert only | `X2B 00 default` |
| 00 | Limiter | insert only | `X2B 00 default` |
| 00 | Noise Gate | insert only | `X2B 00 default` |

## Tier A — the four units (49 saves, ~35 min) — **do this even if you stop after it**

This finishes Colour Verb, Silk Verb, Flanger and Arpeggiator; the four indices proven so far
(ChromaVerb 6, SilverVerb 4, Flanger 3) get confirmed and the other ~70 slots get named.

### ChromaVerb → folder `ChromaVerb`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Room Type | 7th item in the menu (Vocal Hall) | `X2B 01 room-type` |
| 02 | Attack | 17 | `X2B 02 attack` |
| 03 | Size | 93 | `X2B 03 size` |
| 04 | Density | 11 | `X2B 04 density` |
| 05 | Predelay (Sync **off**) | 333 ms | `X2B 05 predelay` |
| 06 | Decay | 4.7 s | `X2B 06 decay` |
| 07 | Freeze | on | `X2B 07 freeze` |
| 08 | Distance | 63 | `X2B 08 distance` |
| 09 | Dry | 13 | `X2B 09 dry` |
| 10 | Wet | 87 | `X2B 10 wet` |
| 11 | Details › Width | 73 | `X2B 11 width` |
| 12 | Details › Mono Maker | on | `X2B 12 mono-maker` |
| 13 | Details › Mono Maker freq | 1234 Hz | `X2B 13 mono-maker-hz` |
| 14 | Details › Quality | 3rd step | `X2B 14 quality` |
| 15 | Details › Early/Late | 29 | `X2B 15 early-late` |
| 16 | Details › Modulation rate | 1.7 Hz | `X2B 16 mod-rate` |
| 17 | Details › Modulation depth | 37 | `X2B 17 mod-depth` |
| 18 | Damping EQ: band 2 | drag to 540 Hz, −7.3 dB | `X2B 18 damping-b2` |
| 19 | Output EQ: band 2 | drag to 540 Hz, +7.3 dB | `X2B 19 outeq-b2` |

Rows 18–19 move two values each (frequency and gain). That is fine and expected — the pair is
distinguishable because one lands near 540 and the other near ±7.3.

### SilverVerb → folder `SilverVerb`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Predelay | 333 ms | `X2B 01 predelay` |
| 02 | Reflectivity | 17 | `X2B 02 reflectivity` |
| 03 | Size | 93 | `X2B 03 size` |
| 04 | Density/Time | 11 | `X2B 04 density` |
| 05 | Low Cut | 234 Hz | `X2B 05 low-cut` |
| 06 | High Cut | 5678 Hz | `X2B 06 high-cut` |
| 07 | Modulation | on | `X2B 07 modulation` |
| 08 | Rate | 1.7 Hz | `X2B 08 rate` |
| 09 | Phase | 43 | `X2B 09 phase` |
| 10 | Intensity | 77 | `X2B 10 intensity` |
| 11 | Dry | 13 | `X2B 11 dry` |
| 12 | Wet | 87 | `X2B 12 wet` |

### Flanger → folder `Flanger`

Order matters here: do **Rate first with Sync off**, then Sync, because turning Sync on may rewrite
the rate slot to a beat value.

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Rate (Sync off) | 1.7 Hz | `X2B 01 rate` |
| 02 | Intensity | 77 | `X2B 02 intensity` |
| 03 | Feedback | −23 (negative) | `X2B 03 feedback` |
| 04 | Mix | 13 | `X2B 04 mix` |
| 05 | Sync | on | `X2B 05 sync` |

### Arpeggiator → folder `Arpeggiator`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Rate | 1/8 dotted | `X2B 01 rate` |
| 02 | Direction | Down | `X2B 02 direction` |
| 03 | Oct Range | 3 | `X2B 03 oct-range` |
| 04 | Inversions | 2nd position | `X2B 04 inversions` |
| 05 | Variation | 2 | `X2B 05 variation` |
| 06 | Lock | on | `X2B 06 lock` |
| 07 | Note Length | 37 % | `X2B 07 note-length` |
| 08 | Length Rnd | 23 % | `X2B 08 length-rnd` |
| 09 | Velocity Base | 77 | `X2B 09 velocity-base` |
| 10 | Velocity Range | 33 | `X2B 10 velocity-range` |
| 11 | Swing | 17 % | `X2B 11 swing` |
| 12 | Live/Grid | Grid | `X2B 12 live-grid` |
| 13 | Latch | on | `X2B 13 latch` |

## Tier B — Compressor and the vintage set (45 saves, ~35 min)

One pass over the Compressor parameter vector on **Vintage FET** names every shared slot; the six
type saves then pin the circuit-type values, and the vintage EQs are one pass each.

### Compressor → folder `Compressor` (start with type Vintage FET)

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Circuit type | Vintage FET | `X2B 01 type-vintage-fet` |
| 02 | Threshold | −23.4 dB | `X2B 02 threshold` |
| 03 | Ratio | 20 (away from 4) | `X2B 03 ratio` |
| 04 | Attack | 5.3 ms (or dial position 5) | `X2B 04 attack` |
| 05 | Release | 333 ms | `X2B 05 release` |
| 06 | Knee | 0.37 | `X2B 06 knee` |
| 07 | Auto Release | on | `X2B 07 auto-release` |
| 08 | Make Up | +7.3 dB | `X2B 08 makeup` |
| 09 | Auto Gain | 0 dB mode | `X2B 09 auto-gain` |
| 10 | Input Gain | +3.7 dB | `X2B 10 input-gain` |
| 11 | Limiter | on | `X2B 11 limiter` |
| 12 | Limiter Threshold | −4.3 dB | `X2B 12 limiter-threshold` |
| 13 | Distortion | Soft | `X2B 13 distortion` |
| 14 | Mix | 63 % | `X2B 14 mix` |
| 15 | Output Gain | −3.7 dB | `X2B 15 output-gain` |
| 16 | Side Chain › Detection | Sum | `X2B 16 detection` |
| 17 | Side Chain filter | On, HP, 234 Hz, Q 1.7, −3.3 dB | `X2B 17 sc-filter` |
| 18 | Circuit type | Studio VCA | `X2B 18 type-studio-vca` |
| 19 | Circuit type | Studio FET | `X2B 19 type-studio-fet` |
| 20 | Circuit type | Classic VCA | `X2B 20 type-classic-vca` |
| 21 | Circuit type | Vintage VCA | `X2B 21 type-vintage-vca` |
| 22 | Circuit type | Vintage Opto | `X2B 22 type-vintage-opto` |

### Vintage Console EQ → folder `Vintage Console EQ`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Output › Drive | 7 | `X2B 01 drive` |
| 02 | Low Cut | 80 Hz | `X2B 02 low-cut` |
| 03 | Low freq | 60 Hz | `X2B 03 low-freq` |
| 04 | Low shape | Peak (if default is Shelf) | `X2B 04 low-shape` |
| 05 | Low gain | +7.3 dB | `X2B 05 low-gain` |
| 06 | Mid freq | 1.6 kHz | `X2B 06 mid-freq` |
| 07 | Mid gain | −5.7 dB | `X2B 07 mid-gain` |
| 08 | High gain | +3.3 dB | `X2B 08 high-gain` |
| 09 | Phase | Linear | `X2B 09 phase` |
| 10 | Output Model | Punchy | `X2B 10 model` |
| 11 | Volume | −4.3 dB | `X2B 11 volume` |

### Vintage Graphic EQ → folder `Vintage Graphic EQ`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Band 63 Hz | +7.3 dB | `X2B 01 band63` |
| 02 | Band 1 kHz | −5.7 dB | `X2B 02 band1k` |
| 03 | Tune | +3 (if the window has it) | `X2B 03 tune` |
| 04 | Drive | 7 | `X2B 04 drive` |
| 05 | Output Model | Silky | `X2B 05 model` |
| 06 | Phase | Linear | `X2B 06 phase` |
| 07 | Volume | −4.3 dB | `X2B 07 volume` |

### Vintage Tube EQ → folder `Vintage Tube EQ`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Low freq | 30 Hz | `X2B 01 low-freq` |
| 02 | Low boost | 7 | `X2B 02 low-boost` |
| 03 | Low atten | 3 | `X2B 03 low-atten` |
| 04 | High freq | 8 kHz | `X2B 04 high-freq` |
| 05 | High boost | 6 | `X2B 05 high-boost` |
| 06 | High bandwidth | 8.5 | `X2B 06 bandwidth` |
| 07 | High atten sel | 10 kHz | `X2B 07 atten-sel` |
| 08 | High atten | 4 | `X2B 08 high-atten` |
| 09 | Drive | 7 | `X2B 09 drive` |
| 10 | Output Model | Silky | `X2B 10 model` |
| 11 | Phase | Linear | `X2B 11 phase` |
| 12 | Volume | −4.3 dB | `X2B 12 volume` |
| 13 | MEQ section | in | `X2B 13 meq-in` |
| 14 | MEQ low freq | 0.5 kHz | `X2B 14 meq-low-freq` |
| 15 | MEQ low peak | 7 | `X2B 15 meq-low-peak` |
| 16 | MEQ dip freq | 3 kHz | `X2B 16 meq-dip-freq` |
| 17 | MEQ dip | 4 | `X2B 17 meq-dip` |
| 18 | MEQ high freq | 3 kHz | `X2B 18 meq-high-freq` |
| 19 | MEQ high peak | 6 | `X2B 19 meq-high-peak` |

## Tier C — Channel EQ and the remaining five (12 saves, ~10 min)

The six parametric bands of Channel EQ are **already solved** — your own converter's
`daw2logic/eq_logic.py` carries the RE-verified per-band indices (`freq/gain/q/on` at 10–13, 18–17,
22–21, 26–29, 30–33, 35–38). So only the things that code does not read are asked for here.

### Channel EQ → folder `Channel EQ`

| # | Control | Set to | Name |
|---|---|---|---|
| 01 | Band 1 type | Low Shelf (if default is Bell) | `X2B 01 b1-type` |
| 02 | Low Cut | 234 Hz, on | `X2B 02 low-cut` |
| 03 | High Cut | 5678 Hz, on | `X2B 03 high-cut` |
| 04 | Output gain | −3.7 dB | `X2B 04 output-gain` |

### The remaining five — defaults only, for now

Tier 0 already covers Space Designer, Tape Delay, Chorus, Phaser, Limiter and Noise Gate. Their
parameter counts are unknown to us, so their control lists arrive once I have read the baselines —
that avoids asking you for rows I cannot address yet. If you want to keep going after Tier B, the
useful next thing is one preset per control on **Chorus** (Rate, Depth, Feedback, Phase, Mix,
Warmth) and **Phaser** (Rate, Depth, Feedback, Sweep, Mix) — those six and five respectively name
their whole vectors and their maps are small.

## Order, and where to stop

1. **Tier 0** — 21 saves, mandatory, ~10 min.
2. **Tier A** — 49 saves, ~35 min. This alone takes item 1 from "four proven indices" to the four
   units fully mapped; stop here and the import still moves a long way.
3. **Tier B** — 45 saves, ~35 min. The analog set then carries real settings instead of ranges.
4. **Tier C** — 12 saves, and I send you the control list for the last five.

Any batch you finish, tell me and I decode it that day — the capture and the importer do not have
to wait for each other. If a control surprises you (missing, differently named, no effect on the
sound), put it in the name (`X2B 08 x-no-effect`) rather than skipping it silently.
