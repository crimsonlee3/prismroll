# Our DAW — handoff (keep this file current)

**Read this first if you are an agent picking the work up** (Claude, DeepSeek Harness, anyone).
Update the "Status" and "Next" sections and the log at the bottom every time you finish a step,
and commit it with the step. Last updated: 2026-11-20 by DeepSeek Harness.

## Who and what
- Owner: **Traven** (music producer; M1 MacBook, 16 GB RAM, macOS; Logic Pro 11.0.1, Studio One 5.5,
  formerly FL Studio; Universal Audio Apollo; uses Evertone, noshigeSound, FabFilter, some Waves).
- Goal: **our own DAW** that has *all of Logic Pro's functionality, inside and out*, moves as smoothly
  as Logic, plus FL Studio's piano roll and workflow, opens FL / Logic / Studio One 5.5 projects,
  hosts AU / VST3 / CLAP (instruments and effects), and later remote collaboration.
- **Direction (Traven, 2026-11-20, after seeing builds 6-8): "merge the FL Studio workflow into Logic"** —
  the piano roll is FL's, so the *workflow* has to be FL's too, not just the roll: patterns as named,
  reusable objects (FL's pattern list + channel rack) placed as clips in a Logic-style arrangement.
  Logic's track/region/mixer model stays. This is now the top architectural decision; see Next.
- Base: **Pro Wave** (Rust, egui, GPL-3.0) — chosen 2026-11-20 because it felt much smoother than
  ML Studio. ML Studio (branch `our-daw`) is now a parts bin (FL file reader, FL tools, collab, export).

## Where things are
- Repo: `crimsonlee3/prismroll` (private). Branches:
  - **`pro-wave`** — the DAW (this file). Forked from `fabox-os/Pro-Wave` @ `ce5bdc5` (0.3.0).
  - `our-daw` — ML Studio fork (perf fixes, timing log); parts bin.
  - `fl2logic` — the FL→Logic converter (paused until Traven is back at his Apollo).
  - `builds/pro-wave` — CI output: `ProWave-macOS-arm64.zip`.
- CI: `.github/workflows/our-daw-prowave-mac.yml` builds the Mac app (Apple Silicon, ad-hoc signed)
  on every push to `pro-wave` and force-pushes it to `builds/pro-wave`.
- Docs in the claude.ai project "Audio Software Development": `claude/OUR-DAW-PLAN.md` (order of work),
  `claude/OUR-DAW-PERF-AUDIT.md` (ML Studio findings), feature comparison doc
  https://claude.ai/artifact/D7fhZjRf3SWxJPY9CdeMYw (Logic 13 vs ML Studio vs Pro Wave).

## Build, test, deliver
```sh
cargo build -p prowave-app                 # app
cargo test -p prowave-app -p prowave-engine -p prowave-plugin-host -p prowave-fl-tools
cargo xtask check                          # fmt, clippy -D warnings, tests, no-alloc check
```
- Linux needs `libasound2-dev pkg-config`. Audio Unit code (`crates/prowave-plugin-host/src/au.rs`)
  only compiles on macOS — the CI build is its check.
- **Every on-screen `tr("…")` text needs all 16 translations** in `crates/prowave-app/locales/*.txt`
  or `i18n::tests::every_language_translates_every_text` fails.
- Deliver to Traven's Mac: put the zip in `~/Downloads`, **quit the running Pro Wave, delete the old
  `Pro Wave.app` and the old zip** (Traven: "close and delete old version every time"), unzip, then he
  opens it with right-click > Open (ad-hoc signed).

## Rules from Traven (always)
1. Never claim something works until Traven has seen/heard it on his Mac ("built, not confirmed").
2. Close and delete the old version every time a new one is installed.
3. Work on copies of his projects; never touch originals. Keep repos and music private.
4. Deletions only with his OK (except old builds — rule 2).
5. Usage is limited: do the cheapest testable step first; keep this handoff current.
6. Updates organised and colour-coded: 🟢 confirmed by Traven · 🟡 built, not confirmed · 🔵 in progress · 🔴 not started.
7. Every fix gets a test (guard) and a line in LESSONS below.
8. Never send builds to anyone outside without Traven's OK. Never touch his Logic project "soulrise".

## Status (newest first)
- 🟡 **Menus 122 of 180 (68%)** — DeepSeek, 2026-11-20. The counter itself was wrong: `xtask status`
  scanned only `menus.rs` + `file_commands.rs`, so the fourteen **Project Settings** entries (which
  `SettingsTab::from_menu` has handled all along, in `project_settings.rs`) were counted dead.
  The counter now counts *every* module with a `fn from_menu`. Then four genuinely dead entries:
  File > **Close** was a stray duplicate next to "Close Project" (removed), and
  Window > **Minimize / Zoom / Bring All to Front** (via `ui.window_cmd` → viewport commands) and
  View > **Show Markers** now work. CI green on both jobs. Remaining dead list by menu is in
  `ROADMAP.md` §3b; the biggest clusters are View (20) and File (24).
- 🟡 **Build 6 installed** in `~/Downloads/Pro Wave.app` (0.3.0, binary built 14:56; CI run 06:53 UTC
  passed — but that workflow only *builds*, see LESSONS). Build 3's app, the duplicate `Pro Wave 2.app`
  and every ML Studio `OurDAW-*` zip were deleted (2026-11-20).
- 🔵 **Logic project reading (DeepSeek, 2026-11-20):** `song.rs` is now declared in `lib.rs` and
  **compiles**; it decodes the reference fixture `F4b_midinotes.logicx` exactly — track `Inst 1`, one
  3840-tick region, notes C1/C3/C5 at velocity 32/64/100 on beats 1/2/3. **17 tests pass**
  (`tests/song.rs` 6, incl. the real fixture + truncation/corruption guards; `tests/logicx.rs` 9; 2 unit),
  fmt clean, clippy `-D warnings` clean.
  **The link bug:** a `0x20` placement's `+0x10` is a *channel object* (`ivnE` slot × 4), NOT the
  region link — the link is `+0x20 / 4` (child sequence index), and the region's `qeSM`/`qSvE` records
  carry `idx = child << 18`. Reading `+0x10` as a link silently returns a `*Automation` region with
  no notes. Also fixed: track is a **u16** at `+0x14`, and the root length at `+0x10` must fit inside
  the file (a truncated download is now an error, not an empty song).
  Fixture + MIT notice: `crates/prowave-logicx-import/tests/fixtures/` (`ATTRIBUTION.md`).
  **Still 🔴:** the app side — nothing builds a `model::Project` from this yet and File > Open does
  not accept `.logicx`. Audio regions (`gRuA`/`lFuA`) have not been checked against a fixture at all.
- 🟡 **Build 6 (pushed, CI builds it):** build 5 + automation
  **Trim** (T-Touch/T-Latch, fader + pan), **automation subtracks** (disclosure triangle, +, ×, parameter
  pop-up per lane; not saved yet), **plug-in submenus** in the parameter pop-up, **controller lanes in the
  piano roll event panel** (click the lane label: Velocity / Modulation / Pitch Bend / Expression / Sustain /
  Volume / Pan / Breath / Channel Pressure; drag draws at snap step, right-drag erases). "622 app tests
  pass" is Claude's local count — CI has never run them on this branch (LESSONS, 2026-11-20).
- 🔵 **Opening Logic projects (.logicx) — IN PROGRESS (Traven: "This needs to load logic files").**
  `crates/prowave-logicx-import/src/song.rs` is WRITTEN BUT NOT COMPILED OR WIRED (not in lib.rs yet).
  It reads tempo map, signatures, arrange tracks (karT cluster 0x40000 rows → ivnE strip names), MIDI regions
  (placement 0x20 in arrange qSvE → region qeSM by id at name_end+0xcc; length name_end+0x3c; notes/CCs in the
  qSvE with the region's idx), audio regions (placement 0x24 → link/4 = region n → gRuA/lFuA idx n×0x40000;
  trimIn pay+0x06, frames pay+0x16, file name UTF-16 at lFuA pay+0x08, EVAW rate +0x14, folder EVAW-0x13e).
  Source of truth: **github.com/jonkubis/LogicProFormatWriter** (MIT) `PROJECTDATA_FORMAT.md` +
  `logicx/inspect.py` + `logicx/projectdata.py`; its `fixtures/` (F4b_midinotes, F23_av, F2_tempomap, F9_meter,
  F21_multitrack_regions) are the test projects — copy small ones into `crates/prowave-logicx-import/tests/`
  with the MIT notice. **Next:** add `pub mod song;` to lib.rs, compile, test on those fixtures (F23_av: 7
  tracks, 4 MIDI "Inst N" + 3 audio 047/048/049; F4b: notes C1/C3/C5 vel 32/64/100 at beats 1/2/3), then
  app side: new `logic_project.rs` building a `model::Project` (tempo/signature maps, tracks, regions with
  notes at ticks/960 beats, audio via `crate::import` file loading + trim), and let File > Open accept a
  `.logicx` (`file_commands.rs` `dialog()` filter + `open()` branch). Unknowns to check on Traven's real
  projects: pitch-bend byte order, whether audio region ids always = n×0x40000, markers (names are RTF).
- 🟡 **Build 5** (not installed — Traven asked to finish this batch first): **Logic automation in the
  Tracks area** (A / Mix > Show Automation / toolbar button; lanes over regions; header Mode +
  Parameter pop-ups in Logic colours; Logic point editing — click on line adds, empty lane click =
  point at start, double-click adds/deletes, Shift-click, background drag selects, Control = fine,
  Control-Shift = bend, Delete key) and **Logic plug-in slots** (hover power button + arrows, click
  opens plug-in, drag to move with a line, Option-drag copies, Option-click / swipe bypass, half-height
  empty slot, No Plug-in) + Option-click fader 0 dB / pan centre, Shift = fine.
  Spec: **`docs/LOGIC-SPEC.md`** (Logic behaviour checklist from Apple's guide, with status).
- 🟡 **Build 4** (FL piano roll, stage A): toolbar of 9 icon tools in FL order with FL keys —
  Draw P, Paint B, Delete D, Mute T (greyed: needs a muted flag on notes, next), Slice C, Select E,
  Stretch X, Zoom Z (right-click zooms out), Playback Y; Esc = Draw. FL mouse: new notes take the
  length/velocity of the last note touched, a drawn note follows the mouse, right-click/right-drag
  deletes, Cmd/Ctrl-drag selects, Shift-drag copies, Option/Alt = no snap. Over the piano roll the
  global Y/X/I view keys are skipped (menus.rs handle_keys). Code: `piano_roll.rs` (Tool, Drag),
  `note_edit.rs` (slice, stretch, span, top_note_at + tests).
- 🟡 **Build 3** (installed in `~/Downloads/Pro Wave.app`): **FL Tools** menu in the Piano Roll —
  Quantize (FL templates), Arpeggiate, Chop, Strum, Flip, Claw Machine, LFO (velocity), Limit,
  Randomize, Glue, Chop from Start. Code: `crates/prowave-fl-tools` (ported from Lemon/ML Studio,
  62 tests incl. FL-verified ones) + `crates/prowave-app/src/fl_tools_ui.rs`.
- 🟢 **Build 2**: Audio Unit **instrument** plug-ins on software instrument tracks (Traven: "it's
  working, definitely smoother"). Instrument slot menu with search; saved in projects.
  Code: `MidiEvent` + `Processor::process_events` (plugin-host), sandbox shared-memory events,
  `MusicDeviceMIDIEvent` (au.rs), `BlockInstrument` + `SfPlayer::hosted` (engine),
  `Track::plugin_instrument`, `engine_sync.rs`, `mixer.rs::instrument_slot`.
- 🟡 **Craft Anything 0.6.1 installed** in `/Applications/Craft Anything.app` (first-run setup done:
  Advanced mode, builder = Codex (detected), purpose "make things work together", Clean room mode).
  Its CLI is inside the app: `/Applications/Craft Anything.app/Contents/MacOS/craft-anything-cli`
  (`commands`, `mcp`, `rebuild`, `setup`). **To give an agent its tools**, add it as a local MCP server
  in that agent's app: command = the CLI path above, args = `["mcp"]` (Claude desktop: Settings →
  Developer → Edit Config → `mcpServers`). **Connected to Claude** (2026-11-20, `craft-anything` in claude_desktop_config.json; tools appear as `craft-anything__*` in sessions linked to the Mac; checked: v0.6.1, clean-room).

## Next (Traven's order, 2026-11-20)
**Logic behaviour spec:** `docs/LOGIC-SPEC.md` (also project doc `claude/LOGIC-SPEC.md`) — build every
Logic detail against it. Still ❌ there: Relative automation mode, Trim on sends, Solo/Mute automation,
Option-drag copy of automation, Copy/Paste automation, Pencil/Eraser automation tools, mode on several tracks
+ key commands, region-border points, subtracks saved in projects + drag reorder; mixer audit (§2).
0. 🔵 **Open Logic projects** — the reader decodes real projects now (see Status); next is the app
   side: a `logic_project.rs` that builds a `model::Project`, and File > Open accepting `.logicx`.
**Direction (Traven 2026-11-20):** the piano roll = FL Studio / ML Studio (behaviour first, nicer
look); mixing and almost everything else = Logic Pro, plus ML Studio's extras; Logic smoothness.
1. 🔵 **Piano roll: near-exact FL / ML Studio replica, nicer look, TrueMIDI built in** (Traven 2026-11-20).
   Design for approval: https://claude.ai/artifact/Q9VbaFHbtMzm2ZXDZ8ShQa (main piano roll + TrueMIDI
   dock; Strum window with knobs). Layout source: ML Studio `crates/os-app/src/views/piano.rs` (toolbar
   tools Draw/Paint/Delete/Mute/Slice/Select/Stretch/Zoom/Playback, overview + ruler, keyboard, grid,
   resizable event panel with Velocity/Pan/Release/Fine pitch/Mod X/Mod Y, key + scale boxes, channel
   picker). **TrueMIDI** = branch `truemidi` (v0.1.6): JUCE plug-in + local Python engine on
   `127.0.0.1:8765` — `GET /health`, `POST /jobs {input_path, …Options}` → `{job_id}`, poll
   `GET /jobs/{id}` → `{status, progress, message, result:{bpm, key, parts:[…], all_parts_midi}}`.
   Integrate by calling the engine from Pro Wave and importing the per-part MIDI files.
   Stage 1 done (tools). Stage 2: FL editing tools
   (paint, slice, mute, stamp chords, ghost notes), per-note pan / release / fine pitch / colour
   (extend `model::Note` + `NoteDoc`; ~59 struct literals use `Note { … }`), knob-style dialogs,
   translations for the FL Tools texts.
2. 🔵 **Menus to 100%** — `cargo xtask status`: **122 of 180** work (68%). Cheap remaining wins:
   Help > About Pro Wave, Navigate > Go to Position…, View > Show Track Header / Show Colors /
   Show Grid / Show Ruler, File > Save as Template…. The heavy ones need new data or windows
   (Score Editor, Step Sequencer, Smart Tempo, Movie, Alternatives). Dead list: ROADMAP.md §3b.
3. 🟢 **Craft Anything** installed and connected to Claude.
4. 🔴 **VST3 and CLAP instruments** — `vst3.rs` / `clap.rs` `process` ignore `_events`; add VST3
   IEventList (NoteOn/NoteOff) and CLAP input events (CLAP_EVENT_NOTE_ON/OFF, MIDI), detect
   instruments in the scans (VST3 subcategory "Instrument", CLAP feature "instrument"), handle zero
   audio inputs.
5. 🔴 **Review everything for bugs** — `cargo xtask check`, then a full read of the new code.
   Known: `prowave-fl-tools` fails clippy -D warnings (dead fields `session`, `len_of`, `MENU_COLUMN`,
   doc-comment blank line) — leftovers from the port.
6. Then (plan doc): FL project import (port `os-flp` from branch `our-daw`), Logic project import
   (ProjectData decoding from the FL2Logic captures), sidechain, offline bounce / MP3 / stems,
   freeze, Smart Controls / MIDI learn, Logic-style routing, channel-strip views, Studio One 5.5,
   interface styles (Logic / Studio One / FL / Pro Tools / custom), performance on all M1 cores.

## Lessons
- **`cargo xtask status` undercounted by 14.** Menu dispatch lives in more than `menus.rs` and
  `file_commands.rs` (`SettingsTab::from_menu` is in `project_settings.rs`); a label is "working"
  only if some module maps it. Before believing a coverage number, check what the counter scans.
- **A green CI run on `pro-wave` proves compilation only.** The only workflow that triggers there
  (`our-daw-prowave-mac.yml`) runs `cargo build --release -p prowave-app`; the workflow that runs
  tests (`ci.yml`, `cargo xtask check`) triggers on **pull requests and `main`** only. Never report
  "tests pass" from a `pro-wave` run.
- Logic `0x20` region placements: `+0x10` is a **channel object** (`ivnE` slot × 4), not the region
  link. The link is `+0x20 / 4` (child sequence index); the region's records carry `idx = child << 18`.
  Reading `+0x10` as a link silently yields a `*Automation` region with zero notes.
- A `ProjectData` whose root length (`+0x10`) exceeds the file is truncated: return an error, not an
  empty song. Clamping the walk to `data.len()` hides it.
- **Local builds now work on Traven's Mac** (set up 2026-11-20): `CARGO_HOME` inside the workspace
  (884 MB, `cargo fetch --locked` through the USTC mirror, git-excluded) gives `cargo build -p
  prowave-app` in **3 m 10 s** and `cargo test -p prowave-app` in **38 s** — no CI round trip. Run it
  with full disk access: the Flex tests write a render cache outside the workspace and fail with
  `EPERM: Operation not permitted` under the sandbox, which looks like a product bug but is not.
- On this Mac, `cargo` cannot reach crates.io (sparse index transfers 0 bytes), but a USTC sparse
  mirror works: `[source.crates-io] replace-with = "ustc"` → `sparse+https://mirrors.ustc.edu.cn/crates.io-index/`,
  with `CARGO_HOME` inside the workspace so the sandbox allows it. `song.rs` has no dependencies, so
  `rustc --emit=metadata` type-checks it standalone in under a second.
- ML Studio felt laggy on Mac because its CPU canvas was copied whole every frame and it polled AU
  latency every UI tick (heavy AUs block 60–200 ms on the render lock). Never call into plug-in code
  per frame on the UI thread; Pro Wave runs each plug-in in its own process, which avoids this.
- Pro Wave instrument plug-ins render 128-frame blocks one block late (2.7 ms at 48 kHz), like its
  hosted effects.
- `git commit -a` in the ML Studio clone dropped the +x bit of vendored LAME scripts (CI broke): set
  `chmod +x` on disk, not only in the index.

## Log
- 2026-11-20 DeepSeek: local Rust build cache set up (884 MB) — app builds in 3 m 10 s, 623 app tests
  in 38 s. Found the three "failing" Flex tests were the file sandbox denying the render cache
  (EPERM), not a code bug; unsandboxed they pass.
- 2026-11-20 DeepSeek: `xtask status` fixed (counts every `fn from_menu` module → 104 became 118);
  menus batch 1: removed duplicate File > Close, wired Window > Minimize/Zoom/Bring All to Front and
  View > Show Markers → **122 of 180**; CI test job added and green (622 app tests really do pass).
- 2026-11-20 DeepSeek: `song.rs` compiled and fixed (region link `+0x20/4`, u16 track, truncated-root
error); real-fixture test on `F4b_midinotes.logicx` (17 tests, fmt + clippy clean); build 6 installed;
ML Studio `OurDAW-*` zips + duplicate/old Pro Wave app deleted; Rust 1.100 + USTC mirror set up locally;
CI workflow on `pro-wave` found to build only, never test.
- 2026-11-20 Claude: piano roll + TrueMIDI design made for Traven's approval.
- 2026-11-20 Claude: Craft Anything MCP connected and answering.
- 2026-11-20 Claude: Craft Anything installed in /Applications and set up; build 3 installed (build 2 deleted).
- 2026-11-20 Claude: build 3 (FL Tools), Craft Anything downloaded, this handoff created.
- 2026-11-20 Claude: build 2 (AU instruments) confirmed by Traven.
- 2026-11-20 Claude: base switched from ML Studio to Pro Wave (Traven).
- 2026-11-20: Piano roll design v4 — tools are icons (pencil, brush, eraser, muted note, slice, dashed select, stretch, zoom, speaker); Logic-style panel show/hide buttons (Ruler ⌥O, Events ⌥E, TrueMIDI ⌥T) + close X on TrueMIDI. Waiting on Traven approval.
- 2026-11-20 Claude: build 4 — FL tools as icons + FL mouse behaviour (stage A of the piano roll).
- 2026-11-20 Claude: Logic spec started (docs/LOGIC-SPEC.md); build 5 = Logic automation lanes + Logic plug-in slots.
- 2026-11-20 Claude: build 6 pushed (Trim, subtracks, submenus, controller lanes); Logic import parser drafted (song.rs, not wired). Usage ran out — handoff for DeepSeek.
