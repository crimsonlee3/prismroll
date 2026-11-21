# Team autosampler — Auto Sampler overhaul

State (verified by the PMO, 2026-11-22): `crates/prowave-app/src/auto_sampler.rs`, 1,490 lines,
committed by the delivery session in `8d2586d`. **Part A (core) is solid**: plan, loop detection,
silence trimming, zone building — 22 tests. **Part B (the window) is a plain egui window**: 0 uses
of `fx_look`, so it is outside the design system and looks like a different program.
Traven asked who is overhauling it: nobody was. This is that team.

Logic reference: Logic Pro 11 User Guide, "Auto Sampler" (support.apple.com) — cite the URLs.

1. **Window on the design system** (`fx_look`): top bar, a display that shows the plan as a
   keyboard × velocity grid (which notes/layers will be sampled, done ones filled in, the current one
   lit during a run), the glass control panel, bottom bar. Both themes; S/M/L/XL.
2. **Logic's controls**, each wired: source track, note range + interval, velocity layers, round
   robins, note duration / sustain / release tail, loop detection on/off with crossfade, auto-trim,
   output instrument name and folder, normalise. Anything the core cannot do yet: add it to the core
   with tests, or disable it with a hover reason — no dead controls.
3. **A run you can watch and stop**: progress per note, time remaining, cancel that leaves a usable
   partial instrument, and preview (play the captured zone under the mouse).
4. **Result**: the built Sampler instrument opens in the Quick Sampler/Sampler window afterwards and
   plays; test that a small plan (3 notes × 2 layers) renders, maps and plays without silence.
Keep Part A's behaviour and tests intact. The ownership note in the module header stays.
