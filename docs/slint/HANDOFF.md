# Slint front end — handoff and team plan (branch `team/slint`, worktree `pw-slint`)

Written by Claude, 4 Dec 2026. Read this whole file before touching the Slint code.

## 1. What this is

`prowave --slint [project]` opens Pro Wave drawn by **Slint 1.18** instead of egui (round-3
"Horizon" design, boards in the Claude design canvas "Pro Wave design: rounds 1 + 2 (Copy)",
section *Round 3*). It is the **same app**: the same `Project` model (`src/model.rs`), the same
Logic import / `.prowave` loading, the same `EngineSync` (`src/engine_sync.rs`). Only the
drawing changes. The egui window stays the shipping app until the Slint one covers everything.

- Rust glue: `crates/prowave-app/src/slint_ui.rs`
- Markup: `crates/prowave-app/ui/slint/main.slint` (compiled by `build.rs`)
- Feature: `slint-ui` (off by default, so the usual `--offline` build is unchanged)
- Build/run on the Mac: `bash ~/Documents/deepseek-harness/default-workspace/claude-slint.sh`
  (`open` to reopen, `open "/path/Song.logicx"` with a project). Builds into `.target-slint`.

## 2. How it is wired (copy this pattern)

1. `slint_ui::run` builds `State { project, sync, ... }` in an `Rc<RefCell<_>>`.
2. A 16 ms `slint::Timer` does what the egui frame loop does: `sync.sync(&mut project)`, then
   reads `track_meters / track_rms / gain_reduction / master_peaks`, rebuilds the strip rows
   (`set_row_data`, not a new model, so nothing flickers), sets playhead / LCD.
3. The UI never touches the engine. A Slint `callback` → a closure in `run` → edits `Project`
   the same way the egui code does (e.g. `crate::automation::moved / released` for fader and
   pan) → the next timer tick pushes it to the engine.
4. Colours come from the `Theme` global (`apply_look`): Horizon and Classic share one layout.

**To port an egui screen:** find where the egui module changes `Project` (or calls a helper
like `automation::moved`, `open_or_insert`, `apply_insert`), call the **same** functions from
a Slint callback, and draw it in `main.slint` (or a new `ui/slint/<screen>.slint` imported by
`main.slint`). Do not reimplement logic that already exists; move shared logic out of the egui
file into a plain function if it is tangled with drawing, and make both front ends call it.

## 3. Rules that bite

- **No allocation on the audio thread**; never touch `prowave-engine`'s `process()` path.
- **i18n:** every `tr("…")` in Rust needs a line in all 16 `crates/prowave-app/locales/*.txt`
  (test `i18n::tests::every_language_translates_every_text`). Slint text is not translated yet;
  keep new user-facing words few and list them in your commit message.
- **Cargo.lock:** the Slint build rewrites it; `git checkout -- Cargo.lock` before committing.
- **Slint is pinned to `=1.18.0`** (1.19 needs `muda ^0.21.1`, the app pins `=0.21.0`).
- **Slint gotchas:** Flickable uses `content-width/height`; put `x: 0; y: 0` on children of a
  Flickable you want at the top; colours with an `e` followed by digits are fine in `.slint`
  files but not inside the `slint!` macro (that is why the markup is a separate file).
- Tests: `cargo test -p prowave-app --offline` must stay at 0 failures (egui code included).
- Verify every change with a picture: build with `claude-slint.sh`, open, screenshot.

## 4. Team split (by file ownership, so teams do not collide)

Each team works in its **own** new `.slint` file and its **own** section of `slint_ui.rs`
(or a new `src/slint_<screen>.rs` module). Only Team A edits `main.slint`'s window layout.

| Team | Owns | Port from (egui) | Notes |
|---|---|---|---|
| **A · Shell** | `main.slint` layout, menus, key commands, window/panel resizing, Open/Save/Save As/recent, undo/redo wiring | `main.rs`, `menus.rs`, `native_menu.rs`, `file_commands.rs`, `undo.rs` | Integrator: merges the other teams' screens into the window. |
| **B · Arrange** | `ui/slint/arrange.slint`, `src/slint_arrange.rs` | `tracks_area.rs`, `inspector.rs` | One scroll for headers + lanes; select, move, trim, split regions; waveforms/notes in regions; track header controls. **Claude does the first drag/select pattern.** |
| **C · Mixer** | `ui/slint/mixer.slint` (move the strip out of main.slint), `src/slint_mixer.rs` | `mixer.rs` | Sends, I/O, group, automation mode, insert menus (add / bypass / reorder / open), third-party GR (`mixer::hosted_reduction` — make it `pub(crate)` and call it), Inserts "Fit to strip / Always pictures" setting. |
| **D · Plug-in windows** | `ui/slint/fx/*.slint`, `src/slint_fx.rs` | `fx_ui.rs`, `analog_ui.rs` | **Claude builds the window pattern + Channel EQ (with Regions) first**; D then ports the rest of the stock plug-ins on that pattern, one per commit, matching the round-3 boards. |
| **E · Editors** | `ui/slint/editors/*.slint`, `src/slint_editors.rs` | `piano_roll.rs`, `step_editor.rs`, `event_list.rs`, `score.rs` | Piano roll first. Claude reviews the first one. |
| **F · Dialogs & settings** | `ui/slint/dialogs/*.slint`, `src/slint_dialogs.rs` | `project_settings.rs` (Appearance with Horizon/Classic/Dark/Light/Black), `plugin_manager.rs`, `plugin_picker.rs`, `new_track_dialog.rs`, import report (colour-coded green/yellow/red, board *R3 · Import report*) | Easiest team: start here. |
| **QA** | — | — | After each merge: full test suite, a picture of every ported screen in Horizon and Classic, and a short "works / broken" list per screen against the egui app. |

Order: F and C can start now. A integrates daily. B, D, E start after Claude lands their first
pattern (arrange drag/select, EQ window, piano roll review).

## 5. Status at handoff

Done in Slint: transport + LCD, tracks list with regions and playhead (read-only), mixer strips
(console faders, pan scope, insert pictures that get thinner as more are added, GR + L/R or
GR + M meters, VOL · GR · PK · RMS read-outs, M/S), Mute all / Solo all / Bypass all /
Disable all, Horizon/Classic, Open…, Space = play/stop, X = mixer.

Known gaps: third-party GR not added yet; headers and lanes scroll separately; no plug-in
windows, editors, settings, recording or saving in the Slint window yet.
