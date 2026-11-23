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

## Channel EQ — decoded (stockmap team, 2026-11-23)

Data: the **three Channel EQ inserts** in a copy of `test 3.logicx` (`GAMETSPP` at 71142,
201474, 341536 in `Alternatives/000/ProjectData`), the untouched Channel EQ in two channel-strip
presets of the reference converter (`4 Midi FX plus 2 Audio FX.cst`, `Session Player Track.cst`),
its `fixtures/channel_eq/ucua_464.bin` (+6 dB on the ~100 Hz band), and the CAP-L9/L10 routing
captures. Only the copy is read; nothing from the project is committed.

Envelope: flags **0xec**, version 1. The Logic 11 saves declare **51** parameters; the older CST
presets declare 52 (one appended at the end). `fileSize` is `24 + 4*dataSize + 8`: the last 8
bytes are a chunk trailer `78 38 50 4c 08 00 00 00` (`x8PL`), so a decoder must clamp to
`dataSize`, not to the file size (the 52-param fixture is 240 bytes for 208 bytes of floats plus
the 8-byte trailer).

Layout: **8 bands, four floats each, from index 2** (`freq`, `gain` or `slope`, `Q`, `on`), then
the **Master Gain at 33**:

| band | type | indices | untouched default |
|---|---|---|---|
| 1 | Low Cut | 2–5 | 20 Hz, slope 2, Q 0.71, on |
| 2 | Low Shelf | 6–9 | 75 Hz, 0 dB, Q 1, on |
| 3 | Parametric | 10–13 | 100 Hz, 0 dB, Q 0.6, on |
| 4 | Parametric | 14–17 | 250 Hz, 0 dB, Q 0.3, on |
| 5 | Parametric | 18–21 | 1040 Hz, 0 dB, Q 0.41, on |
| 6 | Parametric | 22–25 | 2500 Hz, 0 dB, Q 0.2, on |
| 7 | High Shelf | 26–29 | 7500 Hz, 0 dB, Q 1, **off** |
| 8 | High Cut | 30–32 (+on?) | 20000 Hz, slope 4, Q 0.71 |

The three saves decoded side by side (the values that moved are in bold in prose below):

| state | band 1 low cut | band 4 (freq/gain/Q) | band 5 (freq/gain/Q) | band 7 on | band 8 high cut |
|---|---|---|---|---|---|
| @71142 | **31.8 Hz** / **slope 8** / **Q 0.57** | 250 / 0 / 0.3 | 1040 / 0 / 0.41 | off | 20000 Hz |
| @201474 | **216 Hz** / 2 / **2.8** | 250 / 0 / 0.3 | 1040 / 0 / 0.41 | **on** | **605 Hz** |
| @341536 | **68.5 Hz** / 2 / 0.71 | **226 / -2.0** / 0.3 | **2620 / +1.9** / 0.41 | off | 20000 Hz |

Evidence for the layout: the untouched state (CST defaults and `test 3.logicx`) has exactly the
frequency sequence 20/75/100/250/1040/2500/7500/20000 Hz at 2/6/10/14/18/22/26/30; the +6 dB
reference capture moved only index 11 (band 3's gain); the Session Player preset moves 11, 15, 16,
18, 19, 20, 22, 23, 24 and 27 — the gain/Q/freq of bands 3–7 — and no other band field; the
`test 3.logicx` moves above land on the same slots. **Master Gain = index 33** is proven by the
CAP-L10 automation capture: automating Logic's Master Gain to +4.3 dB moved exactly that float
(`docs/KNOWN-BUGS.md` §36, AU parameter id 32), and it is independently confirmed by three of
Traven's real projects that carry Channel EQ automation on AU parameter id 32 (cross-team finding
from `lead-automation`; the state has one leading non-AU float at index 0, so AU id 32 ↔ float
index 33). Because 33 is the master gain, band 8's own fourth float is *not* its on/off; that slot
is not located (candidate 34, which is 1 in every save seen). Our decoder therefore leaves the
high cut off and reports a non-default one.

Copy of the +6 dB capture for band 1: the control is the *~100 Hz* band, and index 10 = 100 Hz /
index 11 = +6.0 dB, so index 11 is band 3's gain, not band 2's.

> **Discrepancy in the reference converter.** `fl-logic-tests/daw2logic/daw2logic/eq_logic.py`
> (read-only) says its `PST_BAND_FIELDS` is RE-verified, but it is **misaligned for bands 2–6**:
> it reads band 2 freq at 18, band 3 at 22, band 4 at 26, band 5 at 30 and band 6 at 35. The
> real states put band 2 at 6, band 3 at 10, band 4 at 14, band 5 at 18, band 6 at 22, band 7 at
> 26 and band 8 at 30. Band 1 (`10/11/12/13`) is right. Its own `PST_DEFAULT_FREQS`
> (`100/250/1040/2500/7500/20000`) lands on 10/14/18/22/26/30, never on its table's slots, so
> its *write* path would overwrite the wrong band (e.g. writing a 250 Hz band at index 18
> overwrites band 5's 1040 Hz). Measured on the CST default (52 floats): its slots
> 18/22/26/30/35 hold 1040/2500/7500/20000/12.2 while its own defaults for those bands are
> 250/1040/2500/7500/20000 — every one is the *next* band's value again; band 1's slot 10 is the
> only match. Our decoder uses the measured layout; the phase file's note that the map is
> "RE-verified" should be read as band 1 only.

Still unproven, and marked so in `crates/prowave-app/src/stock_plugin_map.rs`: band 8's on/off
(candidate 34), the exact slope unit (value × 6; 2 = 12 dB/oct is the only reading that fits the
observed 8 = 48 dB/oct), state slots 0–1 and 35–50, and whether the high cut is enabled at all.
The Tier C capture (`X2B 02 low-cut`, `X2B 03 high-cut`, `X2B 04 output-gain`) pins the rest.

Decoder: `crates/prowave-app/src/stock_plugin_state.rs` (`channel_eq` module and the
`StockPlugin::ChannelEq` arm). The contract table with the same indices:
`crates/prowave-app/src/stock_plugin_map.rs`.

## Space Designer's `.pst` is not the version-1 float vector (2026-11-23)

The only stock-unit preset already on the machine is Space Designer's factory
`/Library/Application Support/Logic/Plug-In Settings/Space Designer/#default.pst`: 10,368 bytes,
**envelope version 5**, flags 0xe7, `dataSize` 108. The payload is `(10368 - 24) / 4 = 2,586`
floats for 108 declared parameters, and the first values are 5.69, 2.2e-9, 1.75e19, 1.14e24 —
the impulse response and its metadata, not a parameter vector. So the Tier 0 `X2B 00 default`
for Space Designer will not be decodable by the `GAMETSPP` float rules; `x2b_map.py` refuses it
by name (envelope version 5) instead of diffing garbage. The other five "defaults only" units
still have no `.pst` on the machine, so their parameter counts remain unknown.

## Out of scope

- Klopfgeist: instrument `GAME` insert (metronome) — its envelope declares more parameters than
  it stores; not one of the four.
- The `GAMETSPP` blob does not contain parameter *names*: index → name can only come from
  captures (or Logic's own UI), which is why the map above stops where it does.
