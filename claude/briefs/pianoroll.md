# Team pianoroll — the piano roll, easier on the eyes; the TrueMIDI dock, fixed

Traven: "the piano roll needs to be easier on the eyes, and the TrueMIDI UI is still messed up."

Scope: `crates/prowave-app/src/piano_roll.rs` (and `fx_look.rs` primitives if a component is missing, kept
small), locales. Reference for intent: `claude/piano-roll-v4.md`, `claude/PIANO-ROLL-STAGE-2.md`, and the
design system `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` tokens (the piano roll must read as the same family).

1. **Easier on the eyes** (do this first, it is the complaint):
   - Contrast and hierarchy: the grid must recede (hairlines, low-contrast bar lines, a slightly stronger
     beat line), notes must be the brightest thing, black-key lanes distinguishable without being loud.
   - Note rendering: rounded, velocity shown by colour *and* height/opacity (not colour alone), selected
     notes clearly ringed, muted notes dimmed (they already are), playhead unmistakable.
   - Density: fewer competing lines — drop the lightest grid subdivisions unless zoomed in; the octave
     line and C labels readable at a glance.
   - Typography: mono numbers for ruler and velocities once team `gui` lands the fonts; 11–13 px scale.
   - Both palettes (Dark/Light/Black) legible; 1024×700 usable; no control clipped.
2. **The TrueMIDI dock fixed** (it is a side panel in the same file): lay it out on the design system — a
   proper header, the health chip, Choose audio / Record, the progress state, KEY/TEMPO/METER readouts,
   quantize, the parts list with Open/Split — nothing overlapping, nothing clipped at the dock's narrowest
   width, every control live or disabled with a hover reason. If a control cannot do anything yet, say so
   in the report instead of drawing it.
Tests: a window test for the dock at its narrow width; a test that the piano roll draws at 1024×700 without
overflow. Screenshots before/after in `claude/shots/pianoroll/`, inspected, both palettes.
