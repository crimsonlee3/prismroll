# GUI audit: every window and dock, cleaned up

Raised by Traven, 2026-11-21: "the GUI team needs to audit the TrueMIDI window and all the UI
windows to clean things up." PMO ticket **D**. Owner: the GUI team (delivery session). This
document is the brief and the acceptance test; findings go in `claude/GUI-AUDIT-FINDINGS.md`.

## What "clean up" means here — four things, in order

1. **Nothing dead.** Every control either does something or is visibly disabled with a hover
   reason. This is the rule that was broken most in the plug-in windows before the design system.
2. **Nothing clipped or overlapping.** At the minimum window size (1024×700) every label, value and
   row must fit; no control may bleed into the neighbouring one; no text may truncate mid-word
   without an ellipsis and a tooltip.
3. **One family.** Chrome, type scale, spacing, corner radii, control shapes and the dark/light
   theme come from the design system (`fx_look`) — not a second private style per window.
4. **Named consistently.** Everything follows `claude/NAMES.md` and the approved names from
   `claude/NAME-APPROVALS.md`. No window invents its own word for a thing another window already
   names.

## Scope — the windows that exist today

| Window / dock | File | Status |
|---|---|---|
| **TrueMIDI dock** (piano-roll side panel: health, Choose audio, drop, progress, KEY/TEMPO/METER, quantize, parts) | `piano_roll.rs` | **first — Traven named it** |
| Piano roll (with Ruler / Events / TrueMIDI panels) | `piano_roll.rs` | second |
| Stock plug-in windows (12 effects) | `fx_ui.rs`, `fx_look.rs` | third (design system already applied; audit the rest) |
| Space Designer | `space_designer_ui.rs` | open (ticket in the handoff) |
| Quick Sampler | `quick_sampler_ui.rs` | open |
| Auto Sampler | `auto_sampler.rs` | open |
| Drum Machine | `drum_machine_ui.rs` | open |
| Smart Tempo editor | `smart_tempo.rs` | open |
| MIDI Transform | `transform_ui.rs` | open |
| Event List | `event_list.rs` | open |
| FL tools | `fl_tools_ui.rs` | open |
| MIDI FX | `midi_fx_ui.rs` | open |
| Musical Typing | `musical_typing.rs` | open |
| Automation lane window | `automation.rs` | open |
| Mixer strip plug-in window host | `mixer.rs` | open |
| CPU cores | `main.rs` | open |
| Plugin Manager | `plugin_manager.rs` | open |
| Project Settings | `project_settings.rs` | open |
| Create New Track / Create Track Stack | `new_track_dialog.rs`, `stack_dialog.rs` | open |
| Edit Groups | `group_editor.rs` | open |
| Undo History | `undo_history.rs` | open |
| Quick Help pane | `side_panes.rs` | open |
| Track dialogs | `track_dialogs.rs` | open |
| Updater | `updater.rs` | open |

Anything not in this list that opens a window: add it to the findings rather than ignoring it.

## The checklist, applied per window

- [ ] Title bar: same height, same close affordance, same order of buttons everywhere.
- [ ] Every control lives or is disabled-with-reason (hover text states why).
- [ ] Text fits at 1024×700; no overlap; long values get an ellipsis **and** a tooltip.
- [ ] Type scale, spacing, radii and colours from `fx_look` tokens; dark **and** light theme both
      legible (photo both).
- [ ] Keyboard: Escape closes, Enter applies where there is a text edit, focus does not get trapped.
- [ ] Every user-facing string through `tr`/`trf`, present in all 16 locales (the i18n test enforces
      this — run it).
- [ ] Names match `NAMES.md` / the approved list; no synonyms for the same control.
- [ ] Sizes: the window is usable at its minimum and at XL; nothing scales into a blur or a clip.
- [ ] No stray debug output, no placeholder text, no "TODO" visible to a user.

## How to work it

1. **Audit before fixing.** Produce `claude/GUI-AUDIT-FINDINGS.md`: one row per finding with
   `file:line`, what is wrong, which of the four categories it breaks, and a severity
   (**A** dead/broken, **B** inconsistent chrome, **C** cosmetic). No fixes in this pass.
2. **Fix in batches, one window per commit**, with the finding ids it closes in the commit message.
3. **Photograph before and after** for each window (shot scenes + Pillow crop + inspect), and put
   the after-shots in `docs/gui-shots/`.
4. **Tests**: `cargo test -p prowave-app --offline` green per commit; the i18n test is the gate for
   strings.

## Acceptance

- Zero category **A** findings open across the listed windows.
- Zero category **B** findings open in the windows that have a chrome (docks and dialogs are judged
  against the family, not required to have a top bar).
- Every listed window photographed at 1024×700 and at M, in dark and light.
- The findings document closed out: every row either fixed (commit) or explicitly deferred with a
  reason and a ticket id.

## PMO notes

- Do not start this before the current queue is reported; this is **D** and slots after the tickets
  already in flight unless the TrueMIDI dock is actively embarrassing in use — in which case do the
  dock alone, first, and report.
- Two sessions still share this checkout: `main.rs` and `mixer.rs` are contested files. If the audit
  needs them, request them through `claude/COMMS/` rather than editing blind.
