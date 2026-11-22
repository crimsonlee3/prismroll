# Daily programme updates — PMO & Special Projects Office

The PMO compiles this from every lead's entry, then answers the decisions Traven has to make.

Every lead appends its own block, newest at the bottom. Format:

```
## <UTC date-time> — <lead> — daily update
PROGRESS
- <what landed>: <commit> · <tests> · <measured number>
ISSUES
- <broken / flaky / blocked / unverified>, or "none open"
DECISIONS NEEDED
1. <one line, a choice Traven can answer in a few words>, with a recommendation
```

Rules: evidence or "unverified"; nothing longer than a screen; no repeating yesterday.

---

## 2026-11-21 16:55 UTC — PMO & Special Projects Office — first daily update

PROGRESS
- Shifted delivery to build 37 (`48335f0`, hash `eb60169d`): stock plug-ins rebuilt on the
  mockup design system, live analyzer, 12-band Pro-Q-class EQ, measured oversampling, presets /
  A/B/C/D / MIDI Learn, Sketch, S/M/L/XL, dual themes. 748 app tests.
- Program handed to PMO: `claude/PLUGINS-HANDOFF.md` (Parts 1–4), mailbox `claude/COMMS/`, team
  tasks `task-1` (QC audit) and `task-2` (takeover).
- Today's measured results: EQ shapes within 0.1 dB of analytic at 44.1/48/96 kHz; alias floor
  +0.1 dB off → −19.6 dB at 4×; migration null-tests within 1e-6; analyzer 2.07 µs per 128-frame
  block amortised; noshigeSound AU confirmed on the GPU path at 1024-sample blocks.

ISSUES
- `flex::tests::huge_edits_are_cut_to_a_size_that_finishes` is flaky under load (pre-existing).
- The PMO session shares this checkout and has pushed over this session's branch twice; the
  owner-per-file rule is written down but not yet enforced by tooling.
- Two stopped agents' tickets (per-band placement, limiter oversampling, parameter ids, Space
  Designer re-skin) are designed but **unimplemented** — handed over in Part 4 of the handoff.

DECISIONS NEEDED
1. Who owns the checkout day to day — this session or PMO? (Recommend: PMO owns it; this session
   delivers only when asked, so nothing collides.)
2. Do we ship the limiter oversampling at all, given the half-band residual means no 1e-6 null
   above −60 dBFS without a clip-difference architecture? (Recommend: yes, with the honest
   residual documented.)

## 2026-11-22 01:25 UTC — PMO & Special Projects Office — status before the design handoff

Traven is taking the **design pass to Claude** (package in `~/Downloads/handoff/`: the work order, the
design system, the mockups, the ledger, the briefs, the governance). Work continues here on behaviour
only until designs come back.

RUNNING (DeepSeek Flash — the Opus teams were cut off twice with no closing message, so the teams moved):
- `eq3` — dynamic bands simple (one drag), ±30 dB gain range, one EQ (Multi-Band EQ retired).
- `tools3` — all 14 Tracks-area tools selectable (no grey placeholders), then the Smart Tool handles drawn on a hovered region.

WAITING: dynamics (−88.5 dB bug first), motion, gui (fonts/polish after the new designs), research
(FabFilter measurement), autosampler.

LEFT BEHIND BY THE CUT-OFF AGENTS (kept, to be finished by the running teams): pw-eq 9 modified files,
pw-tools 4, pw-gui 5 (fonts started), pw-research 1 (measurement harness started).
Disk: 25 GB free after clearing the 16 GB cache. Builds share `pw-delivery/target`.

## 2026-11-22 08:00 Manila (00:00 UTC) — PMO & Special Projects Office — daily update

PROGRESS
- **Build 39 installed** (`d54e404`, hash `1f347746`), 102 commits in the window, **806 app + 332 engine tests green**.
- **EQ (team eq, `25d0aec`→`ac49627`)**: dynamic bands are one drag with **Auto threshold** by default, shaded moving range; **gain range ±30 dB** (Pro-Q 4's, confirmed in their manual) with gain-lane automation rescaled and old projects null-tested; **Multi-Band EQ retired** into the one EQ; a fresh EQ is genuinely empty (no nodes, no panel); format v4 with migrations.
- **Tools (team tools, `aa58d39`)**: **all 14 Logic tools selectable and working** in two real menus (Left-click + Command-click, icons, keys, persisted); the greyed placeholders are gone; **Smart Tool is drawn on hover** (fade handles + curve diamonds, trim brackets, move highlight, drawn pointer, zones scale with height). 21 new tests. Flex was not dead — it works.
- **Design (Claude, `ffd8101`, `f354e8e`, `9435668`)**: eight screens with measurements, tactile knobs/faders/buttons, pan stereo-field popover, Settings one-to-one with Logic, analog faceplates. Handoff: `claude/DESIGN-HANDOFF-2.md`.
- Earlier in the window: mic feed fix + "no frames from the device" diagnostic, BPM field select-all, oversampling selector Off/2/4/8/16× (alias −37.7 dB at 16× vs Off), Tape Delay sync (1/4 @120 BPM = 500.0 ms exactly) — all in build 38.

ISSUES
- **Analyzer shows only ~30–60 Hz** with audio playing (Traven, confirmed in Claude's notes). Tier-1 bug: the FFT bin → x mapping. Ticket E0 in the design handoff, unfixed.
- **Microphone still not recording on Traven's machine**; the fix and diagnostic shipped in build 38 are **unverified** by him.
- **Design rounds 2/2b and the faceplates are built into the app but I have not reviewed or tested them yet** — treat as unverified until they get a test pass.
- Teams were **cut off twice on the Opus route** (no closing message, mid-task); now on the Flash route, **two teams at a time**.
- **Shared build cache serves stale artifacts across worktrees** (both teams hit it: wrong rlib, stale test binary). Workaround in use: `touch` the crate sources before building. Needs a real fix (per-team target dirs).
- **No region looping in the model**, so the Smart Tool's loop handle is deliberately absent.
- Still queued with no team yet: dynamics (−88.5 dB bug first), motion, gui polish, research (FabFilter measurement), autosampler.

DECISIONS NEEDED
1. None that block. The PMO has decided: **the analyzer bug (E0) goes to the front of the queue** — a spectrum that shows only the bass makes every other display look broken — then the design round 2/2b review, then dynamics. Traven can overrule at any time.

## 2026-11-22 22:05 Manila — PMO — QC verdict and the hold

**QC said DO NOT SHIP (1 A finding).** Nothing installed; Traven still has build 42.

- **A: Logic import fails on a real Logic 11 project.** Copy of `~/Music/Logic/test 3.logicx` imports
  11 tracks / 19 regions / 138 notes but reports `plug-ins 0 matched, 0 unmatched` and "no instrument
  identity readable" on every instrument track — the strip identity is not parsed out of a real Logic 11
  ProjectData, only out of our synthetic fixture. Team `logicstrip` is on it, working on a copy of the
  project and deleting the copy (his originals untouched, `soulrise` never opened).
- **Red gate:** `flex::tests::huge_edits_are_cut_to_a_size_that_finishes` is wall-clock bound and fails
  under load (65 s, 95 s vs <60 s). Being changed to bound by work done. Same team.
- **Also unverified:** the spectrum-speed merge (`4a592d31`) landed after QC's tested binary — the re-run
  must cover it.
- **B/C findings queued:** the import report is one unwrapped line clipped at 1024×700 (`menus.rs:1263`);
  the picker's search inherits a previous scroll offset; slot labels elide (`Drum Machi…`); Auto Sampler
  settings not dimmed during a run; TrueMIDI dock needs scrolling at 1024.
- **QC confirmed working:** both build-42 menu defects (scroll + search), GR exactly 0.0 dB at rest,
  delay taps animated, chorus/phaser moving, all four palettes legible, Inter/JetBrains Mono bundled,
  Auto Gain on six plug-ins, multiband understandable, sampler viewer, Auto Sampler meter, spectrum speed.
- Evidence: `claude/QC-AUDIT.md` (commit `cb42493`), 94 pictures in `claude/shots/qc/`.
