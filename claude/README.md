# claude/ — design and planning docs exported from the claude.ai project

Exported 2026-11-20 so any agent (DeepSeek Harness included) has them without the claude.ai links.
`HANDOFF.md` at the repo root is the live status; these are reference docs.

| File | What it is |
|---|---|
| `piano-roll-v4.md` | **The piano roll design (v4)**: what Traven asked for, layout, colours, tools and keys, show/hide toggles, TrueMIDI dock and its engine API, FL tool windows, and what is built vs still to build |
| `piano-roll-design/screenshots/` | Rendered images of the design: all panels, panels hidden, Strum tool window |
| `piano-roll-design/*.dc.html` | The design's source mock-ups (exact colours, sizes, SVG icon paths) |
| `PIANO-ROLL-STAGE-2.md` | What "stage 2" of the piano roll meant, item by item, with status and a suggested order |
| `LOGIC-SPEC.md` | Logic behaviour checklist from Apple's Logic Pro guide (plug-in slots, channel strip, automation), with Pro Wave status |
| `FEATURE-COMPARISON-LOGIC-ML-PROWAVE.md` | Logic Pro 13 vs ML Studio vs Pro Wave, area by area, plus the build order (phases A–D) |
| `OUR-DAW-PLAN.md` | The plan on the Pro Wave base (order of work, rules) |
| `OUR-DAW-PERF-AUDIT.md` | ML Studio performance audit; its lessons (no per-frame plug-in calls on the UI thread) still apply |
