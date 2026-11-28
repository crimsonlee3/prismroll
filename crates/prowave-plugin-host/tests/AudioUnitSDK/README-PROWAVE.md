# AudioUnitSDK, vendored for the test fixture

This is Apple's open-source AudioUnitSDK (github.com/apple/AudioUnitSDK), vendored unmodified
under `include/` and `src/`, with its `LICENSE.txt` (Apache-2.0, which this crate's
GPL-3.0-or-later licence accepts).

It is here for one reason: `tests/fixture_au.cpp` is a real AUv2 effect, and the macOS SDK that
ships with the Command Line Tools does not include the C++ scaffolding (`AUBase`,
`AUEffectBase`, the dispatch tables) that an AUv2 component needs. Vendoring the SDK lets
`build.rs` compile that fixture with the system `clang++` — no Xcode install, no network — so
`tests/au_fixture.rs` can prove a **real Audio Unit** is hosted, and that one which aborts
while processing is survived by the host.

Do not add code here. It is upgraded by replacing the directory with a newer checkout.
