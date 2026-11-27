# Q26 — Linear phase for the stock EQs

Traven: *"we need linear phase mode for plugins, especially with EQ and stuff."*

A per-instance **Linear Phase** switch is appended to the stock EQs. It is a real symmetric FIR
designed from the same magnitude response, not an all-pass; the delay it introduces is reported
through the same latency the mixer's PDC reads.

## The switch

| unit | parameter index | appended after |
|---|---|---|
| Channel EQ (and Multi-Band EQ, same engine) | **136** (`eq::LINEAR_PHASE`) | the Q27 Input/Output trims (134/135) |
| Graphic EQ | **13** (`eq::GRAPHIC_LINEAR_PHASE`) | the Q27/Q34 Input/Output trims (11/12) |

Nothing before them moved. Both default to **0 dB / minimum phase**, so every saved project and
automation lane opens exactly as before. The Graphic EQ's first thirteen parameters are still the
entries of `analog::GRAPHIC_PARAMS` (read by index in `eq::GRAPHIC_PARAMS`), so the analog module
and the extended list cannot drift while `analog.rs` is owned by another port.

## The FIR

`eq::linear::Fir` — 4096 taps, symmetric, group delay **2048 samples**.

1. Evaluate the minimum-phase biquad cascade's magnitude on a 4096-point FFT grid (the same
   `design`/`Sec` machinery the minimum-phase EQ uses, up to four sections per band).
2. The zero-phase impulse response is the inverse transform of that real, non-negative magnitude
   (Hermitian spectrum). The design FFT is an in-place radix-2 implementation.
3. Rotate by half a buffer and apply a symmetric Hann window; normalise at the target's strongest
   bin so the Hann window's DC loss does not move the pass band.
4. Store the coefficients reversed and run a contiguous dot product against a doubled delay line
   (the last 4096 samples are always one slice), with four accumulators per channel. That is the
   only optimisation over the reference design; the transfer function is the symmetrical one.

A symmetric FIR has a constant group delay and a linear phase; the phase at frequency `f` is
exactly `-2π f · 2048 / fs`. Nothing is faked with an all-pass network.

Design is allocation free (all scratch on the stack, the state is inside the boxed `EqState`) and
is rate limited to **one rebuild per 50 ms** while a band moves; the first sample after the switch
turns on designs immediately. The benchmark's design cost is 0.6–1.0 ms under load. The time-varying
spectral bands are **not** part of the static magnitude: while Linear Phase is on the FIR replaces
the whole band path and the spectral section is bypassed. This is stated on the hover text of the
switch and in the module docs.

## Latency and PDC

- `FxKind::ChannelEq.latency_samples_with(params, sr)` returns **2048** while the switch is on
  (else the spectral STFT's latency, else 0); `FxKind::GraphicEq` returns 2048 while its switch
  and IN are on, else 0. The mixer's PDC path in `engine_sync.rs` already reads
  `kind.latency_samples_with`, so a strip compensates the moment the switch is moved.
- `EqState::latency_samples()` and `GraphicEq::latency_samples()` return the same number for the
  per-instance path (`Fx::latency_samples`).
- 2048 samples = **42.7 ms at 48 kHz**, 21.3 ms at 96 kHz; the sample delay is constant, so the
  time halves with the rate. This is the honest cost of linear phase at a 31.5 Hz band; the
  switch's hover text names the delay.

*The order called this `set_latency_samples`; there is no setter with that name in this codebase —
the effect reports its delay through `latency_samples_with` / `latency_samples`, which is what the
mixer and `engine_sync` read. No API was renamed.*

## Measured

Representative Channel EQ setting: 60 Hz low shelf +4 dB, 1 kHz bell +6 dB, 10 kHz high shelf
−4 dB. `--example linear_phase_bench` (release, thread CPU time):

```
magnitude  linear vs minimum phase: worst 0.350 dB at 27 Hz over 160 points, 25 Hz - 19 kHz
latency    linear 2048 samples (42.7 ms), minimum phase 0
cpu        minimum phase ~0.2-1.0 us/sample (0.5-2% of one 48 kHz core)
           linear phase  ~5.8-8.6 us/sample (28-41% of one 48 kHz core)
           4096 taps x 2 channels = 8192 MAC/sample
design     ~0.6-1.0 ms per FIR rebuild (once when the switch turns on, then at most 1 / 50 ms)
```

The CPU figure was taken with `CLOCK_THREAD_CPUTIME_ID` while other builds were running on the
machine; it is the cost of the convolution itself (the delay line and taps are 48 KB per instance,
more than L1, so it is memory-bound). The worst magnitude error is at the lowest band edge, where
4096 taps give 11.7 Hz bins at 48 kHz; the contract's 0.5 dB is met with 0.15 dB of margin.

Unit tests (all in `eq.rs`):

- `linear_phase_is_an_appended_switch_and_reports_its_latency` — indices, defaults, both latency
  paths.
- `linear_phase_fir_is_symmetric_about_its_latency` — the taps mirror around 2048.
- `linear_phase_magnitude_matches_the_minimum_phase_eq` — worst **0.286 dB at 45 Hz** on the test
  setting (printed by the test).
- `linear_phase_flat_is_a_pure_delay` — an impulse leaves at exactly 2048 with unity height, and
  no energy before it.
- `graphic_linear_phase_switch_reports_latency_and_keeps_the_curve` — the Graphic EQ's switch,
  2048-sample latency and the curve within 0.5 dB at 500 Hz–4 kHz.

Full engine suite: **464 passed, 0 failed**; app suite: **1217 passed, 0 failed** (including the
16-locale coverage test, which the new "Linear Phase" label had to pass).

## UI

- **Channel EQ / Multi-Band EQ:** a "Linear Phase" toggle in the bottom bar beside Auto Gain. It
  goes through the same `Edit`/automation path as a knob and is disabled while its lane is played.
- **Graphic EQ:** "LINEAR PHASE" (MIN / LINEAR) in the Advanced drawer, beside the EQ IN switch.
- The label is translated in all 16 locales; the latency is shown as numbers, not prose.

## What is not done

- The FIR is rebuilt on the audio thread (allocation free, rate limited). A future change can hand
  it in from the UI thread, as Space Designer's convolver does, and remove the 50 ms rebuild window.
- Spectral dynamics are bypassed in linear phase (the FIR is designed from the static curve only).
- No linear-phase mode on the other stock EQs (Console/Pult) yet; the same `linear::Fir` can serve
  them once their ports land.
