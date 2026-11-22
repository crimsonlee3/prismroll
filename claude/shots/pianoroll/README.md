# Piano roll shots (team `pianoroll`)

Every picture is the Pro Wave window drawn by the real application, captured without a user
click: `PROWAVE_SHOT_SCENE=<scene> PROWAVE_PALETTE=<palette> prowave --layout-shots <dir>`.
`PROWAVE_SHOT_SIZE=800x520` narrows the run to the smallest window the app allows.
`PROWAVE_PALETTE` takes `dark`, `light` or `black` (night mode).

Scenes used here:

| Scene | What it shows |
|---|---|
| `pianoroll` | the piano roll on the demo's electric piano, with a velocity spread (28…127), a muted note every 13th, and notes 2, 3 and 5 selected |
| `pianoroll-zoom` | the same, rows 16 px and zoomed in, so the note names and selection rings are visible |
| `pianoroll-dock` | the same with the TrueMIDI dock open on a finished four-part job |

`before/` is the parent commit's piano roll (`e076a22`) with only the two shot hooks
(`keep_selection_for_shot`, `zoom_for_shot`) added so the pictures could be framed; `after/` is
this branch.

## Files

- `before/roll-<palette>-1024x700.png`, `after/…` — the acceptance size, all three palettes.
- `before|after/roll-dark-1920x1080.png` — the toolbar with its zoom sliders at a wide window.
- `before|after/roll-zoom-dark-1024x700.png` — names in the notes, selection rings, muted note.
- `inspected/*-before-after-1024x700.png` — the two panels stacked (before on top) at the same
  crop, as they were inspected.
- `inspected/after-zoom-notes-selection-muted.png` — 2× detail of the zoom shot.
- `inspected/after-toolbar-1920x1080.png` — the wide toolbar: menus, nine tool icons, Snap, the
  two zoom sliders, then the Ruler / Events / TrueMIDI buttons; nothing overlaps.

All were inspected with Pillow (`/Users/travenlee/.dsh/dsh-runtimes/dsh-primary-runtime/
dependencies/python/bin/python3`) at full resolution and at 2–4× on the note and toolbar crops.
