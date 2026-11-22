# spectrum-fill shots

The analyzer pictures are of the **engine's real tap**, not a fixture: the shot scenes
synthesize a sung vowel (110 Hz voice on 700 / 1220 / 2600 Hz formants, -12 dBFS peak,
2.5 s then silence), write it into the temp folder and stream it as an audio clip on the
Lead Vocal strip. No file of Traven's is opened.

Run from the worktree (macOS, debug build):

    PROWAVE_SHOT_SCENE=mixvocal PROWAVE_FX_THEME=dark PROWAVE_SHOT_SIZE=1600x838 \
    PROWAVE_SHOT_AT_BEAT=2 ./target/debug/prowave --layout-shots /tmp/shots

`PROWAVE_SHOT_AT_BEAT` takes the picture when the transport reaches that beat instead of
after a fixed frame count (120 bpm: beat 2 = 1 s into the 2.5 s note, beat 7 = 3.5 s,
i.e. 1 s after the note ends), so the display is photographed at a known audio moment
whatever the machine's frame rate happens to be. `PROWAVE_FX_THEME=light` for the Light
pictures; `PROWAVE_FX_SHOW_MENU=settings` opens the plug-in settings menu.

| scene | pictures |
|---|---|
| `mixvocal` | `eq-vocal-{loud,gap}-{dark,light}.png`: the Channel EQ's analyzer over the voice |
| `mixvocal` + `PROWAVE_FX_SHOW_MENU=settings` | `eq-analyzer-settings-dark.png`: Range, Tilt, Speed and Freeze |
| `mixvocalmulti` | `multiband-vocal-{loud,gap}-{dark,light}.png`: the Multi-Band Compressor's analyzer under its band regions |

Measured from the pictures with Pillow (1844x1124 window crops; the display height is
964 px for the 90 dB range, 0 dBFS at the top):

- **loud** (beat 2): the 1 kHz bin draws at level 0.667 of the window, i.e. -30.0 dBFS on
  the selected 90 dB range -- the axis marks 0 / -30 / -60 / -90 are visible on the left.
- **gap** (beat 7): the same bin at level 0.272, i.e. -52.0 dBFS; the curve is still drawn
  across the display, never blanked. (The debug-build audio stream underruns in these
  shot runs stretch wall time, so the drawn fall is larger than the 1 s of audio gap
  alone; the release rate itself is pinned at 3 dB/s by the unit tests.)
