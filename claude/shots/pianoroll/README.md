# Piano roll — lane contrast

`lanes-dark.png` — the demo project's piano roll in the Dark palette,
`./target/debug/prowave --piano --screenshot lanes-dark.png`.
`lanes-rows-crop.png` — the note grid at 2x, so the alternating rows can be judged.

Measured, natural-key lane vs black-key lane, after the change (before in brackets):

| Palette | Contrast | sRGB step |
|---|---|---|
| Dark | 1.20:1 (1.05:1) | 19 (7) |
| Black | 1.20:1 (1.04:1) | 24 (7) |
| Classic | 1.20:1 (1.09:1) | 24 (7) |
| Light | 1.20:1 (1.20:1) | 24 (24) |

The step is no longer a constant: every dark palette lifts its black-key rows by the
step that lands nearest Light's own 1.20:1, because a fixed sRGB step measured anywhere
from 1.04:1 to 1.09:1 depending on how dark the lane was. `piano_roll::tests::
the_grid_recedes_and_the_notes_stand_out` now fails below 1.12:1 or above 1.30:1.
