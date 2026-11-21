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
