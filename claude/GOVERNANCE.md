# Governance — one PMO, one execution line, everything travels up

Traven, 2026-11-21: *"This session here, this is the project management office and will only work
special projects. The other session should have consolidated everything else and they should be
working down from the leads to the various teams. Everything should travel right back up the pipeline
to this session, to me."*

## The line

```
Traven
  │  decisions, priorities, sign-off
  ▼
PMO & Special Projects Office        ← this session. Never writes delivery code.
  │  tickets, sequencing, acceptance, the daily update
  ▼
Delivery lead                         ← the other session. Owns the checkout for code.
  │  work orders, merges, verification
  ▼
Teams (ui-look, ui-blocks, DSP, instruments, import, QC)
  │  work
  ▼
Everything reports back up the same path, to the PMO, and the PMO reports to Traven.
```

**One report a day reaches Traven** — the PMO's. A team that wants something from the sponsor says
it to the delivery lead; the lead puts it on the board; the PMO puts it to Traven with a
recommendation. Nothing skips the line, in either direction.

## Who writes what

| Path | Writer | Reader |
|---|---|---|
| `crates/**`, `xtask/**`, build scripts | **delivery only** | everyone |
| `claude/**` (governance, handoffs, comms, portfolio, names) | **PMO only** | everyone |
| `HANDOFF.md`, `docs/**` | PMO (programme docs) / delivery (technical docs) — announced in `claude/COMMS/` | everyone |
| The team board (`claude/TEAM-BOARD.md`) | delivery | PMO |

The PMO **may read code, run tests and reproduce bugs** — it must not commit code. If the PMO needs a
code change, it is a ticket. That is the rule that keeps the programme honest: the office that
accepts the work does not also write it.

## Decision rights

| Decision | Who |
|---|---|
| What is built next, in what order | **PMO** (on Traven's priorities) |
| How it is built, file layout, team split | **delivery lead** |
| What passes acceptance | **PMO**, on evidence |
| What is installed on Traven's machine, and when announced done | **PMO** |
| Names, portfolio scope, hiring of new workstreams | **Traven**, on PMO recommendation |
| Anything that changes the product's promise to Traven | **Traven** |

## Hold the install until the queue is clear (Traven, 2026-11-22)

"Finish everything before pushing the next app." So: **no new build is installed until every queued
item is merged, the suites are green, and the QC pass on the merged app is written up.** Merging and
pushing branches continues; only the *install* waits. The queue, in order:

1. `dynamics` — −88.5 dB at silence, the red GR lines, the 30 dB cap, meter ballistics, meter alignment
2. `motion` — delay taps animated in the stereo field, chorus/phaser movement
3. `classic` — the OG palette as a fourth option; the MIDI pattern overlap on import
4. `gui` — bundle Inter + JetBrains Mono app-wide, then the per-window polish pass
5. ~~`analog` §10 faceplates~~ — **out of the queue (Traven, 2026-11-22): the design is done. The board
   `claude/plugin-design/round2/Analog-Faceplates.dc.html` and `claude/ANALOG-LOGIC-CONVERSION.md` are in
   the repo and are the spec when we pick it up; nobody designs it again.**
6. `research` — FabFilter measurement specs for §9
7. `autosampler` — the remaining refinements (IN meter, partial stop)
8. `qc` — the pass over the merged app, then the single install

## The QC gate (added 2026-11-22 after four defects reached the sponsor in one build)

Traven: "this is why QC is important." Four things shipped in build 42 that a single pass of actually
using the app would have caught: the plug-in menu would not scroll to its end, typing in the search
field closed the window, no mixing plug-in had auto gain, and the multiband compressor had no usable
face. Each was in a window nobody *used* after building it — the teams verified tests, and tests do
not click.

**Standing rule: a build is not installed until a QC pass has been run against the installed app and
its findings are in `claude/QC-AUDIT.md`.** QC is an independent role: it writes no features, it opens
every window, uses every control, and reports only.

What a QC pass covers, per build:
1. **Every window opens, and every control in it does something** (or is disabled with a reason on
   hover). Click each one; note dead ones.
2. **The four questions a user asks first**: can I find it, can I read it, can I use it without a
   manual, does it do what it says.
3. **The asks in `claude/ASKS-LEDGER.md`** — anything marked shipped is re-checked, not trusted.
4. **Menus and lists reach their end** (scroll, search, long lists).
5. **Both palettes legible**, 1024×700 still usable.
6. The suites are green **and** the build's own artifact was exercised (not a stale download).

## Escalation

1. Team → delivery lead: immediately, on the board.
2. Delivery lead → PMO: same day, in `claude/COMMS/FROM-DELIVERY.md`.
3. PMO → Traven: in the daily update, or immediately if it blocks the day's work.
4. Anything that would cross the line (a spy on Traven's machine, a build sent outside, a change to
   his own projects) is refused, not escalated.

## What "special projects" means here

The PMO runs what has no obvious home in the delivery waves: the recording/monitoring fault when it
blocks everything, the performance programme, import/format questions, audits, and the organisation
itself. It does not run feature delivery — that is the line's job.
