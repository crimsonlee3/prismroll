# Piano roll shots (team `pianoroll`)

Every picture is the Pro Wave window drawn by the real application, captured without a user
click. Two capture modes were used:

- `PROWAVE_SHOT_SCENE=<scene> PROWAVE_PALETTE=<palette> prowave --layout-shots <dir>` — the
  four standard window sizes, one process. The app fits its interface to the window (UI scale),
  so for the small sizes the render is not at 1:1 (a "1024x700" run here is 1638×1120 px). The
  pictures are valid renders of the piano roll at that window but not pixel-exact screenshots.
- `PROWAVE_SHOT_SIZE=1024x700 …` (added for these shots) — one picture at exactly that window
  size. A 1024×700 window comes out 2048×1400 px (Retina, 2×), so `dock/*-1024x700.png` are
  exact acceptance-size renders.

`PROWAVE_PALETTE` takes `dark`, `light` or `black` (night mode).

## Scenes

| Scene | What it shows |
|---|---|
| `pianoroll` | the roll on the demo's electric piano, with a velocity spread (28…127), a muted note every 13th, and notes 2, 3 and 5 selected |
| `pianoroll-zoom` | the same, rows 16 px and zoomed in, so the note names and selection rings are visible |
| `pianoroll-dock` | the same with the TrueMIDI dock open on a finished four-part job |
| `pianoroll-dock-parts` | the dock scrolled to the parts list (the dock body scrolls in short windows) |
| `pianoroll-dock-off` | the dock with no engine running: Choose audio and Record disabled |

`legibility/before/` is the parent commit's piano roll with only the picture hooks added;
`legibility/after/` is commit 1. `dock/before/` is commit 1 (the old dock); `dock/after/` is
commit 2 (the rebuilt dock), both captured at the exact 1024 × 700 window.

## Files

`legibility/`
- `before|after/roll-<palette>-1024x700.png` — the acceptance size, Dark / Light / Black.
- `before|after/roll-dark-1920x1080.png` — a wide window (the toolbar with its zoom sliders).
- `before|after/roll-zoom-dark-1024x700.png` — names in the notes, selection rings, muted note.
- `inspected/*-before-after.png` — the two panels stacked (before on top) at the same crop.
- `inspected/zoom-notes-selection-muted.png` — 2× detail of the zoom shot.
- `inspected/toolbar-1920x1080.png` — menus, nine tool icons, Snap, two zoom sliders, then
  Ruler / Events / TrueMIDI; nothing overlaps.

`dock/`
- `before|after/dock-<palette>-1024x700.png` — the dock at the acceptance size.
- `before|after/dock-parts-dark-1024x700.png` — scrolled to the parts.
- `before|after/dock-min-dark-800x520.png` — the smallest window the app opens.
- `after/dock-offline-dark-1024x700.png` — disabled Choose audio / Record with no engine.
- `inspected/dock-dark-before-after.png`, `dock-light-before-after.png` — before (left) and
  after (right) side by side; `inspected/dock-parts-scrolled.png` — 2× of the parts list.

All were inspected with Pillow (`/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/
dependencies/python/bin/python3`) at full resolution and at 2–4× on the note, toolbar and dock
crops.
