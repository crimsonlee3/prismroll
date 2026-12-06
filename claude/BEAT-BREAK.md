# Beat Break (Beat Breaker-style) — research brief for Claude

**Status:** not started. A first sketch of what "Beat Break" needs to be, for a later plan.

## What it is

Logic's **Beat Breaker** takes a region's audio, finds its slices (transients or a grid), and
plays those slices back as a pattern: repeat, reverse, gate or pitch each slice, on a division
of the bar, time-stretched to the project tempo.

## The shape we would build

- **Item/slice detection** from the region's audio: an onset detector (spectral flux or a
  simple envelope follower with hysteresis) to find slice points, with a manual "grid" mode
  (e.g. sixteenths at the project tempo) as the fallback.
- **A pattern** of steps (one per slice or per division), each with: on/off, repeat count,
  reverse, and a pitch offset in semitones (which needs a cheap pitch shifter, the same
  research as `PITCH-CORRECTION.md`).
- **Output**: the slices re-timed to the grid, so the loop stays in tempo with the project.
- **In the engine**: this is a **region-level** process more than an insert — Logic's version
  is an instrument/plug-in on a track that reads its region. Decide with the UI session whether
  it lives as a region editor (like the Step Sequencer) or an insert that reads the clip under
  it. Report the latency model either way.
- **Tests**: known slice positions on a synthetic click pattern; a repeated slice at 120 BPM
  against the grid; reverse and gate correctness; and a bounce that is identical between two
  runs (determinism).

## Open questions for the plan

1. Does the feature own its audio (a bounce of the region into the plug-in) or read the
   engine's clips live?
2. Slice detection on the audio thread or offline when the region is chosen? (Offline, cached
   in the project, is the likely answer.)
3. How the pattern is stored in the project file, and how it survives a tempo change.
4. What it does when the region is MIDI (Logic's takes audio; we can scope audio-only first).
