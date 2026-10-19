# Native AU state transfer for PrismRoll

**Yes, a hosted AU can be exported as its own valid `.aupreset`, and PrismRoll can restore that same installed AU inside its own AU rack in Logic.** The valid route is to carry the hosted AU’s **native `kAudioUnitProperty_ClassInfo` property list** with its own component identity, not an arbitrary JUCE/VST byte block. This is an AU-to-the-same-AU result. It does not make VST3 state portable to an AU, and it does not make a MIDI drag instantiate an instrument on a new Logic track.

Apple defines the user-preset workflow: set a negative-numbered `AUPreset` as `kAudioUnitProperty_PresentPreset`, fetch `kAudioUnitProperty_ClassInfo`, and save that property list as `.aupreset`. To restore, set that ClassInfo property list back on the target AU. Apple also specifies the standard preset directories and manufacturer/AU-name subdirectory association. [1] AUv3 calls this persistable state `fullState`, which Apple explicitly bridges to AUv2 `ClassInfo`. [2]

## What the inspected sources demonstrate

The pinned JUCE checkout is commit `29396c22c93392d6738e021b83196283d6e4d850`, the commit PrismRoll pins in `CMakeLists.txt:40-48`. For an AU that PrismRoll hosts, JUCE’s `AudioUnitPluginInstanceHeadless::getStateInformation()` calls `AudioUnitGetProperty(..., kAudioUnitProperty_ClassInfo, ...)`, serializes the returned property list in **binary plist** form, and copies it to the `MemoryBlock`. Its corresponding setter parses that plist and calls `AudioUnitSetProperty(..., kAudioUnitProperty_ClassInfo, ...)` before notifying parameter changes: `native_deps/JUCE/modules/juce_audio_processors_headless/format_types/juce_AudioUnitPluginFormatImpl.h:1626-1680`. This is direct source evidence that, for a JUCE-hosted AU, the nested `AudioPluginInstance` state is native ClassInfo—not a JUCE-invented opaque state format. [3]

PrismRoll currently captures that state. `PluginProcessor.cpp:834-842` serializes each channel’s plug-in identifier and XML description, then calls `instruments[index]->getStateInformation(state)` and stores the resulting bytes Base64 as `pluginState`. On restore, `PluginProcessor.cpp:865-893` reconstructs the channel, asynchronously recreates the stored plug-in description/identifier, and `requestPlugin()` applies `c.pluginState` to the newly created child at lines `749-763`. That is a concrete same-AU restoration path: **create the identified installed AU first, then apply its native ClassInfo**.

The outer PrismRoll AU wrapper is also wired to contain all of PrismRoll’s processor state. The JUCE AU client calls `PrismProcessor::getStateInformation()` and places its bytes in the outer AU ClassInfo dictionary under `jucePluginState`; restoring pulls that data back into `setStateInformation()` (`juce_audio_plugin_client_AU_1.mm:831-922`; `juce_AU_Shared.h:37-41`). [4] Therefore, a PrismRoll `.aupreset` can be a one-load “rack” preset: notes, embedded PCM samples, channel data, child AU identities, and child AU states are all inside the outer processor state that Logic restores to the **same installed PrismRoll AU**.

This is demonstrated by static source inspection and Apple’s specified API contract. It was **not** runtime-tested in Logic here: no Mac build, AU instantiation, or Logic launch was performed. A third-party child AU can still reject an old ClassInfo state, refer to missing external samples, or change its state compatibility policy. If the child is not installed, PrismRoll’s asynchronous creation fails rather than silently turning it into a different instrument.

The current MIDI drag is intentionally a different, lossy product. `PluginProcessor.cpp:898-927` writes MIDI note tracks and explicitly reports “instruments and presets are not included”; slide and several expression properties are omitted. This explains a fresh Logic MIDI track using its default instrument such as Studio Grand. It is not evidence that instrument-plus-notes automation is impossible; it means that the current drag artifact is only a `.mid`.

## The correct AU preset export

For a hosted **AU** channel, export the ClassInfo that the child actually returns. Do not build a `data` field from `AudioPluginInstance::getStateInformation()` bytes by hand, and do not serialize a VST3 state block as though it were AU state.

1. Obtain the live child `AudioUnit` handle and its `AudioComponentDescription`. JUCE itself represents an AU identity as `AudioUnit:<category>/<type>,<subtype>,<manufacturer>` and resolves it through `AudioComponentFindNext`; see `juce_AudioUnitPluginFormatImpl.h:95-183` and `:514-545`.
2. Set `kAudioUnitProperty_PresentPreset` to a user `AUPreset` with `presetNumber < 0` and the requested name. Apple calls this out before fetching ClassInfo. [1]
3. Get `kAudioUnitProperty_ClassInfo` on global scope, element 0. Treat the returned `CFPropertyListRef` dictionary as the native payload.
4. Validate the dictionary before writing. The Core Audio header defines its standard keys as `version`, `type`, `subtype`, `manufacturer`, `data`, and `name`. [5] Require 32-bit numeric `type`, `subtype`, and `manufacturer` values to equal the live `AudioComponentDescription`; retain the native `data`, parameter fields, and file references unchanged. Do **not** convert the 4CC identity values to invented strings inside the plist.
5. Serialize that validated dictionary through Core Foundation’s property-list writer—XML v1 is the conservative `.aupreset` representation from Apple’s technical note, while JUCE’s inner host representation may be binary plist. Both are property-list serializations of the same ClassInfo object; do not alter nested `CFData` values.
6. Write `<preset>.aupreset` under `~/Library/Audio/Presets/<manufacturer name>/<AU name>/` (or the local/network equivalent). Apple specifies those locations and says the manufacturer and AU-name directories are how the preset is associated with its AU. [1]

The source identity for the outer PrismRoll component must be queried from the built AU or its live ClassInfo, not guessed into export code. The build metadata does set manufacturer `Prsm` and plug-in code `Prrl` in `CMakeLists.txt:54-65`; its default instrument type should still be taken from the actual `AudioComponentDescription`. Apple requires type, subtype, and manufacturer identifiers for an AU component, with the latter two exactly four characters for the published AU component declaration. [6]

A practical native helper can use the exact sequence above. Its output contract is: **success only if `AudioUnitSetProperty(PresentPreset)` succeeds, `AudioUnitGetProperty(ClassInfo)` returns a valid property-list dictionary, and the three identity fields match the instantiated child AU**. Otherwise report “this child does not expose a valid exportable AU ClassInfo” and retain the PrismRoll-only rack state instead of fabricating a preset.

## What restores where

An exported child `.aupreset` is targeted to that child component. When the same AU is installed and instantiated directly in Logic, Logic can restore it through the standard ClassInfo mechanism. It does **not** instruct Logic to create that child on a new arbitrary Software Instrument channel strip. The user must choose/load that AU, or PrismRoll must already be the outer plug-in that recreates its child internally.

For the desired near-FL workflow, the strongest one-click artifact is an **outer PrismRoll AU preset**. Logic loads PrismRoll; JUCE hands PrismRoll its state; PrismRoll recreates each hosted AU and applies its saved ClassInfo; PrismRoll’s own sequencer contains the notes. That avoids the “MIDI plus Studio Grand” path entirely.

A child-native `.aupreset` is still worthwhile as a companion artifact. It lets a user put the same instrument directly into Logic and load its native preset independently of PrismRoll. It is not a replacement for the outer rack preset because a child AU preset has no PrismRoll sequence/channel-routing semantics.

### AU to the same AU versus VST3 to AU

* **AU → same AU:** feasible and evidenced. JUCE reads/writes `kAudioUnitProperty_ClassInfo` for its AU host instance. Save the ClassInfo property list under the matching component identity, then apply it only to that same identity.
* **VST3 → same VST3 in PrismRoll:** feasible within PrismRoll’s existing generic child-state storage, provided that exact VST3 is installed. JUCE’s `AudioProcessor` contract only promises that a processor restores a block it created through its own `getStateInformation()`/`setStateInformation()` pair. [7]
* **VST3 → AU:** no generic portability promise. The SDK header has legacy preset keys named `vstdata` and `vstpreset`, but their presence is not a general VST3-to-AU conversion API and does not mean a Logic AU will understand another plug-in’s VST3 bytes. [5] A vendor may explicitly document cross-format conversion, or both formats may deliberately share a documented semantic preset format; those are product-specific exceptions that must be tested. Never label arbitrary VST3 bytes as AU ClassInfo or place them in a fabricated `.aupreset` `data` payload.

## Samples, Quick Sampler, and the no-`.cst` boundary

PrismRoll has an internally complete sample representation for its own playback, but it is narrower than Logic Quick Sampler. `Engine.h:20-50` stores PCM left/right data, sample rate, root key, source path, sample mode (`oneShot`/`gated`), `portamentoSeconds`, and `cutItself`; notes store the rack’s slide, portamento, pitch, pan, and modulation values (`Engine.h:26-33`). `PluginProcessor.cpp:723-732` currently loads the file as PCM, fixes the root to MIDI 60, and enables `cutItself` only when the filename contains `808`. The outer state embeds the PCM Base64 at `PluginProcessor.cpp:28-43` and `:837`.

Consequently, PrismRoll can deterministically automate its **own** sample root, one-shot/gated playback, portamento, cut-itself behavior, routing, and notes as part of the outer rack state. It currently does **not** represent sample start/end, loop points, reverse, fades, Quick Sampler Flex/Follow Tempo, or a Quick Sampler-specific cut mode. A transfer must not claim those fields were captured when they were not.

Logic Quick Sampler does offer native controls for sample import, root key, classic/one-shot/slice behavior, sample start/end, fades, reverse, Flex, and tempo following. [8] Its Sampler also exposes zones and supports loading `.exs` instruments, preserving compatible EXS24 zone/group playback, pitch, and velocity parameters. [9] Those documented features show that native sample-plus-note workflows are possible; they do **not** publish a public byte schema for generating Logic channel-strip `.cst` files or Quick Sampler’s private ClassInfo `data` field.

Therefore, **do not fabricate an opaque `.cst`**. A Logic-native Quick Sampler preset becomes exportable only after the actual installed Quick Sampler has loaded/configured the sample through its supported UI or a documented plug-in-specific API, and the actual AU ClassInfo has been captured and identity-validated as above. External sample locations must remain resolvable. The `file-references` preset key exists, but its contents are AU-defined, not a generic instruction to invent file references. [5]

## Feasible transfer payload

Use a versioned PrismRoll transfer bundle alongside native artifacts, rather than overloading `.mid`, `.aupreset`, or `.cst` with information they do not own:

```text
PrismRoll-transfer/
  manifest.json
  rack/PrismRoll.aupreset                 # optional, native outer AU ClassInfo
  child-au/row-01.aupreset                # only when row 01 is an AU
  samples/kick.wav                        # portable source asset when permitted
  notes.mid                               # optional conventional note-only view
```

`manifest.json` should carry stable, inspectable semantics:

```json
{
  "format": "prismroll-transfer",
  "schema": 1,
  "channels": [{
    "channelId": 101,
    "name": "Kick",
    "routing": { "gain": 0.8, "pan": 0.0, "outputPair": 0 },
    "notes": [{ "startBeats": 0, "lengthBeats": 0.25, "pitch": 60,
                "velocity": 0.8, "slide": false, "portamento": false,
                "finePitch": 0, "pan": 0, "modX": 0.5, "modY": 0 }],
    "instrument": {
      "kind": "au-class-info",
      "identity": { "type4cc": "aumu", "subtype4cc": "....", "manufacturer4cc": "...." },
      "presetFile": "child-au/row-01.aupreset",
      "classInfoSHA256": "..."
    },
    "sample": {
      "asset": "samples/kick.wav", "sha256": "...", "sourceSampleRate": 44100,
      "rootKey": 60, "prismRollMode": "oneShot", "cutItself": true,
      "portamentoSeconds": 0.1
    }
  }]
}
```

The textual 4CC values above are manifest metadata for human inspection; the actual child `.aupreset` must retain native numeric ClassInfo identity values. Include **either** `instrument` or `sample` for a channel unless the rack deliberately supports layering. Add future fields such as `startFrame`, `endFrame`, `loopStartFrame`, `loopEndFrame`, `reverse`, and Quick Sampler intent only when PrismRoll really captures and applies them. Mark any Logic Quick Sampler intent as an adapter/manual-application request, not as proof that a private Logic preset was generated.

The outer `PrismRoll.aupreset` is the automate-together deliverable. The manifest and companion child presets/sample assets make the transfer inspectable, testable, and usable outside the outer rack without claiming universal DAW preset portability.

## Native validation and acceptance test

Before enabling export, implement these checks in AU-only code on macOS:

1. Reject a child unless its format is AudioUnit and its current state parses as a Core Foundation property-list dictionary. Keep VST3 under a distinct `vst3-native` manifest kind.
2. Read the live `AudioComponentDescription`, require ClassInfo `type`/`subtype`/`manufacturer` equality, a supported ClassInfo version, and a bounded output size. Atomically write the resulting `.aupreset`.
3. Instantiate a fresh disposable copy of the **same** component identity, call `AudioUnitSetProperty(ClassInfo)` with the captured dictionary, and require `noErr`. Then prepare/render a short deterministic note or run the component’s own validation path. Byte-for-byte re-export equality is not required; successful native restore is the acceptance criterion.
4. On the target Mac/Logic version, test (a) child AU direct preset load, (b) outer PrismRoll preset load and child recreation, (c) missing child/sample behavior, and (d) a VST3 channel remaining VST3-only. Confirm that no failed lookup substitutes a default Logic instrument.
5. For samples, verify checksums and availability of the WAV before application. Test Quick Sampler only by loading its real native state; otherwise use the supported drag-to-Quick-Sampler workflow and apply the manifest’s semantic settings visibly.

No project source was edited and no builds were launched for this research.

**References**

[1]: https://developer.apple.com/library/archive/technotes/tn2157/_index.html "Audio Units how to correctly save and restore presets"
[2]: https://developer.apple.com/documentation/audiotoolbox/auaudiounit/fullstate "AUAudioUnit fullState"
[3]: https://github.com/juce-framework/JUCE/blob/29396c22c93392d6738e021b83196283d6e4d850/modules/juce_audio_processors_headless/format_types/juce_AudioUnitPluginFormatImpl.h "JUCE AU hosted instance implementation"
[4]: https://github.com/juce-framework/JUCE/blob/29396c22c93392d6738e021b83196283d6e4d850/modules/juce_audio_plugin_client/juce_audio_plugin_client_AU_1.mm "JUCE AU client state bridge"
[5]: https://github.com/phracker/MacOSX-SDKs/blob/master/MacOSX10.8.sdk/System/Library/Frameworks/AudioUnit.framework/Versions/A/Headers/AudioUnitProperties.h "Audio Unit preset dictionary keys"
[6]: https://developer.apple.com/library/archive/documentation/General/Conceptual/ExtensibilityPG/AudioUnit.html "Audio Unit component declaration"
[7]: https://docs.juce.com/master/classjuce_1_1AudioProcessor.html "JUCE AudioProcessor state callbacks"
[8]: https://support.apple.com/en-us/102041 "Edit and play single samples with Quick Sampler in Logic Pro"
[9]: https://support.apple.com/en-us/102060 "Create sampler instruments with Sampler in Logic Pro"
