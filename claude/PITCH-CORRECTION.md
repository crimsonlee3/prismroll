# Pitch Correction (PitchCor) — research brief for Claude

**For:** Claude, to research and propose before we build. **From:** the Pro Wave session
(2026-12-06). **Status:** not started; we want a plan and a reference, not code yet.

## What we need

A real-time **pitch-correction insert** comparable to Logic's Pitch Correction (PitchCor):

- Mono first (a vocal insert); stereo later. It sits in a channel strip like any effect
  (`FxKind::PitchCor`), with per-parameter automation and the standard knob panel.
- **Snap to a scale**: chromatic, major/minor and the modes, with a root; a "Speed" (how fast
  it corrects) and an "Amount" (how far toward the target note).
- Low latency: this is a tracking insert, so one device block at most (a few ms), not a
  look-ahead pitch shifter's hundred ms.
- CPU: must coexist with ~50 other inserts on the audio thread, and with our block-based
  strip processing (see `docs/engine/BLOCK-STRIPS.md`): it is called once per device block.
- No GPL code copied into the product. If we use an open-source component, it must be
  permissively licensed (MIT/BSD/Apache-2.0) or used as an external binary we do not ship.
  LGPL is acceptable only if isolated as a dynamic library with relinking rights; GPL is not.

## What to research and report

1. **Pitch detection**: compare YIN/difference functions, McLeod's MPM, SWIPE', and
   autocorrelation with parabolic interpolation — accuracy on a vibrato'd voice, CPU per block
    at 48 kHz, octave-error behaviour, and how they handle a noisy or unvoiced input (the
   insert must pass a consonant through without granulating it).
2. **Pitch shifting** at low latency: PSOLA (time-domain, good for voice, needs a period
   estimate), phase vocoder (artefacts, but block-based and cheap), and the modern
   time-stretch families — **Signalsmith Stretch** (MIT), **Rubber Band** (GPL/commercial),
   **SoundTouch** (LGPL), **libsamplerate** (BSD). Report licensing, latency, quality on a
   monophonic vocal, and how each takes to a *semitones* control that changes per block.
3. **Formant handling**: whether the proposal preserves formants (a voice pitched up by 3
   semitones without formant correction sounds like a chipmunk). Report the cost of a formant
   shift stage.
4. **The scale model**: a note number from the detector (MIDI + cents), the target from the
   chosen scale, and a smoothing policy that does not step audibly. Report the ranges for
   Speed and Amount and what "zero" means (pass-through, exactly).
5. **A concrete recommendation**: the DSP graph, the parameter list with ranges and defaults,
   the latency in samples (including our oversampling, if any), the per-block cost estimate,
   the test signals (a sine sweep, a vibrato'd voice, a noisy voice, silence), and which
   parts we can write ourselves versus which need a vendored permissive library.

## Where it plugs in (for the plan)

- `crates/prowave-engine/src/` — a module like `deesser.rs` / `spreader.rs`: `PARAMS`,
  a state struct with `process(&params, l, r)`, `reduction_db`-style readouts for the window.
- `crates/prowave-engine/src/fx.rs` — `FxKind::PitchCor`, params, state, `from_name`
  (`"pitch correction"`, `"pitchcor"`, `"pitch corrector"`).
- `crates/prowave-app/src/fx_ui.rs` — the standard knob panel; a small note display (the
  detected note and how far it was moved) if cheap.
- `crates/prowave-app/src/stock_plugin_state.rs` — Logic's Pitch Correction state is not
  proven; map by name to defaults like the De-esser, and say so in the import report.

## What we already have that helps

- `crates/prowave-engine/src/eq.rs` has a working FFT (`spectral` module) if the phase-vocoder
  route is chosen; `crates/prowave-engine/src/pult_eq.rs` shows the oversampler and the
  fitting style; `deesser.rs` shows the state/readout shape and the test style (RMS levels).
- The engine processes strips a block at a time now, so a pitch shift with a fixed internal
  block (e.g. 512 frames) fits without new plumbing.

## Do not

- Do not start from GPL sources (Rubber Band's GPL build, aubio's GPL parts).
- Do not add look-ahead latency to the strip: it would move every track's PDC.
- Do not detect pitch per sample; the detector runs per block and the shifter interpolates
  between notes.
