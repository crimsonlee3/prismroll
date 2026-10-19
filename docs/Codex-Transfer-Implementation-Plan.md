# Codex Transfer Implementation Plan

## Purpose and non-negotiable outcome

This is the **complete implementation handoff** for the PrismRoll-to-Logic transfer work. A Codex implementer should be able to begin from this document and the paths named below without being given additional context.

**Product objective:** one explicit, user-initiated transfer should create a **new, token-proven Logic track with the intended sound and an imported Logic MIDI region**, rather than importing notes onto Logic's default instrument (for example, Studio Grand). The first production target is **sample → Quick Sampler + MIDI**. The full scope also includes **same-AU third-party instrument + native preset + MIDI**, and a **same-format VST3 fallback inside a new PrismRoll instance**. It does **not** include generic VST3-to-AU conversion.

This plan is deliberately strict about evidence. A bundle that contains metadata is not evidence that Logic created a track. A compiled helper is not evidence that a Logic profile works. A valid `.aupreset` is not a documented Logic track-creation payload.

## Scope guardrails

- This is an implementation task. Modify source, tests, CMake registrations, packaging and documentation as needed in small reviewed commits; preserve existing behavior and validate each milestone.
- Reuse existing source/test entrypoints where appropriate. Add focused native modules/test targets when required and keep build-system changes explicit and tested.
- Build and test in the available environment. Use a Mac for Swift/AU/PKG checks and an authorized real Logic session for host fixtures. Do not claim Mac/Logic verification from Linux-only tests.
- The runtime helper stays local and user-invoked: no server, watcher, daemon, hidden automation, global event tap, blind keystrokes or unverified coordinate clicking. Development research/build tools are allowed within the current session authorization.
- Every action that can mutate Logic must begin from an explicit in-app user action. Accessibility is requested only after that action, with a clear explanation. The local helper must remain useful for validation when permission is denied.
- Preserve the existing **FL-style visual language, shortcuts, original assets, and Mac/Logic focus**. Transfer UI is an additive export/handoff surface; it must not redesign the piano roll, replace original artwork, or regress existing keyboard behavior.

## P0 prerequisite — real FL gesture hard gate

**Do not begin or advertise transfer UX work as a substitute for these defects.** The newly reported FL direction overrides any stale Acustica-related context: **do not introduce Acustica content, assets, terminology, or speculative fixes.** Read `Codex-Blocking-Tool-Bugs.md`; implement and test the tool fixes alongside the transfer work.

Before transfer milestones can be presented as release-ready, exercise the actual `PianoRoll` mouse/focus lifecycle—`mouseDown`, `mouseDrag`, `mouseUp`, `paint`, cursor update, focus loss, and leave/re-enter—not only toolbar icons, menu state, or rendering/unit tests. A real-gesture fixture must prove:

- Paint **creates notes**; it must not slice instead.
- Slice **splits existing notes** and draws the FL-style cut-line preview; it must not draw notes.
- The active tool cursor survives leaving and returning to the roll and focus changes; it must not silently revert to the ordinary pointer.
- Mute/on-off works on real notes; audition/playback-tool behavior is verified by actual interaction and audible/result state.
- Zoom is not accepted as evidence of tool correctness merely because it is partly working, and selection-grabber success does not waive the failures above.

No icons-only acceptance and no speculative “claim/fix” language is acceptable. Record the input gesture, visible preview, resulting note/mute state, cursor state, and expected/observed playback for each case. This is a **P0 release hard gate before transfer claims** and includes actual tool implementation, not documentation alone.

## Truthful current status

The supplied source is `0.1.6` development. All 18 Linux native suites passed; the separate universal Mac 0.1.6 helper passed compilation/self-tests and C++ fixture validation. The ZIP includes the last fully validated 0.1.5 AU/PKG baseline and the compiled calibration helper in separate directories. The full 0.1.6 AU/PKG and automatic Logic receiver are unverified. `Codex-Current-State.md` and its evidence are authoritative.

| Area | Present implementation | What it is **not** |
|---|---|---|
| Portable MIDI drag | `PrismProcessor::createMidiDragFile` and `createMidiDragFileForChannels` in `Source/PluginProcessor.cpp`; editor drag begins in `Source/PluginEditor.cpp`. It writes ordinary SMF notes, with named tracks for multi-row export. | It does not carry AU identity, AU state, samples, a Logic track recipe, or a promise to avoid the default Logic instrument. |
| Quick Sampler payload | `Source/transfer/QuickSamplerTransfer.cpp` copies in-memory PCM to `sample.wav`, writes one-track format-0 `notes.mid`, hashes both, preserves trailing pattern duration, and rejects unsafe/tampered inputs. | It does not mutate Logic. It currently intentionally marks exact transfer unavailable because gain/pan calibration is required and flags unsupported source semantics. |
| Quick Sampler helper | `MacHelper/Sources/BundleSecurity.swift`, `MIDIParser.swift`, and `TransferPayload.swift` validate the v1 bundle. `LogicInspector.swift` captures a bounded **read-only** AX tree only. `main.swift` disables Create Quick Sampler track. | It contains no real AX mutation adapter. `CalibrationOnlyLogicAdapter` always returns `requiresCalibration`; no track, sample, preset, region, save, delete, or Automation action is performed. |
| Transaction safety model | `MacHelper/Sources/TransferTransaction.swift` has a staged journal and requires a minted token before later mutation. The protocol deliberately exposes no delete/overwrite operation. | Its only shipping adapter is non-mutating. `SelfTests.swift` exercises a fake adapter, not Logic. |
| Generic channel bundle | `Source/transfer/ChannelTransfer.cpp` identifies sample/AU/VST3 sources, writes `notes.mid`, `native-notes.json`, `childState.bin`, and attempts AU plist validation for `child-au.aupreset`. | It is a metadata/prototype exporter. The Swift helper cannot load this schema, no receiver consumes it, no Logic track is created, and its sample path is only an absolute reference—not a copied/hash-verified portable asset. |
| Native AU preset | For a hosted AU, `writeValidatedAuPreset` parses a candidate plist and verifies its numeric `type`, `subtype`, and `manufacturer` against the parsed `PluginDescription` identity before writing XML plist output. | It does not itself set a negative `PresentPreset`, does not obtain the live child `AudioUnit`/`AudioComponentDescription`, and does not prove the emitted preset loads in Logic. `childState.bin` is not a substitute `.aupreset`. |
| VST3 state | Generic bundle marks VST3 state `same-vst3-only` and does not emit an AU preset. | There is no VST3-to-AU converter, and no implemented PrismRoll outer-preset/Logic fallback path. |
| Native Finder/plug-in drag | No track-creation feature is implemented. | Do not claim that `.aupreset`, `.patch`, or `.cst` can create an arbitrary Logic track or add a MIDI region. Their external-drag semantics remain unproven. |

> **Release-language rule:** say “validated export,” “manual preset load,” or “calibration build” until the exact target Logic fixture passes. Say “creates a Logic track” only for a profile that has passed the real host acceptance gates below.

## Transfer contract and hard boundaries

### What must produce the correct Logic sound

1. **Sample source (priority):** create one new software-instrument track with Quick Sampler, import the copied PCM using the profile-proven original/import mode, apply only individually proven sample mappings, apply proven channel mix/routing, then import the single-track MIDI onto that token track.
2. **Third-party AU source:** create one new software-instrument track, select the **exact numeric AU identity**, load the native same-AU `.aupreset`, apply proven channel mix/routing, then import the single-track MIDI onto that token track.
3. **VST3 source:** never select a superficially similar AU or attempt a state conversion. Create a new Logic track containing PrismRoll and restore the exact same VST3 only **inside PrismRoll** from an outer PrismRoll state artifact. See [VST3 fallback and multi-channel policy](#vst3-fallback-and-multi-channel-policy).

All three routes must produce a receipt stating the source, destination, exact state strategy, token, note count, warnings, and verification results. A missing component, state mismatch, missing sample, unsupported source field, inaccessible AX control, or failed read-back is a **hard stop**, not an approximation.

### Native state boundaries

| Source state | Permitted destination | Required artifact / proof | Forbidden shortcut |
|---|---|---|---|
| Hosted AU state | The **same installed AU** with the same numeric `AudioComponentDescription` identity | Actual child AU `ClassInfo` property-list dictionary; numeric `type`, `subtype`, and `manufacturer` equality; native set/load succeeds in the target fixture | Rewrapping arbitrary JUCE bytes as `.aupreset`; selecting by display name only |
| PrismRoll outer state | The same installed PrismRoll AU | A real outer PrismRoll `ClassInfo` artifact captured/validated from the actual built AU; child AUs/VST3s must still be installed | Guessing PrismRoll 4CCs or fabricating an outer ClassInfo dictionary from raw processor state |
| VST3 state | The exact VST3 hosted inside PrismRoll | PrismRoll's own state restore and a real VST3 availability test | VST3 bytes in an AU `.aupreset`, VST3→AU conversion, or substitution with a similarly named AU |
| Quick Sampler state | The installed Quick Sampler on one tested Logic profile | Helper imports real copied PCM through real Quick Sampler UI, applies/read-backs only exposed controls; optional native state capture only after this | Inventing Quick Sampler `ClassInfo`, `.cst`, `.patch`, loop, Flex, reverse, or file-reference schema |
| `.cst` / Logic patch | Manual Logic load only unless a later matrix proves more | An asset created/saved by Logic and a profile-specific observed result | Generating/reverse-engineering `.cst`/`.patch` or calling them a portable track recipe |

**Important:** `childState.bin` is opaque diagnostic/state-carrier data. It must never be renamed to `.aupreset` or placed into an invented plist `data` field. An AU preset is native only when it is a valid native ClassInfo plist for the exact same numeric component.

## Codex handoff package: read order and files to include

When creating the source ZIP for Codex, include this document and the following source-of-truth files. Exclude build directories, `native_deps`, `.git`, temporary transfer bundles, local Diagnostics, installed apps, credentials, and unverified package artifacts. The source tree stays clean; the complete ZIP separately includes the verified baseline PKG, calibration helper and optional Git bundle, with explicit versions, checksums and limits.

1. `docs/Codex-Transfer-Implementation-Plan.md` — this implementation contract.
2. `docs/Logic-Instrument-and-Notes-Transfer-Architecture.md` — governing architecture.
3. `docs/Quick-Sampler-Bridge-0.1.6.md` — current non-mutating Quick Sampler milestone.
4. `docs/transfer-research/au-state.md`, `logic-bridge.md`, and `native-drag.md` — evidence boundaries; do not weaken them.
5. `Source/transfer/ChannelTransfer.h` and `.cpp` — generic bundle/export prototype.
6. `Source/transfer/QuickSamplerTransfer.h` and `.cpp` — strict sample-first payload.
7. `Source/QuickSamplerHandoff.cpp`, `Source/MacQuickSamplerHandoff.mm`, `Source/MacPluginCatalog.mm` — user-triggered handoff and existing macOS AudioUnit entrypoint.
8. `Source/PluginProcessor.h`, `Source/PluginProcessor.cpp`, `Source/PluginEditor.cpp`, `Source/engine/Engine.h` — processor state, MIDI drag, routing, and UI entrypoints.
9. All `MacHelper/Sources/*.swift`, `MacHelper/Info.plist`, `MacHelper/README.md`, `scripts/build-helper.sh`, and `scripts/build-pkg.sh` — helper contract/packaging only; do not treat packaging scripts as host validation.
10. `Tests/QuickSamplerTransferTests.cpp`, `Tests/ChannelTransferTests.cpp`, `Tests/QuickSamplerHandoffTests.cpp`, existing routing tests, and currently registered test configuration.

### Codex kickoff rules

- Start by preserving current v1 Quick Sampler validation and all existing tests.
- Make a schema version bump rather than silently changing v1 behavior. Keep v1 readable as a **validation-only/calibration** payload until it is retired by an explicit compatibility decision.
- Add meaningful tests to existing or new test targets, register them in CMake/CI, and run the supported suites; no separate approval is needed for routine build/test edits.
- Do not widen the helper's filesystem authority. It receives only user-opened/user-dropped local bundles, stages per-run data only where required, and never scans the disk.
- Do not add cloud APIs, browser calls, network transport, logging uploads, or automatic diagnostics submission.

## Exact implementation entrypoints

| Need | Current file / symbol | Required implementation direction |
|---|---|---|
| Prepare copied sample + notes | `Source/transfer/QuickSamplerTransfer.cpp`: `buildPlan`, `manifestJson`, `writeQuickSamplerTransferBundle`, `validateManifestAndAssets` | Retain copied PCM, fixed names, hashes, format-0 one-track SMF, end-of-track pattern length, and strict rejection. Introduce a versioned v2 only for newly required route/mix/profile fields. |
| Quick Sampler send UX | `Source/QuickSamplerHandoff.cpp`: `prepareQuickSamplerTransfer`, `sendSampleToLogicHelper` | Keep it explicitly user initiated. Update status only after a verified helper receipt; never imply that opening the helper created a track. |
| Helper launch | `Source/MacQuickSamplerHandoff.mm`: `launchQuickSamplerTransferHelper` | Keep `NSWorkspace` launch of a local manifest only. Do not add a listener, watcher, or automatic follow-up. |
| Quick Sampler payload decoding | `MacHelper/Sources/TransferPayload.swift` and `BundleSecurity.swift` | Add separate Codable v2 payload/validated-plan types or a format dispatcher. Preserve v1's strict fixed-assets validation. Never give a bundle a target track selector or arbitrary command field. |
| Helper UX | `MacHelper/Sources/main.swift`: disabled Create button, `checkTransfer`, `requestAccessibility`, `inspectLogic` | Add an enabled **only-after-preflight** “Create new [target] track” action. It must be a second explicit user click, not an app-open side effect. UI must distinguish “validated,” “profile approved,” “created/verified,” “partial,” and “stopped.” |
| Safe transaction boundary | `MacHelper/Sources/TransferTransaction.swift`: `LogicTransactionAdapter`, `TransferTransaction.run` | Generalize sample-only stage names into a target plan while preserving order: preflight → create one new token track → prove token → configure target → route/mix → import MIDI → verify → receipt. Do not add delete/overwrite. |
| AX profile capture | `MacHelper/Sources/LogicInspector.swift` | Retain bounded read-only capture. Add a serialized, reviewed profile artifact only after a real capture; actual mutation code must consume immutable selectors/actions from that profile and reject all other Logic/macOS/language tuples. |
| Generic channel export | `Source/transfer/ChannelTransfer.h` / `.cpp`: `writeChannelTransferBundle`, `writeValidatedAuPreset` | Replace prototype-only/absolute-reference limitations with a versioned typed plan, copied/hashes assets when portability is claimed, exact numeric AU identity, artifact hashes, and explicit route/mix semantics. Do not pretend it is a Logic receiver until the helper consumes it. |
| Snapshot + child state source | `Source/PluginProcessor.cpp`: `createChannelTransferBundle` | Take a consistent document/child snapshot, expose source kind and selected-row/all-row request explicitly, and report exactness blockers. It currently calls only `child->getStateInformation()`; native AU preset capture needs additional live-AU proof. |
| Existing native AU catalog | `Source/MacPluginCatalog.mm`: `getInstalledAUInstruments` | Reuse/extend this **existing compiled macOS entrypoint** to expose numeric `AudioComponentDescription` data (type/subtype/manufacturer/version) rather than trusting a name or an XML string. Any new live child `AudioUnit` bridge requires explicit design review. |
| Portable drag fallback | `Source/PluginProcessor.cpp`: `exportMidi`, `createMidiDragFile`, `createMidiDragFileForChannels`; `Source/PluginEditor.cpp`: `startExternalMidiDrag`, `showMidiDragMenu` | Keep existing notes-only labeling. Multi-row drag remains a portable MIDI fallback, not the exact sound-transfer lane. Clearly show when state is non-portable/lossy. |
| New PrismRoll outer fallback | `Source/PluginProcessor.cpp`: state serialization near `getStateInformation`/`setStateInformation`; `Source/engine/Engine.h`: `Document`/`PlaybackSnapshot`; scheduler use in `processBlock` | Add a persisted, explicit native-sequencer mode and a safe state-copy export only after outer AU ClassInfo capture is real. Do not fabricate a PrismRoll `.aupreset` from processor bytes. |
| Actual live/host MIDI routing | `Source/PluginProcessor.cpp` around the source-MIDI receiver routing and `scheduler.process` | Current host MIDI is routed to the selected row; it does not yet provide a verified immutable per-source-row host-MIDI map for an all-row outer-rack import. Implement/test this before any one-rack multi-channel claim. |
| Source tests | `Tests/QuickSamplerTransferTests.cpp`, `Tests/ChannelTransferTests.cpp`, `Tests/QuickSamplerHandoffTests.cpp`; `MacHelper/Sources/SelfTests.swift` | Extend these existing test surfaces for new schemas, blockers, state identity, native-sequencer-off persistence, multiple tokens, and failure/no-delete behavior. They cannot replace real Logic tests. |

## Required v2 plan model

Use a versioned **immutable transfer plan**. It must describe state; it must not contain UI selectors, a destination track index/name, AppleScript, shell commands, or arbitrary paths. The helper derives its AX actions only from the reviewed local profile.

### Common fields

Every v2 item needs at least:

```text
format, schemaVersion, transferId (cryptographic random UUID), createdUtc,
sourcePrismRollVersion, requestedStrategy, channel(s), notes asset + SHA-256,
pattern length/ticks, exactness blockers, warnings, artifact hashes,
profile requirements, and receipt schema version
```

Every source channel needs an explicit state-copy record:

```text
channelMix: {
  prismRollGain: <raw source value>,
  prismRollPan: <raw source value>,
  prismRollPanLaw: "prismroll-linear-pan-v1",
  prismRollOutputPair: <zero-based source pair>,
  muted: <bool>, solo: <bool>
}
```

This is source metadata, not automatic proof of equivalent Logic controls. The receiver must copy **baseline gain, pan, and output-pair intent only onto the newly created token track**, and only through mappings whose profile fixture has demonstrated set-and-read-back correctness. It must never alter routing/mix on an existing selected track.

- For default `gain=0.8`, `pan=0`, and `outputPair=0`, the fixture must still establish what “same level/pan/output” means in Logic; no hidden normalization is allowed.
- For `outputPair > 0`, stop unless the profile specifically proves the corresponding Logic output destination is available and read-back matches. PrismRoll rack output pairs and a Logic device/channel-strip output are not assumed equivalent merely because their numbers look similar.
- Muted/solo source state must be either represented by an expressly verified target behavior or blocked. Do not create an apparently correct but silent/soloed target by accident.

### Quick Sampler v2

Keep v1 intact. A v2 sample request may add `channelMix`, any newly captured source semantic field, and a per-field status requirement. It must still contain copied PCM and exact hashes. It must not claim Quick Sampler start/end, loop, reverse, Flex, Follow Tempo, slice behavior, fades, private file references, or a Quick Sampler preset unless PrismRoll actually captured it and the target profile demonstrates it.

Initial exact mapping target is intentionally small:

- copied PCM, unnormalized;
- tested **Original** import behavior;
- root key only after AX set/read-back;
- only the specifically profiled one-shot/classic behavior;
- gain/pan/output only after their individual target controls are calibrated and read back;
- one one-track SMF landing on the token track at the verified playhead semantics.

`gatedPlaybackMode`, `cutItself`, portamento, native slide, note expression, non-proven nondefault root, unproven mix/routing, and unsupported Quick Sampler controls remain blockers. Do not downgrade a blocker to a warning merely to enable automation.

### Direct third-party AU v2

The direct-AU item must include, in addition to source mix/notes:

```text
source.kind = "au-class-info"
component = { typeUInt32, subtypeUInt32, manufacturerUInt32, version? }
childAUPreset = { path: "child-au.aupreset", sha256, classInfoSHA256 }
presetKind = "native-au-class-info"
```

The 4CC text can be duplicated for display only. The acceptance comparison is the **numeric identity in the native ClassInfo dictionary** and the discovered installed component. The helper must resolve exactly one installed component with that identity; zero or more than one candidate stops the run. It must verify the artifact hash, parse it as plist, and reject any mismatch before opening/modifying Logic.

The helper then creates a new token-tagged track, selects that exact component, loads the native preset through the fixture-proven Logic plug-in settings route, reads back the instrument and preset/state fingerprint, applies proven mix/routing only to that token track, and imports the MIDI. Vendor-private preset browsers are out of scope unless a vendor-specific adapter/profile is separately approved.

### Outer PrismRoll state v2

Do not announce or emit `prismroll-outer.aupreset` until a Mac implementation captures the outer AU's real ClassInfo from the actual built PrismRoll AU and validates its numeric identity. `PrismProcessor::getStateInformation()` is useful input to PrismRoll's own restoration, but by itself is **not** a license to synthesize a native outer `.aupreset`.

Once proven, an outer route may contain all PrismRoll rack state—including exact VST3 state—as a state artifact for the same installed PrismRoll AU. The bundle must state whether MIDI will be represented by a Logic region or run by PrismRoll's native sequencer. It must never do both without the explicit duplication control below.

## VST3 fallback and multi-channel policy

### Single VST3 channel

1. Detect `source.kind == vst3` in `writeChannelTransferBundle`.
2. Preserve the exact VST3 identifier/state only as PrismRoll-owned state. Do not emit an AU preset, AU identity, or a “convertible” flag.
3. If the exact VST3 is installed, use a **new Logic software-instrument token track containing PrismRoll**, not a substitute AU. Restore the validated outer PrismRoll state. If the VST3 is absent or its state rejects restore, stop and report the component/state failure.
4. To meet the user-facing requirement that Logic itself show the notes, generate/import a one-track MIDI region only after the PrismRoll route's native sequencer is disabled and host-MIDI input is proven to drive the intended hosted child.

### Mandatory no-double-play control

A new persisted state field is required, for example `nativeSequencerEnabled` (or an equivalently unambiguous mode enum), on the PrismRoll document/outer-state path. It must be serialized, restored, included in the snapshot, and enforced before `scheduler.process(...)` emits pattern events in the audio AU. It must be visible in the transfer receipt.

- **Logic-region route:** `nativeSequencerEnabled = false`; source notes appear once in Logic as the imported region and drive PrismRoll via host MIDI. This is the required setting for every outer-PrismRoll fallback that imports `notes.mid`.
- **Sound-only emergency/manual route:** `nativeSequencerEnabled = true`; PrismRoll may play its internal pattern, but the receipt and UI must say **no verified Logic MIDI region was created**. This is not a substitute for the one-gesture target.
- Add automated persistence/routing tests proving that the flag prevents internal scheduled note events while external MIDI still reaches the intended child. Add a real Logic offline bounce proving the enabled/disabled variants differ exactly as expected and the region route does not double notes.

### All selected / multi-channel transfer

Do not import a multi-track SMF into an assumed single target track. Logic's placement behavior is version-dependent, and the current source-MIDI receiver routing directs incoming notes to the selected row rather than providing a proven persistent row map.

**Safe first release:** one explicit parent transfer creates **one new tokenized Logic track per source row**. Each child transaction has its own UUID/token, its own single-track MIDI, direct Quick Sampler/direct AU/outer-PrismRoll strategy, source mix/routing request, verification, and receipt. A parent receipt can report partial completion, but a failure must not delete or rewrite an existing track or a previously verified token track.

A single outer PrismRoll track carrying several source rows is deferred until all of the following exist and pass:

1. a persisted, immutable external-MIDI row mapping (not UI selection state);
2. deterministic per-row MIDI-channel/track mapping encoded in the transfer plan;
3. a one-region-or-proven-region-set Logic import strategy that preserves every row's notes;
4. `nativeSequencerEnabled = false` for all internally sequenced rows receiving the imported data;
5. real-host offline bounces showing no missing, doubled, or cross-routed notes and all intended output pairs.

Portable `createMidiDragFileForChannels` remains the all-row **notes-only** fallback. Label it as such.

## Implementation stages and acceptance gates

### Stage 0 — freeze truth and preserve existing behavior

**Implement:** no mutation behavior changes. Add/keep tests that establish the current v1 Quick Sampler bundle, generic channel bundle warnings, and notes-only drag behavior.

**Acceptance:**

- Existing `QuickSamplerTransferTests.cpp`, `ChannelTransferTests.cpp`, `QuickSamplerHandoffTests.cpp`, and helper `--self-test` remain green on their supported platforms.
- v1 validation accepts only fixed copied assets and rejects hash, path, symlink, WAV, MIDI, and malformed-manifest tampering as it does now.
- Product copy says “notes only” for drag and “validation/calibration” for current helper.
- Record the tested baseline and required build/test changes; subsequent stages must implement, build and package the actual functionality.

### Stage 1 — typed v2 plans and local preflight

**Implement:** versioned plan dispatcher and strict typed contracts for sample, direct AU, and outer-PrismRoll/VST3 intent. Retain v1 validation; do not overload it. Extend existing tests/self-tests for v2 integrity, mix/routing metadata, exactness blockers, per-row parent/child tokens, and invalid format combinations.

**Acceptance:**

- Every local asset used for an automatic route is inside the user-selected bundle or explicitly staged as a copied, hash-verified run asset; no portable claim rests on `audioReferencePath`.
- A source VST3 cannot produce `child-au.aupreset` and cannot enter a direct-AU plan.
- An opaque `childState.bin` cannot satisfy a native preset field.
- Sample plans preserve PCM exactly and do not normalize it.
- All unsupported source semantics prevent automatic exact transfer before AX is contacted.

### Stage 2 — real native state extraction, still no Logic mutation

**Implement on a real Mac only:** use the existing macOS Objective-C++ area (`MacPluginCatalog.mm` or approved existing platform source) to obtain numeric installed AU descriptions and establish a reviewed live-child AU ClassInfo capture path. Set a negative user `PresentPreset`, fetch `ClassInfo`, validate native plist/type/subtype/manufacturer, write atomically, and test restoring it to a fresh instance of the exact same AU. Separately establish the real outer PrismRoll ClassInfo capture path before any outer `.aupreset` export.

**Acceptance:**

- A known third-party AU preset is captured as a plist, has unmodified native nested data, and passes exact numeric identity checks.
- A fresh instance of the same component accepts the ClassInfo and renders/validates successfully; byte-for-byte re-export equality is not required.
- Invalid plist, non-AU state, wrong identity, unavailable component, or failed state restore produces no `.aupreset` and a clear blocker.
- No claim about Logic track creation is made yet.

### Stage 3 — real Logic AX fixture and profile approval

**Implement:** keep `LogicInspector` read-only capture. On a physical target Mac, capture and review an immutable profile keyed by **Logic version, macOS version, UI language, helper version, display/AX characteristics as needed**. Add an AX adapter only for this profile, with bounded waits and read-back after every action. Do not use coordinates or unbounded retry.

**Required fixture evidence (store locally with consent; do not upload):**

- Logic and macOS version; helper/app build identity; UI language; screen/display context if selectors depend on it;
- AX capture before/during relevant dialogs, with roles/titles/identifiers/actions for New Tracks, instrument selection, plug-in Settings/preset load, Quick Sampler import, channel strip mix/output, MIDI import, track header/region verification;
- screenshots at each destructive boundary; exact test bundle hashes and known test instrument/preset/sample identity;
- a disposable Logic project containing recognizable pre-existing tracks so no-existing-track-change tests are meaningful.

**Acceptance:** profile discovery proves the controls and read-back endpoints exist before any production adapter enables mutation. A profile mismatch, an unexpected dialog, missing Accessibility grant, playback/recording state, multiple/ambiguous Logic windows, focus loss, or missing action is an immediate pre-create stop.

### Stage 4 — sample-first Quick Sampler transaction

**Implement:** a real profile-gated adapter for the existing transaction model. Generalize stage names as needed without weakening ordering. The user explicitly presses Create. Preflight validates the bundle and fixture first; then it creates one fresh track, assigns/reads back the random token, selects Quick Sampler, imports the verified copied PCM using the proven method, applies only proven root/mode/mix/route values, imports `notes.mid`, verifies the new Logic region, and returns a receipt.

**Acceptance on the exact fixture:**

1. The helper requested Accessibility only from an explicit user click.
2. One and only one new software-instrument track is created.
3. A 128-bit opaque token is appended to the new track name and is re-enumerated/read back before every later mutation. The token was absent before Create.
4. Quick Sampler—not Studio Grand or any default—is visibly selected and the exact copied sample identity is read back to the extent exposed.
5. Root/mode/gain/pan/output are applied only where the fixture can set and read the intended value. Unexposed fields stop, not approximate.
6. The validated format-0 SMF lands as a region on the token track at the fixture-proven playhead/destination. Its note count and duration/trailing silence match the bundle.
7. A bounce/recorded audible comparison demonstrates the expected source sample, timing, pitch/root, and level/pan for the supported subset.
8. Inject failures at each stage: bad hash, missing sample, failed selector, token mismatch, user cancel, MIDI import error. Existing tracks must remain untouched; no cleanup code may delete an existing track. Leave a token-tagged partial new track for user inspection and report it.

### Stage 5 — third-party same-AU + native preset + MIDI

**Implement:** support one known third-party AU test fixture first. Require numeric component identity, validated native `.aupreset`, exact installed component, and a profile-proven native settings/preset loading route. Treat a vendor's private browser as unsupported unless it receives a dedicated adapter/fixture.

**Acceptance:**

- The helper rejects missing/ambiguous/wrong numeric identity before Create.
- It creates a token track, selects exactly that AU, loads exactly the validated preset, and reads back a visible name or approved state fingerprint.
- The imported MIDI region is on the same token track and a real Logic offline bounce proves the expected preset sound—not a default substitution.
- Wrong `.aupreset`, mismatched numeric identity, vendor dialog, unavailable preset control, absent AU, or failed read-back stops without modifying an existing track.

### Stage 6 — outer PrismRoll/VST3 and all-row safe fallback

**Implement:** only after Stage 2 proves real outer state capture. Add the persisted native-sequencer mode, single-row outer-PrismRoll VST3 fallback, and parent/child batch orchestration. Retain same-VST3-only semantics. Do not introduce VST3-to-AU conversion.

**Acceptance:**

- A VST3 source opens only inside the same installed VST3 hosted by a new PrismRoll target. Missing/rejected VST3 state is a stop.
- For a route with imported Logic notes, `nativeSequencerEnabled=false` survives outer-state restore and prevents duplicate internal events.
- Offline bounces in Logic compare: direct PrismRoll fallback with Logic MIDI region; intentionally enabled internal sequence control; and source reference. The Logic-region route has no doubled onsets, no missing notes, and no unexpected default instrument.
- Batch mode gives each row a separate token and receipt. A later row's failure does not touch earlier verified tracks or existing tracks.
- One-rack/multi-row mode remains disabled until the deferred multi-channel criteria are independently passed.

### Stage 7 — native-drag matrix and release wording

Run the real-Mac matrix before adding any direct-drag claim. Test each **existing, real** candidate asset (`.aupreset`, `.cst`, Logic Library patch) from both Finder and PrismRoll where possible against: empty track-header space, blank software-instrument track, populated software-instrument track, Library controls, and Settings controls. Record acceptance, whether a track is created, exact instrument identity, restored preset/sample state, MIDI placement, and behavior after retry/failure.

**Acceptance:** only a fully documented pass for an exact asset/target/result may expose a narrowly named native-drag affordance. Do not generate `.cst`/`.patch`, do not invent schemas, and do not advertise a generic external `.aupreset` track-header drop if the matrix has not proved it. Otherwise expose native artifacts as **Save preset for manual Logic load** and retain the helper for automated track creation.

## Transaction safety contract

The adapter must retain the current safety invariant from `TransferTransaction.swift`:

1. Validate the immutable selected bundle and all hashes before contacting Logic.
2. Confirm the exact approved profile and a safe Logic state; enumerate existing headers only for comparison.
3. Mint a cryptographically random token; never derive it from channel name.
4. Create exactly one new target track per child transaction.
5. Rename/find/read back the newly created token track. If proof fails, stop; never use selected, last, indexed, similar-name, or pre-existing tracks as fallback.
6. Before every configuration, route/mix, and MIDI operation, re-prove token association.
7. Verify exact target state and region outcome; issue a durable local receipt/journal.
8. On cancel/failure, report token/stage/observed state. **Never automatically delete, overwrite, save, close, or modify an existing Logic track/project.**

Measure observed Logic Undo behavior in the disposable fixture and report it accurately. Do not invent a host-wide undo-grouping API or market the workflow as a one-Undo transaction without recorded evidence.

## Known code gaps to close

1. **No production AX adapter:** `CalibrationOnlyLogicAdapter` is the only shipping adapter and intentionally throws for every mutation. There is no AX create-track, token rename/proof, Quick Sampler load, AU select/preset load, routing, MIDI import, or verification implementation.
2. **Quick Sampler UI is intentionally disabled:** `main.swift` has a disabled Create button. `TransferPreflightReport` is hard-coded to a new Quick Sampler plan and says the build is read-only.
3. **Generic bundle has no receiver:** the helper decodes only `prismroll-quick-sampler-transfer` v1; it cannot validate or execute `prismroll-channel-transfer` bundles.
4. **Generic sample artifact is not portable:** `ChannelTransfer.cpp` stores `audioReferencePath` as an absolute external path rather than copying/hash-verifying the audio inside the generic bundle.
5. **AU extraction is incomplete for a production native preset claim:** current code writes from `AudioPluginInstance::getStateInformation()` and parsed plugin identifier; it lacks live `AudioUnit` access, negative `PresentPreset` setup, live component query, fresh component restore test, and real Logic load proof.
6. **Outer PrismRoll preset export is absent:** no code creates or validates a real outer PrismRoll ClassInfo `.aupreset`; do not substitute raw `PrismProcessor` state.
7. **No native sequencer-off state exists:** `Engine.h` has no such document/snapshot field, and `PluginProcessor.cpp` always asks the scheduler for pattern events. An imported Logic MIDI region could therefore double-play with restored internal notes until this is implemented.
8. **No safe one-rack multi-channel host-MIDI map exists:** current source MIDI notes are directed to the selected row; `createMidiDragFileForChannels` produces a multi-track notes file but does not establish Logic destination mapping to an outer PrismRoll rack.
9. **Channel mix/routing is not executable in the helper:** v1 records sample gain/pan and current generic native sidecar records gain/pan/output pair, but no profile-calibrated Logic mixer/output application or read-back exists. `outputPair` is not in the v1 Quick Sampler contract.
10. **No real-host acceptance evidence:** Swift self-tests use `FakeAdapter`; C++ tests validate files and warnings. Neither proves AU load, track creation, region placement, output route, or audio in Logic.
11. **Full 0.1.6 AU/PKG and real Logic are not verified:** the separate universal helper compile/self-test is verified, but it does not establish AU installation or a real receiver. Keep the included 0.1.5 baseline installer separate from 0.1.6 source and helper evidence.
12. **Native drag remains unproven:** no matrix result supports direct `.aupreset`, `.cst`, or patch drag as an instrument-plus-MIDI transfer protocol.

## Definition of done

The implementation is ready to claim the requested one-gesture experience only when the selected route is profile-enabled and its receipt proves all of the following:

- the user explicitly initiated the local transfer and granted only necessary local permission;
- a fresh token-proven Logic track was created, with no default-instrument substitution;
- copied sample or exact same-AU/same-VST3 state was loaded using its valid strategy;
- baseline gain, pan, and output routing were copied only where fixture-calibrated to the new token track;
- one validated Logic MIDI region landed on the token track at the documented position;
- PrismRoll outer fallback disables native sequencing when the Logic MIDI region drives it, preventing double playback;
- a real Logic offline bounce verifies audible/timing correctness for the supported scope;
- failure/cancel leaves existing tracks untouched and never performs automatic deletion; and
- product wording reflects the profile and limits actually tested.

Until then, retain the present truthful behavior: portable MIDI drag is notes-only; Quick Sampler transfer is a copied-PCM/validation/calibration prototype; direct native presets are manual-load artifacts only; and VST3 state remains PrismRoll-internal, same-format state.

## Latest feedback appended by the handoff coordinator

Also resolve `Codex-Count-In-Sync-Bug.md` (4/8-beat count-in must phase-align with Logic metronome on every start, including arming while playing) and the note-length-template behavior in `Codex-Blocking-Tool-Bugs.md` (click existing note, draw next at same duration). These are real-user requests arriving after this roadmap was drafted. Do not infer four/eight bars from speech when the current UI is four/eight beats.

## Non-portable note attributes: additional hard boundary

`nativeSequencerEnabled=false` prevents double playback for an instrument-only fallback, but it also means ordinary Logic MIDI cannot replay private native slide/portamento/expression flags. Separate this from the same-VST3 preset fallback: implement verified bend/MPE conversion, reject exact transfer of unsupported notes, or offer a clearly labeled native-pattern/sound-preserving destination with only non-sounding or explicitly scoped Logic region content. Never label an SMF plus a private sidecar as fully editable native slide notes in Logic.

## New per-channel pitch requirement

Follow `Codex-Channel-Transpose-and-Scale-Mapping.md`: add per-row transpose and optional white-key scale mapping, persist raw source notes, release the actual held destination, and bake or restore the transform exactly once during transfers. This is newly requested and not yet implemented in the handoff snapshot.
