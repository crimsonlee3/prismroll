# Traven's decisions, 2026-11-23 — and what they unlock

1. **Build the seven analog units — YES.** 1176, LA-2A, VCA/SSL bus, dbx, Neve 73, API 560, Pultec EQP, from
   the approved board (`claude/plugin-design/round2/Analog-Faceplates.dc.html`) and
   `claude/ANALOG-LOGIC-CONVERSION.md`. Ticket **L1**, team `analog`.
2. **Smart Tool trim hides content — YES.** Trimming an audio region's start must hide content, not re-anchor
   it (Logic/Studio One behaviour): the region keeps its `start_frame` offset and gains a content offset, so
   dragging the start back reveals the audio again. Ticket **S1**, model + engine + Smart Tool.
3. **A real per-region gain stage for MIDI/instrument tracks — YES.** Today MIDI region "gain" is velocity
   scaling; it becomes a true gain stage applied to the track's output. Ticket **G1**.
4. **Perf — PMO decided: finish the plug-ins first.** He did not pick between the two, and the analog build plus
   the two model tickets are already in flight; the live-track buffer + multi-core graph start immediately
   after them, not before. If he wants them sooner he says so and they jump the queue.
5. **Logic's own plug-ins (SilverVerb, ChromaVerb, Flanger, Arpeggiator) — Claude is building those UIs and
   handing them over.** Do not design them here; when the handoff arrives it becomes a build ticket like the
   analog set. Until then they stay named-but-not-restored in the import report, which is honest.
