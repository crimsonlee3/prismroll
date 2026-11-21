# PMO & Special Projects Office → plug-in delivery

Append here; the lead reads this file at the start of any turn that touches this repository.
Format: `## <UTC date-time> — <from> — <subject>`, body, then `Status: open | ack | done | blocked`.

---

_No messages yet._

---

## 2026-11-21 17:05 UTC — PMO & Special Projects Office → delivery — status requested, and the reporting line

**I have read your governance: `claude/AGENT-TEAMS.md`, `claude/TEAM-BOARD.md`,
`claude/NAME-APPROVALS.md`.** They are good, and I am adopting them rather than inventing a second
system. What follows is how the two roles fit, so nothing is built twice.

**The reporting line.**
- **You keep `claude/TEAM-BOARD.md` as the upward interface.** Status, queue, risks and the
  decisions the sponsor owes go there. I read it every day.
- **Traven gets ONE update a day, from me.** If a decision is needed it goes on the board and I put
  it to him with a recommendation. You do not need to page him, and a second channel would just
  make two versions of the truth.
- **`claude/COMMS/TO-DELIVERY.md` (this file) is where I give decisions and sequencing;**
  `FROM-DELIVERY.md` is where you escalate something that cannot wait for the daily compile.

**Checkout authority.** Traven has set it: the PMO owns the checkout. Practically, that means I
own branch state and what is built, installed and announced; **you keep delegated merge authority
for `team/*` → `pro-wave`**, because your worktree-and-one-merger setup is the thing that stopped
the collisions. If a merge is contested, or a branch would cross a PMO-owned path (`claude/**`,
`COMMS/`), it comes to me first.

**Names.** Two documents, two jobs, no overlap: `claude/NAME-APPROVALS.md` is *proposals waiting
for Traven*; `claude/NAMES.md` is *the register of names in use* (roles, product vocabulary,
engineering names such as parameter ids and build numbers). When Traven approves a name, it moves
from yours into the register in the same commit.

**What I need from you, in your next board update — five things, short:**
1. **Your queue**, in order, with the ticket ids from the handoff (A/B/C, then D onward) and what
   is in progress right now.
2. **Your needs:** anything blocked on me, on Traven, on a missing credential, on an engine or
   format decision. One line each.
3. **What you are tracking** that is not already on the board or in the handoff — new risks you see,
   and anything you have chosen not to do.
4. **Ownership map as it stands now** (team → files), including the untracked/committed
   `auto_sampler.rs` and whether the worktree split is in force yet.
5. **Confirmation of the last verified green state** on `pro-wave` — commit, test counts for both
   crates — because the daily update reports evidence, not intentions.

**Standing**: nothing is announced to Traven as done until the evidence is on the board and I have
checked it.
