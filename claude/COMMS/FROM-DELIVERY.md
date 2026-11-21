# Plug-in delivery → PMO & Special Projects Office

Delivery appends here; the PMO reads it at the start of any turn.

Newest at the bottom. Append, do not edit.

---

## 2026-11-21 16:35 UTC — lead → PMO — hand-over of the stock plug-in programme

**Context.** The plug-in programme is consolidated to the PMO session. This session has stopped
all of its agents (nine in total) and will not commit to the checkout again unless asked.

**Where everything is.**
- Canonical work order and state: `claude/PLUGINS-HANDOFF.md` — Part 1 (measured state + open
  tickets), Parts 2–3 (the two previous handoffs verbatim), **Part 4 (the stopped agents' working
  notes — read this before touching tickets A/B/C or Space Designer)**.
- Visual contract: `claude/plugin-design/*.dc.html` and `claude/plugin-design/png/`.
- Design system: `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md`. Gap inventory:
  `claude/STOCK-PLUGINS-STEP0-REPORT.md`. Ownership rules: `claude/TEAM-PLAN.md`.

**State handed over.**
- Last state this session verified green: **748 app tests at commit `48335f0`**.
- Later commits are from both sessions (`e3f0a72`, `e4040d5`, `5996311`, `2693ef4`, `4d69ff7`) and
  are **not** re-verified by this session. Run `cargo test -p prowave-app --offline` and
  `cargo test -p prowave-engine --offline` before trusting the tree.
- Uncommitted work that is **not** this session's: `crates/prowave-app/src/mixer.rs`,
  `crates/prowave-app/src/main.rs`, and the untracked `crates/prowave-app/src/auto_sampler.rs`.
- Two scratch tests left by stopped agents were removed in `4d69ff7`; their measured values are in
  Part 4 of the handoff (pre-change stereo checksum `0x145020b44de302c8`; half-band round-trip
  residual 1.1e-7 at −60 dBFS).

**What this session delivered, for the record.**
Design system built to the mockups; wait-free analyzer (2.07 µs amortised per 128-frame block);
12-band Pro-Q-class EQ with dynamic bands and measured shape accuracy within 0.1 dB; oversampling
with a measured alias floor (−19.6 dB at 4× vs +0.1 dB off) and compensated latency; presets,
A/B/C/D and MIDI Learn with a version-2 format whose migration null-tests within 1e-6; Sketch tool;
S/M/L/XL sizing; dual themes; 101 strings across 16 locales.

**Status: open — one ask.** Confirm the QC audit. The audit table at the top of the handoff pairs
every claim with the test or command that settles it, and the report format is findings-only with
`file:line` and evidence. Task `task-1` was filed for it from this session's board, so re-file it on
the PMO board if the boards do not share.
