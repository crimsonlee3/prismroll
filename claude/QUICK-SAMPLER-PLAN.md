# Ticket G: the Quick Sampler window, overhauled

Traven, 2026-11-21: "**quick sample needs its ui overhaul**." Owner: GUI team (delivery).
`crates/prowave-app/src/quick_sampler_ui.rs` is 504 lines written before the design system existed:
it has its own private palette, its own knob drawing, no window sizing, no theme support, and its
controls are a subset of what the engine can already do. This ticket brings it in line and finishes
it — same bar as the plug-ins.

## Part 1 — the look (no new features in this part)

Rebuild the window on `fx_look`, exactly as the other stock plug-ins were rebuilt:

- 44 px top bar (logo, name, preset field with `‹ ›`, A/B, help, settings, close), a full-bleed
  **waveform display**, the glass control panel, 34 px bottom bar with MIDI Learn / Channel /
  bypass / **S M L XL**.
- The **theme palettes** apply (ticket F): Black, Dark, Light — no private colours left in the file.
- The waveform becomes the display the mockups imply for every plug-in: the whole sample drawn to
  the display width, the played part bright, the trimmed part dimmed, `start`/`end` drawn as
  draggable handles with value bubbles, the loop region tinted with its own handles, and the play
  head drawn while a note sounds (the analyzer tap already gives us level; the sampler needs a
  position, which is cheap to publish).
- Knobs from `fx_look::knob`; no local knob code. Every control gets a hover description in Help
  mode.
- Window resizes S/M/L/XL by the family scale factors; the display scales with it.

## Part 2 — the functionality

Everything Logic's Quick Sampler does for a **single sample**, in this order. The engine work is
called out explicitly because some of it is not a knob.

**Already real:** start/end, loop range and the four play modes (One shot / Loop / Gate / Sustain),
root key, tune (cents), gain, pitch tracking, ADSR, waveform display, drag-to-open, presets, saved
with the project.

**To add — engine (`prowave-engine/src/sampler.rs`), then the control:**
1. **Filter** per zone: cutoff, resonance, type (LP/HP/BP), plus its own envelope amount. The sampler
   has **no filter stage at all** today; this is DSP, not UI.
2. **Reverse**, **fade in / fade out**, **loop crossfade**.
3. **Velocity sensitivity** (how much velocity moves level, and optionally cutoff).
4. **Loop snap to zero crossing** (avoid clicks at the loop point).
5. **Normalize / "optimise"** (trim silence, normalize peak) as a destructive action on the loaded
   sample with an undo entry.
6. **Root auto-detect**: estimate the pitch of the loaded sample and set the root, with a button to
   apply it (and a note of the estimated note).

**To add — window only:**
7. **Sample info**: file name, length in seconds, sample rate, channels, root note.
8. **Drag a file onto the window** to replace the sample (the track-level drop already works; the
   window should accept it too).
9. **Loop-mode menu** already exists — show it in the display as a pill so the mode is visible
   without opening a menu.
10. **Zero-latency preview**: clicking the waveform auditions that part of the sample.

## Part 3 — the six-point bar

Same as ticket E: real `ParamInfo` for every control, design-system window with no dead controls,
factory + user presets with A/B/C/D, all strings in 16 locales, tests (parameter layout, a DSP test
per new effect — reverse, filter, crossfade, normalize — a window test, `assert_no_alloc`), and a
null/checksum test proving nothing else changed.

## Acceptance

- The window matches the family at M and XL, photographed in **all three palettes**, compared by eye
  against `claude/plugin-design/png/Main.png` and `Components.png` for the chrome and controls.
- No control in the window is disabled or inert: filter, reverse, fades, crossfade, velocity,
  normalize, auto-detect root and audition are all live.
- A loaded drum hit plays identically through the whole range with pitch tracking off, and loops
  without a click (measured: no discontinuity above the sample's own noise floor).
- `cargo test -p prowave-app --offline` and `-p prowave-engine --offline` green.

## Sequencing

**G** after **D** (GUI audit), before the bulk of **E** — the sampler is one window, and doing it
early means the audit's checklist gets applied to it by construction rather than retrofitted. It is
smaller than one E batch and it is a window Traven uses constantly.
