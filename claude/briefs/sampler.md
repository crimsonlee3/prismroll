# Team sampler — Sampler + Auto Sampler: one-to-one with Logic, and the best-looking sampler on the Mac

Traven: "I need the Auto Sampler pretty much one to one to the Logic one. I need it to look better — the
best looking modern sleek sampler plugin." Boards: `claude/plugin-design/round2/AutoSampler-Run.dc.html`,
`AutoSampler-Result.dc.html`, and (Quick Sampler) `QuickSampler-2` if present; engine ticket **E6** and
**E7** in `claude/DESIGN-HANDOFF-2.md` §8b. Logic reference: Logic Pro 11 User Guide, "Auto Sampler" and
"Quick Sampler" (support.apple.com) — match the workflow one-to-one; draw our own artwork.

State to start from: `crates/prowave-app/src/auto_sampler.rs` (1,490 lines: solid core with 22 tests, a
plain-egui window outside the design system) and `quick_sampler_ui.rs` (504 lines, pre-design-system).

DO, in this order, one commit each:
1. **Auto Sampler window on the design system** (`fx_look`): plan display (keyboard × velocity grid, done
   cells filled, current one lit), progress + time remaining + cancel that still yields a usable partial,
   the glass control panel with Logic's controls (source track, note range + step, velocity layers, round
   robins, note length/sustain/release, loop detect + crossfade, auto-trim, normalise, instrument name and
   folder), result view that opens the built instrument. Every control wired or disabled with a reason.
2. **Quick Sampler window** to the same standard + engine E6 (filter stage, reverse, fades, loop
   crossfade, zero-crossing snap, normalise, root detect, playhead), appending parameters only.
3. **Sleek pass**: the sampler family should be the best-looking sampler on the platform — follow the
   design system's tactile pass (§8a) and the boards' measurements exactly; typography via the bundled
   fonts once team gui lands them.
4. Tests: a 3-note × 2-layer plan renders, maps and plays without silence; loop detection finds a loop
   in a synthetic sample; the window tests for the plan grid and progress.
Constraints: his own projects and samples are untouchable; the rendered samples belong to whoever owns
the source instrument (keep the module header note); no renumbering existing parameters.
