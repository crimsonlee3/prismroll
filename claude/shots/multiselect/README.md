# Multi-selection pictures (team `multiselect`, QA round 4 tickets E1/E2)

Every picture is made by the layout-shot mode at 1470×920, with the mixer hidden so the whole
Tracks area is in the frame:

```sh
# Dark (the default palette)
PROWAVE_SHOT_SCENE=marquee   PROWAVE_SHOT_SIZE=1470x920 \
  target/debug/prowave --layout-shots /tmp/multi
PROWAVE_SHOT_SCENE=select-all PROWAVE_SHOT_SIZE=1470x920 \
  target/debug/prowave --layout-shots /tmp/multi
PROWAVE_SHOT_SCENE=hotkeys   PROWAVE_SHOT_SIZE=1470x920 \
  target/debug/prowave --layout-shots /tmp/multi

# Light
PROWAVE_PALETTE=light PROWAVE_SHOT_SCENE=marquee ...   # and select-all
```

| Picture | What it shows |
|---|---|
| `marquee-dark.png`, `marquee-light.png` | The rubber band dragging from empty space over bars 1–8 and the first six tracks. The four regions it touches (Classic Electric Piano, Steinway Grand Piano, Analog Pad, Drummer) are outlined as selected; Electric Bass and Lead Vocal, below the band, are left alone. The contextual hint line under the lanes shows the selection gestures on the left and "4 regions selected — edits apply to all of them" on the right. |
| `select-all-dark.png`, `select-all-light.png` | Edit > Select All: all six regions of the demo song outlined together, the hint line counting them. |
| `quick-help-dark.png` | The Quick Help window with the Tracks-area gestures and the multi-selection rule written out in full. |

The band is the frozen picture of the live rubber band (the `marquee` scene sets
`TracksView::shot_band`); the drawing itself is the same `draw_rubber_band` the drag uses, so the
picture cannot drift from the real band. The selected outline is the palette's text ink, 1.6 px.
