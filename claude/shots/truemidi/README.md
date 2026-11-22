# TrueMIDI dock shots (team `truemidi-life`)

Every picture is the Pro Wave window drawn by the real application, captured without a click and
without a real TrueMIDI engine: the shot scenes place the engine's lifecycle state by hand
(`truemidi_engine::Lifecycle::frozen`, `pianoroll-dock-*` in `main.rs`), and its backend never
polls. No test or picture run starts the Python engine.

## How they were made

```bash
for palette in dark light; do
  for scene in pianoroll-dock-off pianoroll-dock-starting pianoroll-dock \
               pianoroll-dock-failed pianoroll-dock-queued; do
    PROWAVE_SHOT_SCENE=$scene PROWAVE_PALETTE=$palette PROWAVE_SHOT_SIZE=1280x800 \
      ./target/debug/prowave --layout-shots claude/shots/truemidi/$palette/$scene
  done
done
```

`PROWAVE_PALETTE` takes `dark`, `light` or `black`; `PROWAVE_SHOT_SIZE=1280x800` gives one
picture at that window size (here the dock is at its full 260-point design width). The window is
1280 x 800 points, saved at Retina 2x as `layout-1280x800.png` (2560 x 1600 px).

The dock is the right 260 points; `inspected/` holds that crop (524 x 590 px) made with Pillow,
and the two contact sheets below. Each was inspected by eye.

| File | What it shows |
|---|---|
| `dark/pianoroll-dock-off/layout-1280x800.png` | engine down: red dot, **Start engine** in the header, "Engine not running — Start engine, or queue a file", Choose audio / Record dimmed with their hover reason |
| `dark/pianoroll-dock-starting/layout-1280x800.png` | starting: spinner arc, "Starting engine… 19 s", header button now **Stop**, status "Starting the TrueMIDI engine… 19 s" |
| `dark/pianoroll-dock/layout-1280x800.png` | ready: green dot "Engine ready · MuScriptor", **Stop**, a finished job (Done · 140 BPM · F minor), full green progress bar |
| `dark/pianoroll-dock-failed/…` | a failed start: "Engine failed to start", and the status line begins with the real reason — `ModuleNotFoundError: No module named 'fastapi'` — not "engine not running". The full stderr/log tail is in the health chip's hover text (the shot shows the one-line form). |
| `dark/pianoroll-dock-queued/…` | a file dropped while the engine is down: "Lead vocal.wav queued — Start engine or Record", nothing refused |

The same five scenes are captured in Light (`light/…`).

## `inspected/`

- `dock-states-dark-light.png` — the three required states (down / starting / ready), Dark and
  Light, in one sheet.
- `dock-failure-and-queue.png` — the failure message and the queued-file evidence (Dark).
- `dock-<scene>-<palette>.png` — the ten dock crops on their own.

## What the inspection found

- The header row reads left to right: status dot, chip text, Start engine / Stop. At the dock's
  narrowest width (184 points, the 1024 x 700 window) the chip elides but the button keeps its
  words; at 260 points (these pictures) everything fits.
- The drop hint, its second line and the status line all fit at 260 points with the new wording;
  at 184 points they elide with "…" as the rest of the dock does.
- The dock never shows a dead control while the engine is down: Start engine, Choose audio,
  drag-and-drop, Record, the options, quantize and "Start engine at launch" are all drawn live.
  Choose audio and Record are the same bright buttons in the `-off` scene as in `-dock`; a drop
  while down lands in the queue (the `-queued` scene) instead of being refused.
- In the Light palette the new texts keep their contrast: chip text is `lk.label`, the failure
  status uses the palette's arm (red) colour, the Start engine button uses the accent.
