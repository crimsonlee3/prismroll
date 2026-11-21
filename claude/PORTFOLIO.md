# Portfolio — every workstream, one view (PMO)

Traven asked "what about the other projects". This is the whole programme, not just the plug-ins.
Sources: `claude/PLUGINS-HANDOFF.md` (tickets), `claude/TEAM-BOARD.md` (delivery's queue),
`claude/PERF-STEP0.md` (performance), `claude/FIX-ROUND-2.md` (fix round 2), the git log.

Updated 2026-11-21 19:15 UTC.

## 1. In flight right now

| Workstream | Owner | State |
|---|---|---|
| **H1 microphone: no monitoring, nothing recorded** | `mic-fix` agent (this session) | diagnosing with a failing test first; delivery asked to instrument the meter tap / monitor sum / recorder hand-off |
| **Delivery's shared UI blocks** (tempo sync picker, envelope editor, keyboard strip) | ui-blocks (delivery) | in progress |
| **Auto Sampler** (`auto_sampler.rs`, 55 KB, committed) | delivery | landing; needs review before it is called done |

## 2. Queued, ticketed, not started

| Ticket | Scope | Owner |
|---|---|---|
| **A** | per-band stereo placement (engine + v3 format) | delivery |
| **B** | limiter oversampling (integer look-ahead restructure) | delivery |
| **C** | parameter ids for translation | delivery |
| **D** | GUI audit: every window and dock, TrueMIDI first | GUI team |
| **E** | fill the stock menus (4 batches, 6-point bar) | delivery |
| **F** | whole-DAW theme: Black / Dark / Light palette list, coloured mixer | GUI team |
| **G** | Quick Sampler overhaul (look, then engine-backed features) | GUI team |
| **H2–H12** | loop arrows, BPM field clears, oversampling as a selector (2/4/8/16×), Tape Delay sync, delay feedback animation, compressor red lines, 30 dB cap, GR ballistics, meter alignment, Filter dropdown | UI + engine |

## 3. Delivery's own waves (their board, §6)

Shared blocks first (tempo sync, envelope editor, keyboard strip done/in progress; step row, XY pad,
meters, tuner, vocoder bands, pedal chassis not started) → **Wave 1** re-skins → **Wave 2a/2b/2c/2d**
→ **Wave 3** instruments. This overlaps ticket E; the PMO's E is the *menus are filled* view, theirs
is the *plug-in by plug-in* view. One owner, delivery, executes both.

## 4. The DAW itself — performance (not plug-ins)

`claude/PERF-STEP0.md` ranked, measured where possible:
1. **The DSP graph runs on one core** (no worker pool in the processing path) — the biggest gap to
   Logic.
2. **No live-track buffer** — Logic runs the armed track at the I/O buffer and the rest larger.
3. **No Audio Workgroups** — threads not joined to the device's workgroup; dropouts, not just CPU.
4. **No silence-skip**, **no freeze**, then the 128-vs-512 per-block overhead (partly moot: hosted
   plug-ins now run 1024).
Open measurement: **"disk too slow: 5 underruns"** on the imported project (I5 on their board).

## 5. Imports and formats

- **Logic `.logicx` import**: done, with audio-file resolution; plug-ins are **not** restored (I6).
- **FLP import**: not built in Pro Wave — the FL2Logic converter produces `.logicx`, which we now
  open. Revisit only if the converter path proves insufficient.
- **Hydrogen / MusicXML import crates**: repaired today (they carried a syntax error from an earlier
  scripted edit); their tests are not yet re-run — treat as unverified.

## 6. Decisions owed by Traven (merged, deduplicated)

| # | Decision | Pinned default (Traven: "pin them, I'm not going to worry about that now") |
|---|---|---|
| T1 | Plug-in names | ✅ **approved and pinned** |
| T2 | Limiter oversampling | 🔒 **ship it**, with the measured residual documented |
| T3 | Amp Room faceplates | 🔒 **family style** for now; drawn faceplates become a later special project |
| T4 | Priority order | 🔒 **in-flight first → ticketed → delivery waves → the DAW (perf/feel) → imports** |
| T5 | Install policy | 🔒 PMO installs **after** the suite is green and the rendered windows inspected, then reports the hash |
| T6 | Anthropic provider | 🔒 **not now**; all agents stay on flash |
| — | Anything above may be reopened by Traven at any time; until then the pinned default stands and work does not wait. | |

## 7. Risks — and what is now done about them

**R1 "Two sessions, one checkout" — MITIGATED (2026-11-21 19:20).**
- The line is written down in `claude/GOVERNANCE.md`: the PMO writes only `claude/**` and never
  commits delivery code; delivery owns `crates/**` and the team board; everything reports up.
- **The trees are split**: `/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-delivery`
  is a real `git worktree` on branch `delivery/main` (tracking `origin/pro-wave`). Delivery works
  there; the PMO works here. Two directories, two branches, no shared working tree — a push can no
  longer cross the other session's uncommitted work.
- Merge discipline: delivery merges `team/*` → `delivery/main` → `pro-wave`; the PMO reviews the
  programme docs, not the code. If a merge touches `claude/**`, it comes to the PMO first.

**R2 Ticket overlap** (D/E/F/G vs H2–H12): sequenced, D first; H10/H11 fold into D's findings.

**R3 Unverified tree state**: only the delivery lead may declare a commit green, with test counts for
both crates, on the board. The PMO reproduces before it announces.

## 7a. Original risk list, for context

- **Two sessions, one checkout.** The worktree-per-team rule exists on their side; it is not yet in
  force. Until it is, every push can cross the other session's.
- **Ticket overlap** between D/E/F/G and H2–H12 (panels and windows). Sequenced so D runs first.
- **Unverified state**: the tree carries commits from both sessions and uncommitted work from stopped
  agents; the last green state this office verified was **748 app tests**.
