# Current state for Codex — 2026-10-19

## Version and confidence

**Last validated compiled Mac build:** PrismRoll 0.1.5, source commit `6464e6c343e972528a095994ca27dbe5ad909c34`. The included development PKG passed universal arm64/x86_64 binary checks, the 17-suite macOS native test run, Apple AU validation of Instrument (`aumu Prrl Prsm`) and MIDI FX (`aumi Prmf Prsm`), and installation on a disposable Mac runner. It is a tested development baseline, not a bug-free final product: the user reports tool and count-in synchronization defects in live Logic.

**Latest source:** 0.1.7 on `manus/fixes-0.1.7`, extending the separately frozen 0.1.6 handoff snapshot. It includes the complete existing plug-in plus the new sample-only transfer writer, processor/menu launch path, Swift/AppKit companion and packaging changes. The full Linux source builds after replacing a runtime reference to undefined `JUCE_MAC` with a platform guard. All **18 Linux native regression suites passed**. Logs are in `docs/validation/Native-Tests-0.1.6-Linux.txt`.

The companion passed a separate universal Mac compile, headless self-test and real C++ fixture validation; this does not validate Logic automation. Its evidence is recorded separately in `docs/validation/Helper-Mac-Verification.md`. The latest complete 0.1.7 AU/MIDI FX/helper/PKG check is pending at this edit; its final status will be recorded below. Do not treat the 0.1.5 PKG as a 0.1.6 package or declare the automatic receiver complete.

**Actual Logic automatic import:** not implemented/verified. `CalibrationOnlyLogicAdapter` intentionally refuses mutation. Fake-adapter state-machine tests, bundle validation and source compilation do not establish track creation or sound restoration.

## 0.1.7 implementation added here

Per-channel transpose and white-key Major/Natural-minor mapping are implemented across compiled sequence events, live keyboard and GUI preview. Recording keeps source pitches; notes-only MIDI export bakes sounding pitches once. Old sample-helper v1 refuses nondefault pitch rather than exporting the wrong key. Source transform metadata is retained in generic prototype sidecars.

Actual Paint, Slice/cut-line, Mute/Audition, template duration and adaptive visible Rack cells have dedicated real-mouse tests. Component-level cursor entry/focus refresh is implemented, but Logic host focus remains a local acceptance gate. A headless phase utility and real processor tests cover count alignment, variable tempo/buffers and latency-aligned audio-only clicks. The last-frame count test was corrected to inspect the frame before and at the target—not to expect positive remaining time after a block that already ends on that boundary.

These are native implementation additions, not proof of an automatic receiver or commercial instrument/preset support. Preserve the original user reports and retest in Logic.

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

## Receiver development continuation — 0.1.8

The `manus/receiver-0.1.8` source extends the tested fix line. It implements live native AU ClassInfo capture with exact numeric component identity, custom-preset policy, hashing and different-instance restoration tests; a true schema-2 sample/MIDI plan with once-baked pitch, copied PCM and calibration requirements separate from unsupported features; and a native AX receiver driver/transaction backend plus an explicit profile-gated Create button. The separate sample-v2 Linux target passed. Mac native-AU and universal Swift/cross-language verification is pending at this edit.

The production approval policy deliberately has zero approved Logic fixtures. No actual new Quick Sampler/AU track or Logic MIDI region has been created/verified by this backend on the user's Mac. V2 samples with cut-self, non-main output or mute/solo remain blocked by the current adapter, even if the plan can represent the requirement. A direct third-party AU receiver and same-format VST3 fallback are not complete merely because native AU capture now exists. Read `Receiver-Priority-and-Native-References.md` and the new receiver/native-AU/v2 implementation files before continuing.
