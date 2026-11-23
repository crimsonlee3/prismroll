# Design request — for Claude (design), back to the PMO (build)

From the PMO & Special Projects Office, 2026-11-22. Traven wants the **design** work done by Claude
(where the original plug-in mockups came from) to save build-side tokens; this office and its teams
then **build** from what comes back. Repository: `crimsonlee3/prismroll`, branch `pro-wave`.

## Read first
- `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` — the rulebook you wrote (tokens, type, spacing, motion).
- `claude/plugin-design/*.dc.html` and `png/` — the existing mockups. **Keep this family**; the build
  already matches its measurements (accent `#5b9bff`, window `#141a26→#07090d`, 44 px top bar, 34 px
  bottom bar, glass panels, 80 px knob).
- `claude/ASKS-LEDGER.md` — everything Traven has asked for and its state.
- `claude/briefs/*.md` — what each build team is doing now (so the designs fit the work in flight).

## The line on FabFilter (verified)
Take everything functional one-to-one: layout and arrangement of controls, the big-display workflow,
node and band-panel interaction, what each control does, ranges, curves, meter behaviour, analyzer
style, colour-coding that carries meaning. **Draw our own artwork**: no traced or pixel-copied knobs,
icons or graphics, no FabFilter names or logos. (CJEU C-393/09 §46–49; EU design reform May 2025
covers GUIs/icons; Pro-Q 4's visuals are inside the 3-year unregistered-design window.)

## Traven's words that drive this
"Our GUI looks cheap compared to what it could be — it needs to be more polished." · "I should feel
like I'm using the FabFilter EQ." · "Dynamic bands are too hard to use." · "Just the bunch of red lines
when doing gain reduction — everything else looks fine." · "The delay feedbacks don't show from the
different nodes… an animation so you can see where the delays go in the stereo field." · "The chorus
doesn't have the graphic movement." · "The smart tools need to be based on the drop-down with all the
tools." · "A black palette with a coloured mixer — as an option."

## What to design (in priority order)

1. **The main window, polished** — tracks area, control bar/transport, inspector, mixer, library.
   This is the "looks cheap" item: type scale with Inter + JetBrains Mono (being bundled now), spacing,
   radii, hairlines, hover/selected states, empty states. Logic's layout stays; make it look premium.
2. **Palettes**: Dark (today), Light, and **Black with a coloured mixer** — strip body = track colour
   at 10–16 % over black, header 22–28 %, fader cap/knob arcs/meter scale at full strength, Aux/Bus/
   Master fixed distinct colours, mute/solo/arm dominant over the tint. Show contrast on tinted strips.
3. **EQ, Pro-Q workflow**: empty start state; creating a band; the **dynamic band** (one-drag ring on
   the node and on the gain knob, shaded dynamic range on the curve, auto threshold); the compact band
   panel under the selected node; ±30 dB scale.
4. **Compressor**: one quiet GR trace instead of many red lines; the IN/GR/OUT block aligned with the GR
   number at its needle; 30 dB meter scale. Everything else stays as it is.
5. **Delay (Timeless-style)**: taps as nodes in time × stereo position, feedback echoes decaying,
   ping-pong alternation, how the animation moves; **Chorus/Phaser**: how the voices/notches move.
   Describe the motion (timing, easing, what drives it) — the engine publishes delay time, levels and
   LFO phase.
6. **Tracks-area tools**: icons and cursors for all 14 Logic tools (Pointer, Pencil, Eraser, Text,
   Scissors, Glue, Solo, Mute, Zoom, Fade, Automation Select, Automation Curve, Marquee, Flex), the two
   tool menus, and the **Smart Tool handles drawn on a hovered region** (fade corners + curve, trim
   brackets, loop handle, move highlight) for audio, MIDI and step-sequencer regions.
7. **Quick Sampler** window (waveform display, start/end/loop handles, play-mode pills, sample/
   envelope/filter sections) and **Auto Sampler** window (keyboard × velocity plan grid, run progress,
   result).
8. **TrueMIDI dock** in the piano roll.

## What to hand back
- Per screen: a `.dc.html` mockup + PNG at 1× and 2× in `claude/plugin-design/` (same as before), in
  Dark; Black + coloured mixer for the mixer screen; Light for one representative screen.
- **Measurements, not just pictures**: sizes, paddings, radii, stroke widths, colours (hex/rgba), type
  sizes/weights, and for motion: durations, easing, what value drives it. The build reproduces numbers.
- A short `claude/DESIGN-HANDOFF-2.md`: list of screens delivered, anything that needs a capability the
  engine lacks (so the PMO can ticket it), and any change to the design-system tokens.
- Commit to `pro-wave` under `claude/` only (that path is the PMO's; code is the build teams').

When it lands, the PMO assigns each screen to its build team and reports back to Traven.
