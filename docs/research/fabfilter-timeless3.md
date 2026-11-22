# FabFilter Timeless 3 — black-box spec for the §9 bundle build (Pro Wave Tape Delay)

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au`. Black-box only: public manual, the AU's own
parameter/text API, audio. Nothing read from inside the bundle; no names/logos/artwork copied.

- AU: `61756d66:46335473:46616246` — FabFilter / Timeless 3.
- **Loads headless, no licence dialog**: **1007 AU parameters, all 1007 writable** through our
  host, latency 0 samples.
- Fresh instance: Delay Time 350 ms, Read Mode `Tape`, Ping Pong Off, main tap enabled at 0 dB,
  all 15 extra taps unused, Feedback 0 %, Mix 50 %, Wet Level 0 dB, Stereo Width 100 %,
  filters unused, Drive/Lo-Fi/Diffuse/Dynamics off, Pitch 0.
- Parameter dump: `data/timeless3-params.csv`; measurement CSVs: `data/timeless3-*`.
- Manual: <https://www.fabfilter.com/help/timeless> (help index; installed unit is Timeless 3).

## Parameter list

### The delay itself
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Delay Time | 5.000 ms … 5.000 sec | 350.0 ms | 5.000 ms / 254.8 ms / 804.2 ms / 2.490 sec / 5.000 sec |  |
| 1 | Delay Time Pan | Left: 400% / Right: 100% … Left: 100% / Right: 400% | Left: 100% / Right: 100% | Left: 400% / Right: 100% / Left: 200% / Right: 100% / Left: 100% / Right: 100% / Left: 100% / Right: 200% / Left: 100% / Right: 400% |  |
| 2 | Delay Offset | 50.0% … 200% | 100% | 50.0% / 70.7% / 100% / 141% / 200% |  |
| 3 | Delay Sync | 0…4 (indexed) | Free | 0:Free · 1:1/2 Note · 2:1/4 Note · 3:1/8 Note · 4:1/16 Note |  |
| 4 | Delay Read Mode | 0…1 (indexed) | Tape | 0:Tape · 1:Stretch |  |
| 5 | Delay Freeze | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 6 | Ping Pong | 0…2 (indexed) | Ping Pong Off | 0:Ping Pong Off · 1:Ping Pong L-R · 2:Ping Pong R-L |  |


`Delay Time` is a 5 ms … 5 s log knob (`# text: 5.000 ms / 151.6 ms / 500.0 ms / 1.650 s /
5.000 sec`). `Delay Time Pan` is a *stereo time* control: its text is
`Left: 100% / Right: 100%` at centre, ±200/400 % to one side — it offsets the two channels'
delay times (measured: the two channels arrive ~2.5 ms apart at the default 350 ms). `Delay
Offset` scales the tap times 50…200 %. `Delay Sync` has only five positions
(Free, 1/2, 1/4, 1/8, 1/16 note); `Ping Pong` is Off / L-R / R-L.

### The 15 extra taps (AU 7…81; one tap = 5 parameters)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 7 | Delay Tap 1 Used | 0…1 (indexed) | Unused | 0:Unused · 1:Used |  |
| 8 | Delay Tap 1 Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled |  |
| 9 | Delay Tap 1 Time Factor | 0.00% … 100% | 50.0% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 10 | Delay Tap 1 Level | 0…1 | -INF dB | -INF dB / -24.08 dB / -12.04 dB / -5.00 dB / 0.00 dB |  |
| 11 | Delay Tap 1 Pan | -1.00 … 1.00 | 0.00 | -1.00 / -0.50 / 0.00 / 0.50 / 1.00 |  |


Tap *n*'s block starts at AU `7 + (n-1)*5`. `Time Factor` is a 0…100 % fraction of the delay
time (measured: 25/50/75 % of a 200 ms delay = taps at 50.5 / 100.9 / 150.5 ms); `Level` is
linear 0…1 displayed in dB (−INF…0 dB); `Pan` −1…+1.

### Main tap (AU 82…84)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 82 | Delay Tap Main Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled |  |
| 83 | Delay Tap Main Level | 0…1 | 0.00 dB | -INF dB / -24.08 dB / -12.04 dB / -5.00 dB / 0.00 dB |  |
| 84 | Delay Tap Main Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |


### Feedback (AU 85…89)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 85 | Feedback | 0.00% … 200% | 0.00% | 0.00% / 50.0% / 100% / 150% / 200% |  |
| 86 | Feedback Pan | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 87 | Feedback Cross Mix | 0.00% … 100% | 0.00% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 88 | Feedback Invert Left | 0…1 (indexed) | Normal | 0:Normal · 1:Inverted |  |
| 89 | Feedback Invert Right | 0…1 (indexed) | Normal | 0:Normal · 1:Inverted |  |


Feedback is 0…**200 %**, with its own pan, a cross-feed `Feedback Cross Mix`, and per-side
polarity invert.

### Filters 1…6 (AU 90…143; one filter = 9 parameters)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 90 | Filter 1 Freq | 4.812 Hz … 75616 Hz | 75616 Hz | 4.812 Hz / 53.875 Hz / 603.20 Hz / 6753.6 Hz / 75616 Hz |  |
| 91 | Filter 1 Gain | -30.00 dB … +30.00 dB | 0.00 dB | -30.00 dB / -15.00 dB / 0.00 dB / +15.00 dB / +30.00 dB |  |
| 92 | Filter 1 Pan | -1.00 … 1.00 | 0.00 | -1.00 / -0.50 / 0.00 / 0.50 / 1.00 |  |
| 93 | Filter 1 Peak | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 94 | Filter 1 Style | 0…10 (indexed) | Clean | 0:Classic · 1:Gentle · 2:Raw · 3:Tube · 4:Metal · 5:Easy Going · 6:Smooth · 7:Hard · 8:Hollow · 9:Extreme · 10:Clean |  |
| 95 | Filter 1 Shape | 0…6 (indexed) | Low Pass | 0:Low Pass · 1:High Pass · 2:Band Pass · 3:Bell · 4:Low Shelf · 5:High Shelf · 6:Notch |  |
| 96 | Filter 1 Slope | 0…3 (indexed) | 12 dB/oct | 0:6 dB/oct · 1:12 dB/oct · 2:24 dB/oct · 3:48 dB/oct |  |
| 97 | Filter 1 Enabled | 0…1 (indexed) | Enabled | 0:Disabled · 1:Enabled |  |
| 98 | Filter 1 Used | 0…1 (indexed) | Unused | 0:Unused · 1:Used |  |


Filter *n*'s block starts at AU `90 + (n-1)*9`. `Freq` is log-mapped (the text at the top of the
range reads ~75.6 kHz, i.e. the filter can be opened far above the audible band); `Styles` are
the analog filter characters; `Filter Routing` (below) is Serial / Parallel / Per Channel.

### Routing, colour and output (AU 144…162)
| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 144 | Filter Routing | 0…2 (indexed) | Serial | 0:Serial · 1:Parallel · 2:Per Channel |  |
| 145 | Drive | 0.00% … 100% | 0.00% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 146 | Drive Enabled | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 147 | Lo-Fi | 0.00% … 100% | 0.00% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 148 | Lo-Fi Enabled | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 149 | Diffuse | 0.00% … 100% | 0.00% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 150 | Diffuse Enabled | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 151 | Dynamics | -1.000 … 1.000 | 0.000 | -1.000 / -0.500 / 0.000 / 0.500 / 1.000 |  |
| 152 | Dynamics Enabled | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 153 | Pitch Shift | -12.000 semitones … 12.000 semitones | 0.000 semitones | -12.000 semitones / -6.000 semitones / 0.000 semitones / 6.000 semitones / 12.000 semitones |  |
| 154 | Pitch Shift Enabled | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 155 | Pitch Shift Mirroring | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 156 | Pitch Shift Routing | 0…1 (indexed) | Inside Feedback | 0:Inside Feedback · 1:Outside Feedback |  |
| 157 | Stereo Width | 0.00% … 100% | 100% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 158 | Wet Level | 0…1 | 0.00 dB | -INF dB / -27.00 dB / -18.00 dB / -9.00 dB / 0.00 dB |  |
| 159 | Wet Pan | Left: 0 dB / Right: -INF dB … Left: -INF dB / Right: 0 dB | Left: 0 dB / Right: 0 dB | Left: 0 dB / Right: -INF dB / Left: 0 dB / Right: -6.02 dB / Left: 0 dB / Right: 0 dB / Left: -6.02 dB / Right: 0 dB / Left: -INF dB / Right: 0 dB |  |
| 160 | Mix | 0.00% … 100% | 50.0% | 0.00% / 25.0% / 50.0% / 75.0% / 100% |  |
| 161 | Lock Mix | 0…1 (indexed) | Unlocked | 0:Unlocked · 1:Locked |  |
| 162 | Num Active XY Controllers | 0…6 (indexed) | 0 | 0:0 · 1:1 · 2:2 · 3:3 · 4:4 · 5:5 · 6:6 |  |


`Filter Routing`: Serial / Parallel / Per Channel. The colour section is **Drive**, **Lo-Fi**,
**Diffuse**, **Dynamics** (±1, a compressor/expander in the delay path), **Pitch Shift** ±12
semitones (with mirroring and inside/outside-feedback routing), **Stereo Width**, Wet Level/Pan,
**Mix** (0…100 %, default 50 %), Lock Mix.

### The modulation system (AU 163…1006)
  - core delay/filter/output (listed above): 301 parameters
  - XY controllers (hor/ver/mode/range): 24 parameters
  - XLFOs (freq/offset/balance/phase/glide/sync/steps): 432 parameters
  - modulation slots (5 params each): 250 parameters

That is the famous half of Timeless: 6 XY pads, 6 XLFOs with up to 16-step sequencers, envelopes
and a 50-slot mod matrix (each slot: source, level, bypassed, inverted, target). None of it is
automatable through a simple parameter list beyond what the CSV shows; our product needs its own
mod matrix engine (`crates/prowave-engine/src/fx.rs` has none).

## Measured behaviour (impulse into the delay; taps = peaks above −70 dB ≥ 1 ms apart)

`data/timeless3-delay-default.csv` — fresh instance (Mix 50 %, FB 0 %, 350 ms):

| path | arrival | level |
|---|---|---|
| dry | 0.0 ms | 0.00 dB |
| main tap L / R | **349.9 / 352.4 ms** | −21.8 dB |
| repeat 2 | 699.0 / 705.3 ms | −34.4 dB |
| repeat 3 | 1047.6 / 1058.6 ms | −46.0 dB |

The two channels are ~2.5 ms apart (Delay Time Pan default), and the wet main tap is far below
the dry level at Mix 50 % — Timeless is not a simple equal-power crossfade.

`data/timeless3-delay-100ms.csv` (Mix 100 %, Wet 0 dB, FB 0 %, Delay 100 ms): wet tap at
**99.4 ms (L) / 100.0 ms (R), −17.4 dB**, with a −53.7 dB "ghost" 2.5 ms after every tap. The
ghost is the tape-read interpolation smearing a one-sample impulse, so **use these CSVs for
timing and pan, not for absolute gain**: a single-sample impulse cannot measure the wet path's
broadband gain. (A steady multitone test of the wet path does give the gain: see below.)

- **Ping-pong L-R** (100 ms, FB 70 %): L → L 100.4 → **R 201.7** → L 302.0 → R 402.9 → L 502.6 ms,
  alternating sides every pass; each pass loses ~5.6–7 dB. R-L mirrors it.
- **Multi-tap** (Delay 200 ms, taps 25/50/75 %, pans −1/0/+1): input L gives
  **L 50.5 ms (−17.2 dB), L 100.9, R 100.9 (the centred tap), R 150.5** — so Time Factor is
  relative to the main delay time and Pan is a real per-tap pan.
- **Feedback decay** (100 ms, Mix 100 %, Wet 0 dB): feedback 50 % → repeats at 100/200/300/400 ms
  at −17.4/−26.9/−35.3/−41.0 dB (≈8 dB/pass measured); feedback 90 % → −17.3/−21.9/−25.2 dB
  (≈3–4 dB/pass measured). Again the impulse smearing inflates the first loss; the *lead-in*
  and *decay shape* are the useful part. Feedback sweeps to 200 %.
- **Sync**: the host in this test provides no transport tempo, and the unit falls back to
  **80 BPM**: 1/2 note = 1500 ms, 1/4 = 750 ms, 1/8 = 375 ms (1500/750/375 measured). In sync
  mode the two channels arrive ~7 ms apart (vs 2.5 ms free) — the sync path adds its own
  stereo time offset.
- **Wet-path low cut (open question)**: a steady 1/3-octave multitone field through Mix 100 %
  (FB 50 %) shows the wet path is **not flat**: −45 dB at 20 Hz, −9.5 dB at 160 Hz, ≈−3 dB at
  500 Hz, flat above 1 kHz (relative to ~−6 dB overall wet trim). That is roughly a 12 dB/oct
  high-pass around 200–300 Hz in the default `Tape` read mode. Worth re-measuring with a sweep
  before we copy it; it may be the tape read-mode's DC/head behaviour.

## GAP LIST against our Tape Delay (`crates/prowave-engine/src/fx.rs`, `DELAY_PARAMS` line 181)

| area | Timeless 3 (measured) | ours (`DELAY_PARAMS`) | gap |
|---|---|---|---|
| taps | **15 extra taps + main tap**, each time factor / level / pan; time factor = % of delay time (measured 25→50 ms, 50→100, 75→150 for 200 ms) | **1 tap** | 15 taps + per-tap level/pan/time factor: the central sound of the plug-in |
| delay time pan | per-side time offset ±400 %; measured 2.5 ms L/R at default and 7 ms in sync | none | add stereo time offset |
| ping-pong | Off / L-R / R-L, alternates every pass (measured L 100 → R 202 → L 302 ms) | crossfade `Ping-Pong` 0/1 (fx.rs:2156) that swaps feedback, not true ping-pong routing | rebuild as L-R/R-L routing with alternating taps |
| feedback | **0…200 %**, pan, cross-mix, per-side invert | 0…0.95 | range and the feedback pan/cross/invert section |
| read modes | Tape / Stretch (tape-style interpolation, measured ghosting) | plain linear interpolation | tape read character (and the measured wet-path low cut belongs to it) |
| filters | **6 filters** in the path: freq/gain/pan/peak/style(11)/shape(7)/slope(6…48), routing Serial/Parallel/Per Channel | single one-pole `Tone` 500–16 kHz LP | six-state-variable-style filters with routing, pan, drive characters |
| colour | Drive, Lo-Fi, Diffuse, Dynamics (±comp/expander), Pitch ±12 st with mirroring/routing | none | character section (and it is where the "analog" sound lives) |
| modulation | **6 XLFOs with step sequencers, 6 XY pads, envelopes, 50-slot matrix** | none | the motion half of the plug-in: needs a modulation engine and the display's LFO/XY panel |
| sync | 5 divisions (Free, 1/2, 1/4, 1/8, 1/16); no tempo supplied → falls back to **80 BPM** | 14 divisions (dotted/triplets, fx.rs:463) at 120 BPM default | we are richer here, but must match the *fallback tempo* behaviour (Pro's 80 BPM) and the 5-division UI if we go one-to-one |
| stereo width | Stereo Width 0…100 % | none | width |
| wet/dry | Wet Level, Wet Pan, Mix %, Lock Mix | Mix 0…1 | level/pan/mix as separate controls |
| freeze | Freeze switch | none | freeze (read-mode hold) |
| filters/delay latency | 0 samples | 0 | ✓ |

## Top behaviours for the one-to-one feel
1. **The tap field**: up to 15 taps whose times are factors of the delay and which each appear
   at their own pan position — this is what Timeless' display draws in the stereo field and what
   makes its patterns impossible to mimic with a single tap.
2. **Real ping-pong routing plus feedback colour** (feedback pan/cross-mix, filters and Drive
   inside the loop): the repeats darken, widen and cross channels as they decay.
3. **The motion layer**: XLFOs + XY pads + mod matrix, with the delay time/feedback/filters as
   modulation targets — Timeless without modulation is only a third of the plug-in.
