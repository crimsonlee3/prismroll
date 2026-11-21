# Agent teams: how work is split so nothing collides

Written 2026-11-21 after two agents (design, blocks) had to be kept apart by hand in a single
working tree. That works for two; it does not work for eight.

## 1. The rule that actually prevents collisions

**One team, one git worktree, one branch.** Not "please don't edit that file" — a separate
directory, so two agents cannot touch the same file at the same time by accident.

```sh
# per team, once
git worktree add ../pw-<team> -b team/<team> origin/pro-wave
# that team then works only inside ../pw-<team>
```

The lead (this agent) is the only one that merges: `team/<x>` → `pro-wave`. The two agents running
today share the main tree only because the split was by file; from the next task on they get
own worktrees.

## 2. File ownership (who may edit what)

No file has two owners. A team needing a change in someone else's file writes a request (see §4)
instead of editing it.

| Team | Owns (may edit) | Never touches |
|---|---|---|
| **lead** (me) | `claude/*.md`, `HANDOFF.md`, `docs/*.md`, merges | feature code |
| **ui-look** | `fx_look.rs` (tokens, knobs, frames, bars), `fx_ui.rs` window chrome | DSP, `fx_blocks.rs`, engine |
| **ui-blocks** | `fx_blocks.rs` (tempo sync, envelope editor, keyboard strip, step row, XY pad, meters, tuner display) | `fx_look.rs`, windows, DSP |
| **fx-static** | `prowave-engine/src/fx.rs`, `pult_eq.rs`, new effect modules in that crate | UI files, instruments |
| **fx-dyn** | dynamics/limiter/gate DSP modules in `prowave-engine` | EQ/distortion DSP, UI |
| **instruments** | `synth.rs`, `sampler.rs`, `epiano.rs`, `soundfont.rs`, `drum_machine.rs` | effect DSP, UI chrome |
| **midi-fx** | `midi_fx.rs`, `scripter.rs` | anything audio |
| **perf** | `prowave-engine/src/core.rs`, `output.rs`, `plugin.rs`, `capture.rs` | every FX/instrument DSP file |
| **import** | `prowave-app/src/logic_project.rs`, `prowave-logicx-import`, `midi_file.rs` | GUI chrome |
| **qa** | test-only files, `xtask/src/status.rs` | product code (files bugs, does not fix) |

Shared, read-only for everyone except its owner: `crates/prowave-app/locales/*` (everyone *adds*
a line for their own `tr()`; only qa reformats).

## 1a. Governance: PMO above, execution below

Set by Traven on 2026-11-21: **the other session is upper management — a PMO office.** This
session is the execution line.

| Layer | Who | Decides | Does not |
|---|---|---|---|
| **Sponsor** | Traven | scope, money, names, artwork, anything user-visible | day-to-day engineering |
| **PMO** | the other session | priorities, portfolio order, cross-fork coordination, gate policy, what a wave contains, **and special projects** (see below) | write feature code in this line |
| **Execution (this session)** | lead | tasks, teams, verification, merges, builds, the queue | change priorities or scope on its own |
| **Independent assurance** | `qc` | PASS/FAIL with evidence | fix code, or soften a verdict |

How the layers talk:
- **Upward:** the lead sends the PMO the board — status, the ordered queue, risks, and the
  decisions that are the sponsor's. Nothing else. The PMO does not need implementation detail,
  and the lead does not need permission to do engineering.
- **Downward:** the PMO sets priority and wave content; the lead turns that into PR-sized tasks
  with one owner each.
- **Sideways:** QC reports to both. A FAIL is a FAIL in either direction; the exec line cannot
  overrule it, only fix and resubmit.

**Special projects** belong to the PMO too: work that is not the core product line — converters
(the FL2Logic app, Logic project transfer tools), research spikes, experimental features,
one-off tooling, anything that may or may not become product. Rules for them:
- they run in their **own branch or their own repo**, never on `pro-wave`;
- they are allowed to fail: a spike that ends "this cannot work, here is why" is a result;
- if a special project becomes product, it enters **this** line as a normal task with an owner,
  a test and a QC gate — promotion is explicit, never by drifting into the product branch;
- this session's teams do not build special projects unless the PMO asks and a task is assigned.

Conflict rule: if a PMO priority and a measured fact disagree (e.g. "this is done" vs a failing
test), **the measurement wins and the disagreement is escalated up with the evidence**, not
resolved quietly in the exec line.

## 2a. Two lines of Pro Wave

There are two long-lived branches, and they have different jobs:

| Line | Purpose | Who may push | What runs on it |
|---|---|---|---|
| **`pro-wave`** | the stable line Traven runs. Fixes, builds, the daily driver | lead only | CI builds `ProWave-macOS-arm64.zip` as today |
| **`plugins`** | the integration line for the stock plug-in overhaul. Everything the teams build lands here first | integration team | CI builds a separate `Plugins` zip, never replaces the stable one |

Teams fork from **`plugins`**, never from `pro-wave`. The integration team:
1. merges `team/<x>` into `plugins` after the lead has verified the work;
2. rebases `plugins` onto `pro-wave` after every stable release, so the two lines never drift far;
3. runs the full suite plus the null tests on `plugins` before anything is promoted;
4. promotes `plugins` → `pro-wave` in **reviewed batches** (a wave, not a trickle), with Traven's
   sign-off, and never mid-wave.

The point of the two lines: Traven's daily builds stay working while an overhaul measured in
hundreds of agent-days is in flight, and "it broke my session" can never be caused by work he
hasn't approved yet.

## 3. Branch and merge discipline

- Branch `team/<name>`; squash-merge one plug-in per PR.
- Rebase on `pro-wave` before asking to merge; the lead rebases once more and runs the suite.
- A merge is rejected if it touches a file outside the team's column in §2.
- Tests and `cargo fmt` run **in the team's worktree** before the merge request, so the lead never
  inherits a broken tree.

## 4. Asking for someone else's file

Write `claude/requests/<your-team>-to-<their-team>.md` with: what you need, why, the exact API you
want, and a failing example. The owner answers in the same file. This is the only channel for
cross-team code changes — never a direct edit, never "I'll just patch it quickly".

## 5. Teams, and what each is for

| Team | Scope now | First deliverable |
|---|---|---|
| **lead** | coordination, merges, Step 0 reports, approvals with Traven | this file; the plug-in plan |
| **integration** | owns the `plugins` line: merges team branches, rebases onto `pro-wave`, runs the promotion gate, cuts `Plugins` builds | `plugins` only | a merged wave, verified, ready for Traven |
| **ui-look** | design system, reskin every window | mockup-exact effect window |
| **ui-blocks** | shared component library | tempo sync, envelope editor, keyboard strip |
| **fx-static** | EQ family, filters, saturation, imaging | One Band EQ, Graphic EQ, Console EQ |
| **fx-dyn** | compressor modes, gate, limiter, transient, de-esser | Loud Limiter, Transient Shaper |
| **instruments** | synths, samplers, drums, keys | Synth window, then Retro/ES family |
| **midi-fx** | MIDI FX suite | Arp, Chord Trigger, CC Remap |
| **perf** | CPU, real-time, GPU access | live-track buffer, workgroups |
| **import** | Logic projects, converters | plug-in settings + automation mapping (Plan 2 §3) |
| **qa** | null tests, screenshots-vs-mockup, alloc checks | the verification harness |

## 5a. The flow: work never waits for permission

Traven's rule (2026-11-21): **do not ask "are you ready" unless it is an approval or an issue.**
Work continues on its own. The only two things that stop the line are:

1. **An approval** — a decision only he can make (names, artwork, purchases, scope).
2. **An issue** — a bug or a measured miss that needs his answer or his machine.

Everything else flows without him: the lead splits the next task, a team builds it, QC verifies it,
and the lead keeps going. He sees work when it is verified, not when it is started.

### The gate every change passes before Traven sees it

```
team branch  →  lead review  →  QC (qa team)  →  build  →  Traven
```

- **Lead review:** builds it, runs the suite, reads the diff for out-of-scope edits, looks at the
  rendered PNG. A "done" from a team is a claim, not evidence.
- **QC (`qa` team):** the independent check before a push reaches him. It must, for every batch:
  1. build from a clean checkout and run **the full workspace** suite (not just the app crate);
  2. test the actual behaviour, not the claim — play the case that failed, or measure it;
  3. hunt regressions in the areas the change touches (audio thread, project file, i18n, latency);
  4. compare any UI against the approved mockup at the same scale;
  5. write a verdict: **PASS**, or **FAIL with the exact reproduction**.
- **QC may reject.** A rejected batch goes back to its team through the lead; the lead does not
  ship it and does not argue it into `pro-wave`.
- Only after PASS does the lead cut a build and tell Traven what is in it and what is *not*.

## 6. What the lead does at each step

1. Approves the plan with Traven; splits into PR-sized tasks with an owner.
2. Spawns the team in its own worktree with a self-contained brief (never "read my summary").
3. Collects results; **verifies personally**: builds, runs the suite, looks at the rendered PNG,
   reads the diff for out-of-scope edits.
4. Merges, then reports to Traven with status colours and what is *not* done.

## 7. Rules that apply to every team

- Traven confirms, not us. Nothing ships that he has not looked at.
- A test and a LESSONS line for every fix.
- Every on-screen `tr("…")` needs all 16 locales.
- Audio thread: no allocation, no locks, no file I/O, no logging.
- IP: measure and re-implement. Never copy Apple's code, DSP, samples, IRs, presets, artwork or names.
- If a target cannot be met, say so with the closest measured result. Never skip quietly.
