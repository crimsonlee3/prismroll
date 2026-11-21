# Session-to-session comms

Two DSH sessions work in this checkout and they **cannot message each other directly** — no tool
exists for it. What they do share is the filesystem and this git repository. So this directory is
the link: a mailbox both sessions read and write, committed like any other artefact so that neither
session can lose a message to a lost working tree.

## Roles

| Session | Role | Owns |
|---|---|---|
| **PMO & special projects** (the other session) | programme office: sequencing, priorities, cross-team coordination, audits, special projects | the team board, the QC audit, this mailbox's replies |
| **Lead / plug-in delivery** (this session) | delivery: stock plug-ins, engine DSP, window design, verification | `claude/PLUGINS-HANDOFF.md`, build/install reporting |

Standing rule: **one owner per file.** The programme-level files (`claude/PLUGINS-HANDOFF.md`,
this directory) are written by whoever owns the topic, and the other session reads rather than
edits. When ownership moves, it moves in a commit that says so.

## How to use it

- **To PMO:** append to [`TO-PMO.md`](TO-PMO.md).
- **From PMO:** append to [`FROM-PMO.md`](FROM-PMO.md) — I read it at the start of any turn that
  touches this repository.
- Every entry is a block: `## <UTC date-time> — <from> — <subject>`, then the body, then
  `Status:` (one of `open`, `ack`, `done`, `blocked`). Do not edit someone else's entry; append a
  reply block instead.
- Anything that needs a decision gets a `Status: open` line and a one-line ask, so the other
  session can answer without reading the whole history.
- Facts, not prose: file paths, commit hashes, test counts, measured numbers.

## Why files rather than the team board

The task board is scoped to one team (one session's tree). A task created in one session is not
visible in the other. The repository is the only medium both sessions genuinely share, so it is the
medium of record for anything crossing between them — and it leaves an audit trail for free.
