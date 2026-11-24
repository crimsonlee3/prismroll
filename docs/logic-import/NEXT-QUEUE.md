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

**Sharpened 2026-11-23 after `lead-workflow` read it against the code. Two corrections to my own
ticket:**

- The engine's `Route` does **not** carry a strip format (`routing.rs:35` is
  `{ bus_in, output, sends }`); the only `stereo` nearby is `MonitorTrack::stereo`, which is about
  input monitoring, not playback. So this needs a real engine change — a format on `Route` (or a
  `SetFormat` command), its `PartialEq`/`sanitized`, and the fold in `mix_strips`. **Size is M–L,
  not M**, and `crates/prowave-engine` is in scope.
- The format must be derived from the **file header** (`AudioFile::channels`), not from a decoded
  sample: mono is lost at decode today (`SampleData` is `Vec<[f32;2]>`, mono is duplicated to
  `[s, s]`). Detection is cheap; only playback needs the engine.

**Decided (phase lead, 2026-11-23):**

| # | Question | Decision |
|---|---|---|
| 1 | Derivation per kind | Audio from `AudioFile::channels`; Quick Sampler from its source file; Sampler/SFZ/EXS stereo if any loaded sample is stereo; synth/SoundFont/AU/Drummer stereo; Aux/Bus/Stereo Out stereo; External MIDI/VCA/Folder none |
| 2 | Derived vs chosen | The user's choice persists and wins; derive only when the project has no saved value. A later sample load never flips a format the user set |
| 3 | Stereo file dropped on a mono track | Summed to mono **and reported** in the status line and Import Report. Not silently, not by rewriting the route, not by refusing the drop |
| 4 | Downmix | `(L+R) × 0.5` into both channels at unity; a stereo strip passes L/R untouched. The test is `L == R` |
| 5 | Control | A two-state `Mono`/`Stereo` button in the channel strip's footer beside M/S (Mixer and Inspector), click cycles, hover says it. No new row, so Q5's height maths is untouched |
| 6 | Persistence | `TrackDoc.format: Option<String>` ("mono"/"stereo"), serde default = derive; round-trips through `project_io::{to_doc,from_doc}` |
| 7 | Recording | Out of scope. The format is playback of what is on the track; `input_stereo` keeps controlling recording |
| 8 | Evidence | Engine tests: mono file on a mono track renders `L == R`; switching a stereo track to mono changes the render and switching back restores it; the format round-trips through save+load. Plus a `--screenshot` of the strip button |

**The no-change case is part of acceptance:** a project that has no saved format must render exactly
as it does today (stereo), or the change is not done.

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

---

## Q8 — Pick several files and drag them in together (samples, stems)

> "we multi drag in samples / stems, the ability to pick and drag"

**Traven, 2026-11-23.** The browser selects one file; a drag carries one path
(`drag_drop::DragFile`), so a folder of stems or a handful of samples means one drag each.
He wants to pick several and drag them as one gesture.

**Decided (phase lead):** match Logic, which is what he means by "the ability to pick and
drag":

1. **Selection:** Shift-click a range and Cmd/Ctrl-click to add or drop, in the browser's file
   list, with the selection visible (the row highlight, plus "3 files" in the status or the
   browser footer). A drag started on a selected row carries **the whole selection**; a drag
   started on an unselected row carries just that row.
2. **The payload becomes a list, not a path** — `DragFile { paths: Vec<PathBuf> }` — so the
   ghost, the Quick Sampler question and the import all read one shape. The OS drop path
   arrives as a list already.
3. **Where they land:** one new audio track per file, each region starting at the **same drop
   bar** (that is what makes a stem set line up), named for its file, in the order the files
   were selected. Not sequential — a stem set must stay aligned, and Logic does the same.
4. **The Quick Sampler question** is asked only when a **single** file is dropped on a
   software-instrument track; a multi-file drop always makes audio tracks, because that is
   what stems are.
5. **Failure:** a file that cannot be opened is left out and **named** in the status line; the
   others still land. Nothing is dropped silently, and a failed multi-drop never leaves a
   half-made track.

- **Where:** `drag_drop.rs` (payload), `file_browser.rs` (selection and the drag start),
  `tracks_area.rs` (`drop_preview` over N files: one ghost per file, or one ghost plus a
  count), `drop_import.rs` (`plan`/`apply`/`import` over a list), `import.rs`
  (`place_audio_region` per file).
- **Accept:** Shift/Cmd-click selects several files; dragging one of them carries all; the
  ghost shows what will land; dropping 3 files at bar 5 makes 3 tracks with 3 regions all
  starting at bar 5, each named for its file; a 4th file that cannot be read is named in the
  status line and does not stop the other three; a single file on an instrument track still
  asks Optimized or Original.
- **Size:** M. Independent of the install; lands in the next build.

---

## Q9 — Track stacks, with the summing options

> "track stacks as well with the summing options"

**Traven, 2026-11-23**, said in the same breath as Q8 (multi-drag). What already exists, so the
ticket is about the gap and not the whole feature:

- `model::create_track_stack(picked, summing)` builds **folder** and **summing** stacks, with a
  new bus for summing (`free_bus`, skipping buses in use), children re-parented, a parent that
  cannot be deleted by deleting one child, and release putting the children back on Stereo Out.
  Covered by `a_folder_stack_gathers_the_picked_tracks_under_a_parent`,
  `a_summing_stack_is_an_aux_strip_that_its_children_send_to`,
  `the_summing_bus_skips_buses_in_use`, `releasing_a_summing_stack_sends_its_children_back_to_stereo_out`,
  `folding_a_folder_stack_hides_its_children_only`, `a_track_stack_wraps_the_track_and_can_be_released_again`.
- `stack_dialog.rs` is Logic's own dialog: folder or summing, with Apple's two descriptions, opened
  by **Track ▸ Create Track Stack…** when two or more tracks are selected.

**Two readings, and which one is true decides the work:**

1. **It should be reachable from the multi-drop** (Q8): drop six stems, and be offered "make a
   summing stack of these" — one bus, one fader for the group. That is not built.
2. **The existing stacks are missing something** — for example the mixer does not group the
   children, the summing Aux does not appear where it should, folding does not work in the
   tracks area, or the dialog is not reachable from where he is looking.

**Decided (phase lead):** build (1) only after Traven says it is what he meant; if (2), the
first job is to reproduce it — the six tests above are the contract, so a bug will be in what
they do not cover. Either way this lands after Q8, on the same base.

---

## Q10 — Hide duplicate plug-ins (the same product as an AU and a VST3)

> "Let's also build in a high duplicate. Instruments in mixing plugins, especially if we have the AU
> version in a VST3, we should be able to toggle on to like auto hide that or something."

**Traven, 2026-11-23.** A product installed in more than one format appears once per format in the
Audio FX menu and the Instrument menu. On his Mac, Audio Units dominate (1001 components) while
VST3 is rare (2 bundles), so the AU is almost always the one he wants.

**Decided (phase lead):**

1. **A toggle, persisted, in both places he meets the list**: the **Plugin Manager** (where he can see
   everything) and the picker menus (where he picks). Default **on** — hide duplicates — because a
   duplicate list is noise until someone wants the other format.
2. **Duplicates are grouped by product, not by file**: same manufacturer and same name, case-insensitive,
   ignoring formatting suffixes like `(m)` / `(s)` / `x64` when they are the only difference. A product
   named differently in each format is not a duplicate — do not guess.
3. **Preferred format order**: **AU → VST3 → CLAP** on macOS; **VST3 → CLAP → AU** elsewhere. The kept
   entry is only the default choice; the picker shows which format it is (an `AU`/`VST3`/`CLAP` tag on
   the row) so the list never becomes anonymous.
4. **Nothing is hidden silently.** With the toggle on, the Plugin Manager still lists every format, with
   the non-preferred ones marked as hidden from the menus, so he can find the VST3 when he wants it and
   switch which one the menus offer for a product. That is the "or something" that stops a hidden
   plug-in from becoming an invisible one.
5. **The Logic import is untouched**: it matches Audio Units by identity and name because that is what a
   `.logicx` names. This item changes menus, never the importer.

- **Where:** `plugins.rs` / `hosted_plugins.rs` (the catalog and its grouping), `plugin_picker.rs` (the
  menus and the format tag), `plugin_manager.rs` (all formats listed, the hidden ones marked, the
  toggle), plus the settings file the other view preferences already use, and 16 locales for the new
  strings.
- **Accept:** with a product installed as both AU and VST3, the Audio FX menu shows it **once**, tagged
  with the format it will load; turning the toggle off shows both; the Plugin Manager shows both either
  way and says which is hidden; the choice survives a restart; a product whose two formats have
  different names is not merged; the Logic import still matches AUs exactly as before.
- **Size:** M. Independent of Q8 — it touches the plug-in surfaces, not the drag or the browser.

---

## Q11 — The tempo field, and resizing the track lanes

> "that main toolbar menu being jacked up, especially the BPM. I double click there, why is the main BPM
> still in there, I'm trying to type right — that needs to go away when I double click there. And when
> you're going through the BPM it shouldn't be going through decimals unless you go in there and type a
> decimal; dragging up and down should just be doing whole numbers. … for the sequencer playlist view,
> where you have your tracks, you should be able to make them bigger up and down, and wider/longer left
> and right … all those things in the menu need to be added."

**Traven, 2026-11-23**, while testing 0.4.0. Three quality-of-life fixes and one menu gap:

1. **Double-clicking the tempo field must clear it** so typing replaces the value instead of appending to
   it. (Selecting all on focus is not enough for him — he wants the old value gone.)
2. **Dragging the tempo changes whole BPMs, not decimals.** Fractional tempo only when typed. Today the
   drag walks through decimals, which he calls out explicitly.
3. **Track lanes resize**: taller and shorter per track (a drag on the lane's bottom edge, and a global
   "make all tracks bigger/smaller"), and wider/longer horizontally (the timeline zoom he can already
   reach, given a menu entry and consistent keys).
4. **Those actions belong in the menu**, not only on a drag handle: bigger/smaller tracks, zoom in/out,
   zoom to fit — wherever Logic puts them, so they are findable.

- **Where:** `menus.rs` (entries), `tracks_area.rs` (lane-height drag and the zoom keys),
  `transport`/`tempo` editing (the BPM field), `i18n` (16 locales for any new string).
- **Accept:** double-click the tempo → the field is empty and typing sets it; dragging the tempo moves
  in whole BPMs and never lands on 134.7 unless typed; a lane's bottom edge drags taller and shorter and
  the change sticks; menu entries exist for bigger/smaller tracks and for zoom in/out/fit, and they do
  what they say.
- **Size:** S–M. Independent of the import work; lands in the next build.

---

## Q12 — Routing menus that actually let you route, and bigger capacities

> "When trying to click the output, it just shows stereo out … I should be able to change the stereo out
> to anything, output it to a bus … I should be able to change the stereo out input as well … the amount
> of plugins you can add, increase that to 50 max … the amount of buses, set that to 200, we need at
> least 200 buses."

**Traven, 2026-11-23.** Three things, and the first is a design error I made:

1. **The Output slot on a track navigates instead of offering a choice.** I decided in Q5 that a plain
   click navigates to the destination strip; he clicked Output and got the Stereo Out strip, which reads
   as "it just shows Stereo Out". Split it by slot, which is what he asked at each time:
   - **Output slot: plain click opens the destination menu** — Stereo Out, then every bus up to the
     limit, plus a way to make a new bus. **Option-click / right-click navigates** to the strip.
   - **Send slot: unchanged** — plain click takes you to the bus (his Q5 ask), Option/right-click opens
     the menu.
2. **An Aux strip's destination must be changeable too** (`mixer.rs:2769` returns early for `Aux`), in
   both directions: which bus it listens to (its Input) and which bus or Stereo Out it feeds. The engine
   already supports Aux→Bus after the routing work; the interface does not expose it.
3. **Capacities:** plug-in inserts per strip **15 → 50** (`prowave-engine::fx::MAX_INSERTS`), buses
   offered in the menus **32 → 200** (`mixer::MENU_BUSES`; the engine's `MAX_BUSES` is already 256, so
   the engine is not the limit). The bus list must **scroll** rather than run off the window — reuse
   `plugin_picker::scrollable_list`, which already caps and scrolls every hosted list.

- **Where:** `mixer.rs` (`output_slot`, `input_slot`, `MENU_BUSES`), `prowave-engine/src/fx.rs`
  (`MAX_INSERTS`), the project file if a saved rack can hold more than it used to, and any list that
  enumerates inserts or buses.
- **Accept:** a track's Output menu lists Stereo Out and the buses, and choosing one routes to it; an Aux
  can listen to one bus and feed another; the menus reach 200 buses and scroll; a strip takes 50 inserts
  and the rack scrolls instead of clipping; a project saved with 50 inserts reloads with 50.
- **Size:** M. Touches the engine's constants, so it needs the engine suite green.

---

## Q13 — The file browser pane must resize (deep paths are cut off)

> "the more I went down into some volumes, it got cut off again, and it's not expandable — I can't expand
> it to see what I'm actually doing."

Deep folders push the path beyond the pane and there is no way to widen it. Fix: a **draggable divider**
between the browser and the tracks area (the mixer bottom panel already has drag-resize patterns to
copy), and the pane remembers its width. Long paths get a horizontal scroll or elision with the full path
on hover, so nothing is unreachable at any width.

- **Where:** `file_browser.rs`, the side-pane layout in `main.rs`/`tracks_area.rs`.
- **Accept:** drag the divider to widen and narrow; it survives a restart; a path longer than the pane is
  either scrollable or elided with the whole path on hover; the tracks area keeps its minimum width.
- **Size:** S–M.

---

## Q14 — Mono/stereo as Logic's symbol, with the text as an option

> "where it says mono/stereo at the bottom … I'd rather it be that circle that turns to the double
> connected circle … make that a choice that can be toggleable, but that's what I want by default."

The footer button becomes Logic's **channel-format symbol** by default: one circle for mono, two linked
circles for stereo. A preference switches back to the words `Mono`/`Stereo` for anyone who prefers them.
Tooltip keeps the words either way, so the symbol is never the only explanation.

- **Where:** `mixer.rs:2517` (the footer button), the settings file the other view preferences use,
  16 locales for the preference label.
- **Accept:** default shows the symbol, mono is one circle and stereo two linked ones; the preference
  switches to the words and back; the tooltip always names the format; the choice survives a restart.
- **Size:** S.

---

## Q15 — The plug-in menus: denser, and the submenu stays put

> "look at the plugin menus … I feel like I have to immediately scroll too far, maybe there's too many
> spaces between those manufacturers … and that plugin menu just needs to stay off to the right — you go
> to a manufacturer and then inside the manufacturer's folder should be all the plugs, that needs to hang
> to the right and not get in the way of just other stuff. I feel like right now it's able to move around."

**Traven, 2026-11-23.** Three symptoms, one shape — Logic's:

1. **Denser manufacturer list.** The rows are spaced so loosely that only a few manufacturers fit before
   he must scroll. Reduce the row height/padding so the first menu shows as many as a menu of its height
   can, without making it cramped: Logic fits roughly 20+ names in the same space.
2. **The submenu hangs to the right of its parent and stays there.** Opening a manufacturer must put that
   manufacturer's plug-ins in a panel attached to the parent's right edge, anchored, and it must not
   drift, jump to the pointer, or sit over the parent list. He describes it as "able to move around",
   which means it is following the cursor or re-anchoring per frame.
3. **Manufacturer → its plug-ins**, as a two-level structure: the first menu is manufacturers only, the
   second is that manufacturer's products. If a product is findable in both, the search field is the
   place for it, not a flat list.

- **Where:** `plugin_picker.rs` (`MENU_CHROME`, the menu and submenu construction, `scrollable_list`),
  and the mixer's Audio FX menu which embeds it (`mixer.rs:1606`). Same file family as Q10.
- **Accept:** the manufacturer menu fits noticeably more names before scrolling; opening a manufacturer
  shows its plug-ins in a panel attached to the right edge that does not move while the pointer travels
  into it; the parent list stays visible and unobstructed; choosing a plug-in still inserts it; the
  search field still narrows the list and keeps the menu open.
- **Size:** S–M. Goes to the plug-in lead with Q10, same files.

---

## Q16 — Freeze a track

> "I don't know if you have a freeze function in here … similar to Studio One … that's worth thinking
> about."

**Traven, 2026-11-23**, while chasing crackles on a project with heavy third-party instruments
(Acoustica TH5/TH8). Logic's Freeze renders a track — instrument and effects — to audio and stops
running its plug-ins, so a heavy instrument costs nothing while the track plays. Ours has no freeze at
all.

Decided (phase lead):
1. **Freeze is per track and reversible**, with the two Logic modes: *source only* (instrument rendered,
   effects still live) and *full* (instrument and effects rendered). Start with **full**, which is what
   answers his problem.
2. **A frozen track keeps its sound, its level, its sends and its automation.** The rendered audio is an
   ordinary file in the project's cache, so the track plays exactly as it did, minus the CPU.
3. **The interface must never lie about it**: the strip shows frozen, the plug-ins are dimmed and not
   clickable while frozen, and unfreezing restores them. Editing a region or a plug-in while frozen
   either thaws automatically or refuses with a reason — never silently ignores the edit.
4. **PDC stays correct**: the rendered audio carries the same latency the live chain reported, or the
   track slides against its neighbours. That check belongs in the acceptance, not in a bug report.

- **Where:** rendering off-line per track (the bounce path already exists), `model::Track` (frozen state
  and the render's file), `mixer.rs` strip UI, `project_io` (persist frozen + file), `engine_sync`.
- **Size:** L. The biggest single item on this list; it should be its own programme, not a Friday job.

---

## Q17 — Disable a plug-in so it leaves RAM, not just bypass it

> "we need like a disable plugin version so that it's like not loaded in the RAM … not only can you turn
> a plugin off you can disable it."

Two states, and we only have the first:

- **Bypass** (we have it on effects: `model::Insert.bypass`): the plug-in stays loaded and still costs
  its memory; audio passes through it.
- **Disable / deactivate** (we do not have it): the instance is **unloaded**, its RAM and any background
  work released, and the slot stays in the rack greyed so it can be enabled again. Studio One's
  "deactivate" is the model he named; Logic does not really have this, which is why he asked for the
  Studio One behaviour specifically.

Decided: a third state per insert and per instrument — **off / bypassed / disabled** — where *disabled*
drops the hosted instance (`hosted_plugins` rack slot) so the memory goes back, and enabling it reloads
with its saved state. The project file must remember which plug-ins were disabled, so opening a project
does not re-load everything a user turned off.

- **Where:** `model::Insert` (state, not a bool), `hosted_plugins` (drop the instance, keep the slot),
  `engine_sync` (skip a disabled insert in the chain), mixer/fx UI (the third state), `project_io`.
- **Accept:** disabling a heavy AU drops its memory (measured, not asserted by reading a flag), audio
  still plays through the empty slot, enabling it restores the plug-in with its settings, and the state
  survives save and reopen.
- **Size:** M.

---

## Q18 — The Instrument slot has no power switch

> "I don't think I even see a turnoff button for VST instruments, like third party instruments, or even
> probably instruments in general."

True: effects have a bypass, the **instrument** slot does not have an on/off at all, so a third-party
instrument cannot be silenced without removing it. That is a gap in the same family as Q17 and much
smaller: a power control on the Instrument slot that stops the instrument being fed (and, with Q17,
optionally unloads it), leaving the plug-in and its settings in place.

- **Where:** `mixer.rs` / inspector instrument slot, `model::Track` (the state), `engine_sync`.
- **Accept:** the control turns a hosted instrument off and back on without losing its settings; a muted
  instrument produces silence while its track's effects still work; the state survives save.
- **Size:** S.

---

## Q19 — A plug-in crash must not take the DAW with it (and warn about x64 plug-ins)

Found 2026-11-23 from Traven's own crash report: `prowave-2026-11-23-215022.ips` —
**EXC_BAD_ACCESS / SIGSEGV at 0x0**, faulting thread inside a hosted plug-in:

```
pthread_mutex_lock
juce::ReferenceCountedArray<juce::MessageManager::MessageBase>::add
juce::Timer::TimerThread::run
```

The image is **`NUW x64`** — an Intel plug-in, running under Rosetta inside our arm64 app. It
crashed on its own timer thread and terminated Pro Wave (pid 52199) at 21:50. The noise he heard
on the machine is very likely the same plug-in misbehaving before it died.

**The defect is ours, not the plug-in's:** Audio Units are hosted **in process**
(`hosted_plugins::add` sets `in_process: true`), so any AU that segfaults kills the app. CLAP and
VST3 already have a sandboxed path (the `prowave-plugin-host` crash reports from the same evening
are our own tests proving the sandbox catches a crashing CLAP fixture). AUs have no such path, and
`AGENTS.md` states the requirement plainly: *"Must survive plugin crash without DAW crash."*

Decided (phase lead):
1. **An AU crash must be survivable** — either an out-of-process AU host on the same protocol as
   CLAP/VST3, or, if an in-process AU cannot be isolated, a documented, user-visible refusal to
   host known-crashing AUs and a crash guard that the app can recover from. Pick the one that can
   be proved with a crashing fixture; do not claim isolation without a test that kills it.
2. **Warn about x64 (Intel) plug-ins.** They run under Rosetta, are heavier and less stable, and he
   has 1001 AUs of which some are x64. The plug-in list should mark them, and the Import Report
   should say when a project names one.
3. **The crash must be reported, not silent** — a notice naming the plug-in when hosting fails or a
   plug-in dies, so the next crash is a message instead of a mystery.

- **Where:** `hosted_plugins.rs` (`in_process`), `prowave-plugin-host` (AU backend and the sandbox
  protocol), the plug-in catalog (architecture), `logic_project.rs` (report line), 16 locales.
- **Accept:** a deliberately crashing AU fixture does not terminate the app; the app names the
  plug-in that died; an x64 plug-in is marked in the list; a project naming an x64 AU says so in
  the report.
- **Size:** M–L. This is the difference between "a plug-in can take your session" and a DAW.

---

## Q20 — A dropped file keeps playing after it is gone (and after a new project) — BUG, first

> "I pulled a track in from the file Explorer on the right panel. It just played, and then when I pulled
> another one in, the previous one was still playing. Deleted everything, started a new project, and
> that same wav file was still playing."

A sound that outlives its region, its project and File > New is a leaked audio source in the engine —
and it is the best explanation for "I can hear audio from the other project". Severity: highest on
this list, because it makes the app untrustworthy: he cannot stop a sound he deleted.

- Repair: whatever plays a dropped file must be owned by the project and released when the project is
  replaced, when the region/track is deleted, and on stop. Reproduce with two drops in a row, then
  delete, then File > New, and assert silence at every step — on the engine, not on a flag.
- **Where:** `engine_sync.rs` (song replacement and clip players), `drop_import.rs`, the Quick Sampler
  path if the drop made a sampler voice, `core.rs` (clip handles).
- **Accept:** drop A, drop B → only B plays; delete both and File > New → silence; the engine holds no
  player for a region that is gone.
- **Size:** M. Needs the exact repro from Traven: was it dropped onto an empty lane (audio track) or
  onto an instrument track (Quick Sampler)?

---

## Q21 — Auto-stretch and sample-rate conversion on import, with a "don't ask again"

> "we need some type of auto stretch … the dialog box that pops up and asks do you want to auto stretch
> it to the tempo, or even project conversion right, if it's 44.1 or 48 kilohertz — and the little box
> you can click on or off if you don't want to see that message."

One question on import, with the two independent answers (time-stretch to tempo; sample-rate convert to
the project) and a "Don't ask again" that remembers the choice.

- **Where:** `import.rs`/`drop_import.rs` (the question), `prowave-stretch` (the stretch),
  `audio_prefs`/`view_prefs` (the remembered answer), 16 locales.
- **Accept:** a 44.1 kHz loop into a 48 kHz project asks, and converting makes the region line up
  sample-accurately; "don't ask" is respected on the next drop and can be reset in settings; choosing
  "keep original" leaves the file untouched.
- **Size:** M.

---

## Q22 — Reorder tracks by dragging them in the list

> "In the playlist step sequencer view, you should be able to rearrange your tracks by dragging and
> dropping them on that side panel."

Drag a track by its header/list row and drop it above or below another. Must respect stacks (a child
stays under its parent), keep the selection with the track, and keep mixer order following the arrange
order.

- **Where:** `tracks_area.rs` (rows and drop indicator), `model.rs` (`move_track` honouring folders),
  `mixer.rs` only if the strip order cache is stale.
- **Size:** S–M.

---

## Q23 — Several knobs moved at once

> "when you control-click or shift-control-click several different ones, you should be able to drag the
> volume knobs, the gain knobs, and they should all move at once."

Multi-select strips, then drag one fader/pan/knob: every selected strip moves by the same delta (relative,
not absolute), in one undo step.

- **Where:** `mixer.rs` (selection state and drag handling), `menus.rs` (command wiring).
- **Size:** M.

---

## Q24 — A stem import screen: identify, bulk-rename, colour

> "when we import a bunch of stems … some type of smart reader or something like AI that can read the
> stems and see what kind of stems they are. You should have options like bulk rename … and colour them
> … a whole interface in there for importing stems."

A drop of N files opens a listing before anything lands: each file's likely role from its name and
content (kick, snare, hats, bass, vocal, keys…), an editable name, a colour, track order, and bulk
rename. **On-device heuristics first** (name tokens, spectral centroid/level, transient density) — no
network, no model download unless he asks.

- **Where:** new `stem_import.rs` (analysis + the screen), `file_browser.rs` (entry point),
  `drop_import.rs`, `i18n`.
- **Size:** L. Its own programme.

---

## Q25 — TrueMIDI outside the piano roll, and drops into it

> "TrueMIDI … it only is really on the piano track … how can I use TrueMIDI inside of the app without
> having to pull the app … maybe that's on the master, on a stereo bus … and dragging into TrueMIDI
> still doesn't work from our side panel browser."

Two things: TrueMIDI must be reachable on any strip (master/bus included), and a file from the browser
must be draggable onto the TrueMIDI dock.

- **Where:** `truemidi.rs`/`truemidi_engine.rs` (dock placement), `file_browser.rs` (the drag payload
  must be accepted by the dock), `main.rs`.
- **Size:** M.

---

## Q26 — Linear phase for the stock EQs

> "we need linear phase mode for plugins, especially with EQ and stuff."

A per-band or per-instance Linear Phase switch on our Channel EQ (and the other stock EQs), with the
latency that follows it reported to PDC.

- **Where:** `prowave-engine/src/eq.rs` (and the analog EQs), `fx.rs` params, PDC reporting, UI.
- **Size:** L (a linear-phase implementation is a real DSP job, not a checkbox).

---

## Q27 — Output and input gain on the stock dynamics and EQs, and "No input"

> "we need output gain knobs for most of those stock plugins, like dynamics and EQs … You already have
> auto gain … also the input as well, and you should be able to select no input, because sometimes these
> stems obviously don't need an input."

- **Output gain** on every stock dynamics/EQ unit that lacks it, and **Input gain** where it makes
  sense; both through the parameter/automation system (no dead controls).
- **Input slot gains a "No input"** choice for strips that never record, so a stem track is not bound
  to an interface input it does not use.
- **Where:** `fx.rs`/`fx_ui.rs` for the unit parameters, `mixer.rs` for the input menu, `i18n`.
- **Size:** M.

---

## Q28 — The Stereo Out's own format is switchable too (mono fold on the output)

> "Also on the stereo output, we should still be a toggle — mono or stereo. Things on mono track."

Q14 gave every strip the channel-format symbol but deliberately left **Stereo Out and Master as a fixed
"Stereo"** (a drawn slot, not a button). He wants the **Stereo Out** to be a real toggle: one click sums
the whole mix to mono — the classical check of whether a mix survives mono — and back.

Decided:
- **Stere Out switches; Master stays fixed.** The Master is the final output after the output strip, and
  a format on both would be two folds in a row with one of them invisible.
- **The fold is the same one the strips use** — `(L+R) × 0.5` into both channels — applied at the output
  stage, so the meters show what leaves the app rather than what was summed.
- **It is saved with the project** and reported like any other format; a project that opens in mono says
  so on the strip.
- Toggling during playback must not click: the change happens at a block boundary like the other
  format changes.

- **Where:** `model::Project` (the output format), `engine_sync` (`Route`/output stage), `core.rs` (the
  fold at the output), `mixer.rs` (the Stereo Out footer becomes a button), `project_io`, 16 locales if
  a string is needed.
- **Accept:** clicking the Stereo Out footer sums the mix to mono and the meters agree; clicking again
  restores stereo; the state survives save and reopen; the Master stays fixed; a mono *track* keeps its
  own switch (Q14) and is unaffected by the output's.
- **Size:** S–M.

---

## Q29 — Solo and mute for every track at once, in the mixer's toolbar

> "In the mixer view next to where it says send faders on … we should definitely have a solo/mute so I
> can solo or unmute all the tracks at once."

A pair of buttons in the mixer's toolbar, beside the view and **Sends on Faders** controls:

- **Mute All** — mutes every strip; clicking again **restores the mutes that were on before**, it does not
  blindly unmute everything (that is what makes it safe to use mid-mix).
- **Solo All** — solos every strip; clicking again clears the solos, restoring the ones that were set
  before it was pressed.
- **Both are toggles with a visible state** (lit while active), and the strip buttons keep showing the
  truth — a strip that was already muted before "Mute All" is still muted after it is released, and one
  that the user mutes while Mute All is on stays muted when it is released.
- **Solo and mute together keep the engine's current rule** (a mute wins over another strip's solo), so
  pressing Solo All while some strips are muted must not produce silence by accident — the expected
  result is "everything audible", and the acceptance tests exactly that.
- Not saved with the project: these are mixer actions, not a mix state.

- **Where:** `mixer.rs` (toolbar buttons and the remembered per-strip states), `UiState` (the two toggles
  and the stacks of states), `engine_sync` only if the mute/solo push needs it, 16 locales.
- **Accept:** Mute All silences everything and releasing it returns the exact previous mute pattern; Solo
  All makes everything audible (including strips muted before) and releasing returns the previous solo
  pattern; a strip toggled while either is active is not lost when the toggle is released; both buttons
  read as on while they are.
- **Size:** S–M.

---

## Q30 — Crash safety: survive, report, and offer to reopen

> "my pro wave looks like it just frozen crash … we definitely got to build some type of crash safety
> thing. Logic just stops the program and says do you want to reopen … mine kind of just froze."

Two failures in one night, both from hosted plug-ins, both fatal:

- `prowave-2026-11-23-215022.ips` — SIGSEGV in **`NUW x64`** (`juce::Timer::TimerThread`).
- `prowave-2026-11-24-001145.ips` — SIGSEGV in **`bx_crispytuner`** (`pthread_mutex_lock`).

Both are third-party plug-ins dying on their own threads and taking the app with them, because those
plug-ins run **in our process**. The crash notice added in Q19/1 names a plug-in *after* the fact, which
is useless when the process is gone.

What he asked for, and what it means here:
1. **A plug-in must not be able to end the session.** Out-of-process hosting for Audio Units (the
   sandbox already supports them, including their editor windows), with an in-process escape hatch per
   plug-in for the ones that need the GPU path.
2. **When the app itself does die**, it should offer what Logic offers: reopen with the work recovered.
   That means a **recovery snapshot** — the project as edited, written on a timer and on structural
   changes (not every keystroke) — and on the next start after an unclean exit, "Pro Wave quit
   unexpectedly. Reopen *project*?" with the recovered copy beside the last saved one.
3. **A frozen window must say so**: if the main thread has not drawn a frame in N seconds, a watchdog
   notice ("not responding — a plug-in may be blocking") rather than an app that silently stops
   repainting. The plug-in start already has a ten-second report; the frame loop needs the same honesty.

- **Where:** `prowave-plugin-host` (AU backend, sandbox policy), `hosted_plugins.rs` (per-plug-in
  in-process flag), `main.rs` (recovery snapshot + the reopen prompt + the frame watchdog),
  `project_io` (a recovery file beside the saved project), `i18n`.
- **Accept:** a crashing AU fixture does not end the app and is named on the strip; after a deliberate
  `SIGKILL` the next launch offers the recovered project and reopening restores the edits; a window that
  stops drawing for N seconds says so.
- **Size:** L. The most important L on this list: two plug-ins killed the app in one evening.

---

## Q31 — The Input/Output trims are in the wrong place, too big, and cover meters

> "You added input and output in the most random place on all the plugins … it needs to be smaller, and a
> better place — a place where it's easy, not in the middle of anything. It's either over the gain
> reduction meter or over something important for me to see."

The Q27 trims are drawn by one common panel at the window's **top right**, over the face plate's artwork
and sometimes over the gain-reduction meter. Fix:

1. **Its own footer bar at the bottom of the plug-in window**, consistent for every unit, with the face
   laid out *above* it so nothing is covered — the panel must reserve its height, not float over the
   drawing. This is the same pattern the mixer strip uses for its footer.
2. **Smaller**: a compact IN and OUT pair (≈30–34 pt knobs) with the value visible in small text, not only
   on hover — he has to be able to read the trim without hunting.
3. **Never over a meter or a readout.** The acceptance is drawn-geometry: no rectangle of the panel
   intersects the gain-reduction meter, the EQ curve area, or any face plate control.
4. **No duplication**: units whose face plate already carries an IN/OUT (FET 76, Console 73, Tube EQP,
   Pult) show nothing extra in the footer — the footer only carries the *appended* trims.
5. Same footer position and size in every unit that has trims, so the eye learns one place.

- **Where:** `fx_ui.rs` (the common panel → a footer bar), `analog_ui.rs`/face layout if the drawing area
  needs the reserved height, and the analog faceplate coverage test.
- **Accept:** a screenshot of the Compressor (which has a GR meter), the Channel EQ and one analog face
  showing the footer at the bottom, the meter and controls unobstructed; the footer is the same in all
  three; an analog unit with its own IN/OUT shows no duplicate footer knobs.
- **Size:** S–M.

---

## Q32 — Choosing or changing a plug-in must open its window

> "when I select a plugin or change a plugin, the plugin window doesn't automatically [pop up]. It should
> be automatically popping up."

Q4 was marked done because `InsertAct::Add` sets `fx_window`, and there is a test for it. He is telling us
the paths he actually uses do not. Reproduce every path and fix the ones that are missing:

1. **Add from the Audio FX menu** — sets the window (already).
2. **Replace** an existing insert — `InsertAct::Replace` does **not** set `fx_window` today. That is
   "change a plugin", the exact case he named.
3. **The hosted picker** (CLAP/VST3/AU browser) — check whether it goes through `InsertAct` or its own
   insert path; if its own, it needs the same window call.
4. **Choosing an instrument** in the Instrument slot should open the instrument's window too — same
   expectation, same moment.
5. **Clicking an insert slot that already holds a plug-in should open its window**, not the add/replace
   menu; the menu moves to a chevron or right-click (Option-click stays as the menu on the slot). That is
   Logic's behaviour and it is what "select a plugin" means to him.
6. Imported inserts never open windows — that stays true (eleven windows on a project open would be worse
   than none).

- **Where:** `mixer.rs` (`apply_insert`, the insert slot's click handling and the instrument slot's menu),
  `plugin_picker.rs` only if its insert path is separate, `fx_ui.rs` if the window needs raising.
- **Accept:** choosing a new effect opens its window; replacing one opens the replacement's window;
  picking a hosted AU/VST3/CLAP opens it; choosing an instrument opens its window; clicking a filled
  insert slot opens that window and the menu is reachable by right-click/Option-click; opening a project
  with inserts opens no windows.
- **Size:** S.

---

## Q33 — Input/Output on Chorus and the rest of the modulation units

> "you still need input output on the chorus — like auto gain, needs to be on their right — and some of the
> other modulation stock plugins."

Q27 covered the dynamics and the EQs. The **modulation and time-based stock units** were not in that list,
so Chorus (and its neighbours) have no trims at all:

- **Chorus, Phaser, Flanger, Delay, Reverb, Space Designer, Amp, Multi-EQ, Multi-Comp, the analog units'
  neighbours** — every stock unit that processes audio gets an **Input** and an **Output**, appended after
  its existing parameters so no saved index or automation lane moves (the Q27 rule).
- **Placement follows Q31**: they are drawn in the **same footer** as every other unit's trims — right of
  the other readouts, never over a meter — not in a second, different place per face.
- Units whose face plate already carries IN/OUT (FET 76, Console 73, Tube EQP, Pult) still show nothing
  duplicated.

- **Accept:** the Chorus window shows the footer pair with values; a +6 dB output trim measures +6.0 dB on
  the unit's own output; the parameter is automatable and round-trips through save; every stock unit that
  processes audio has both trims (a test that enumerates `FxKind` and asserts each one carries them, so
  the next unit added cannot silently miss them).
- **Size:** M, and it should land **with** Q31 so there is only one placement change.

---

## Q34 — Fold Input and Output into a menu at the bottom of the plug-in window

> "fold the output and input in to a menu at the bottom"

**This replaces the footer-knob idea in Q31/Q33.** He does not want two more knobs on the face or in a band;
he wants the trims **folded into a menu at the bottom of the window**:

- A compact **I/O entry in the window's bottom bar** (the same place every unit), which opens a small
  panel holding **Input** and **Output** — numeric fields you can drag, with their values readable, and the
  same pair for every unit that has them.
- **Nothing on the face**: the bottom bar reserves its height as it already does, so no artwork, meter or
  curve is covered, and the window does not grow a second control band.
- The entry shows the current trims at a glance (e.g. `IN 0.0  OUT 0.0`) so the fold does not hide the
  state; opening it is for changing them.
- Units whose face plate already carries IN/OUT (FET 76, Console 73, Tube EQP, Pult) show the entry too,
  driving the same parameters rather than a duplicate pair.
- Coverage is Q33's: every stock unit that processes audio gets both, appended after existing parameters.

- **Accept:** the Compressor, Channel EQ and Chorus each show the entry in the bottom bar, the face
  unobstructed, and opening it changes Input or Output with a measured effect (+6 dB in = +6.0 dB); a
  drag on the field works; the values survive save; the `FxKind` enumeration test still asserts every
  processing unit has both.
- **Size:** S–M (smaller than Q31's band: fewer pixels, less layout).

---

## Q35 — Rename and reorder tracks in the mixer

> "I also cannot rename tracks or move them around in the mixer view."

Two gaps, both in the mixer:

1. **Renaming is only reachable through Track ▸ Rename Track… and its dialog** (`track_dialogs`), and the
   inline rename that exists in the tracks area is for **regions**, not tracks. So in the mixer there is no
   way to rename a track at all. **Double-click a strip's name to edit it in place**, Enter commits, Escape
   cancels, and the same double-click works on the arrange header so there is one gesture for one idea.
2. **Reordering exists on the arrange headers (Q22) but not in the mixer.** **Drag a strip left/right to
   move its track**, using the same `Project::move_track` the arrange drag uses, so a stack moves as a
   block and a child cannot be dropped outside its parent, with a visible insertion line between strips.
   The mixer's own order is read from `p.tracks`, so nothing else needs to change.

- **Where:** `mixer.rs` (strip name hit area and the drag), `tracks_area.rs` (header double-click),
  `model::move_track` (already exists), `i18n` if a hint string is added.
- **Accept:** double-click a mixer strip name, type, Enter → the name changes in the mixer, the arrange
  header and the Inspector; Escape leaves it untouched; drag a strip → the track moves, a stack moves with
  its children, a child refuses to leave its parent, and the arrange area reflects the new order
  immediately; the drag is one undo step.
- **Size:** S–M.

**Q35 amendment (Traven, same day):** *"anywhere the track name exists — the inspector, the mixer, or the
region area — should allow double-click rename."* So the gesture is **one** implementation used by every
surface that shows a track's name:

- tracks area header, mixer strip name plate, and the **Inspector's** track name — same double-click, same
  edit-in-place, same Enter/Escape, same single undo step, all writing `Track.name`.
- Not per-surface copies: one helper, three call sites, so a fourth surface added later cannot be the one
  that forgot.
- Double-clicking a **region** name still renames the region (that is the existing behaviour and it must
  not change under this gesture).

---

## Q36 — Traven is delivering new DSP for the analog-modelled stock units (same faceplates)

> "ill be delivering some new code for the analog modeled stock plugins" … "(same faceplates, new sound) for now."

DSP only: **FET 76, Opto 2A, Bus VCA, Classic VCA, Console 73, Graphic 560, Pult/Tube EQ** keep their boards
(`plugin-design/round2/*.dc.html`, drawn by `analog_ui.rs`) and change inside. The models live in
`crates/prowave-engine/src/analog.rs`, `pult_eq.rs`, `eq.rs`, with parameters declared in `fx.rs`.

Rules for landing it:
1. **Parameter order is frozen.** Q27/Q34 appended Input/Output after each unit's existing parameters so no
   saved automation lane moved. New controls append; nothing existing moves without a migration.
2. **Audio-thread rules**: no allocation, no lock, no syscall inside `process()`.
3. **`claude/ANALOG-LOGIC-CONVERSION.md` is the contract** for what each unit must do: clean models null to
   ≤ −60 dB against the reference render; saturating models match the gain-reduction curve within 0.5 dB and
   the harmonic profile within 3 dB up to the 5th harmonic. A model that changes a unit's sound **on purpose**
   updates those numbers with the before/after written down, not by deleting the test.
4. **The bypassed golden test stays**: a bypassed unit must remain byte-identical, or a "new sound" becomes a
   change to every project that has the unit switched off.

**Prerequisite in flight:** an A/B harness (`analog_ab`) that renders the same signal through the old and the
new model and reports the null depth, the gain-reduction curve delta and the harmonic profile, so a delivery is
measured in minutes rather than argued about.

