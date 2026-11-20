# Test fixtures

`F4b_midinotes.logicx` is sample data from **LogicProFormatWriter**
(https://github.com/jonkubis/LogicProFormatWriter), © Jon Kubis, used under the MIT licence
(see `LICENSE-LogicProFormatWriter`). Only `Alternatives/000/ProjectData` and
`Alternatives/000/MetaData.plist` are copied here: they are the smallest project that carries
MIDI notes (C1/C3/C5 at velocity 32/64/100 on beats 1/2/3), which `tests/song.rs` asserts against.
