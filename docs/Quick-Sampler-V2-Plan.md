# Quick Sampler Transfer V2 Plan

## Status and scope

**Schema 2 is a validated, immutable local transfer plan—not a completed Logic transfer.** It creates no Logic track, calls no Accessibility selector, contains no UI selector or command, and does not generate a Quick Sampler preset, AU state, private file reference, `.cst`, or Logic patch.

The existing schema-1 exporter and validator remain unchanged. Schema 2 is validated by dedicated C++ and Swift readers; **a V1 validator must not be described as accepting V2**.

## Fixed copied bundle

A V2 bundle has exactly these regular, non-symlink files in one local directory:

| File | Purpose | Validation |
|---|---|---|
| `manifest.json` | Typed immutable plan | schema/field/range/path and forbidden-field validation |
| `sample.wav` | Copied source PCM | fixed filename, byte count, lowercase SHA-256, float PCM WAV metadata |
| `notes.mid` | One-track sounding-note SMF | fixed filename, byte count, lowercase SHA-256, format 0, one track, 9600 PPQ, paired notes only, EOT at pattern end |

The exporter copies **unnormalized in-memory PCM**. `SampleData::sourcePath` is not used. Audio data, root key, timing, gain, pan, sample rate, source path, and authored source notes are never modified during export.

## Typed plan contract

V2 uses:

```text
format: "prismroll-quick-sampler-transfer"
schemaVersion: 2
token: UUID
requestedStrategy: "quickSampler-original-v2"
receiptSchemaVersion: 1
```

In addition to the copied asset descriptors, it carries these object dictionaries:

| Object | Meaning |
|---|---|
| `source` | `sample-pcm` source semantics: source root, mode, cut-self, channel portamento duration, and counts for native slide, portamento, and note-expression states |
| `pitchPolicy` | Original channel transpose, scale mapping/root, the `baked-sounding-midi-v1` policy, and count of intentionally omitted unplayable/out-of-range pitches |
| `channelMix` | Raw PrismRoll gain/pan, declared linear pan law, zero-based output pair, muted, and solo source state |
| `profileRequirements` / `calibrationRequirements` | The exact required Quick Sampler profile proofs |
| `unsupportedFeatures` | Semantics that cannot be faithfully represented in the constrained MIDI/initial Quick Sampler route |
| `warnings` | Human-readable hard-blocker/calibration visibility; never a substitute for a receiver proof |

No field may provide a target track index/name, target folder path, arbitrary asset path, AX/UI selector, AppleScript, shell command, or general command. The Swift and C++ validators reject the known forbidden top-level command/target fields and accept only the two fixed asset names.

## Sounding-pitch policy

PrismRoll's raw authored piano-roll notes stay raw. On V2 export only, each ordinary audible note is copied to a private export clone and converted once through `channelPitch(channel, authoredPitch)`.

- The source channel transform is then reset to Off/zero **only in the private clone** used by the V1 SMF writer.
- The resulting SMF therefore carries intended sounding MIDI pitches once; a receiver must not apply the PrismRoll transform again.
- Strict scale-map black keys and values that would leave MIDI 0–127 yield no sounding event. They are omitted—not clamped or wrapped—and the plan records `bakedPitchOutOfRangeIgnored` plus a count.
- A native slide is not ordinary MIDI. It is omitted by the narrow SMF export and recorded as actual `nativeSlide` unsupported state. Per-note portamento and note expression are likewise hard unsupported flags, not approximations.

## Exactness gate

`exactTransferSupported` is **always `false` in an emitted V2 manifest**. A file cannot prove behavior on a particular Logic/macOS/UI-language accessibility profile.

The required calibration fields are deliberately present even for apparent defaults:

1. `gainControlCalibration`
2. `panControlCalibration`
3. `rootKeyControlCalibration`
4. `originalImportCalibration`
5. `sampleModeControlCalibration`
6. `outputPairControlCalibration`
7. `cutItselfControlCalibration`

A future receiver must reject the plan before contacting Logic unless an immutable approved profile proves every required mapping with set-and-read-back behavior. This is true for source `gain=0.8`, `pan=0`, `root=60`, output pair 0, and false cut-self: defaults are source metadata, not evidence of identical destination behavior.

`unsupportedFeatures` are separate from calibration requirements. Examples include `nativeSlide`, note `portamento`, `noteExpression`, gated playback, source muted/solo state, and a non-default channel portamento duration. A UI becoming enabled does not turn any of these flags into `false` or authorize approximation.

## C++ API

`Source/transfer/QuickSamplerTransferV2.h` publishes:

- `writeQuickSamplerTransferPlanV2(...)`
- `validateQuickSamplerTransferPlanV2(...)`
- `quickReadHeader(...)` with `QuickSamplerTransferHeaderV2`

The writer calls the existing V1 writer **only on a private transformed clone** to retain its proven PCM and strict SMF serialization. It atomically replaces that temporary V1 manifest with the schema-2 plan and invokes the independent V2 validator. The V2 validator does not call the V1 manifest validator.

## Swift API and receiver boundary

`MacHelper/Sources/TransferPlanV2.swift` supplies:

- `QuickSamplerTransferPlanV2.quickReadHeader(at:)`
- `QuickSamplerPlanValidatorV2.load(directoryOrManifest:)`
- `ValidatedTransferPlanV2`
- `ApprovedQuickSamplerProfileV2`

`ValidatedTransferPlanV2.validatedV1Equivalent` is intentionally **calibration-blocked** (`exactTransferSupported == false`) so a legacy transaction cannot mistake file validation for receiver approval. Only `validatedTransfer(afterApproving:)` can create a transaction-shaped carrier, and only after the caller presents a named profile that proves every V2 calibration requirement and no `unsupportedFeatures` remain.

This conversion is an adapter boundary, not a claim that V1 reads V2 and not a permission to mutate Logic. Existing helper UI and receiver wiring remain unchanged; the shipping adapter is still calibration-only/non-mutating.

## Tests

`Tests/QuickSamplerTransferV2Tests.cpp` covers:

- copied, unnormalized PCM and unmodified authored source document;
- one-time transpose/scale pitch baking and source root metadata;
- required calibration fields at default gain/pan;
- unsupported source flags with source attributes retained;
- unplayable-pitch omission warning rather than wrapping/clamping;
- hash tampering, traversal path defense, V1/V2 validator separation, and preview-tone rejection; and
- `fixture-path.txt`, a portable bundle path in the V2 test output directory for macOS Swift cross-validation.

Native tests validate local artifacts and gates only. They do not verify Quick Sampler import, root/mix/output mapping, track creation, MIDI placement, AX selectors, or an audible Logic result.
