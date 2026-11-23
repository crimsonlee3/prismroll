# Stock plug-in state blobs — decoded (ticket X2)

Data: a copy of Traven's four-insert test project at `/tmp/x2/proj.logicx` (ProjectData
117,656 bytes). The original in `~/Music/Logic/` is never touched; nothing from the project is
committed. Anchor values from Traven: ChromaVerb **Decay = 2.5 s**, SilverVerb **Size = 40 %**,
Flanger **Rate = 0.5 Hz**, Arpeggiator **Rate = 1/16, Direction = Up**; everything else is that
plug-in's factory default — so the blob *is* the default vector plus one known change.

Decoder: `python3 claude/round3-dsp/tools/decode_stock_state.py /tmp/x2/proj.logicx`
(add `--json`; `--pst file.pst` for a bare preset). Stdlib only.

```
ChromaVerb  (UCuA record at 27323, PST 348 bytes, version 1, flags 0x11f, 81 parameters)
SilverVerb  (UCuA record at 28143, PST  80 bytes, version 1, flags 0x96,  14 parameters)
Flanger     (UCuA record at 27879, PST  56 bytes, version 1, flags 0x92,   8 parameters)
Arpeggiator (UCuA record at 36149, PST 586 bytes, version 1, flags 0x12c, 65 parameters)
```

(The project also carries the metronome Klopfgeist, a `GAME` instrument insert — not one of the
four and not decoded here, see "Out of scope" below.)

## The envelope (verified against two independent documents)

A stock insert is one `UCuA` record. Its payload: 12-byte name at `+0x78`, `GAME` at `+0x84`,
40 bytes of fixed fields, then at `+0xAC` a Logic `.pst` preset in the `GAMETSPP` envelope:

| offset | field | value here |
|---|---|---|
| 0x00 | u32 LE file size | 348 / 80 / 56 / 586 |
| 0x04 | u32 LE format version | 1 |
| 0x08 | u32 LE parameter count (`dataSize`) | 81 / 14 / 8 / 65 |
| 0x0C | 8-byte magic | `GAMETSPP` |
| 0x14 | u32 LE flags (plug-in constant) | 0x11f / 0x96 / 0x92 / 0x12c |
| 0x18 | float32 LE × `dataSize` | the settings |

This matches the format documented in the reference repo
(`fl2logic-ref/fl-logic-tests/daw2logic/third_party/LogicFiles/Sources/Models/PST_FORMAT.md`)
and the Channel EQ reverse-engineering there, which reads the Channel EQ preset at
`GAMETSPP position + 12` (`daw2logic/eq_logic.py`). It also corrects two things in the earlier
quick pass:

- The **payload is 4-byte aligned from the magic**: values start 12 bytes after `GAMETSPP`,
  i.e. after the flags word. The `1f010000` in the example is `flags` (0x11f = 287), not a
  value; the first values are `00000000` = 0.0, `0000c842` = 100.0, `00004842` = 50.0.
- The `0.50001` the earlier pass saw for the Flanger was a **big-endian misread across a float
  boundary**: at `GAMETSPP + 27` the bytes are `3f 00 00 86`, spanning the tail of one float and
  the head of the next. Read little-endian at `GAMETSPP + 12 + 3*4`, Flanger value 3 is exactly
  `0.5` — the proven Rate.

Header facts that fell out of this:

- `fileSize = 24 + 4 * dataSize` for ChromaVerb (348), Flanger (56) and SilverVerb (80); the
  envelope ends exactly at the end of the `UCuA` record.
- The Arpeggiator's `dataSize` (65) counts the parameter floats; its envelope is longer
  (`fileSize` 586, padded to 588 record bytes) because after the 65 floats it carries a
  302-byte tail: a `bplist00` NSKeyedArchiver with `UU ID`, `USteps`, `ActiveSteps` and the
  step grid (`Length`, `Type`, `Velocity`, `Note`). That tail is why naive float decoding of
  the whole 586 bytes shows garbage from index 65.
- Klopfgeist (instrument `GAME`) is the exception: it declares `dataSize` 15 but stores 10
  floats in a 64-byte envelope. The effects here all match; a decoder must clamp to the bytes
  the envelope actually holds.

## Cross-checks against real Logic factory states in the repo

Two real `#default.pst` / preset blobs exist inside channel-strip presets in
`fl2logic-ref/fl-logic-tests/daw2logic/third_party/LogicFiles/Tests/Resources/examples/`:

- **Arpeggiator** from `Instrument with 4 MIDI FX/4 Midi FX.cst`: envelope header is *identical*
  to ours (586 / version 1 / 65 / flags 0x12c) and **all 65 float values are identical**; only
  the UUID string inside the step-grid archive differs. So Traven's saved rate 1/16 and
  direction Up are the factory defaults — nothing in the blob identifies their indices.
- **ChromaVerb** from `Session Player Track/Session Player Track.cst` ("Studio One.pst" preset,
  same envelope header 348 / 1 / 81 / 0x11f): a different preset, not a default, but useful as a
  second sample: index 6 moves 2.5 → 0.69 s (decay, consistent), 9/10 move 60/60 → 9/93 (a wet
  mix, so Dry/Wet), 2 moves 50 → 30 (a smaller room, so Size). It also shows all 81 slots are
  independent parameters (no checksums), so a one-change capture can pin every index.

## Per-plug-in tables

"log2" is given for values that are plausibly frequencies (the handoff asks for it); "—" means
the index is not assigned. Values are stored in the plug-in's own units.

### ChromaVerb → Colour Verb (81 values)

| # | value | log2 | name (handoff list) | unit | confidence |
|---|---|---|---|---|---|
| 0 | 0 |  | Room Type (14 names, enum 0..13) | enum | probable (default = first name) |
| 1 | 100 |  | Attack | % | guess |
| 2 | 50 |  | Size | % | probable (preset moves 50→30) |
| 3 | 0 |  | — (freeze? distance?) | — | unknown |
| 4 | 8 |  | — (predelay?) | — | unknown |
| 5 | 0 |  | — (predelay sync?) | — | unknown |
| **6** | **2.5** |  | **Decay** | **s** | **PROVEN** (the only 2.5; saved Decay = 2.5 s) |
| 7 | 0 |  | — (decay sync?) | — | unknown |
| 8 | 0 |  | — (freeze?) | — | unknown |
| 9 | 60 |  | Dry | % | probable (preset 9/93) |
| 10 | 60 |  | Wet | % | probable (preset 9/93) |
| 11 | 50 |  | Width | % | guess |
| 12 | 50 |  | Early/Late | % | guess |
| 13 | 100 |  | Quality | ? | guess |
| 14 | 0 |  | Mono Maker on/off | 0/1 | guess |
| 15 | 20 | 4.322 | Mono Maker frequency | Hz | guess |
| 16–35 | see below |  | Damping EQ block (structural) | mixed | structure probable, names not |
| 36–66 | see below |  | six-band Output EQ block (structural) | mixed | structure probable, names not |
| 67–80 | see below |  | output-EQ / damping-EQ level tail (structural) | mixed | unproven |

Values 16–35: `0, 1, 0, 25, 0.5, 2, 12, 0, 210, 1, 0.75, 530, 0.75, 2, 1960, 0.7, 0.88,
5500, 0.88, 0.89`.
Values 36–66: `0, 1, 0, 20, 2, 0.71, 1, 200, 0, 1, 1, 500, 0, 0.6, 1, 2000, 0, 0.6, 1,
5000, 0, 1, 1, 10400.000977, 2, 0.71, 0, 1, 0, 0, 0`.
Values 67–80: `1.33e-15, -6.6, -8.1, -3.3, 1.33e-15, -6.6, -8.1, -1.5, 0, 0, 0, 0, 0, -3`.

Reading of the blocks (not proven, recorded so the capture can confirm instead of start over):
the step of 4 at 39/43/47/51/55/59 (`20, 200, 500, 2000, 5000, 10400` Hz) looks like the six
Output-EQ band frequencies with gain/Q/enable around them; 24/27/30/33 (`210, 530, 1960, 5500`
Hz) looks like a four-band Damping EQ; 0.71/1/0.6 are plausible Q values. Note `10400.000977`
is not a round UI number: the envelope stores the plug-in's converted value, so mapping by
"round number" alone would be wrong — the index must be confirmed by a capture.

### SilverVerb → Silk Verb (14 values)

| # | value | log2 | name (handoff list) | unit | confidence |
|---|---|---|---|---|---|
| 0 | 0 |  | Predelay | ms | guess |
| 1 | 30 |  | Reflectivity | % | guess |
| 2 | 20 |  | — (Size? Density/Time?) | % | unknown |
| 3 | 20 |  | — (Density/Time?) | % | unknown |
| **4** | **40** |  | **Size** | **%** | **PROVEN** (only 40 in the blob; saved Size = 40 %) |
| 5 | 6000 | 12.551 | High Cut | Hz | guess |
| 6 | 410 | 8.679 | Low Cut | Hz | guess |
| 7 | 100 |  | Intensity | % | guess |
| 8 | 0.65 | -0.621 | Rate | Hz | guess |
| 9 | 0.51 |  | Phase | fraction/deg | guess |
| 10 | 60 |  | Dry | % | guess |
| 11 | 70 |  | Wet | % | guess |
| 12 | 30 |  | — (extra control) | % | unknown |
| 13 | 1 |  | Modulation on/off | 0/1 | guess |

The handoff lists 12 controls; the preset has 14 slots, so two are extras we have not seen on
Logic's panel (or two of ours are split differently). 0.65 / 0.51 / 410 are converted values,
not round UI numbers. Only the Size index is proven; nothing else can be identified from one
changed value among several percent controls.

### Flanger (8 values)

| # | value | log2 | name (handoff list) | unit | confidence |
|---|---|---|---|---|---|
| 0 | 0 |  | Sync | 0/1 | guess |
| 1 | 50 |  | — (Intensity/Feedback/Mix) | % | unknown |
| 2 | 50 |  | — (Intensity/Feedback/Mix) | % | unknown |
| **3** | **0.5** | -1.000 | **Rate** | **Hz** | **PROVEN** (the only frequency-typed value; saved Rate = 0.5 Hz) |
| 4 | 67 |  | — (Mix?) | % | unknown |
| 5 | 0 |  | — (advanced control) | — | unknown |
| 6 | 0 |  | — (advanced control) | — | unknown |
| 7 | 0 |  | — (advanced control) | — | unknown |

Logic's five controls are Sync, Rate, Intensity, Feedback, Mix; the envelope has eight slots, so
three are Logic's own extras (phase/low cut/through-zero equivalent). The percent values 50,
50, 67 can be any of Intensity/Feedback/Mix — not provable from one anchor.

### Arpeggiator → Arpeggiator (65 values, none assigned)

All 65 values equal the factory `#default.pst` in `4 Midi FX.cst`, so the saved Rate = 1/16 and
Direction = Up **are** the defaults; no index is proven. Shape of the vector (for the capture):
mostly enum/boolean slots (0/1), percentages at 16 (`90`), 19–21 (`50, 80, 100`), small enums at
28 (`3`), 34/35 (`5, 2`), 41/42 (`108, 36, 40`), then repeated `-1`/sentinel pairs 49–60 (unused
keyboard/controller slots), sentinel `1e30` = `caf24971` marks unused slots. Step grid is in the
nested bplist, not in these floats.

## What still needs captures (one change per save — or one save with one change per track)

The fastest form: one project, N tracks each with the plug-in at default, one control changed
per track, one save — a diff against the default vector identifies that control's index. A
control changed to a value no other control uses (e.g. `17.3 %`, `333 ms`, `1234 Hz`, enum 7,
toggle on) removes all ambiguity.

1. **ChromaVerb** (~70 remaining slots): Room Type, Attack, Size, Density, Predelay/Sync,
   Decay/Sync, Freeze, Distance, Dry, Wet, Width, Mono Maker (+freq), Quality, Early/Late,
   Mod rate/depth, each Damping-EQ point (band count unknown: reading suggests 4 at indices
   24/27/30/33), each Output-EQ band (freq/gain/Q/type/enable; reading suggests 6 at 39/43/…),
   and the tail 67–80. That is the only way to settle the 81 value → control map.
2. **SilverVerb**: Reflectivity, Density/Time, Low Cut, High Cut, Modulation on/off, Rate,
   Phase, Intensity, Dry, Wet and the two unknown percent/extras — identifies 2, 3, 5–13.
3. **Flanger**: Intensity, Feedback, Mix, Sync on/off — identifies 0, 1, 2, 4, 5–7.
4. **Arpeggiator**: Rate (1/8 vs 1/16), Direction (Down), Oct Range, Variation, Lock, Note
   Length, Length Rnd, Velocity Base/Range, Swing, Live/Grid, Latch — at minimum Rate and
   Direction to start carrying settings; the grid itself is already readable from the nested
   plist if we want the step lanes.
5. One **fresh default save per plug-in** (insert, don't touch, save) would confirm that the
   four blobs here are the current Logic version's defaults; cheap insurance as Logic updates.

## What is wired (this branch)

- `prowave-logicx-import`: `PluginInsert::native_state` now carries a `GAME` insert's whole
  `GAMETSPP` envelope (header + floats), validated (magic, version, count fits, size fits) and
  clamped to the record; `None` for Audio Units / malformed envelopes. Synthetic fixture
  (`SYNTHETIC_strips.logicx`) got a hand-written ChromaVerb blob; tests read it back.
- `prowave-app`: `stock_plugin_state.rs` decodes the envelope into the round-3 parameter shapes
  (`VerbParams` = Colour Verb, `SilkParams` = Silk Verb, `FlangerParams::from_logic`) and the
  importer reports the carried settings (e.g. `Keys: ChromaVerb → Colour Verb: decay 2.500 s`).
  Only proven indices are applied; Arpeggiator is reported but left at defaults. The remaining
  wiring (engine DSP, `FxKind` variants) is blocked on `claude/round3-dsp` moving into
  `prowave-engine` — it is not on `delivery/main` yet, so the four inserts still report
  unmatched, but now with their settings decoded alongside.

## Out of scope

- Klopfgeist: instrument `GAME` insert (metronome) — its envelope declares more parameters than
  it stores; not one of the four.
- The `GAMETSPP` blob does not contain parameter *names*: index → name can only come from
  captures (or Logic's own UI), which is why the map above stops where it does.
