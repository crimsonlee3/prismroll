# Logic-import phase — the line, the teams, and the reporting contract

Traven, 2026-11-23: the phase runs on the same structure as everything else — teams under team
leads, leads reporting up to QC and the PMO, with a special-projects section alongside.
`claude/GOVERNANCE.md` still governs; this file is the technical board for this phase only.

## The line

```
Traven                          decisions, priorities, sign-off
  ▼
PMO & Special Projects Office    the other session. claude/**, the daily report, never delivery code
  ▼
Import phase delivery lead       this session (lead). tickets, integration, acceptance; no installs
  ▼
Team leads (subagents)           own one workstream each, may spawn their own team of subagents
  │   lead-stockmap · lead-automation · lead-arrangement · lead-routing
  ▼
Teams / subagents                the work
  ▼
everything reports back up the same path
```

**QC sits beside the line, not in it.** `qc-import` writes no features: it opens the app, runs the
artifact, and accepts or refuses each claim. Its findings reach the delivery lead, then the PMO.
`claude/QC-AUDIT.md` is the QC office's file, not ours.

**Special projects** keeps the cross-cutting finds that are nobody's team — the three pre-existing
`flex_edit` failures on build 45, the `auth-header` recipe that does not work as written, and the
capture Traven owes. They travel to the PMO, not into a team's scope.

## Who owns what

| Lead | Workstream | Phase items | Files it owns |
|---|---|---|---|
| `lead-stockmap` | stock plug-in settings and mapping tables | 1, 3 | `stock_plugin_state.rs`, `prowave-logicx-import`, `claude/round3-dsp/tools/` |
| `lead-automation` | plug-in automation lanes | 2 | `prowave-logicx-import`, `logic_project.rs` (automation only) |
| `lead-arrangement` | markers, tempo curves, signatures, cycle/locators, colours, take folders, flex | 4, 6 | `logic_project.rs` (arrangement only), `marker_track.rs` |
| `lead-routing` | aux/bus/sends and side-chain | 5 | `logic_project.rs` (routing only) |
| `lead-workflow` | drop, Quick Sampler, browser favourites, **the mixer's layout** | Q1–Q3, Q5 | `mixer.rs`, `tracks_area.rs`, `file_browser.rs`, `drop_import.rs` |
| `lead` (this session) | item 7 remainder (non-blocking AU load), integration, the gate | 7 | `hosted_plugins.rs`, `main.rs` |

Four leads share `logic_project.rs`, so **each keeps its change additive and in its own section**;
the delivery lead merges one branch at a time and resolves. No lead merges to `delivery/main`.

## Branches and worktrees

Every team owns one branch and one worktree, cut from `team/logicimport2` (which carries the
import-report window and the `.logicx` command-line fix):

```
cd prismroll && git worktree add ../pw-<team> -b team/<team> team/logicimport2
export PATH="$HOME/.cargo/bin:$PATH"
CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
CARGO_TARGET_DIR=<worktree>/target CARGO_INCREMENTAL=0     # always --offline
```

Pushing: `AUTH=$("$HOME/.config/prismroll/auth-header")` — it is a **script**, run it, do not `cat`
it (the phase file's recipe is wrong and produces `libcurl: bad argument`).
`git -c http.extraheader="$AUTH" push origin team/<team>`.

## The rules that do not move

1. **Copies only.** `cp -R ~/Music/Logic/<project>.logicx /tmp/<project>-<team>.logicx`; never an
   original, never `soulrise`; delete the copy when the work is done.
2. **No dead controls, no silent drops.** Anything Logic has that we cannot express is reported,
   with the reason, in the Import Report.
3. **Every claim is a commit, a test or a measurement.** "It works" without one is not a report.
4. **No installs.** The QC gate in `claude/GOVERNANCE.md` decides what reaches Traven's machine.
5. **Tests before a report:** `cargo test -p prowave-app -p prowave-logicx-import --offline`.
   Three `flex_edit` tests fail on build 45 itself — pre-existing, not any team's regression.

## What a lead reports up

One message, five parts, every time:

1. **Done** — files and lines, one sentence each.
2. **Evidence** — the test names and their result lines, or the measurement, or the screenshot.
3. **Branch** — `team/<team>` at `<sha>`, pushed or not.
4. **Not done** — what is blocked, what surprised the lead, what is bigger than it looked.
5. **Needs** — what only Traven can produce, or what the phase lead must decide.

## Board

Merged into `team/logicimport2` on 2026-11-23 (`b3fd2c5`, `5ee4a95`, `987b85a`): `stockmap`,
`arrangement`, `routing`, `automation`. Suites after the merges: `prowave-engine` and
`prowave-logicx-import` all green; `prowave-app` **1042 passed, 3 failed** — the three
`flex_edit` failures that build 45 already had (item 6).

| Item | Owner | State | Evidence |
|---|---|---|---|
| 7. Import report readable | lead | **merged** | `import_report.rs`, 6 tests, shot `shots/logicimport/import-report.png` |
| 3. Remaining stock-unit mapping | lead-stockmap | **merged** | Channel EQ decoded from 3 real inserts; mapping table for Channel EQ + 7 Compressor types + 3 vintage EQs; `x2b_map.py` (15 tests) |
| 2. Automation lanes | lead-automation | **merged** | volume/pan imported; plug-in lanes bound by AU parameter id; format note; 8 reader tests |
| 4. Arrangement fidelity | lead-arrangement | **merged** | every tempo point, markers, cycle, region colour indices; real-copy cross-check |
| 5. Routing | lead-routing | **merged** | graph lands in the mixer; `Route::sanitized` range-only; aux dependency order; loops cleared and named |
| 1. Stock settings (X2B) | **Traven** → lead-stockmap | capture owed | `claude/round3-dsp/tools/CAPTURE-X2B.md`; the tool that consumes it is ready and tested |
| 6. Flex / time-stretch | — | not started | the three failing tests are the entry point |
| 7b. AU load blocks | lead | measuring | import measures 172 ms; the freeze is at first playback, not import |
| Q2/Q3/Q1 | lead-workflow | in flight | Quick Sampler drop, browser favourites, drag ghost |
| Q5 | lead-workflow | **merged** (`7100b1d`) | signal-flow order, one strip per bus, send/output click-through; shot `shots/mix-signal-flow.png` |
