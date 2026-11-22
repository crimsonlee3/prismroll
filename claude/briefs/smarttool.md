# Team smarttool — five zones become seven, with the latch fix

Approved by Traven: `claude/SMART-TOOL-SPEC.md`, section "APPROVED". Seven zones: trim start, trim end,
fade in, fade out, gain, slice, move.

Work in `crates/prowave-app/src/track_tools.rs` (zone math) and `tracks_area.rs` (gesture handling), plus the
model/engine only for the new per-region **gain** field. Rules: `claude/briefs/COMMON.md`.

Order, one commit each with tests:
1. **Latch the zone on mouse-down** and use it for the whole gesture (the reported bug: pressing the edge and
   trimming moved the whole region because the zone was recomputed after the pointer moved).
2. **Slice zone** (bottom 25 % of height): hover shows a snapped slice line, click cuts at the snapped
   position; Option = no snap. Audio regions split (and give the right half its own start_frame, as region
   split already does), MIDI regions split notes and the region, pattern regions split at the stepped row.
   Snap comes from the project's Snap setting — reuse it, do not add a second snap.
3. **Gain zone** (top band between the fade corners): per-region gain in dB, drag up/down with a dB bubble,
   double-click resets to 0. Needs a `gain_db` field on `Region` (append to the project document with a serde
   default, old projects unchanged), and the engine applies it when the region is mixed (it is a per-region
   gain, before the region's fades), with a test that −6 dB halves the level.
4. **Cursors and hover affordances** for all seven zones, drawn on the region; the priority order above.
Tests: zone math at several region sizes and shapes; a real drag in the harness for trim (region length
changes, start moves, no move), fade, gain (level changes), slice (two regions, snapped positions); MIDI and
pattern slice; snap inheritance.
Screenshots: a hovered audio region in each zone (7 pictures) in Dark and Light, inspected.
