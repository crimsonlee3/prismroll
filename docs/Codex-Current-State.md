# Current state for Codex — 2026-10-19

## Version and confidence

**Last validated compiled Mac build:** PrismRoll 0.1.5, source commit `6464e6c343e972528a095994ca27dbe5ad909c34`. The included development PKG passed universal arm64/x86_64 binary checks, the 17-suite macOS native test run, Apple AU validation of Instrument (`aumu Prrl Prsm`) and MIDI FX (`aumi Prmf Prsm`), and installation on a disposable Mac runner. It is a tested development baseline, not a bug-free final product: the user reports tool and count-in synchronization defects in live Logic.

**Latest source:** 0.1.6 development snapshot. It includes the complete existing plug-in plus the new sample-only transfer writer, processor/menu launch path, Swift/AppKit companion and packaging changes. The full Linux source builds after replacing a runtime reference to undefined `JUCE_MAC` with a platform guard. All **18 Linux native regression suites passed**. Logs are in `docs/validation/Native-Tests-0.1.6-Linux.txt`.

The companion passed a separate universal Mac compile, headless self-test and real C++ fixture validation; this does not validate Logic automation. Its evidence is recorded separately in `docs/validation/Helper-Mac-Verification.md`. The entire 0.1.6 AU instrument/MIDI FX and combined installer have **not** been validated on a Mac/Logic session. Do not treat the 0.1.5 PKG as a 0.1.6 package or declare the automatic receiver complete.

**Actual Logic automatic import:** not implemented/verified. `CalibrationOnlyLogicAdapter` intentionally refuses mutation. Fake-adapter state-machine tests, bundle validation and source compilation do not establish track creation or sound restoration.

## Blocking user reports arriving during handoff

Read `Codex-Blocking-Tool-Bugs.md` and `Codex-Count-In-Sync-Bug.md`: paint, slice cut-line and empty-space behavior, mute/audition, cursor exit/reentry, plus intermittent count-in phase mismatch with Logic's metronome. These supersede broad older build-status claims. Repair and test actual gestures/host phases; don't count icons or a retry as success.

## Source map

| Responsibility | Entry points |
| --- | --- |
| Data/engine, sample voices, slides, scheduler | `Source/engine/Engine.h`, `Engine.cpp` |
| MIDI capture | `Source/recording/RecordingEngine.*` |
| Audio callback, AU/VST3 hosting, graph ownership, state | `Source/PluginProcessor.*` |
| Native FL-familiar piano roll/rack/menus/tools | `Source/PluginEditor.*` |
| MIDI/native score and direct drag | `Source/ScoreFiles.cpp`, processor/editor exports |
| General sample/AU/VST3 payload prototype | `Source/transfer/ChannelTransfer.*` |
| Sample-specific durable PCM/SMF/schema/validation | `Source/transfer/QuickSamplerTransfer.*` |
| Sample helper launch/preparation | `Source/QuickSamplerHandoff.cpp`, `Source/MacQuickSamplerHandoff.mm` |
| Swift helper UI, safety, transaction model and inspector | `MacHelper/Sources/*.swift` |
| Installer/universal helper | `scripts/build-pkg.sh`, `package-macos.sh`, `build-helper.sh` |
| Private Mac build recipe | `.github/workflows/build.yml` |

No source sample, commercial plug-in binary, user preset or account credential is bundled. The tiny `Tests/fixtures/quick-sampler-bundle` is generated from test PCM, not a user sound. `sourcePath` is not used for copied-PCM exports. The added `SampleData::isPreviewTone` flag prevents a new default audition tone from being transferred as a loaded sample; legacy projects without this field default false, so older built-in-tone provenance is not reliably inferred.

## Clean-source prerequisites

macOS: Apple Xcode Command Line Tools/SDK, CMake >=3.22 and C++20 compiler. Swift compilation targets macOS 11 and both architectures. Logic and real third-party AUs/VST3s must be supplied on the test Mac; they are not distributable build dependencies.

Linux native/UI tests (Ubuntu package names): `cmake ninja-build g++ libasound2-dev libx11-dev libxext-dev libxinerama-dev libxrandr-dev libxcursor-dev libxcomposite-dev libfreetype6-dev libfontconfig1-dev libgl1-mesa-dev xvfb openbox`. See existing CI for package installation; GUI tests use a finite Xvfb/Openbox session, not a persistent desktop service.

The exact JUCE archive is included under `dependencies/`; CMake uses it with SHA-256 verification before trying a network download. Do not depend on `/home/ubuntu/native_deps/JUCE`, the prior sandbox path. Build in a NEW directory so the archive doesn't carry host-specific caches.

Engine-only portable tests:

```sh
cmake -S . -B build-engine -DPRISM_BUILD_PLUGINS=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build build-engine --parallel 3
ctest --test-dir build-engine --output-on-failure
```

Native build/tests and Mac helper commands are in `AGENTS.md`. `.github/workflows/build.yml` has the complete AU validation/package recipe; adapt runner repository access in your own session rather than assuming credentials.

## Host and transfer boundaries

The generic channel payload is NOT interchangeable with the new sample-only schema; no generic Swift receiver currently consumes it. A direct exported sample file may create Quick Sampler through documented Logic UI, but an SMF alone will not identify that instrument. Native .aupreset drag is an experiment pending a target/version matrix. Current generic AU-state extraction is not sufficient evidence of live native ClassInfo capture/restoration for every AU. See the complete implementation plan for the gaps.

User testing takes place in Logic. Automated Linux tests do not emulate AU hosting, Logic focus/menus, real native drop, dynamic plug-in suspension, real commercial presets, hardware MIDI latency or offline Logic bounce. Record those observations separately.
