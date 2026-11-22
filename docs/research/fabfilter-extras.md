# FabFilter Pro-DS, Pro-R 2, Saturn 2 — measured surface (next round)

These three installed units were loaded and their parameter surfaces measured in the same
session as the six specs, because the brief lists all nine installed FabFilter AUs. They are
**not** part of this round's six specs (Pro-Q 4, Pro-C 2, Timeless 3, Pro-L 2, Pro-G, Pro-MB);
this file records what loaded and where the data is, so the next round does not redo it.

All three load headless with no licence dialog, process audio at 48 kHz in 1024-frame blocks,
and expose their parameters read-only where noted.

| AU | AU id | AU params | writable | latency @48 k | data |
|---|---|---|---|---|---|
| Pro-DS | `61756d66:46505372:46616246` | 20 | 17 | 720 samples (15 ms) | `data/preds-params.csv` |
| Pro-R 2 | `61756d66:46523270:46616246` | 136 | 136 | 0 | `data/pror2-params.csv` |
| Saturn 2 | `61756d66:46533261:46616246` | 951 | 948 | 0 | `data/saturn2-params.csv` |

Read-only through the AU API: Pro-DS `Band Processing`, `Lookahead Enabled`, `Oversampling`;
Saturn 2 `Oversampling` and `High Quality` (3 read-only in all); Pro-R 2 none. A read-only
control cannot be measured through parameters; it is a GUI/state-only setting.

## Pro-DS parameter summary (all 20)

| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Mode | 0…1 (indexed) | Single Vocal | 0:Single Vocal · 1:Allround |  |
| 1 | Threshold | 0…1 | -36.00 dB | -INF dB / -45.00 dB / -30.00 dB / -15.00 dB / 0.00 dB |  |
| 2 | Range | 0.00 dB … 24.00 dB | 6.00 dB | 0.00 dB / 6.00 dB / 12.00 dB / 18.00 dB / 24.00 dB |  |
| 3 | Band Processing | 0…1 (indexed) | Wide Band | 0:Wide Band · 1:Split Band | read-only through AU |
| 4 | Stereo Link | 0% … 100%, 100% Mid-only | 100% | 0% / 50% / 100% / 100%, 50% Mid-only / 100%, 100% Mid-only |  |
| 5 | Stereo Link Mode | 0…1 (indexed) | Mid | 0:Mid · 1:Side |  |
| 6 | Lookahead | 0.000 ms … 15.00 ms | 10.00 ms | 0.000 ms / 3.750 ms / 7.500 ms / 11.25 ms / 15.00 ms |  |
| 7 | Lookahead Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled | read-only through AU |
| 8 | Audition Triggering | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 9 | Side Chain Input Signal | 0…1 (indexed) | Normal input | 0:Normal input · 1:External |  |
| 10 | High-Pass Frequency | 2000.0 Hz … 20000 Hz | 7500.0 Hz | 2000.0 Hz / 3556.6 Hz / 6324.6 Hz / 11247 Hz / 20000 Hz |  |
| 11 | Low-Pass Frequency | 2000.0 Hz … 20000 Hz | 14000 Hz | 2000.0 Hz / 3556.6 Hz / 6324.6 Hz / 11247 Hz / 20000 Hz |  |
| 12 | Audition Side Chain | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 13 | Midi State | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 14 | Oversampling | 0…2 (indexed) | Off | 0:Off · 1:2x · 2:4x | read-only through AU |
| 15 | Input Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 16 | Input Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 17 | Output Level | -1…1 | 0.00 dB | -INF dB / -18.00 dB / 0.00 dB / +18.00 dB / +36.00 dB |  |
| 18 | Output Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 19 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |


## Pro-R 2 parameter summary

The AU publishes Space, Decay Rate, Distance, Brightness, Style, Character, Thickness, Stereo
Width, Ducking, Mix, Freeze, Auto Gate, predelay/decay/post-EQ tilt parameters and a large
per-band reverberation-EQ section (the full text table is in `data/pror2-params.csv`).
Key defaults: Space 2.5 s, Decay Rate 100 %, Distance 50 %, Brightness 0 %, Style Modern,
Character 30 %, Stereo Width 70 %, Ducking 0 dB, Mix 30 %, Auto Gate off, Lock Mix locked.

## Saturn 2 parameter summary

The AU publishes a 6-band multiband saturation: global Input/Output Gain and Pan, Bypass, Mix,
`Num Active Bands`; per band Feedback Amount/Frequency, **Dynamics**, **Style (28 modes)**, Drive,
Drive Pan, Bass/Mid/Treble, Level, Pan, crossover frequencies/slopes, and the shared modulation
system (XY controllers, XLFOs with step sequencers, 50-slot mod matrix — the same shape as
Timeless 3's). The full parameter/text table is in `data/saturn2-params.csv`. Key defaults:
1 active band, Style `Subtle Tube`, Drive 0 %, Mix 100 %.

If the next round wants specs for them, run the same harness with the commands in
`docs/research/README.md`; the parameter dumps above already fix the full control list and
ranges.
