# Slint front end — handoff for DeepSeek (branch `team/slint`, worktree `pw-slint`)

Written by Claude (Opus 5.5) on 4 Dec 2026 at the end of its session. Everything you need is in
this repo and in `default-workspace`; nothing lives on Claude's side. Read this whole file, then
`docs/slint/FEATURE-TRACKER.md`, then look at the pictures in `docs/slint/design/`.

## 0. Where things are (absolute paths on Traven's Mac)

| What | Where |
|---|---|
| Workspace | `/Users/travenlee/Documents/deepseek-harness/default-workspace` |
| Git repo (root worktree) | `…/default-workspace/prismroll` |
| **This work** (Slint) | worktree `…/default-workspace/pw-slint`, branch **`team/slint`** |
| Earlier Claude work (egui) | worktree `…/default-workspace/pw-ui`, branch **`team/ui`** |
| Your engine / release lines | `pw-logicimport2`, `pw-delivery` — **do not touch from this work** |
| Design references (round 3) | `pw-slint/docs/slint/design/*.png` (+ the `.html` source of each board: exact colours, sizes, fonts) |
| Build/run script | `…/default-workspace/claude-slint.sh` (build + push + open), `claude-slint.sh open [project]` |
| egui check script | `…/default-workspace/claude-verify.sh` (`test`, `build`, `push` steps; for `pw-ui`) |
| Logs and screenshots | `…/default-workspace/claude-logs/` |

Branch state at handoff:
- `team/ui` — `b16f8df` Horizon palette (**pushed**), `b960b46` mixer read-outs/GR/console caps
  (**local, not pushed**; its last GR/L/R spacing tweak was not re-tested: run
  `claude-verify.sh` then `claude-verify.sh push`).
- `team/slint` — branched from `team/ui`: the Slint front end, this handoff, the tracker and the
  design pictures. **Verified on Traven's Mac 4 Dec 2026: release build OK (7 min), pushed to
  origin, app opens.** Commit this handoff edit and push again before you start.
- Nothing is merged into `delivery/main`. Merge only when Traven asks for a build.

## 0b. Where the Slint front end is now (DeepSeek's session, 5 Dec 2026)

Branch `team/slint` is pushed after every green build; `team/ui` is pushed at `b960b46`. Tests:
`cargo test -p prowave-app --offline` (1251 pass) after every commit; the Slint release build is
the check for markup.

| Team | Covered now | Still open |
|---|---|---|
| A · Shell | transport, Open, Open Recent, Save / Save As, undo/redo over the egui `History`, Menu (File/Edit/View/Look), Bounce Project (⌘B), five looks, Settings, Import Report, `--slint-shot` | the native macOS menu bar (`muda`), recording, MIDI in/out wiring, updater, the Delete key (this Slint build's `KeyEvent` has text/modifiers but no key code) |
| B · Arrange | regions: select, move (in time and across tracks), trim both edges, fades, split at playhead (⌘T), delete (menu); waveforms from the peak overview (the Slint front end computes overviews for Logic imports, which the reader leaves empty); click-to-position playhead; zoom; record-arm; shared header/lane scroll | multi-select/marquee, fade curve, region inspector, tool menus |
| C · Mixer | strips, meters, readouts, pan, M/S, automation mode, all-buttons, third-party GR, insert menu/pickers/move-by-drag, OUTPUT picker, SENDS add/remove/level/pre-post/reorder, GRP assignment | group editor and its attribute toggles, per-strip stereo/mono |
| D · Plug-ins | Channel EQ (graph, nodes, FREQ/GAIN/Q sliders), Compressor (GR trace), FET 76, Opto 2A, Console EQ and Tube EQ hand-drawn; every other stock unit on the scrolling plate; the insert picker lists hosted CLAP/VST3/AU effects and their editors open through the host | a few more hand-drawn boards |
| E · Editors | Piano Roll (notes, tools, velocity lane, zoom), Step Sequencer (pitch lanes, 16ths, kit pad names for Drum Machine tracks), Event List (table), Score (staff view) | Smart Controls needs an instrument-parameter API that does not exist yet; Drummer-genre lane names; notation depth |
| F · Settings | all nine pages wired: General, Appearance, Audio, MIDI, Metronome, Synchronization, Tuning, Recording, Shortcuts | nothing placeholder left |

Smoke test before merging: build with `--features slint-ui`, then run
`PROWAVE_SLINT_NO_DOCK=1 PROWAVE_SLINT_SHOT_MS=6000 prowave --slint "<a Logic project>" --slint-shot /tmp/a.png`
and look at `docs/slint/QA-PICTURES.md` for the expected shapes; the picture set covers all five
looks, the menu, the piano roll and Settings.

## 1. What this is

`prowave --slint [project]` opens Pro Wave drawn by **Slint 1.19.1** instead of egui, in the
round-3 "Horizon" design. It is the **same app**: the same `Project` model (`src/model.rs`), Logic
import / `.prowave` loading, and `EngineSync` (`src/engine_sync.rs`), so it plays the same sound.
Only the drawing differs. The egui window stays the shipping app until the Slint one covers
everything; both build from the same crate.

- Rust glue: `crates/prowave-app/src/slint_ui.rs`
- Markup: `crates/prowave-app/ui/slint/main.slint` (compiled by `build.rs`)
- Feature flag: `slint-ui` (off by default, so the normal `--offline` build is unchanged)

Shell keys in the Slint window: Space play/stop, X dock, Cmd-S Save, Shift-Cmd-S Save As,
Cmd-Z undo, Shift-Cmd-Z redo (the egui window's same history), Cmd-B Bounce Project (needs an
audio output, so not from a --slint-shot run).

Pictures for QA: [`QA-PICTURES.md`](QA-PICTURES.md) lists the current set and how to retake them.
The switches (no sound card, one frame, then quit; Horizon by default):
```sh
"$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/shot.png
PROWAVE_PALETTE=light "$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/light.png
PROWAVE_SLINT_OPEN=settings PROWAVE_SLINT_PAGE=audio "$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/audio.png
PROWAVE_SLINT_FX=1:0 "$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/eq.png
PROWAVE_SLINT_MENU=0:0 "$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/menu.png
PROWAVE_SLINT_ADD=0 "$CARGO_TARGET_DIR"/release/prowave --slint --slint-shot /tmp/picker.png
```
`PROWAVE_PALETTE` takes `horizon|dark|light|black|classic`; `PROWAVE_SLINT_OPEN=settings`
opens the Settings window for the shot and `PROWAVE_SLINT_PAGE=audio` picks its page;
`PROWAVE_SLINT_FX=<strip>:<slot>` opens that insert's face and the shot saves it; `PROWAVE_SLINT_MENU=<strip>:<slot>` leaves an insert menu open for the shot;
`PROWAVE_SLINT_OPEN=menu` opens the application menu for one;
`PROWAVE_SLINT_ROUTE=<strip>:output|send` opens the route picker;
`PROWAVE_SLINT_ADDKIND="<effect name>"` appends that stock effect to the first track and opens
its face (used to photograph the FET 76, which no project had);
`PROWAVE_SLINT_SELECT=<track>:<region>` selects a region;
`PROWAVE_SLINT_FADE=<track>:<region>:<in beats>:<out beats>` gives a region its fades;
`PROWAVE_SLINT_DOCK=<0..5>` opens a dock tab (1 is the piano roll);
`PROWAVE_SLINT_SETTINGS_PAGE=<0..8>` opens Settings on that page (with PROWAVE_SLINT_OPEN=settings);
`PROWAVE_SLINT_NO_DOCK=1` hides the dock and `PROWAVE_SLINT_SHOT_MS=<ms>` waits longer before
the picture (Logic projects need a few seconds to compute their audio overviews);
`PROWAVE_SLINT_ADD=<strip>` opens the insert picker for it. The `Theme` global now lives in `ui/slint/theme.slint` so every window can import it
without a cycle; `main.slint` re-exports it.

Build and test (from `pw-slint`):
```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
export CARGO_TARGET_DIR=/Users/travenlee/Documents/deepseek-harness/default-workspace/.target-slint
export CARGO_INCREMENTAL=0
cargo build -p prowave-app --release --features slint-ui      # first time needs the network
"$CARGO_TARGET_DIR"/release/prowave --slint                    # demo project
"$CARGO_TARGET_DIR"/release/prowave --slint "/path/Song.logicx"
cargo test -p prowave-app --offline                            # egui + shared code, must stay green
git checkout -- Cargo.lock                                     # the Slint build rewrites it
```
Push (never print the auth file): `AUTH=$("$HOME/.config/prismroll/auth-header"); git -c http.extraheader="$AUTH" push origin team/slint`

## 2. How it is wired (copy this pattern for every screen)

1. `slint_ui::run` builds `State { project, sync, … }` in an `Rc<RefCell<_>>`.
2. A 16 ms `slint::Timer` does what the egui frame loop does: `sync.sync(&mut project)`,
   `sync.sync_effects(&project)`, then reads `track_meters / track_rms / gain_reduction /
   master_peaks`, updates rows with `set_row_data` (never a new model per frame), sets the
   playhead and LCD, and refreshes open plug-in windows.
3. The UI never touches the engine. A Slint `callback` → a closure in `run` → edits `Project`
   the **same way the egui code does** (e.g. `crate::automation::moved / released` for fader and
   pan) → the next tick pushes it to the engine.
4. Colours come from the `Theme` global. **Each Slint window has its own copy of the global**:
   call the matching `apply_look_*` when you create a window (see `apply_look_to!`).
5. Extra windows (plug-ins, Settings, Import Report) are separate `export component … inherits
   Window` in `main.slint`, created in Rust and kept alive in `State` while open.

**Porting an egui screen:** find where the egui module changes `Project` (or calls helpers like
`automation::moved`, `mixer::open_or_insert`, `apply_insert`), call the same functions from a
Slint callback, and draw it in a new `ui/slint/<screen>.slint` imported by `main.slint`. Do not
reimplement logic that exists. If logic is tangled with egui drawing, move it into a plain
function both front ends call (and keep the egui tests green).

## 3. Rules that bite

- **No allocation on the audio thread**; never touch `prowave-engine`'s `process()` path.
- **i18n:** every `tr("…")` in Rust needs a line in all 16 `crates/prowave-app/locales/*.txt`
  (test `i18n::tests::every_language_translates_every_text`). Text inside `.slint` is not
  translated yet — Team A: add Slint's `@tr()` + a bridge to `i18n.rs` before release.
- **Cargo.lock:** `git checkout -- Cargo.lock` before every commit (only version bumps commit it).
- **Slint is pinned to `=1.19.1` and, on this branch, `muda` to `=0.21.1`.** Slint's winit
  backend always brings `muda` on macOS; the app's macOS menu bar uses `muda` too. Two muda
  versions in one binary fail the release (LTO) link with `__CLASS_MudaMenuDelegate: symbol
  multiply defined`, so both must resolve to the **same** muda. Change the two pins together.
- **Linux:** Slint 1.19's `fontique` fails to compile against `fontconfig-sys` there
  (unresolved `FcCharSet…` imports). Mac only for now; not a Mac problem.
- **Slint markup:** Flickable uses `content-width/height` (not `viewport-*`); give children of a
  Flickable `x: 0; y: 0` when they must sit at the top; keep markup in `.slint` files (the
  `slint!` macro chokes on colours like `#0e10ff`).
- **Linux builds** of the crate fail at `prowave-plugin-host/src/lib.rs` (`mod au;` is not gated
  on macOS) and `hosted_plugins.rs::intel_only` (uses `host::arch`). Not a Mac problem; gate both
  with `#[cfg(target_os = "macos")]` if you build on Linux.
- Verify every screen with a picture against `docs/slint/design/` in **Horizon and Classic**.

## 4. Done in Slint at handoff

- Window shell: top bar (Open…, transport, LCD, Look Horizon/Classic, Dock, Import Report,
  Settings), Space = play/stop, X = show/hide the dock.
- Tracks: headers (M/S, select) and read-only lanes with regions and playhead.
- Dock tabs: **Mixer** (working) + Piano Roll, Step Sequencer, Event List, Score, Smart Controls
  (placeholders that name their team and egui source file).
- Mixer: console fader caps (drag, double-click = 0 dB), pan scope (drag, double-click =
  centre), inserts as plug-in pictures that get thinner as more are added (3P = third-party),
  GR + L/R meters (GR + M on mono), VOL · GR · PK · RMS read-outs, M/S, Mute all / Solo all /
  Bypass all / Disable all (each puts back what was there when pressed again).
- Plug-in windows: click an insert picture → a third-party plug-in opens **its own editor**
  (`hosted_plugins::open_editor`); a stock plug-in opens the **generic parameter window**
  (`FxWindow`: one slider per `ParamInfo`, bypass) — every stock effect is editable now.
- Settings window: page list; **Appearance** works (Horizon/Classic); other pages are
  placeholders naming their egui source.
- Import Report window: opens after a Logic import, colour-coded green/yellow/red with counts.

## 5. Team split (by file ownership, so teams do not collide)

Each team works in its **own** `.slint` file and its **own** Rust module
(`src/slint_<area>.rs`, declared next to `slint_ui` in `main.rs` behind the same feature). Only
Team A edits `main.slint`'s `MainWindow` layout and `slint_ui.rs::run`.

| Team | Owns | Port from (egui) | First tasks |
|---|---|---|---|
| **A · Shell** | `MainWindow`, `slint_ui.rs::run`, menus, key commands, Save/Save As/recent, undo/redo, window/panel sizes, translations in Slint | `main.rs`, `menus.rs`, `native_menu.rs`, `file_commands.rs`, `undo.rs`, `recent_files.rs` | Save (Cmd-S) via `file_commands`; macOS menu bar (`native_menu.rs`); undo/redo (`undo::History`); one shared scroll for headers + lanes; resizable dock. |
| **B · Arrange** | `ui/slint/arrange.slint`, `src/slint_arrange.rs` | `tracks_area.rs`, `inspector.rs`, `new_track_dialog.rs`, `track_dialogs.rs` | Select / move / trim / split regions (copy the egui maths), waveforms and notes in regions, zoom, track header controls, the Inspector (board R3 · Main window). |
| **C · Mixer** | `ui/slint/mixer.slint` (move `Strip` & friends out of `main.slint`), `src/slint_mixer.rs` | `mixer.rs` | Third-party GR: make `mixer::hosted_reduction` `pub(crate)` and add it to the strip's GR (stock + 3P add); sends, I/O, group, automation mode; insert add / remove / reorder / bypass menus; "Fit to strip / Always pictures" setting; real goniometer dots (needs an engine tap — keep the audio thread alloc-free). |
| **D · Plug-in windows** | `ui/slint/fx/*.slint`, `src/slint_fx.rs` | `fx_ui.rs`, `analog_ui.rs`, `fx_look.rs` | Replace the generic `FxWindow` per plug-in with its round-3 face, **Channel EQ first** (boards `R3-Channel-EQ.png`, `R3-Channel-EQ-Region.png`): curve from `prowave_engine::eq_response_db`, nodes = `eq::index(band, field::…)` params, click curve = add band, drag node = freq/gain, wheel = Q, floating band panel; then Compressor (`R3-Compressor.png`), then the rest. |
| **E · Editors** | `ui/slint/editors/*.slint`, `src/slint_editors.rs` | `piano_roll.rs`, `note_edit.rs`, `step_editor.rs`, `event_list.rs`, `score.rs`, `smart_controls.rs` | Piano roll first (replace the dock placeholder). |
| **F · Dialogs & settings** | `ui/slint/dialogs/*.slint`, `src/slint_dialogs.rs` | `project_settings.rs`, `palette.rs`, `plugin_manager.rs`, `plugin_picker.rs`, `audio_prefs.rs`, `logic_project.rs` | Fill the Settings pages (Audio first: device, buffer); add Dark / Light / Black looks to `apply_look_to!` from `palette.rs`; Appearance options from `R3-Settings-Appearance.png`; give each import-report line a real status in `logic_project::Imported` instead of the word guess in `slint_ui.rs::report_level`; plug-in picker for empty insert slots. |
| **QA** | — | — | After every merge into `team/slint`: `cargo test -p prowave-app --offline`, a picture of every ported screen in Horizon and Classic, and a works / broken list per screen versus the egui window. |

Order: **F and C start now**, A integrates daily. B, D and E start with the first task in their
row. Mark progress in `docs/slint/FEATURE-TRACKER.md` in the same commit as the work.

## 6. Known gaps (so nobody thinks they are bugs)

- No recording, saving, bounce, MIDI in/out, undo, menus, editing of regions yet (Team A/B).
- Third-party GR is in the Slint strip (Team C), but sends can only be levelled and made
  pre/post: changing the output and adding a send still belong to the egui window.
- Headers and lanes scroll separately (Team A).
- The pan scope's cloud follows the live L/R balance, not true goniometer samples (Team C).
- Text in `.slint` is English only (Team A).
