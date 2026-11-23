# Test fixtures

`F4b_midinotes.logicx` is sample data from **LogicProFormatWriter**
(https://github.com/jonkubis/LogicProFormatWriter), © Jon Kubis, used under the MIT licence
(see `LICENSE-LogicProFormatWriter`). Only `Alternatives/000/ProjectData` and
`Alternatives/000/MetaData.plist` are copied here: they are the smallest project that carries
MIDI notes (C1/C3/C5 at velocity 32/64/100 on beats 1/2/3), which `tests/song.rs` asserts against.

`SYNTHETIC_arrangement.logicx` is generated from `SYNTHETIC_strips.logicx` by the same
example. It adds the arrangement a project opens with: a tempo track of three points (120 at
bar 1, 60 at bar 2, 90 at bar 3) so the importer keeps every point after the first; two
markers ("Intro" at bar 1 as a plain text record, "Chorus" at bar 3 as the RTF document a
Logic rename writes); Cycle on with the locators at bars 2 and 6 (not the donor's 1–5
default); and the bar-1 region carrying the palette colour index 36 (24 + the Color window's
swatch 12).

`SYNTHETIC_strips.logicx`, `SYNTHETIC_34.logicx` and `SYNTHETIC_logic11.logicx` are generated
from that donor by `examples/make_synthetic_fixtures.rs` (`cargo run -p
prowave-logicx-import --example make_synthetic_fixtures`). They add records the donor does not
have, so the tests can check reading plug-ins and instruments and converting positions:

- `SYNTHETIC_strips.logicx`: three arrange tracks whose mixer strips sit in a different order in
  the file than the tracks (a positional match would shift every plug-in). The first track's strip
  carries a Drum Kit Designer kit and a FabFilter Pro-Q 4 Audio Unit, the second's a Quick Sampler
  single sample and a Compressor, the third (an audio track) an uninstalled UAD Fairchild 660 and
  a Channel EQ. The kit names four samples in its saved state (`kick`, `snare`, `hat`, `tom`); all
  but `tom` are in `Media/Audio Files`. The first track has two one-bar MIDI regions, at bar 1 and
  bar 2.
- `SYNTHETIC_34.logicx`: the donor in 3/4 with a region at bar 3 that is one bar long, for the
  ticks → beats → bars conversion.
- `SYNTHETIC_logic11.logicx`: the donor with every `ivnE` channel-strip UUID removed, so the
  reader must link a track to its strip by the 1-based channel number the `ivnE` stores right
  after its name (the real Logic 11 shape). Its first strip also carries a Quick Sampler named
  `Q-Sampler` and identified by its own `MELC` 4CC instead of `GAME`.

Regenerate all after changing the reader's record layouts; the files are committed so the tests
do not need the donor bundle to be writable.
