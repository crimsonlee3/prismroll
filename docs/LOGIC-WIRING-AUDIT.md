# Logic parity wiring audit

Traven, 2026-11-20: *"The baseline should be pretty much Logic Pro… all those simple things like the
UI interact, the mixer, all the bells and whistles Logic has. Not small fix after small fix."*

So this document is the method, not a bug list. Its job is to stop the whack-a-mole: every control
Logic has is a row, and every row must end up "wired" — meaning a click does something you can see
or hear.

## The failure class this exists to catch

`mixer.rs`'s EQ slot: `eq_thumb()` painted the slot every frame and **nothing ever interacted with
it**. It looked finished in screenshots and did nothing when clicked. That is not one bug, it is a
class, and it is invisible to tests because a painted control has no code path to test.

**Definition used here:** a control is *wired* when (a) the pointer lands on it and it reports a
click, (b) something changes in `Project`/`UiState`, and (c) that change reaches sound, disk, or the
window. All three, or it is not wired.

## Method (repeatable, per area)

1. **List** the controls Logic puts in that area (source: `docs/LOGIC-SPEC.md`, Apple's Logic Pro
   guide, and the app itself — screenshots at `--layout-shots`).
2. **Classify** each control in the code as one of:
   - `WIRED` — has `ui.interact` (or menu arm) → model change → engine/disk/window effect.
   - `PAINTED` — drawn, no interaction. *This is the EQ slot class.*
   - `MENU-ONLY` — reachable from a menu but not from the control (§ what the EQ slot was).
   - `MISSING` — no code at all.
3. **Fix in batches per area**, not per control: one build per area, tests for the batch.
4. **Record the result** in the table below so the next session starts from parity, not discovery.

Static grep finds `PAINTED` cheaply: a `slot(...)`/`rect_filled` call on a rect that no
`ui.interact` in the same function covers. `WIRED` needs the model change confirmed — a click that
sets a flag nothing reads is still unwired.

## Baseline: the channel strip (Logic's Inspector + Mixer strip)

Every row is a Logic control. Status from the 2026-11-20 read of `mixer.rs`/`inspector.rs`.

| Control | Logic behaviour | Status |
|---|---|---|
| EQ slot | click inserts stock **Channel EQ** and opens it; click again opens | **`WIRED` 2026-11-20** (`open_or_insert_channel_eq`, test) |
| Compressor slot | same, stock **Compressor** | `MISSING` — the strip has no compressor row at all (`Rows`: setting, gain_red, eq, input, fx, …); adding one is a layout change in `Rows`/`row()` |
| Setting menu | plug-in list for the strip | `WIRED` (`setting_menu`) |
| Audio FX rows | insert, drag to move, Option-drag copy, bypass | `WIRED` (`insert_slot`) |
| Instrument slot | pick a plug-in, open its window | `WIRED` (build 2) |
| Input / Output | routing pickers | `WIRED` (checked: both have `ui.interact` ids at mixer.rs 1608 / 1692) |
| Sends + level knob | send to bus, pre/post | `WIRED` |
| Group | mix group membership | `WIRED` |
| VCA | assign to VCA | `WIRED` |
| Automation mode | Off/Read/Touch/Latch/Write/Trim | `WIRED` |
| Pan, fader, meter, M/S | — | `WIRED` |
| Gain reduction meter | from first comp/limiter | `WIRED` |
| Peak display red on clip | — | audit |
| Dim, Input Monitoring, Record, Bounce (output) | — | audit |

Rule for the next session: **do not add a new control until every row above is `WIRED` or is a
conscious, recorded decision to drop it.**

## Craft Anything — what it can and cannot do here

It is installed (`/Applications/Craft Anything.app`, CLI inside the bundle) and its "Study" mode can
inspect a running app's windows, accessibility tree and behaviour — i.e. black-box observation of
Logic, which is in scope. It cannot and must not be used to disassemble or decompile Logic's
binaries; that is out of scope and agreed. What it is genuinely useful for: enumerating Logic's
controls per area so step 1 of the method is fast and complete instead of from memory.

## Reported by Traven 2026-11-20 (build 11) — fix next

| Where | Report | Diagnosis to check |
|---|---|---|
| Inspector / mixer instrument slot | loading an instrument needs an extra sub-folder/drop-down instead of one list | `instrument_slot()` opens a search menu; Logic shows the instrument list straight away — flatten to one level |
| Inspector, "Audio FX" row | the label hangs outside/over its bubble | the inspector has no label column (`caption()` draws it centred) — the audio FX caption is drawn at the wrong rect or width |
| Recording | "messed up a little bit" | fixed in `0344875`: Record now rolls the transport |

## Traven's build-13 reports (2026-11-20, 22:10) — queue

| Report | Plan |
|---|---|
| Double-click a send → open its bus (Aux strip) to the right | needs mixer selection/focus semantics: `send_slot`'s `resp.double_clicked()` → select the Aux strip for that bus and bring it into view |
| Send knob had no colour, "can't tell if I'm inputting more" | **done**: Logic's green ring around the knob, arc length = send level (`send_slot`, READ_GREEN) |
| A mono WAV stays mono: no way to switch the channel to stereo | channel-format switch (mono/stereo) on the strip: model + engine, a real feature not a wire |
| Pro Tools-style gain reduction: a vertical GR meter beside the peak meter, and a number on the horizontal GR bar | the horizontal bar exists (`r.gain_red`); add the number there first, then a vertical GR meter next to the peak meter with the same ballistics |

## Beyond parity (later, after the baseline is wired)

- **Stem separation**: Logic's 4-stem splitter is the baseline; the newer open models split drums
  into kick/snare/toms/cymbals and more. That is a later phase, and it needs a licence check on any
  model weights before they ship inside a GPL app.
- TrueMIDI integration, FLP import: queued after the baseline is wired.
- GUI polish: last, by Traven's instruction.
