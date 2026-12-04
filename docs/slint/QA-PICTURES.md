# Slint front end — QA pictures

Every picture is one frame of the running Slint window, taken with `--slint-shot` (see
[`HANDOFF.md`](HANDOFF.md) for the `PROWAVE_SLINT_*` switches used to open a window, a page, a
dock tab or a plug-in face before the shot). The demo project is the one the window starts with
unless a project path is given.

| Picture | Look | What it shows |
|---|---|---|
| [`qa/main-horizon.png`](qa/main-horizon.png) | Horizon | The whole window: top bar, arrangement, dock (Mixer) with six strips and the Stereo Out. |
| [`qa/main-dark.png`](qa/main-dark.png) | Dark | The same window in the dark look. |
| [`qa/main-light.png`](qa/main-light.png) | Light | The same window in the light look. |
| [`qa/main-black.png`](qa/main-black.png) | Black | The same window in the black look. |
| [`qa/main-classic.png`](qa/main-classic.png) | Pro Wave Classic | The same window in the classic (egui) look. |
| [`qa/menu-black.png`](qa/menu-black.png) | Black | The Menu pill's list: Open/Save/Save As, Undo/Redo, Split/Delete, Settings, Import Report, Dock, and the five looks. |
| [`qa/pianoroll-light.png`](qa/pianoroll-light.png) | Light | The dock's Piano Roll on the first region: staff grid, notes, tool row, velocity lane. |
| [`qa/settings-black.png`](qa/settings-black.png) | Black | Settings > Appearance: the five look cards and the palette shared with the egui window. |

More pictures of individual faces live beside the work in `claude-logs/slint-team-*/` in the
workspace (Channel EQ, Compressor, FET 76, Opto 2A, the shared plate, insert menu, sends,
route pickers, Score, Event List, Step Sequencer, waveforms, Settings pages).

## Taking a picture again

```
PROWAVE_PALETTE=horizon .target-slint/release/prowave --slint --slint-shot /tmp/shot.png
```

Add the switches to choose what is open: `PROWAVE_SLINT_OPEN=menu|settings`, `PROWAVE_SLINT_PAGE=audio`,
`PROWAVE_SLINT_SETTINGS_PAGE=n`, `PROWAVE_SLINT_DOCK=n`, `PROWAVE_SLINT_SELECT=t:r`,
`PROWAVE_SLINT_FX=t:s`, `PROWAVE_SLINT_MENU=t:s`, `PROWAVE_SLINT_ADD=t`, `PROWAVE_SLINT_ADDKIND="FET 76"`,
`PROWAVE_SLINT_ROUTE=t:output|send`, `PROWAVE_SLINT_NO_DOCK=1`, `PROWAVE_SLINT_SHOT_MS=ms`.
