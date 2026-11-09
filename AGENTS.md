# PrismRoll — instructions for the coding agent

## Start here

**Before anything else, read `docs/TEAM-BOARD.md`** (versions installed, branch and head, who has claimed which files, where work stopped). Several Claude sessions (desktop, phone, cloud) work on PrismRoll: claim an area there before editing, and update it (and its claude.ai copy) after each milestone.

This is a native C++20/JUCE 8.0.12 audio plug-in project, NOT a web app. The user has authorized continuing implementation. Read `docs/Codex-Task-Brief.md`, `docs/Codex-Transfer-Implementation-Plan.md`, `docs/Codex-Current-State.md`, and `docs/Core-Requirements.md` before editing. Read the actual source and tests referenced there. Historical build notes are evidence, not the current task specification.

Read `docs/Codex-Count-In-Sync-Bug.md` for intermittent DAW-metronome phase mismatch on start/restart; eventual alignment on retry is not a fix.

Read `docs/Codex-Blocking-Tool-Bugs.md` first: note-length reuse, paint, slice-line preview, mute, audition and cursor lifecycle are new blocking real-Logic reports. Repair actual gestures before counting icon UI as done. The Rack also needs visible multi-bar step expansion, not only 1-bar paging.

Primary mission: complete a fast in-DAW handoff from PrismRoll channels into NEW Logic tracks with the correct sound and editable MIDI. Do the sample -> Quick Sampler + MIDI route first; then same-AU instrument + exact preset + MIDI; then a clearly scoped same-VST3-in-PrismRoll fallback, multi-channel transfer and proven native drag UX. Do not stop at an architecture report or reimplement the existing exporter from scratch.

Keep FL Studio-familiar piano-roll/Channel Rack visuals, mouse behavior and shortcuts. The user explicitly rejected Acustica as a reference; do not apply a conflicting inferred preference. Do not replace the native UI with a modern dashboard or omit manual-inventory features. Existing independent assets stay independent; do not copy FL binaries, proprietary source, logos or extracted icon assets.

## Build and test

Dependencies: CMake >=3.22, C++20 compiler and JUCE source. `dependencies/juce-8.0.12.tar.gz` is included and CMake checks its pinned SHA-256. No sandbox absolute path is required.

```sh
cmake -S . -B build-codex -DCMAKE_BUILD_TYPE=Release
cmake --build build-codex --parallel 3
ctest --test-dir build-codex --output-on-failure
```

For macOS universal AU builds use `-DCMAKE_OSX_ARCHITECTURES='arm64;x86_64' -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0`. Read `.github/workflows/build.yml` for the tested AU validation and native PKG recipe. On Linux, install the X11/ALSA/font/OpenGL development dependencies and `xvfb openbox` listed in `docs/Codex-Current-State.md`. A quick no-GUI engine check uses `-DPRISM_BUILD_PLUGINS=OFF`.

The Swift companion builds on macOS only:

```sh
PRISM_QUICK_SAMPLER_FIXTURE="$(tr -d "\r\n" < build-codex/quick-sampler-transfer-output/fixture-path.txt)" bash scripts/build-helper.sh build-helper-codex
```

The companion supports `--self-test` and `--validate <bundle>` without Logic or an Accessibility prompt. Its first real adapter is deliberately calibration-gated, not a completed Logic automation implementation. Do not weaken assertions to make a build pass; resolve the real defect and document any legitimate fixture change.

## Non-negotiable integration boundaries

- Standard MIDI carries notes, NOT an AU identity, preset, sample or Logic track. Never call notes-only drag a full-instrument transfer.
- Never invent a `.cst`, Quick Sampler preset, Library-patch schema or private Logic API. Prove a version-specific native route or use a user-invoked helper.
- Same-AU transfer requires actual native ClassInfo state and exact numeric component identity. Opaque JUCE/VST3 state is not an `.aupreset`.
- VST3-to-AU preset conversion is NOT assumed. Preserve same-format state or stop with a useful explanation.
- Real Logic controls require a target-build Accessibility fixture and explicit permission. Native/unit tests alone do not prove real track creation, exact preset restoration, region placement or bounce.
- Work only on a token-proven NEW destination track. Never overwrite, delete, close or save existing user projects/tracks as a fallback. No global typing, blind coordinates, hidden watcher, daemon or automatic permission grant.
- Keep copied sample assets durable and referenced safely. Preserve PCM and explicit gain/root/mode requirements; do not normalize or render effects into a sample silently.
- Do not disturb real-time audio: no file I/O, allocation, UI calls or blocking locks in the audio callback.
- Preserve host sync, loop-start notes, count-in pickup, keyboard releases, polyphony and single-pass MIDI monitoring. Do not duplicate PrismRoll sequencing when restoring a fallback instrument to play Logic MIDI.
- User deliverables remain double-click PKG installers. Terminal build commands are for the coding agent, not the end user.

## Work process

Use a feature branch/worktree. Establish the current build/test baseline, then implement in small verified commits. Reuse the included research and existing modules; research only an unresolved API/host behavior. Finish each milestone with source, test results, installer and an honest scope statement. If the local environment lacks Logic/Accessibility, implement everything testable and request the smallest necessary real-Mac fixture rather than claiming success or abandoning the feature.

Do not push, publish releases, broaden repository visibility, grant third parties access, or install onto the user's Mac unless separately authorized in that session. There are no credentials in this package. Keep the repository and user-provided sample/preset assets private.

## Additional user feature — per-channel pitch

Read `docs/Codex-Channel-Transpose-and-Scale-Mapping.md` and `docs/Logic-Test-Fixes-0.1.7.md`. The 0.1.7 source now implements per-channel transpose and optional white-key Major/Natural-minor mapping, separate from note-edit shortcuts and sample root/tuning/sample rate. Keep the implementation and its engine/runtime tests; do not start it from scratch. Verify it in real Logic and preserve held-note destinations, raw recorded pitches and exactly-once export/destination transformation.

## Latest implementation branch

`manus/fixes-0.1.7` follows the frozen `codex-handoff-0.1.6` snapshot. It adds functional Paint/Slice/Mute/Audition gestures, cut-line preview, persistent component cursors, exact note-length reuse, adaptive multi-bar Rack steps and host-phase count-in. `Codex-Blocking-Tool-Bugs.md` and `Codex-Count-In-Sync-Bug.md` preserve the original reports; consult `Codex-Current-State.md` for newer evidence and any remaining host defects. Native mouse/MIDI tests are not a substitute for Logic focus, metronome, commercial presets or true automatic receiver testing.

## Active receiver continuation

This source snapshot may be on `manus/receiver-0.1.8`. Native AU capture and the profile-backed sample receiver action backend are now implemented; reuse `Source/transfer/NativeAUPreset.*`, `QuickSamplerTransferV2.*`, and `MacHelper/Sources/{AXReceiverProfile,AXReceiverDriver,ProfiledLogicAdapter,TransferPlanV2}.swift` rather than restarting them. Actual shipping profile admission stays closed until the real Logic fixture is captured and verified. Continue that binding/testing, then direct AU track/preset/MIDI, then VST3/selected-row/native-drag routes. Studio One follows real Logic acceptance and the user's workflow test period.

## Shared sample-transfer continuation: 0.1.9

The current `manus/sample-handoff-0.1.9` branch adds automatic root suggestions, manual root controls and independent Rack duplication. Guided tiles and `ExperimentalQuickSamplerReceiver` use the same validated `TransferDragPayload`. The explicit experimental action performs actual native AX operations and both file drags in a narrowly scoped Untitled English Logic 11.0.1 test project; it is not a digest-approved production profile. `QuickSamplerVisualControls` handles the custom-drawn waveform/root/mode with local window-only Vision checks and readback. Never call native drag acceptance proof of MIDI contents or sound. Basic automatic dispatch and guided fallback must be compiled together before user transfer testing. Continue repairing real control/placement failures instead of replacing the receiver with a disabled scaffold. Original PCM stays intact; baseline channel mixer-level parity and unsupported slide/Cut Itself mappings remain explicit limitations.
