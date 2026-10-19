# Native AU preset backend

`Source/transfer/NativeAUPreset.h` defines a **macOS-only native Audio Unit ClassInfo backend**. It provides the state artifact needed for a direct same-AU handoff: an already-hosted AU's actual `kAudioUnitProperty_ClassInfo` dictionary, serialized as a native binary plist, verified against the exact live numeric `AudioComponentDescription`.

This backend is necessary for the third-party-AU lane of the PrismRoll transfer goal. It is **not** a Logic track-creation implementation, does not make Finder drag create a Logic track, and does not convert VST3 state to AU.

## Public ABI

The complete public interface is in [`Source/transfer/NativeAUPreset.h`](../Source/transfer/NativeAUPreset.h).

- `ComponentIdentity` contains `uint32_t type`, `subtype`, and `manufacturer`. These numeric values, not a name or textual 4CC, are the identity comparison.
- `captureNativeAUPreset(AudioPluginInstance&, PluginDescription, options)` is the JUCE host entry point. It obtains only `AudioPluginInstance::getPlatformSpecificData()` and passes that real handle to the native implementation. JUCE 8.0.12's hosted AU implementation returns its actual `AudioUnit` from that accessor; no handle is guessed.[2]
- `captureNativeAUPresetFromAudioUnit(void*, ...)` is the narrowly scoped native bridge used for a controlled macOS test or an approved live-AU bridge. The pointer must be a real `AudioUnit` from a host or `AudioComponentInstanceNew`, never arbitrary data.
- `validateNativeAUPreset(bytes, expectedIdentity, maximumBytes)` parses a plist, requires a root dictionary, and requires numeric `type`, `subtype`, and `manufacturer` fields to equal `expectedIdentity` exactly.
- `restoreToExactAU(void*, PluginDescription, bytes, maximumBytes)` rechecks the target's live component and validated plist before setting `kAudioUnitProperty_ClassInfo`. Use it only with a fresh or otherwise explicitly disposable instance of the exact same AU.

A successful `NativeAUPresetResult` contains `nativePlistBytes`, its `nativePlistSHA256`, the live `ComponentIdentity`, `classInfoIsExactNativeState`, and warnings. The parent transfer plan can hash the exact emitted bytes and carry the numeric identity as typed metadata without inventing a plist wrapper or `data` dictionary.

## Capture invariants

The code rejects the following before returning an exportable native result:

1. A `PluginDescription` that is not the JUCE `AudioUnit:` identifier form, including VST3 descriptions.
2. A null AU handle or a handle without an `AudioComponent`.
3. A live `AudioComponentDescription` whose numeric identity differs from the `PluginDescription` identifier.
4. A ClassInfo value that is not a plist dictionary, cannot be serialized as a property list, has non-integral/incorrect identity fields, or is larger than the configured bound. The default bound is 64 MiB.
5. Restore to any target whose live numeric component identity does not match.

The implementation reads the live identity using `AudioComponentInstanceGetComponent` followed by `AudioComponentGetDescription`; it never trusts display names, XML alone, or a plug-in's ordinary JUCE state blob. Its ClassInfo serialization is a direct Core Foundation property-list serialization of the object returned by the AU. It retains nested AU-defined `CFData`, parameter data, and file references unchanged. It does not construct a `data` key and it does not attempt AU/VST3 conversion.

## TN2157 PresentPreset policy and source safety

Apple's user-preset sequence is: assign an `AUPreset` with a negative number as `kAudioUnitProperty_PresentPreset`, then read `kAudioUnitProperty_ClassInfo` and save that property list.[1] The API models this explicitly:

- `explicitUserInitiatedNegativeUserPreset` is the default. It requires both `options.userInitiated = true` and a non-empty `userPresetName`. It sets `presetNumber = -1`, reads the live ClassInfo, and reports `presentPresetWasRetagged` and `canBeSavedAsStandaloneCustomPreset`.
- `requireAlreadyNegativeUserPreset` makes no source change and succeeds only if the AU currently reports a negative preset number. It is eligible for a standalone custom preset.
- `readOnlyClassInfo` makes no `PresentPreset` change. It returns exact native ClassInfo with `capturedReadOnlyClassInfo = true`, but deliberately leaves `canBeSavedAsStandaloneCustomPreset = false`. A caller must not label this as a TN2157 custom `.aupreset` save.

The code **never restores a previous positive/factory preset** after capture. Re-selecting it could reset the user's parameters or otherwise alter the currently audible state. The retag and the absence of such a restoration are surfaced as warnings. If the policy or the AU makes the documented flow unsafe, capture stops with a typed error instead of loading a fallback preset or silently changing parameters.

Capture and restore also require JUCE's message thread and reject calls without it. The function documentation explicitly prohibits `processBlock`, audio callbacks, worker threads, and unattended/background flows. The parent must invoke the user-preset naming path only from an explicit UI/export command after it has made a stable child-AU snapshot decision.

## Parent integration contract

CMake, processor, exporter, and receiver wiring remain parent-owned. A recommended parent flow is:

1. Confirm the selected channel has an actual hosted AU and retain its `PluginDescription` snapshot.
2. On the explicit message-thread export action, call `captureNativeAUPreset` with `userInitiated = true`, a user-visible requested preset name, and the configured bounded size.
3. Require `succeeded()`, `classInfoIsExactNativeState`, and `canBeSavedAsStandaloneCustomPreset`. Treat a warning or error as a transfer blocker unless the caller intentionally selects the read-only diagnostic route.
4. Atomically write `nativePlistBytes` as `child-au.aupreset`, carry `identity.type/subtype/manufacturer` and `nativePlistSHA256` in the transfer plan, and validate the bytes again before receiver-side AU creation.
5. The receiver must resolve and instantiate exactly one installed component with the same three numeric values, then call `restoreToExactAU` on that newly created target. A failed resolve, validation, or restore is a hard stop; do not choose a similarly named AU or a default instrument.

The optional native acceptance check can create a separate disposable same-identity instance and call `restoreToExactAU`. It must not apply a restore to the original live source merely to test it.

## Native macOS test

`Tests/NativeAUPresetTests.cpp` is an Apple-only test fixture and intentionally uses the built-in **Apple DLS Synth** through `AudioComponentFindNext` and `AudioComponentInstanceNew`; it does not require Logic or commercial plug-ins and writes no user preset fixture. It verifies:

- capture from a real AU, a non-empty native plist, a SHA-256, and exact numeric ClassInfo identity;
- restoration to a distinct DLS Synth instance;
- rejection of a non-AU `PluginDescription`, an identity-tampered plist, non-plist bytes, and a deliberately too-small size limit;
- refusal to retag a source without explicit user initiation, and read-only capture being marked ineligible for a standalone custom preset;
- explicit rejection from a worker/non-message thread, representing the mandatory audio-callback prohibition.

It is suitable for a macOS CI target that compiles the Objective-C++ source and links AudioUnit/CoreFoundation. It cannot run in the Linux headless test matrix.

## Limits

The backend proves only **AU-to-the-same-AU native-state extraction and application**. An AU may reject old ClassInfo, depend on external sample locations, or expose vendor-specific compatibility limits. A successful standalone child `.aupreset` is still not evidence that Logic created a track, attached MIDI, resolved external files, or recreated a whole PrismRoll rack. Outer PrismRoll AU state requires a separately captured and identity-validated outer ClassInfo artifact; ordinary `AudioProcessor::getStateInformation()` bytes are not permission to fabricate one.[3]

**References**

[1]: https://developer.apple.com/library/archive/technotes/tn2157/_index.html "Audio Units how to correctly save and restore presets"
[2]: https://github.com/juce-framework/JUCE/blob/29396c22c93392d6738e021b83196283d6e4d850/modules/juce_audio_processors_headless/format_types/juce_AudioUnitPluginFormatImpl.h "JUCE AudioUnit hosted instance implementation"
[3]: transfer-research/au-state.md "PrismRoll native AU state research"
