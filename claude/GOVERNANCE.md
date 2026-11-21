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
