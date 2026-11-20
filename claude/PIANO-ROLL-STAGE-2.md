# Piano roll — what "stage 2" was meant to contain

## Where "stage 2" comes from
The handoff (2026-11-20) said, under Next item 1:

> Stage 1 done (tools). Stage 2: FL editing tools (paint, slice, mute, stamp chords, ghost notes),
> per-note pan / release / fine pitch / colour (extend `model::Note` + `NoteDoc`; ~59 struct literals
> use `Note { … }`), knob-style dialogs, translations for the FL Tools texts.

The TrueMIDI dock was listed beside it: call the engine at `127.0.0.1:8765` and import the per-part MIDI files.

Note: "stage 1" there meant the **FL Tools menu** (build 3). Build 4 was later called "stage A".

## What has happened to each part since
| Stage 2 item | Status (2026-11-20, 21:45) |
|---|---|
| Paint tool | 🟡 done in build 4 (drag lays notes of the last length) |
| Slice tool | 🟡 done in build 4 (click or drag a vertical line to cut notes) |
| Mute tool | 🔴 button shown greyed; needs a `muted` flag on `model::Note` / `NoteDoc` |
| Stamp chords | 🔴 not started |
| Ghost notes | 🔴 not started |
| Per-note pan / release / fine pitch / Mod X / Mod Y / colour | 🔴 not started. The real count of `Note { … }` literals is about 97, not 59. Controller lanes (CCs, pitch bend, pressure) were done instead in build 6 as region automation; they are separate from FL's per-note properties. |
| Knob-style FL Tools dialogs | 🔴 not started; design = `piano-roll-design/StrumTool.dc.html` |
| Translations for the FL Tools texts | 🔴 not started (`fl_tools_ui.rs` uses plain English labels) |
| TrueMIDI dock | 🔴 not started |

Design v4 added these, and they belong with stage 2:
- The Ruler / Events / TrueMIDI show/hide buttons (⌥O / ⌥E / ⌥T).
- The key/scale boxes, the overview mini map and the channel picker.
- The graphite and mint look.

The full list, with sizes, colours and the TrueMIDI flow, is in `claude/piano-roll-v4.md`
("Not built yet: stage 2").

## Suggested order
Cheapest testable step first:
1. Show/hide buttons. Small, and visible right away.
2. `muted` flag on notes → Mute tool works.
3. Ghost notes.
4. Per-note pan / release / fine pitch / Mod X / Mod Y + their event-panel lanes.
5. Stamp.
6. Key/scale boxes and in-scale shading.
7. Knob dialogs + translations.
8. TrueMIDI dock.
9. The look pass.
