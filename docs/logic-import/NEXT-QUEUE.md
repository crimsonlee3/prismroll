# Queue — Traven, 2026-11-23 (stated during the Logic-import phase)

His words are quoted; where I describe Logic's behaviour it is from the manual and the
reference photos, and anything I have not verified is marked **verify**.

**Traven's order, 2026-11-23:** Q2 → Q3 → Q5 → Q1. Q4 is folded into the import phase now. Q6 is
tracked but not picked, so it waits.

**Done:** Q7 (piano roll lane contrast), Q2 (Quick Sampler Optimized/Original), Q3 (favourite
folders), Q1 (drag ghost). **Next:** Q5 (mixer signal-flow order + click-through to the bus), then
Q6.

---

## Q1 — Drag-and-drop preview: Logic's animation, from the file browser and Finder

> "we need to do a better animation for drag and drop it needs to be more similar to Logic's
> animation when you drag and drop from the file Explorer"

Logic shows a translucent ghost of the region under the pointer, the track it will land on lit
up, and a vertical insertion line at the bar where it will start; the ghost carries the file name
and length. Dropping inserts at that bar, at that track.

- **Where:** `tracks_area.rs` + `drop_import.rs` + `drag_drop.rs` — `9c0a7c7`/`e2c8e65`/`e7a907a`.
  **Met for browser drags** (screenshot `docs/logic-import/shots/drop-preview.png`). A macOS Finder
  drag shows no live ghost: winit 0.30 reports only the drop, not the hover, so a Finder drop lands
  at the right bar without a preview. A platform hover hook is a separate ticket.
- **Accept:** a dragged file paints a ghost with name and target bar, lights the target track, and
  the region lands exactly where the ghost showed; a screenshot test (`--screenshot`) plus a click
  test for the drop bar.
- **Size:** M. No dependency.

## Q2 — Quick Sampler drop asks Optimized or Original

> "in quick sampler the drag and drop right when you drag and drop from the file Explorer it should
> give you that optimized or original the same way logic kind of does and ask you how you want it"

A drop on a software-instrument track should ask, the way Logic does, whether the sample comes in
optimised or as-is. **What Optimized is, per Apple's own description of Quick Sampler** (not my
paraphrase): it analyses the content, optimises its tuning and loudness, searches for loop points
and cuts silence. Quick Sampler has no tempo parameter, so **no tempo detection is part of this** —
that would be a Smart Tempo feature.

- **Where:** `quick_sampler_ui.rs`, `main.rs` (`quick_sampler_for`), `inspector::use_sampler`,
  `sampler_load.rs`.
- **Verify:** Logic's exact wording and options before building — do not invent a dialog.
- **Accept, met** (`9c0a7c7`): dropping a file on a software-instrument track asks; Optimized cuts
  edge silence, roots at the detected fundamental without resampling, loops the played part,
  normalises it, and the sampler plays at the detected pitch; Original leaves the file and the zone
  untouched; cancelling leaves the track alone; the file is never rewritten.
- **Size:** M–L (the analysis is the work). Depends on Q1 for the drop itself.

## Q3 — Favourite folders in the file browser

> "in File Explorer, I should have a way to, like, favorite a bookmark folder, so I don't always
> have to go through a bunch of folders"

- **Where:** `crates/prowave-app/src/file_browser.rs` plus the settings that already persist
  (`audio_prefs`, `recent_files`), a "Favourites" section above the tree, star/unstar inline.
- **Accept:** starring a folder puts it at the top, it survives a restart, and a missing favourite
  is shown as unavailable instead of vanishing silently.
- **Size:** S–M. No dependency.

## Q4 — A plug-in's window opens when you insert the plug-in

> "when I load a plugin, the interface needs just pop up … right now I'm having to go click and pop up"

Logic opens the plug-in window on insert.

- **Where:** every path that inserts an effect — `plugin_picker.rs`, `fx_ui.rs`, `mixer.rs`,
  `menus.rs` — sets `mixer.fx_window = Some((track, slot))`; the hosted-AU path already does this
  for the hosted browser (`main.rs` demo path sets it), so most of it is wiring.
- **Accept:** inserting from the mixer, from the picker and from the menu opens the window; a
  second insert replaces the shown window; closing it does not close the plug-in.
- **Size:** S. **Fold into this phase's usability item** rather than the queue.

## Q5 — The mixer shows the signal flow, and a send takes you to its bus

> "When I'm looking at the mixer view. If I have a track going to Stereo Out, to the right of that
> track in the mixer view I should be seeing the Stereo Out … now if I have it going to a bus I
> should be seeing that bus to the right of it. This is on the side panel view. If I have sends on
> there and I click on one send, that right channel should show the send so that I can mess with
> that send if I need to, plug in, I can do any edits"

Clarified 2026-11-23. This is **not** a routing column and **not** an arrange-view chip — those were
my guesses. It is the mixer laid out the way Logic lays it out, plus navigation:

1. **Strips in signal-flow order:** the tracks (in arrange order), then the Aux strips (by bus),
   then Stereo Out, then Master. So a track's destination is always the strip to its right, and a
   bus is to the right of the tracks that feed it. One strip per bus — a bus is not duplicated
   beside every track that sends to it.
2. **Clicking a send slot jumps to the bus it feeds:** that strip is selected and scrolled into
   view, so its inserts and fader can be worked on immediately. Same for the output: clicking a
   track's Output slot takes you to the bus or Stereo Out it runs into.
3. **The send itself stays editable in place** (level, pre/post) — the click navigates, it does not
   replace the send's own control.

- **Where:** `crates/prowave-app/src/mixer.rs` — `StripKey` ordering (today every track is a strip
  in arrange order, with Aux among them), the strip selection/scroll state, and the send and output
  slots' click handling.
- **Depends on:** the imported routing graph from `team/routing` (a flow order drawn from a graph we
  do not import would be a dead control).
- **Accept:** with a project where track 1 → Bus 3 and tracks 2–3 send to Bus 3, Bus 3's strip sits
  to the right of the tracks and only once; clicking track 1's Output slot selects Bus 3; clicking a
  send on track 2 selects the same strip; the send's level is still editable where it is; a project
  with no sends shows tracks then Stereo Out, nothing invented.
- **Size:** M (ordering is small; the click-through and scroll-into-view is the work).

## Q6 — A track knows whether it is mono or stereo

> "tracks need to automatically know when something needs to be stereo or mono"

Logic gives every strip a channel format, mono or stereo, chosen from what is on it — the audio
file's channel count, the instrument's samples — and shows it at the bottom of the strip.

- **Where:** `model.rs` (a format per track, next to `TrackKind`), `engine_sync.rs` (`Route`… the
  engine route already carries `stereo`), the audio import path (`import.rs` knows the file's
  channels) and the instrument paths (`quick_sampler`, `instrument`).
- **Accept:** a mono file imports to a mono track and plays its one channel down the middle; a
  stereo file to a stereo track; a stereo file dropped on a mono track is reported, not silently
  summed; the format is visible and changeable, and changing it is not a no-op.
- **Size:** M. Pairs with Q5 (the format indicator sits on the same strip).

---

## What is *not* in this queue but came out of the phase

- Three `flex_edit` tests fail on build 45 itself (`quantize_moves_the_hits…`,
  `pitch_is_corrected…`, `a_region_can_follow_the_project_tempo`). They are item 6's starting
  point, and the QC gate cannot pass until they are fixed or waived.
- The phase file's auth recipe (`AUTH=$(cat …)`) is wrong — the file is a script, run it.
- Traven's `test 3.logicx` has **no automation of any kind** (13 empty Automation sequences), so
  automation placement can only be validated against the projects that do carry lanes.

---

## The six projects that carry automation (found by `lead-automation`, names only)

Real plug-in parameter lanes, which is what item 2 and the stock map both need:

| Project | Points | Where |
|---|---|---|
| `All Angels C#min.logicx` | 633 | 1 fader + 632 plug-in, insert slot 1 |
| `Last Mile 150 E min.logicx` | 62 | plug-in, slots 1 and 3 |
| `Navbiii 115.logicx` | 9,717 | plug-in, slot 3 |
| `Seeing Double 140.logicx` | 10 | fader only, across 5 strips |
| `almost sure.logicx` | 1 | fader |
| `falling Girls.logicx` | 2 | fader, two strips |

`test 3.logicx` has none, so validation happens against these three, on copies, by name.

## Q7 — Piano roll: the alternating rows need to read apart in the dark themes (DONE)

> "in the darker themes, the piano role. The alternating kind of colors … one of them's got to be a
> little bit lighter gray"

Measured, the black-key lane against the natural-key lane was **1.04–1.09:1** on the three dark
palettes and 1.20:1 in Light — so the complaint was only ever true of the dark themes. Every dark
palette now lifts its black-key rows by the step that lands nearest 1.20:1 (Dark 19, Black 24,
Classic 24), and the contrast test fails below 1.12:1 or above 1.30:1 so it cannot drift back.
Evidence: `claude/shots/pianoroll/`.
