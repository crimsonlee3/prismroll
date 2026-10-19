# Logic Instrument-and-Notes Transfer Architecture

## Decision

Build **two explicit transfer lanes**, and make an **on-demand macOS companion** the recommended exact-channel path:

1. **Portable MIDI drag** is the dependable no-helper route. PrismRoll continues to render a Standard MIDI File (SMF) and exposes that file through the existing external file drag. It transfers **notes only**; it must not be labelled as transferring an instrument, preset, samples, or a Logic track.
2. **Companion import** is the opt-in route for “create a new Logic instrument track with these notes and this known instrument state.” It is a version-profiled Accessibility (AX) workflow, not a host integration or a single standard drag payload.

Do **not** promise a pure-plugin one-drop operation that creates an arbitrary Logic AU, restores its preset, and inserts MIDI. Public documentation does not establish that contract for an SMF, `.aupreset`, Logic Library patch, or `.cst` dropped on a Logic track header.

## Lane 1 — portable MIDI export

PrismRoll writes a conventional `notes.mid` for every external drag. The file is the interoperability contract: tracks, note events, timing, and other SMF-supported MIDI data only. Logic documents Finder/All Files Browser MIDI drop/import behavior, and MASCHINE’s MIDI Dragger is a comparable documented notes-to-MIDI-file design. Neither establishes instrument-state transport in the MIDI file.

The drag UI should say **“Drag MIDI notes”** (or equivalent) and should explicitly show a warning badge when the current sound depends on nested plug-ins, internal samples, or non-portable state. This lane remains available even when no companion is installed.

## Lane 2 — native Logic preset assets, only after proof

Expose native assets as separate, accurately scoped exports; never attach them to the SMF and call the result one atomic channel:

- **Child AU `.aupreset`**: export only for a hosted Audio Unit whose live `ClassInfo` is a valid property-list dictionary and whose numeric type, subtype, and manufacturer match the intended AU. The exporter sets a negative `PresentPreset`, obtains the child `ClassInfo`, and writes that unmodified plist. This is a same-installed-AU preset artifact: it contains AU class-info state, not MIDI or a Logic track-creation instruction.
- **PrismRoll outer AU preset**: retain PrismRoll’s existing outer-state design for restoring its own notes, internal PCM/sample settings, and same-installed nested-AU state after PrismRoll itself is instantiated in Logic. It is the richest same-environment restoration path, but it is still not a documented external drag-to-track protocol.
- **Logic Library patch**: Logic documents that selecting a compatible Library patch applies the patch’s instrument plug-in and effects to the selected track. It does not document MIDI-region payload or an external Finder/plug-in drag that creates a track. Treat any `.patch` drop workflow as unproven until tested.
- **`.cst`**: do not generate or reverse-engineer it. Its schema and track-creating external-drag semantics are undocumented in the supplied evidence.

Offer a native drag affordance only if the acceptance matrix proves an exact asset, exact target, and exact result. Otherwise expose these files as **“Save preset for manual Logic load”**, not “drag to create channel.”

## Recommended companion design

Ship a separately launched, user-invoked **PrismRoll Logic Transfer Helper**. The plug-in prepares a versioned local transfer bundle; the user clicks **Send to Logic** in the helper (or invokes the helper from a clearly disclosed handoff), rather than relying on Finder drag semantics.

### Transfer bundle

Use a local, versioned bundle containing:

- `manifest.json`: schema version, opaque transfer token, creation time, source PrismRoll version, intended AU description (type/subtype/manufacturer), preset type, required sample identifiers/checksums, and explicit capabilities/limits.
- `notes.mid`: the portable MIDI rendition used for the destination MIDI region.
- optional `child-au.aupreset`: only the validated AU `ClassInfo` artifact described above.
- optional `prismroll-outer.aupreset`: PrismRoll’s native outer preset when restoring PrismRoll plus its nested state is the selected strategy.
- optional PCM files plus manifest checksums, only where PrismRoll owns the source audio and the user elected to include it.

The manifest must distinguish **required** from **best-effort** state. A VST3 state is never presented as convertible to AU. Missing files, an absent AU, an identity mismatch, an invalid plist, or a checksum failure is a hard stop before Logic is modified.

### Helper sequence

The helper runs only after the user grants macOS Accessibility permission and selects a supported Logic/macOS/UI-language profile.

1. Validate the complete bundle before contacting Logic. Resolve the exact installed AU by its numeric component identity; reject ambiguous, substituted, or missing plug-ins.
2. Bring Logic forward and create **one new software-instrument track**. Do not infer intent from, modify, or append MIDI to an existing track.
3. Assign a unique opaque token to the new track name and read it back through AX. If token proof fails, stop; the helper must not continue on a merely selected track.
4. Use the documented AU menu path, with profile-specific AX selectors, to choose the exact AU. Read back the visible target/instrument state where the UI exposes it.
5. Apply the selected state strategy:
   - For a direct same-AU path, load the validated matching `.aupreset` into that AU.
   - For a PrismRoll-rack path, instantiate PrismRoll and load its outer preset so PrismRoll restores its own notes, internal samples, and supported nested state.
6. Import `notes.mid` into the token-proven new track using the target Logic workflow. Then verify the expected region/notes destination through the available UI evidence.
7. Verify preset/sample state to the extent that the target control exposes reliable read-back. On any verification failure, stop and tell the user which stage failed; do not silently substitute a sound.
8. Maintain a transaction journal of attempted actions. Prefer a single Undo when Logic supports it, but do not make an undocumented host-wide undo grouping API a prerequisite. A failed import may leave only its own token-proven new track for explicit cleanup; it must never delete or rewrite an existing track. Report any partial result clearly.

This intentionally mirrors publicly demonstrated AX patterns—MIDI import, nested AU menu traversal, and preset selection—while treating selectors, destinations, and transaction behavior as Logic-version-dependent.

## Supported scope and explicit limits

**Same AU + preset.** This is the strongest automation target. A helper can automate it when the destination AU is installed, the numeric component identity matches, the `.aupreset` is valid `ClassInfo`, the target Logic build exposes a usable preset control, and AX read-back passes. That is feasible as a targeted, tested profile; it is not a generic cross-plug-in or cross-format promise.

**Quick Sampler.** Support it as a **bounded helper mapping**, not a fabricated preset format. After a sanctioned Quick Sampler configuration, capture its actual native AU state. The current PrismRoll sample state can represent PCM, root key, one-shot/gated behavior, portamento, cut-itself, and notes, but not Logic Quick Sampler start/end, loop, reverse, or Flex state. Therefore the helper may automate import and only those mappings that a target-build AX fixture can set and read back. It must reject or mark incomplete any request requiring the missing Quick Sampler controls. The documented Quick Sampler sample-import controls make this a credible target, but their AX exposure and exact behavior still require proof.

**VST3.** Preserve VST3 state only within PrismRoll for the same VST3. Do not attempt VST3-to-AU state conversion. Logic-facing arbitrary-instrument transfer requires an AU destination.

## Required real-Mac acceptance gates

These gates precede claims that automatic track creation works. Payload export, state validation and a non-mutating inspector can be implemented before the real-Logic fixture. Run them on the actual target macOS, Logic version, UI language, and a known third-party AU; record screenshots/AX dumps, exact asset hashes, and observed outcomes.

1. **Native-drop matrix:** From Finder and PrismRoll, test `.aupreset`, `.cst`, and Library-patch candidates on empty track-header space, blank and populated software-instrument tracks, and Library/Settings controls. For each, record acceptance, track creation, exact AU identity, preset/sample restoration, and MIDI placement. A complete pass is required before advertising any native preset drag.
2. **AX fixture:** Grant Accessibility permission to the helper, capture the Logic AX tree, then prove new-track creation, token read-back, nested AU selection, direct preset load, and MIDI landing on the token track.
3. **State failure fixture:** Test absent/mismatched AU, invalid preset, absent sample, checksum mismatch, and inaccessible control. Each must fail before an unverified or substituted sound is committed.
4. **Quick Sampler fixture:** Prove the allowed sample import/mapping controls and read-back individually. Do not expand the mapping list based on visual assumptions.
5. **Rollback fixture:** In a disposable project, verify cancellation/failure never changes an existing track. Measure the host Undo steps rather than claiming one-step atomicity without evidence; verify cleanup addresses only the token-proven new track.

Without Accessibility permission, Lane 2 companion automation is unavailable; users retain portable MIDI drag and manual preset loading. Native drag experiments themselves need a real Logic test but not AX permission unless automated observation is used.

## Implementation order

1. Keep the existing SMF external drag untouched and relabel/document it as notes-only.
2. Add AU-only `ClassInfo` export/import validation, identity matching, and clear unsupported-state errors.
3. Define the transfer-bundle schema and build a non-mutating inspector/dry-run report.
4. Build the helper against one pinned Logic/macOS/UI-language profile with explicit AX permission onboarding.
5. Implement the token-proven direct-AU plus SMF workflow, then its failure and safe-rollback tests.
6. Add the PrismRoll outer-preset route and, only after its dedicated fixture passes, bounded Quick Sampler mapping.
7. Advertise a native Logic drag lane only for matrix-proven cases; keep all other cases on the helper/manual path.

## Sources

- [Apple: Standard MIDI files in Logic Pro](https://support.apple.com/guide/logicpro/standard-midi-files-lgcpdf6a3851/mac)
- [Apple: Logic Library patches overview](https://support.apple.com/guide/logicpro/patches-overview-lgcp2bc4b02f/mac)
- [Apple: Create a plug-in track by drag and drop](https://support.apple.com/guide/logicpro/insert-a-plug-track-drag-drop-lgcp7641a0e8/mac)
- [Apple Technical Note TN2157: Audio Unit presets](https://developer.apple.com/library/archive/technotes/tn2157/_index.html)
- [Apple: `AUAudioUnit.fullState`](https://developer.apple.com/documentation/audiotoolbox/auaudiounit/fullstate)
- [Apple: Create tracks in Logic Pro](https://support.apple.com/guide/logicpro/create-tracks-lgcpff5da064/mac)
- [Apple: Work with Audio Units in Logic Pro](https://support.apple.com/guide/logicpro/work-with-audio-units-in-logic-pro-for-mac-lgcp22a0dab0/mac)
- [Apple: Accessibility action API](https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction)
- [Apple: Quick Sampler](https://support.apple.com/en-us/102041)
- [Native Instruments: MASCHINE MIDI Dragger](https://docs.native-instruments.com/online-guides/maschine-mk3-manual/en/working-with-patterns-and-clips)
- [JUCE pinned AU state implementation](https://github.com/juce-framework/JUCE/blob/29396c22c93392d6738e021b83196283d6e4d850/modules/juce_audio_processors_headless/format_types/juce_AudioUnitPluginFormatImpl.h)
- [logic-automator public AX implementation](https://github.com/gzinck/logic-automator/blob/main/logic.py)
- [Blue Cat PatchWork documentation](https://www.bluecataudio.com/Doc/Product_PatchWork/)

## Prototype work started

The complete-channel bundle exporter is being coded as a separate native module. It recognizes sample versus installed AU versus VST3 sources, carries exact notes and sampler settings alongside standard MIDI, and validates native AU state before offering an AU preset. This implements the information needed by a future Logic receiver; it does not claim that Logic already consumes that bundle or that an ordinary MIDI drag automatically creates the correct instrument.
