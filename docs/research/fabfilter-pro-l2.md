# FabFilter Pro-L 2 — black-box spec for the §9 bundle build (Pro Wave Limiter)

Measured 2026-11-22 at 48 kHz in 1024-frame blocks through
`crates/prowave-plugin-host/examples/measure_au`. Black-box only: public manual, the AU's own
parameter/text API, audio. Nothing read from inside the bundle; no names/logos/artwork copied.

- AU: `61756d66:464c3270:46616246` — FabFilter / Pro-L 2.
- **Loads headless, no licence dialog**: 32 AU parameters, **only 15 writable** through the AU
  API; the rest (Style, Oversampling, True Peak Limiting, Lock Output, all meters) are read-only
  and can only be changed from the plug-in window/state.
- **Latency: 3115 samples at 48 kHz = 64.90 ms**, reported by the AU and confirmed by the impulse
  onset (first sample at 3115). Measured identical at Lookahead 0, 0.2 and 5 ms — the unit's
  latency is fixed, it is not the lookahead setting.
- Fresh instance: Style `Modern` (read-only), Lookahead 0.2 ms, Attack 250 ms, Release 500 ms,
  Channel Link Transients/Release 100 %, Output Level 0.00 dBTP, Lock Output Locked,
  True Peak Limiting On, Oversampling Off, Dithering Off.
- Parameter dump: `data/prol2-params.csv`; measurement CSVs: `data/prol2-*`.
- Manual: <https://www.fabfilter.com/help/pro-l> (help index).

## Parameter list (all 32, including read-only)

| AU idx | parameter | range | default | unit's own text at 0 / .25 / .5 / .75 / 1 | notes |
|---|---|---|---|---|---|
| 0 | Gain | 0.00 dB … +30.00 dB | 0.00 dB | 0.00 dB / +7.50 dB / +15.00 dB / +22.50 dB / +30.00 dB |  |
| 1 | Style | 0…7 (indexed) | Modern | 0:Transparent · 1:Punchy · 2:Dynamic · 3:Allround · 4:Aggressive · 5:Modern · 6:Bus · 7:Safe | read-only through AU |
| 2 | Lookahead | 0.000 ms … 5.000 ms | 0.200 ms | 0.000 ms / 1.250 ms / 2.500 ms / 3.750 ms / 5.000 ms |  |
| 3 | Attack | 0.000 ms … 10.00 sec | 250.0 ms | 0.000 ms / 39.06 ms / 625.0 ms / 3.164 sec / 10.00 sec |  |
| 4 | Release | 0.000 ms … 10.00 sec | 500.0 ms | 0.000 ms / 107.2 ms / 857.3 ms / 2.894 sec / 10.00 sec |  |
| 5 | Channel Link Transients | 0% … 100% | 100% | 0% / 50% / 100% / 100% / 100% |  |
| 6 | Channel Link Release | 0% … 100% | 100% | 0% / 50% / 100% / 100% / 100% |  |
| 7 | Channel Link Center | 0…1 (indexed) | Excluded | 0:Excluded · 1:Included |  |
| 8 | Channel Link LFE | 0…1 (indexed) | Excluded | 0:Excluded · 1:Included |  |
| 9 | Oversampling | 0…5 (indexed) | Off | 0:Off · 1:2x · 2:4x · 3:8x · 4:16x · 5:32x | read-only through AU |
| 10 | True Peak Limiting | 0…1 (indexed) | On | 0:Off · 1:On | read-only through AU |
| 11 | Dithering | 0…5 (indexed) | Off | 0:Off · 1:16 Bits · 2:18 Bits · 3:20 Bits · 4:22 Bits · 5:24 Bits |  |
| 12 | Noise Shaping | 0…3 (indexed) | Optimized | 0:None · 1:Basic · 2:Optimized · 3:Weighted |  |
| 13 | Filter DC Offset | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 14 | Side Chain Triggering | 0…1 (indexed) | Off | 0:Off · 1:On |  |
| 15 | Unity Gain | 0…1 (indexed) | Off | 0:Off · 1:On | read-only through AU |
| 16 | Audition Limiting | 0…1 (indexed) | Off | 0:Off · 1:On | read-only through AU |
| 17 | Bypass | 0…1 (indexed) | Not Bypassed | 0:Not Bypassed · 1:Bypassed |  |
| 18 | Output Level | -30.00 dBTP … 0.00 dBTP | 0.00 dBTP | -30.00 dBTP / -22.50 dBTP / -15.00 dBTP / -7.50 dBTP / 0.00 dBTP |  |
| 19 | Lock Output | 0…1 (indexed) | Locked | 0:Unlocked · 1:Locked | read-only through AU |
| 20 | Receive Midi | 0…1 (indexed) | Enabled | 0:Enabled · 1:Disabled |  |
| 21 | Show Advanced | 0…1 (indexed) | Hide | 0:Hide · 1:Show | read-only through AU |
| 22 | True Peak Metering | 0…1 (indexed) | Show True Peaks | 0:Show Sample Peaks · 1:Show True Peaks | read-only through AU |
| 23 | Display Mode | 0…4 (indexed) | Slow Down | 0:Slow Down · 1:Fast · 2:Slow · 3:Infinite · 4:Off | read-only through AU |
| 24 | Meter Scale | 0…6 (indexed) | -48 dB | 0:-16 dB · 1:-32 dB · 2:-48 dB · 3:K-12 · 4:K-14 · 5:K-20 · 6:Loudness | read-only through AU |
| 25 | Loudness Time Scale | 0…2 (indexed) | Short Term | 0:Momentary · 1:Short Term · 2:Integrated | read-only through AU |
| 26 | Loudness Meter Scale | 0…1 (indexed) | Target +9 | 0:Target +9 · 1:Target +18 | read-only through AU |
| 27 | Loudness Meter Origin | 0…1 (indexed) | Absolute | 0:Absolute · 1:Relative | read-only through AU |
| 28 | Loudness Meter Target | -60 … 0 | -23 | -60 / -45 / -30 / -15 / 0 | read-only through AU |
| 29 | Loudness Integrated Peak Time Scale | 0…1 (indexed) | Max Momentary | 0:Max Momentary · 1:Max Short Term | read-only through AU |
| 30 | Loudness Recording | 0…1 (indexed) | Recording | 0:Paused · 1:Recording | read-only through AU |
| 31 | Loudness Auto-Reset | 0…1 (indexed) | Disabled | 0:Disabled · 1:Enabled | read-only through AU |


## Measured behaviour

### Ceiling / static transfer vs input peak (1 kHz sine, 2 dB steps; sample peak at the output)
- Output Level **0 dBTP** (factory): unity until 0 dBFS input; at 0 dBFS out peak **−0.03 dBFS**
  (GR 0.03 dB); at +6 dBFS out **−0.01 dBFS** with GR 6.01 dB. The ceiling holds at 0.00 dB
  sample peak; no overshoot was measurable with 997 Hz either (at 0 dBFS out −0.02; +3 dB in →
  out −0.02; +6 in → out −0.01). True-peak limiting kept the sample peak ≤ 0 dBFS throughout.
- Output Level **−6 dBTP**: everything is 6 dB lower (the Output knob is locked to the ceiling:
  lowering the ceiling lowers the whole signal) — out = in − 6 dB until the ceiling takes over,
  then out clamps at **−6.01 dBFS** vs input (GR 12.01 at +6 in). The ceiling itself is exact.
- Gain **+12 dB**: +12 dB of gain until the ceiling; at −10 in out is −0.02 (GR 9.98), at 0 in
  GR 12.01, then constant output 0 dBFS. So `Gain` is the drive into the ceiling.

### Attack / release (1 kHz burst −40 → +6 dBFS, 2 s, then back)
- **Gain reduction is applied at the burst's first sample** (measured gain −5.82 dB at t = 0,
  −6.02 by 0.2 ms) at every Attack setting: the lookahead (and true-peak detector) acts before
  the peak leaves the plug-in. The Attack knob did not change the onset in this test.
- Release from 6 dB GR, 10/50/90 %: default (Release 500 ms text) **60 / 283 / 882 ms**; fast
  (Release 10 ms) **45 / 171 / 512 ms**; slow (Release 10 s) **313 / 1766 / 3931 ms** and still
  −2.02 dB after 5 s. The knob's text is not the 10–90 time (500 ms text → 882 ms 10–90).
- Steady multitone (−20 dBFS per 1/3-oct tone): output gain −0.66 dB @20 Hz … −0.36 dB @16 kHz —
  a slightly frequency-dependent GR because the tone field's true peaks exceed the ceiling; the
  limiter is true-peak driven, not sample-peak driven.

### Not measurable through the AU parameter API (read-only)
Style (8 modes: Transparent, Punchy, Dynamic, Allround, Aggressive, Modern, Bus, Safe),
Oversampling (Off…32x), True Peak Limiting On/Off, Unity Gain, Audition Limiting, Lock Output,
Dithering/Noise Shaping were reachable as parameters but **Style/Oversampling/True Peak/Lock are
read-only in the AU** — Style cannot be automated at all. Dithering and Noise Shaping are
writable but their effect is below the audio we can separate (not measured). LUFS/true-peak
meters are GUI data, not parameters.

## GAP LIST against our Limiter (`crates/prowave-engine/src/fx.rs`, `LIMIT_PARAMS` line 223)

| area | Pro-L 2 (measured) | ours | gap |
|---|---|---|---|
| latency | **fixed 3115 samples (64.9 ms)** at 48 kHz, independent of lookahead | lookahead window 2 ms → reports 95 samples (fx.rs:522-535) | the master limiter's PDC behaviour differs by ~60 ms and the amount cannot be set; at minimum report the true latency we add, and decide whether to match the fixed figure |
| ceiling | **true-peak** ceiling (sample peak never crossed 0 dBFS on 997 Hz/1 kHz); exact at the Output Level setting | sample peak clamp to Ceiling, then hard `clamp(-ceiling, ceiling)` (fx.rs:2336) | true-peak (oversampled) detection and ceiling |
| drive/ceiling | Gain 0…30 dB into Output Level −30…0 dBTP, **locked** so lowering the ceiling moves the gain | Gain 0…24 dB, Ceiling −12…0, independent | output section semantics (lock / dBTP labels) and range |
| attack | Attack 0…10 s, but GR onset is instant due to lookahead; affects recovery | no attack control | add Attack (recovery law) |
| release | Release 0…10 s, program/style dependent; 500 ms text = 882 ms 10–90 | Release 10…1000 ms one-pole (fx.rs:2324) | range + law (10 s, style dependence) |
| lookahead | 0…5 ms control; the unit's internal latency stays 3115 | fixed 2 ms | control + (accept fixed internal latency) |
| styles | 8 styles (read-only in AU, so unmeasurable) | none | style menu: mastering "feel" |
| channel linking | Transients/Release 0–100 %, Center/LFE include/exclude | stereo linked by `max(|L|,|R|)`, no controls | linking controls; matters for stereo image at the ceiling |
| true peak / oversampling | TP on (default), oversampling Off…32x, read-only | none | TP detection + oversampling select |
| dither/noise shaping | 16/18/20/22/24 bit dither, 4 noise-shaping modes, DC filter | none | output stage for the master bus |
| metering | GR history with ceiling line, true-peak, LUFS I/S meters, dither/DC indicators | no LUFS, GR value only | master-meter publish (LUFS momentary/short/integrated + true peak) |
| auto gain | shown as no Auto Gain here; `Gain` is the control | Auto Gain appended (fx.rs:227) | UI parity only |

## Top behaviours for the one-to-one feel
1. **True-peak ceiling exactness**: the output never crosses the ceiling — that is what lets a
   mastering limiter be trusted and what our sample-peak clamp cannot yet promise.
2. **Lookahead + attack that grabs a transient without delaying the musical feel**: GR appears
   at the first sample (measured −5.8 dB at t = 0) and release is program/style dependent.
3. **The fixed, honest latency + the GR history display** (waveform history with GR band from
   the top, ceiling line, true-peak/LUFS meters): the visual feedback of how hard it is working
   is inseparable from the feel at the master bus.
