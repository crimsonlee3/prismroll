# Team spectral — EQ spectral dynamics (Pro-Q 4 "spectral dynamics" equivalent), engine ticket E1

Traven named this one explicitly. Design: `claude/DESIGN-HANDOFF-2.md` §0 note 2 and §8b **E1**; board
`claude/plugin-design/round2/EQ-4-Spectral.dc.html`. Pro-Q 4 manual: https://www.fabfilter.com/help/pro-q/
(spectral dynamics section) — match behaviour, draw our own artwork, no names/logos.

What to build, in the engine (`crates/prowave-engine/src/`), with the UI exposing it:
1. **Per-band spectral dynamics**: for a band in spectral mode, the gain is applied **per FFT bin**
   inside the band's frequency range, driven by each bin's own level against the band threshold
   (STFT with overlap-add; a low/medium/high resolution choice — e.g. 1024/2048/4096 — with the
   resolution exposed as a per-band or global setting).
2. **Correct overlap-add**: Hann or sqrt-Hann analysis+synthesis with 75 % overlap; unity gain through
   the band when below threshold (a null test on a band with no dynamics must stay bit-close); no
   zipper noise; parameter smoothing per frame.
3. **Latency**: report the STFT latency through the effect's `latency()` so PDC compensates; a bypassed
   or non-spectral band adds nothing.
4. **Display data**: publish the per-bin gain (or the band's instantaneous gain curve) wait-free so the
   window can draw the shaded spectral area; no allocation or locks on the audio thread
   (`assert_no_alloc` test).
5. **Tests**: a steady tone inside the band above threshold gets reduced by the expected dB and a tone
   just outside the band's range does not; a sweep shows the reduction following the band; a
   band with no dynamics nulls within −100 dB against the static EQ at the same settings; latency is
   reported and compensated (existing PDC tests style); CPU sanity (report µs per block).
6. Keep the existing static/dynamic (broadband) band behaviour unchanged; spectral is an additional
   per-band mode, appended parameters only (no renumbering), old projects null-test identical.

Working rules: see `claude/briefs/COMMON.md` (env, shared build cache, one change → test → commit → push,
`assert_no_alloc`, format migrations with tests, i18n for strings).
Explain the DSP you chose in the report: window, frame size, overlap, how per-bin gain is smoothed, the
measured reduction accuracy and the latency in samples at 48 kHz.
