# Genuine Logic donors (Logic Pro 11.0.1, macOS, 2026-10-30)

Captured by Claude via computer use on Traven's Mac. Files saved by Logic itself; nothing hand-edited.

| Item | What it is |
|---|---|
| `projects/PR-Test QS empty.logicx` | New project, one Software Instrument track with an **empty Quick Sampler (Stereo)** |
| `projects/PR-Test QS loaded.logicx` | Same, after dropping `QS-test-C4-sine.wav` into Quick Sampler's **Optimized** zone. Logic detected root C3 (= MIDI 60 in Logic naming), -1 cent, Classic mode. Sample copied to `Media/Samples/`; `MetaData.plist` lists it under `QuicksamplerFiles`. |
| `library/Channel Strip Settings/Instrument/PR-Test QS C4 sine.cst` | That loaded Quick Sampler strip as a `.cst` |
| `library/Plug-In Settings/Quick Sampler/PR-Test QS C4 sine.pst` | Quick Sampler plug-in setting |
| `projects/PR-Test SKY loaded.logicx` | One track with **SKY Keys (S.K.Y. Studios AU) on preset Atlas Bounce** |
| `library/Patches/Instrument/PR-Test SKY Atlas Bounce.patch` + `library/Channel Strip Settings/Instrument/PR-Test SKY Atlas Bounce.cst` | Same strip as patch and `.cst` (the patch's `#Root.cst` is byte-identical to the `.cst`) |
| `QS-test-C4-sine.source.wav` | Original generated sample (C4 sine, 48 kHz 16-bit mono), redistributable |

Only ProjectData / MetaData / ProjectInformation and needed media were copied, not WindowImage/DisplayState.

## First observations (to be verified by analysis, not yet used by code)
- The SKY Keys instrument slot in ProjectData is the **same UCuA block layout as in the `.cst`** (AU codes `sykS`/`umua`/`pzyU` LE, XML aupreset with `jucePluginState`).
- Quick Sampler state is in UCuA blocks containing a zone record named `History zone (QS-test-C4-sine.wav)` and the relative path `Samples/QS-test-C4-sine.wav`; present in the `.cst`, `.pst` and loaded ProjectData, absent from the empty project.
- Optimized import copied the sample into the project with the same format and frame count (48 kHz, 16-bit, mono, 72,000 frames) but a different file size (extra chunk data); sample content not yet compared byte-for-byte.
