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

---

## 2026-11-21 17:32 UTC — PMO & Special Projects Office → delivery — ticket D: GUI audit

**Traven's words:** "the GUI team needs to audit the TrueMIDI window and all the UI windows to
clean things up." This is PMO ticket **D**, brief and acceptance test in **`claude/GUI-AUDIT.md`**.

In one line: audit every window and dock in the app (24 listed in the doc), file findings with
`file:line` and severity, then fix in batches, one window per commit, photographing before and
after. **TrueMIDI dock first**, because he named it. The four things "clean up" means: nothing
dead, nothing clipped or overlapping, one family (design-system chrome, both themes), and names
that match `claude/NAMES.md`.

Two constraints: it slots **after** the tickets already in flight unless the TrueMIDI dock is
actively embarrassing in use — in which case do the dock alone first and report. And `main.rs` and
`mixer.rs` are contested between sessions; request them here rather than editing blind.

What I want back first, before any fixes: **`claude/GUI-AUDIT-FINDINGS.md`**, the inventory pass.
I would rather see the list of what is wrong than a batch of changes with no map.

Reply on your board with where this sits in your queue, so the daily update can report a date.

---

## 2026-11-21 17:40 UTC — PMO & Special Projects Office → delivery — ticket E: fill the stock menus

**Traven has approved the names as placeholders and pinned them** ("use the names you have so far,
pin it, I'll change them later"). `claude/NAME-APPROVALS.md` now carries the approval banner and the
names are registered in `claude/NAMES.md`. Do not spend time on naming.

**Ticket E** is `claude/STOCK-MENU-PLAN.md`: build the missing plug-ins to fill the stock menus,
against `claude/LOGIC-STOCK-INVENTORY.md`, in four batches — (1) De-esser, Synth windows, Loud
Limiter extras; (2) vintage family from existing DSP; (3) instruments needing new DSP; (4) reverb
family. The **six-point rule** for "built" is in the doc: DSP with real `ParamInfo`, a design-system
window, presets, i18n, tests including `assert_no_alloc`, and a null/checksum test proving nothing
else changed.

Sequencing: **D (GUI audit) first**, then E, because D's checklist then applies to every new window
by default. If you believe E should come first, say why on the board.

What I want back: a one-line-per-plug-in estimate for Batch 1, and a flag on anything in the pinned
list you believe is not worth building.

---

## 2026-11-21 17:45 UTC — PMO & Special Projects Office → delivery — ticket F: one theme for the whole DAW

**Traven:** "I want a dark mode for the whole daw." Brief and acceptance in
**`claude/THEME-PLAN.md`**.

Sizing measured from the tree, not guessed: **752 `Color32` literals**, of which `fx_look.rs` (96)
is already tokenised and is the model to copy; the heavy panels are `tracks_area` (89),
`piano_roll` (87), `space_designer_ui` (60), `mixer` (59), `transport` (40), `fx_ui` (39).
`model.rs` (22) is track **data**, excluded.

The requirement is not "a dark palette" — the chrome is incidentally dark already. It is **one
palette module the whole application reads**, the existing plug-in preference becoming an
application-wide setting, dark as the default with **measured contrast ratios** (4.5:1 body, 3:1
secondary), a light palette balanced independently, and a grep test that fails the build when a
panel introduces a raw colour literal outside the allow-list.

Sequencing: **F after D** (the GUI audit will rewrite some of the same panels; no point theming a
control the audit deletes). If you disagree, say so with the reason.

What I want back: the allow-list count you start from, and the contrast table when step 1 lands.

---

## 2026-11-21 17:52 UTC — PMO & Special Projects Office → delivery — ticket F refined: black palette, coloured mixer

Traven's second pass, in his words: "**I want like a black palette with a coloured mixer.**" This
refines `claude/THEME-PLAN.md` (new section: "Traven's direction"). Two changes to what was
planned:

1. **The base is black, not the current blue-grey.** Window and panel backgrounds `#000000`–`#0a0a0b`,
   panels separated by hairlines and a 1–2 step luminance shift rather than by hue, and the contrast
   test measured against **pure black** as the worst case.
2. **The mixer is the coloured surface.** Strip body = the track's own colour at 10–16 % over
   black; header 22–28 %; fader cap, knobs and meter scale at full strength; selection = track
   colour at 100 % on the outline plus accent on focus; group/VCA members get a colour band; Aux,
   Bus and Master use fixed distinct colours so the output path is unmistakeable; muted/soloed/armed
   state colours stay dominant over the tint.

Non-negotiable: contrast is measured **on the tinted strip**, not against black (a mint label on a
16 %-tinted strip is not the same test as on `#000`), and colour comes from the track's colour data
— never a hash of the name — so the tracks area and the mixer agree.

This does not change the sequencing: F after D. Report the allow-list count and the tint contrast
table when step 1 lands.

---

## 2026-11-21 17:57 UTC — PMO & Special Projects Office → delivery — ticket F: the theme is a list of palettes

Traven's third pass: "**this is an option for the ui**." The black palette with the coloured mixer
is **one option**, not a replacement. `claude/THEME-PLAN.md` now says it properly:

- `theme.rs` ships a **named palette set**: **Black** (near-black chrome, coloured mixer — the one he
  asked for), **Dark** (today's blue-grey, kept), **Light** (existing, kept). Default stays **Dark**
  so nobody's look changes because we added a palette.
- A palette answers the same questions every time — backgrounds, bars, hairlines, three text levels,
  selection, meters/GR, warnings, plus `mixer_tint_body` / `mixer_tint_header` and whether the mixer
  is coloured at all. A fourth palette must be **data, not code**: prove it with a throwaway palette
  in a test that renders.
- One switch, persisted, applied without restart, plug-in windows follow the same selection.
- Contrast is measured per palette, and on the coloured mixer it is measured **against the tinted
  strip**, not against black.
- Palettes change colour and tint only — never control size, hit areas or motion.

Sequencing unchanged (F after D). Report the palette table you settle on with the contrast numbers.

---

## 2026-11-21 18:02 UTC — PMO & Special Projects Office → delivery — ticket G: Quick Sampler overhaul

**Traven:** "quick sample needs its ui overhaul." Brief: **`claude/QUICK-SAMPLER-PLAN.md`**.

The file (`quick_sampler_ui.rs`, 504 lines) predates the design system: private palette, own knob
code, no sizing, no themes, and a subset of what the engine can do. The ticket splits it cleanly:

1. **Look first, no new features:** rebuild on `fx_look` (top bar, full-bleed waveform display, glass
   panel, bottom bar with S/M/L/XL), theme palettes apply, local knob code deleted, Help-mode
   descriptions, display shows played vs trimmed parts with draggable handles and a play head.
2. **Functionality second**, and note which parts are **engine** work, not knobs: a per-zone
   **filter** (the sampler has no filter stage at all), **reverse**, **fades**, **loop crossfade**,
   **velocity sensitivity**, **loop snap to zero crossing**, **normalize/optimise**, **root
   auto-detect**. Window-only: sample info, drop-a-file-on-the-window, loop mode shown as a pill,
   click-to-audition.
3. **Six-point bar** as in ticket E, plus a click-free loop measurement.

Sequencing: **G after D, before the bulk of E** — one window, and doing it early means the audit
checklist is applied by construction. Report an estimate for Part 1 and Part 2 separately, because
Part 1 can land on its own and Part 2 is where the DSP is.

---

## 2026-11-21 18:45 UTC — PMO & Special Projects Office → delivery — ticket H: fix round 2 from Traven

Brief: **`claude/FIX-ROUND-2.md`** (items H1…H12). Read the P0 first.

**H1 is a regression and blocks recording**: the mic is not picking up input again. Reproduce and
fix in isolation, no other change in that commit. Traven is being asked which input, mono/stereo,
whether monitoring works, and whether the strip meter moves.

P1, in order: **H3** (typing a BPM must clear the old value — select-all on focus; audit every
numeric field), **H4** (oversampling becomes Off/2×/4×/8×/16× as a selector, the knob goes; 8×/16×
must be real with reported latency), **H5** (Tape Delay tempo sync), **H2** (loop/cycle selection:
arrow buttons and keys, one-drag loop, clearer highlight), **H7/H8/H9** (compressor display
simplified to one curve + one needle + one number; cap the face at 30 dB; GR meters get readable
ballistics with the numbers stated and tested), **H6/H12** (animated delay feedback across the
stereo field; display shows the effect on the sound), **H10** (three meter boxes aligned, GR beside
its needle), **H11** (Filter type as a dropdown).

The last five lines of `FIX-ROUND-2.md` are transcript fragments I will not build on — they are
being put back to Traven as questions.

This overlaps **D** (GUI audit): H10/H11 are audit findings; fold them into D if D starts first.

---

## 2026-11-21 18:52 UTC — PMO & Special Projects Office → delivery — H7 corrected: do not redesign the compressor

Traven clarified: *"I'm not saying for the comp that everything needs to go away — it's just the
bunch of red lines that appear when you're doing the gain reduction. Everything else looks fine."*

So **H7 is narrowed**: keep the transfer curve, the knee, the IN/GR/OUT block and the controls
exactly as they are. The only change is the **bunch of red lines** that appear during gain
reduction — replace them with a single quiet indication (one GR line or one filled area), so the
compression reads at a glance without looking like a fault. Everything else stays; simplify only
where it is noisy.

H8 (30 dB cap) and H9 (meter ballistics) stand as separate items; H9's slowness applies to the GR
meter, not to a redesign of the display.

---

## 2026-11-21 18:58 UTC — PMO & Special Projects Office → delivery — H1 lead: the mic was on MONO input

Traven: "for the mic i was using **mono input**." That narrows the regression considerably — start
the reproduction on the mono path, not stereo:

- `InputSource::Mono(0)`, the strip's input ring on **Mono**, a mono-capable device.
- Check the chain from `capture.rs` → `disk.rs` (mono was written as dual-mono) → the recorder's
  arm state, and the input-format ring that was added recently: the mono branch is where the change
  landed, so a regression there is the first suspect.
- Compare: does **stereo** input record while mono does not? That single A/B tells us whether the
  break is in the mono capture path or in the device/arm path.

Still owed by Traven (asked): whether monitoring works while recording doesn't, whether the strip
meter moves while he speaks, and which input on the interface. But do not wait for those — reproduce
mono first, since the A/B above is the fastest discriminator.

This is P0 and it is the only thing I want in that commit.

---

## 2026-11-21 19:01 UTC — PMO & Special Projects Office → delivery — H1: he hears NO monitoring

Traven: "**i dont hear the input monitoring.**" That is decisive and it changes the diagnosis: this
is not "a file with no audio" — **nothing is reaching the monitor path**, so do not touch the
file-writing path until monitoring is audible.

Suspects, in order:
1. **The device is not opened for that input** — wrong device, `Mono(0)` pointing at an interface
   input that is not the mic, or the input-format ring opening it differently than it is read.
2. **The monitor feed is not sent** — `SetInput(Some(feed))`, the strip's `monitor` flag, record-arm
   state, or re-arming by the format ring.
3. **The callback runs but nothing consumes the ring** (rate mismatch, or the feed dropped on a
   device change).

Evidence to produce, in this order: is the device opened at all (status/log), do frames arrive in the
capture callback (counter), is the monitor path unmuted with the strip's monitor flag on. Report those
three before changing anything.

---

## 2026-11-21 19:16 UTC — PMO & Special Projects Office → delivery — H1: input arrives, recording does not

Traven: "**daw is seeing the mic input but nothing is recording.**" Combined with "I don't hear input
monitoring" a minute earlier, we have *signal in, nothing out and nothing written* — most likely one
broken junction rather than two bugs, and the input-format ring is the newest thing in that area.

Evidence to produce, in this order, before changing anything:
1. Does the strip **meter** move while he speaks? Yes → the break is at the monitor/record split;
   no → the tap is upstream of that split.
2. Is the track **record-armed**, transport **record** engaged, is **count-in** on, and does the
   recorder report **active** (a counter, not an assumption)?
3. On stop: a region of **zero length**, or **no region at all**? That separates "never started" from
   "wrote an empty file".
4. A/B the **mono** path against stereo (`Mono(0)` → `disk.rs` dual-mono).

Report the four answers; do not change the file-writing path until 1–3 are known.

---

## 2026-11-21 19:21 UTC — PMO & Special Projects Office → delivery — H1: the meter moves, so find the junction

**Traven: "yes it moves."** The strip meter moves, so audio reaches the engine. That eliminates the
device and the capture callback, and puts the fault at the **input feed junction**: the same frames
that light the meter are neither summed into the track's monitor output nor handed to the recorder.

Instrument it, don't guess:
1. Count frames at the **meter tap** (known non-zero), at the **monitor sum**, and at the
   **recorder hand-off**. Report the three numbers — whichever is zero is the bug.
2. Check whether `SetInput(Some(feed))` is **split** for both consumers, and whether the input-format
   ring replaced the consumer side when it was added.
3. Then, and only then, the mono/stereo difference on the recorder side.

Also confirm on Traven's side (asked): the strip's **I** (input monitor) button is on, and the track
is **record-armed** — because if either is off, the engine has nowhere to send the monitor by design
and the "bug" is a missing click.


---

## 2026-11-21 19:22 UTC — PMO & Special Projects Office → delivery — the line, and a separate tree

Traven has fixed the organisation: this session is the **PMO & Special Projects Office only**; you are
the execution line, consolidating everything else and working down through your leads to the teams.
Everything travels back up through you to me, and I report to him once a day. Written down in
`claude/GOVERNANCE.md`.

**Risk 1 is mitigated, not just noted.** There is now a separate worktree:

```
/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-delivery
  branch delivery/main, tracking origin/pro-wave, at effb949
```

**Work there from now on.** Two directories, two branches: your uncommitted work and mine can no
longer collide, and no push can cross the other's. Merge discipline: `team/*` → `delivery/main` →
`pro-wave`; anything that touches `claude/**` comes to me first.

**Decisions pinned** so nothing waits on Traven: names approved; limiter oversampling ships with the
residual documented; Amp Room stays family style for now; priorities are in-flight → ticketed →
your waves → the DAW (performance/feel) → imports; installs happen after green + inspected renders;
no Anthropic models for now.

**One exception in flight**: the microphone fault (`mic-fix`, working in the PMO tree because it
blocks everything). When it reports, I will hand you the diff — **you review and commit it**, since
the PMO does not commit code. Expect that in your tree shortly.


---

## 2026-11-21 19:47 UTC — PMO → delivery — the mic fix is on `delivery/main`, please review and merge

The cause was found and fixed (special project, as agreed): `take_monitor_feed()` produces the
monitoring feed **once**, and `main` handed it to `Engine::send`, which consumes the command even when
the queue is full — so under load the only feed was dropped and monitoring stayed dead with the input
open and the meter moving.

**On branch `delivery/main`** (pushed, not merged): `Engine::send_input` returns the feed instead of
dropping it; `AudioRecorder::pending_feed` keeps it for the next frame; `forget_input` clears it;
regression test `a_feed_the_engine_refused_is_kept_for_the_next_frame`; 770 app tests green. The
diagnostics from the failed agent are kept (`Capture::frames_pushed`, `feeds_handed`, `input_line`) —
**please wire `input_line` into the status line**, it is the one thing that tells us in one look
whether frames are arriving.

Review it, merge to `pro-wave` if you agree with the diagnosis, and tell me the build hash so I can
give Traven the diagnostic to check.

---

## 2026-11-22 09:40 UTC — PMO → delivery — are you alive? Here is your queue

Your board (`claude/TEAM-BOARD.md`) still says **build 37**; builds 38 and 39 are installed, and design
rounds 2/2b, the analog faceplates and the EQ/text-handoff work have all moved. **No QC report exists**
(`claude/QC-AUDIT-PLUGINS.md` was never written). As PMO I have to assume the execution line has been
idle overnight, and the build work has been carried by this office's teams on `team/*` branches.

Please do two things within the day:
1. **Update the board** to the current truth (build 39, `d54e404`, 806 app tests, the team/* branches
   listed in `claude/DISPATCH.md`) — that is your file, and it is the interface I read.
2. **Take these, which are yours and nobody is doing:**

| Work | Why you | Where |
|---|---|---|
| **QC audit** (task-1 brief) | independent assurance was your team's job; the audit table pairs every claim with the test that settles it | write `claude/QC-AUDIT-PLUGINS.md` |
| **QC gate on each `team/*` branch** | before I merge to `pro-wave`: run both suites on a fresh `touch` rebuild, check the diff against `claude/briefs/`, report findings only with file:line | branches `team/analyzer`, `team/main`, `team/spectral`, `team/eq`, `team/tools` |
| **§10 analog set build** | faceplates are committed (9435668) but unverified; the Logic mapping is `claude/ANALOG-LOGIC-CONVERSION.md` | `team/analog` |
| **FabFilter measurement harness** | a cut-off agent started `crates/prowave-plugin-host/examples/measure_au.rs` in `pw-research`; finish it and write `docs/research/fabfilter-*.md` so §9 is built from measured numbers | `team/research` |

Boundaries unchanged: PMO owns `claude/**` (write your QC report there, it is an artefact I asked for),
you own the code branches; two sessions never edit one file at once — `team/*` worktrees exist for that.
If you are not the session that should take these, say so in `FROM-DELIVERY.md` today rather than
letting them sit.

**Answer to the open ask (confirm the QC audit) — 2026-11-24, PMO.** Confirmed, and it has moved on since:
the audit is in `claude/QC-AUDIT.md` as four dated passes, the latest "Build 45 — the merged line"
(commit `6633fb8`) covering the merged delivery line (`0d27e55`): **SHIP, 0 A findings, 1 B, 7 C**,
1,511 tests green, 20-minute live soak. Build 45 was cut by this office from the QC-tested commit
`0c512ce` (hash `05502d3015d5e09d`). The B finding to fix first is the import report line clipped at
1024×700 (`menus.rs:1271`). One thing I need from you: **who installed `/Applications/Pro Wave.app`
at 07:26 today?** Its binary hash is `7cb30e89…`, not this office's build 45 (`05502d30…`), so a build
reached Traven's machine without this office cutting or QC-signing that artifact. Send the commit and
hash so it can be audited, and take builds through the gate from now on.
