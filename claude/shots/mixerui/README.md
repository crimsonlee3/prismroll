# Mixer/UI round 4 — pictures (team `mixerui`)

Every picture is a `--layout-shots` render of the real app, cropped and (for the contact
sheets) labelled with Pillow. The commands that made them are below.

## `m1-compressor-slot-caption.png` — ticket M1, the labelled slot

The mixer's channel strips: the row under the EQ thumbnail used to be a blank area. It now
says **Compressor** (English) / **Kompressor** (German), in the caption ink the mixer's other
empty slots use (`Audio FX`, `Sends`). A strip whose slot is filled shows the model's name
instead (`FET 76`, …); the same slot opens whichever merged compressor is there.

```
PROWAVE_SHOT_SCENE=mix PROWAVE_SHOT_SIZE=1024x700 \
  target/debug/prowave --layout-shots /tmp/slot-en
PROWAVE_LANG=de PROWAVE_SHOT_SCENE=mix PROWAVE_SHOT_SIZE=1024x700 \
  target/debug/prowave --layout-shots /tmp/slot-de
```

## `m1-compressor-model-menu.png` — ticket M1, one Compressor with a model menu

The five single-band compressors behind one window, the model menu open on each: the main
digital **Compressor** (the default the slot loads), **FET 76**, **Opto 2A**, **Bus VCA**,
**Classic VCA**. The window title stays “Compressor” and the chip next to it names the circuit;
choosing a row swaps the circuit **and its faceplate** in the same insert slot. The Multi-Band
Compressor is not in this menu — it stays its own plug-in.

```
PROWAVE_SHOT_SCENE="mixfx:FET 76" PROWAVE_FX_SHOW_MENU=compressor \
  PROWAVE_SHOT_SIZE=1500x1000 target/debug/prowave --layout-shots /tmp/variant-fet
# … and the same for "Compressor", "Opto 2A", "Bus VCA", "Classic VCA".
```

## `m2-mixer-heights.png` — ticket M2, the resizable Mixer

The same 1024×700 window with the Mixer panel dragged to its three bounds: the shortest
height that still shows a whole channel strip (faders, M/S, name labels intact), a middle
height (the Tracks area above reflows to the space left), and the whole view (the Tracks area
is gone, the Mixer takes everything under the control bar). The two-line grab handle on the
panel's top edge is visible in the middle picture; the height is kept in
`<config>/prowave/mixer.txt` for the next session.

```
PROWAVE_MIXER_HEIGHT=min PROWAVE_SHOT_SCENE=mix PROWAVE_SHOT_SIZE=1024x700 \
  target/debug/prowave --layout-shots /tmp/mixer-min
# … =mid and =max for the other two.
```

## `p1-tempo-sync.png` — ticket P1, tempo sync

Top: the Chorus's window with **Sync to tempo** on and the division **1/4**; the display reads
2.00 Hz (one LFO cycle per 1/4 note at the project's 120 BPM). The Phaser has the same pair of
controls; with Sync off the note-value menu is quiet and says why on hover.

Bottom: Space Designer with the note button above **Predelay** lit (sync on); the read-out
shows `1/4 · 500 ms` and the knob picks the note value. The Tape Delay already had Sync +
Division; those are now the same mechanism for all four synced effects.

```
PROWAVE_FX_SHOT_SYNC=1 PROWAVE_SHOT_SCENE=mixfx:Chorus PROWAVE_SHOT_SIZE=1500x1000 \
  target/debug/prowave --layout-shots /tmp/sync-chorus
# … "mixfx:Phaser" and "mixfx:Space D" for the others.
```
