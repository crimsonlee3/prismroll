# Pro Wave Black Mode: QC checklist and wiring list

Owner: Traven. Written by Claude, 2026-12-13.

This file has two jobs:
1. List every UI fix made on `team/blackmode-v3`, so none of them regresses.
2. List what the UI still needs from the engine, so the merge is a checklist rather than a guess.

**Where this UI lives:**
- Repo `crimsonlee3/prismroll`, branch **`team/blackmode-v3`** (it grew from `team/slint`).
- Every push builds `ProWave-BlackMode-v3-macOS-arm64.zip` on branch `builds/blackmode-v3`.
- `pro-wave` / `builds/pro-wave` is the other line: the egui app that runs in parallel. Don't push UI work there.
- DeepSeek: push UI and engine work for this UI to `team/blackmode-v3`. Merging into `pro-wave` only with Traven's OK.

**Rule for every agent (DeepSeek, Codex, Claude):** before any build goes to Traven, run

```sh
python3 tools/qc/blackmode_qc.py          # code checks, a few seconds
python3 tools/qc/blackmode_qc.py --ui     # plus driven UI checks (Linux, Xvfb, debug build), about 3 minutes
```

Rules:
- Ship only when it prints `N/N passed`.
- A failure means a fix below came undone. Fix it, don't delete the check.
- Add a check for every new fix.
- Pictures from the UI run land in `qc-out/`. Look at them.
- Report to Traven with 🟢 (he has seen it working), 🟡 (built and checked here only), 🔴 (blocked) and 🙋 (waiting on him).

## A. Why it's smooth now (never undo these)

| # | Rule | Where | Check |
|---|------|-------|-------|
| Q1 | **Never hand Slint a new model in the 16 ms loop.** Write changed rows into the existing model. A new model rebuilds every plate, knob and touch area in that `for`, which cuts off drags (faders, send knobs, insert reorder) and makes everything stutter. This covers the mixer strips (`strip_update`/`reuse_rows`), the inspector strips (`insp`, one `VecModel`) and the egui hit areas (`egui-rects`, one `VecModel`). | `slint_ui.rs` | Q1 ×3, U1, U2 |
| Q2 | The master strip is index -1. It must never become track 0 (`ti()`). That bug made one knob move another. | `slint_ui.rs` | Q2 |
| Q3 | `embed::hit_rects` must include the Library and Inspector (`lay.side`) minus the Slint strip area. Without it, the Region/Track arrows, fields and Library get no clicks. | `embed.rs` | Q3, U8 |
| Q4 | Every window opened after the main one is its **child** (`child_hook`, feature `unstable-winit-030`). Kardeaa faces are placed with `place_face`: centred over Pro Wave, one picture pixel per screen pixel (sharp on Retina), at most 75% of the window. Their shape is locked, so there are no black side bars. | `slint_ui.rs`, `Cargo.toml` | Q4 ×3, U9 |
| Q5 | **FemtoVG stays the default** while egui draws into Slint's GL context. Skia plus egui_glow corrupts frames ("flush failed"), and that was the start-up crash. Pro Wave starts with an empty project; `PROWAVE_DEMO=1` gives the demo. | `select_renderer()` | Q5 ×2 |

## B. Features that must keep working

| # | What Traven asked for | Check |
|---|----------------------|-------|
| Q6 | Up to **50 inserts** a strip, Studio One style. Three show; scroll with the wheel or the bar, with a "+N" count; adding one scrolls to it. | Q6, U7 |
| Q6 | **Pan:** drag the scope (or use the wheel). The read-out shows C / L n% / R n% while panning, then the levels. The scope's grey wedges show the rest of the mix; green is this track. | Q6, U3 |
| Q6 | **Output slot** on every strip ("OUT Stereo Out"). Click it to pick the output. | Q6 |
| Q6 | **Sends:** click the bus pill for a bus menu (or Remove Send). The knob turns with a left drag, the wheel, or a double-click (default). | Q6, U2 |
| Q6 | **Buses:** every bus something plays into gets an Aux strip automatically (Logic does this). Right-click a strip for Route to New Bus / Send to New Bus. | Q6 ×2 |
| Q7 | **Space** plays and pauses. **Return** plays from the start. Both work unless a text field is being typed in. Clicking the egui layer, or opening a menu, gives the keyboard back to the window. | Q7, U5 |
| Q7 | **Plug-in search:** typing goes straight into the insert menu's Search. | Q7, U6 |
| Q7 | **Tempo:** double-click, type, Backspace, Return. The old value is a hint, not drawn underneath. | Q7 |
| Q7 | **Key:** click the KEY cell to pick from 24 keys. | Q7, U4 |
| Q7 | **Pro Wave menu › Settings…** | Q7 |
| Q8 | **Look:** COMP \| EQ is one split pill. The power dot is on the plate's left. Inspector strips are compact (EQ / AUDIO FX / SENDS). The fader scale is 9 px and thins out when the fader is short. Light look has no pure white. | Q8 ×4 |
| Q10 | **Moving plug-ins:** the held plate follows the mouse (lifted, outlined, shadow), the others slide aside to show where it will land, and the list scrolls by itself near the top or bottom edge, as in Logic or LUNA. The drag is measured in window coordinates, because the plate moves under the mouse. | Q10 ×2, U10 ×2 |
| Q10 | **Finder / Explorer drops:** files dragged in from the system reach the Tracks area (winit `HoveredFile`/`DroppedFile` → egui). The drop ghost glides, lights the target row and marks the bar with a line and a tag. | Q10 ×2 |
| Q11 | **Scopes:** each strip's green wedge is the sound through that strip: its measured pan and width (engine `track_width` = 1 - L/R correlation), drawn as a goniometer angle, atan(side/mid). An ordinary stereo mix opens wide, and mono is a line. The old linear map drew real mixes almost mono. The faint grey wedges are every other sounding track, so you see where this one sits in the mix. The Stereo Out shows the whole mix, from the leftmost to the rightmost edge of the louder tracks, until the engine measures the master's own correlation (section D). | Q11 ×3 |
| Q12 | **Last build of 2026-12-13:**
- File › Import › Audio File takes several files at once.
- With Cycle on, Play/Space starts at the cycle's left edge.
- Dragging a cycle area covers whole bars (from the bar pressed in to the bar under the mouse), with an amber "N bars" tag.
- Instrument strips show an **INST** slot ("+ Load Instrument" when empty); click it to load or change the instrument. | code |
| Q9 | Our own art only: no original product names on panels or minis. | Q9 |

## C. Still open from Traven's list (2026-12-13 20:00)

- [ ] Playlist (tracks area) pan knob drawn like the send knob, and the track volume thumb drawn as a small mixer fader cap (`tracks_area.rs`: `pan_knob`, `volume_slider`).
- [ ] Inspector width can be dragged.
- [ ] Rename the Stereo Out / master. Needs a name field in the model.
- [ ] Playlist track rename: make the double-click area the whole name row.
- [ ] Inspector right strip should follow the send you click (show that bus's Aux), as Logic does.
- [ ] "Create Track" for a bus, so it shows in the playlist.
- [ ] **Plug-in header bar (Gemini, 2026-12-13).** It's in the repo at `crates/prowave-app/ui/slint/plugin_header/`: `slint/PluginHeaderBar.slint` (one 44 px row drawn in code, no image assets), its theme, and two mockups (`ProWave_1Row_Stock_Plugin_Header_Aligned.png` for stock/analog, `ProWave_AU_Default_Wrapper_Mockup.png` for third-party). Traven's copy is in `Downloads/ProWave_Plugin_Header_Pack`. Note: the Drive file Claude downloaded through the connector held the old UI pack; use the repo copy. To do:
  1. Import it into `fx/kardeaa.slint`, at the top of `KardeaaWindow`. The window height becomes plate + 44 px, and `place_face` and the aspect lock must count the header.
  2. Give it to every stock face, and to the third-party plug-in window with `is_stock_analog: false`.
  3. **Wire before showing.** Nothing may look like it works if it doesn't. Hide any control whose engine part isn't there yet. Already available: Power (insert bypass), Undo/Redo (project history), Auto Gain (`strip-auto-gain`). Needs work:
     - Preset `< >` and the menu (app side)
     - A/B compare and Copy/Paste (app side, store the insert's params)
     - Link and Pin (app side)
     - View size (scale the face: `place_face` with a factor)
     - HP / LP / MIX / HARM / OUT micro-knobs, DELTA, SC, oversampling, STEREO mode: these need engine parameters on every analog unit. They go on DeepSeek's list in section D.
- [ ] On the Mac, winit sends no pointer moves during a system file drag, so a Finder drop lands where the pointer entered. If that's a problem, track the position from `HoveredFile` and the next `CursorMoved`.
- [ ] **The rack (not built yet).** Gemini's art is in Drive › Kardeaa plug-in suite › `16_ProWave_Rack`:
  - the target picture `reference_mockup_19_empty_FIXED.png` (Claude's fix of the stray square)
  - `rack_header_blank_1x.png`
  - the rack controls folder (`btn_rack_add_slot`, `btn_rack_bypass_on/off`, `btn_rack_autogain_on/off`, `toggle_rack_left/right`, `knob_rack_trim`)
  - the 500-series reference mockups (`17_KA-1081-500`, `18_KA-1084-500`, `19_KA-1066-500`)

  Build it in Slint as its own window or dock panel. Show a strip's Kardeaa inserts stacked as rack units, each with bypass, Auto Gain and trim, plus the "add slot" button. Every control must be wired (rack bypass = insert bypass, trim = the insert's in/out gain).
- [ ] Arrange and piano roll rebuilt in Slint (see `BLACKMODE-V3-HANDOFF.md` §3).
- [ ] Gemini mini fixes: Noise Gate "RELEAS", Colour Verb "W".

## D. Wiring list: UI ready, engine needed

| UI control | UI state | Engine needs |
|------------|----------|--------------|
| Stereo Out scope, measured | estimated from the tracks' pans and widths | the engine should measure the master's L/R correlation the way it does per track (`track_lr` in `core.rs`) and publish `master_width`. Then use it in place of the estimate in `strips_model`. |
| Track format follows the audio (mono vocal file = mono track; stereo file = stereo) | the strip's stereo/mono button | import should set the track's channel format from the file. A mono track with a stereo plug-in (a reverb) turns stereo from that insert on, as in Logic (mono→stereo plug-in), so the scope shows the width the reverb adds. Traven, 2026-12-13: a mono vocal with reverb showed no width. |
| Header micro-knobs (HP, LP, MIX, HARM, OUT), DELTA, SC, oversampling, stereo mode | header drawn, not wired | per-unit engine parameters for every analog unit |
| Master (Stereo Out) pan | not drawn yet | a `master_pan` in the model and engine, then the scope on the master strip drives it |
| Send on/off dot | not drawn yet | `SendSlot.enabled` (or `mute`), sent to the engine so a disabled send passes no signal |
| Bus on/off (disable an Aux) | right-click menu Disable exists for inserts only | a track/Aux "disabled" flag the engine skips |
| Ghost wedges / green wedge | drawn from `track_width`, `track_rms`, pan | already wired (`EngineSync::track_width/track_rms`). Keep them per track. |
| Gain reduction meter | drawn | `gain_reduction(n)`, wired |
| Auto Gain (-18 dBFS) | button wired | `auto_gain_feed`, wired |
| Engine command ring | n/a | `GARBAGE_CAPACITY` 512 (DeepSeek's `e56edbc`). Keep it, or the busy project rejects commands and knobs seem dead. |

When DeepSeek's engine branch is merged:
1. Run the QC script.
2. Play the demo and watch the meters and scopes move.
3. Then work through section D.
