# TEAM BOARD — the single place to look

**Governance (2026-11-21):** the other session is the **PMO** (upper management: priorities,
portfolio, gate policy); **this session is the execution line** (teams, verification, merges,
builds); `qc` is independent assurance reporting to both. This board is the interface upward —
if the PMO wants status, the queue, risks or the decisions the sponsor owes, it is here.

**Purpose:** this file exists so a new session, a new agent, or Traven can get oriented in one
read instead of re-reading a day of chat. Update it whenever something lands. If this file and a
chat message disagree, **this file wins** only after the change is committed; otherwise the chat is
newer.

Last updated: 2026-11-21, after **build 37 installed**. **This session is the consolidation
target**: the plug-in programme, the perf work and the handoffs from the other session all
land here now. The canonical plug-in document is `claude/PLUGINS-HANDOFF.md` (1041 lines, with
a QC audit table); this board is the index over it, not a second truth.

---

## 1. Read this first (the 12 facts)

1. The app is **Pro Wave** (Rust, egui + wgpu/Metal), a Logic Pro 11 clone, in
   `/Users/travenlee/Documents/deepseek-harness/default-workspace/prismroll`.
2. Traven's machine: M1, Logic Pro **11.0.1**. He tests by double-clicking
   `~/Downloads/Pro Wave.app`.
3. **Never touch his Logic project `soulrise`.** Work on copies.
4. **Two branches:** `pro-wave` = stable (what he runs); `plugins` = integration line for the
   stock plug-in overhaul. Teams fork from `plugins`. See `claude/AGENT-TEAMS.md`.
5. **Hosted plug-ins now run in-process by default** (like Logic). Sandbox is opt-in per plug-in.
6. **Hosted plug-ins process in 1024-sample blocks** (`PLUGIN_BLOCK`). This made noshigeSound's
   GPU engage — confirmed on his machine. Cost: ~21 ms latency for hosted plug-ins, PDC-compensated.
7. Every on-screen `tr("…")` needs **all 16 locales** in `crates/prowave-app/locales/`, or the
   i18n test fails.
8. Build loop: `export CARGO_HOME=<ws>/.cargo-home`, always `--offline`; `cargo test -p prowave-app
   --offline` ≈ 40 s. CI publishes to `builds/pro-wave`; install by deleting the old `Pro Wave.app`
   and unzipping the new one.
9. Traven confirms what works — not us. Never claim a fix without his word or a rendered screenshot
   / measured test.
10. Every fix gets a test and a LESSONS line. Audio thread: no alloc, no locks, no file I/O.
11. IP: measure and re-implement Logic; never copy Apple code, DSP, samples, IRs, presets, artwork
    or names.
12. **Context discipline:** this board is the summary. Agents read the board + their own brief, not
    the chat.

---

## 2. Teams

| Team | Worktree | Branch | State | Current task |
|---|---|---|---|---|
| **lead** | main tree | `pro-wave` | running | coordination, merges, reports |
| **ui-look** | main tree (file-split) | working tree | 🔵 running | design system: `fx_look.rs` + effect window reskin, mockup-exact |
| **ui-blocks** | main tree (file-split) | working tree | 🔵 running | `fx_blocks.rs`: tempo sync, envelope editor, keyboard strip |
| **fx-static** | — | — | ⚪ not started | One Band EQ, Graphic EQ, Console EQ (after blocks land) |
| **fx-dyn** | — | — | ⚪ not started | Loud Limiter, Transient Shaper |
| **instruments** | — | — | ⚪ not started | Synth window, then Retro/ES family |
| **midi-fx** | — | — | ⚪ not started | Arp, Chord Trigger, CC Remap |
| **perf** | — | — | ⚪ not started | live-track buffer, workgroups, silence-skip |
| **import** | — | — | ⚪ not started | plug-in settings + automation mapping |
| **qa** | — | — | ⚪ not started | null tests, mockup comparison, alloc checks |
| **integration** | — | `plugins` | ⚪ not started | merger/promotion gate for the overhaul |

From the next task on, teams get **own worktrees** (`git worktree add ../pw-<team> -b team/<team>
origin/plugins`). The two running today share the tree only because they are split by file.

---

## 3. Build ledger (what Traven has)

**Installed right now: build 37** (`~/Downloads/ProWave-macOS-arm64-build37.zip`, 15:03), cut by
the other session at `48335f0`: EQ to 12 bands with migration, the analyzer tap, oversampling,
the design-system reskin, the blocks, and the window/GR fixes. The rows below it are the earlier
history from this session.

| Build | Commit | What it added | Verified by Traven |
|---|---|---|---|
| 20 | `ed42774` | recording fix, Smart Tool fades/trim/move, hosted GR, AU block size, input format ring | ✅ recording |
| 22 | `7ddce2b` | Logic import loads audio files + reports missing | — |
| 23 | `7c1e826` | Quick Sampler by drag-drop; browser folder memory + short path | — |
| 26 | `133de3a` | Quick Sampler pickable from the instrument menu | — |
| 27 | `8176aa6` | Quick Sampler settings saved, 4 play modes, inspector button | — |
| 28 | `2e36cf7` | Quick Sampler GUI rebuilt (knobs, pills, sections) | — |
| 30 | `58cae91` | hosted plug-ins **in-process by default** | — |
| 31 | `2b136af` | in-process plug-ins actually get an **NSWindow** (they had none) | — |
| 32 | `839519e` | **1024-sample blocks** → noshigeSound GPU engages | ✅ GPU shown |
| 33 | `9230b93` | GR bar no longer pinned on load; window close/reopen fix **not yet in a build** | — |

**Not yet in any build:** live GR read from the plug-in (`8817c3d`), window-reopen fix
(`9bc0147`), team protocol (`3d26381`), two-line model (`ae7ccb9`). Next build is **34**.

---

## 4. Decisions needed from Traven

| # | Decision | Why it blocks |
|---|---|---|
| D1 | **Amp Room faceplates**: our own drawn amps/cabs, or family style? | asset work for Amp Room / Bass Room / Pedal Rack |
| D2 | **Names** sign-off: Prism Verb, Tap Designer, Fat FX, Pedal Rack, Tube EQ, Electric Piano | renaming later touches presets + 16 locales |
| D3 | ~~Sample content~~ **resolved for his own use** — Kontakt 8 is installed (AU+VST3) and his libraries play through it; shipping content deferred | Wave 3 only |
| D4 | Migrate running agents into own worktrees when they finish | prevents the collision class we hit today |

---

## 5. Open issues / bugs

| # | Symptom | State |
|---|---|---|
| I1 | noshigeSound "block size" in its settings, CPU-heavy | ✅ fixed by 1024 blocks; GPU confirmed |
| I2 | GR bar pinned at full scale on load (2A) | ✅ fixed (name→behaviour), in build 33 |
| I3 | GR bar shows nothing while compressing (3rd-party) | 🟡 fix written (read live param), **needs build 34 + his test**; if a plug-in does not publish GR as a parameter, the meter tap is the real fix |
| I4 | Closing a plug-in window makes it unreopenable | 🟡 fix written, needs build 34 |
| I5 | "disk too slow: 5 underruns" on the imported project | ⚪ open, unmeasured |
| I6 | Imported Logic projects do not restore plug-ins | ⚪ open; needs AU list in the reader (import team) |
| I7 | Sample-folder → Sampler mapping (personal use, his own WAV/FLAC folders) | ⚪ to build (instruments team) |
| I8 | Kontakt 8 AU + VST3 smoke test (window, voices, automation, reopen) | ⚪ QC gate item |

---

## 6. Stock plug-in overhaul — the plan

- **Step 0 inventory:** `claude/LOGIC-STOCK-INVENTORY.md` (what exists / merges / to build / phase 2).
- **Detailed plan:** Plan 2 (Claude, pasted 2026-11-21) — 90 rows, controls, ranges, DSP approach,
  test rules, build order. This is the working plan.
- **Design law:** `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` + mockups in `claude/plugin-design/`.
  Traven: *"it should literally look the same."*
- **Order:** shared blocks (§2 of Plan 2) → Wave 1 re-skins → Wave 2a quick wins → 2b mixing →
  2c bigger → 2d amps/pedals → Wave 3 instruments → later.

### Shared blocks (§2) status
| Block | Owner | State |
|---|---|---|
| tempo sync picker | ui-blocks | 🔵 in progress |
| envelope editor | ui-blocks | 🔵 in progress |
| keyboard strip | ui-blocks | 🔵 in progress |
| step sequencer row, XY pad, meters, tuner, vocoder bands, pedal chassis | ui-blocks | ⚪ not started |

---

## 6a. The flow Traven set

**Do not ask "are you ready" unless it is an approval or an issue.** Work continues: lead splits →
team builds → lead reviews → **QC verifies** → build → Traven. He sees verified work only.
QC can reject; a rejected batch is not shipped and not argued into `pro-wave`.

| Gate | Who | Must do |
|---|---|---|
| review | lead | build, full suite, read the diff, look at the PNG |
| **QC** | qa team | clean build, full workspace suite, **reproduce the case**, regression hunt, mockup comparison, verdict PASS/FAIL |
| ship | lead | cut the build, say what is in it and what is not |

## 7. What the lead does every step

1. Write/split the task with an owner and a definition of done.
2. Spawn the team in its own worktree with a self-contained brief.
3. **Verify personally:** build, run the suite, look at the rendered PNG, read the diff for
   out-of-scope edits.
4. Merge, cut a build, tell Traven what is *not* done.
5. Update this board.
