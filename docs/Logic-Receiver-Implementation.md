# Logic receiver implementation

`MacHelper/Sources/AXReceiverProfile.swift`, `AXReceiverDriver.swift`, and `ProfiledLogicAdapter.swift` implement the **profile-gated native Accessibility receiver** for the sample-first Logic route. The code is deliberately capable of the required transaction only after a reviewed real-host fixture is compiled into the helper. It does not add AppleScript, CGEvent, coordinate clicks, blind global keystrokes, shell execution, cloud transport, a service, a watcher, save, close, delete, overwrite, or automatic cleanup.

## Shipping gate

`AXReceiverProfileApprovalPolicy.shipping` contains **no profiles and no approved SHA-256 fixture digests**. Therefore `ProfiledLogicAdapter.shipping()` always returns `requiresCalibration` before it connects to Logic or performs an AX action. Opening the helper must not call `run`; the parent-owned UI should invoke `TransferTransaction(adapter: ProfiledLogicAdapter.shipping()).run(transfer)` only from its separate, explicit **Create new Quick Sampler track** button.

The profile matcher is exact on all of the following:

- Logic bundle identifier `com.apple.logic10`;
- Logic short version;
- macOS version string as captured by `LogicInspector`;
- current Logic UI language; and
- the canonical JSON SHA-256 digest of the immutable compiled profile, present in the independently compiled approval whitelist.

A version tuple by itself does not authorize mutation. Zero matches, duplicate matches, a profile digest missing from the whitelist, missing Accessibility trust, or an invalid profile are all pre-create stops.

## Fixture content required before enabling a profile

A reviewed fixture must provide immutable, bounded paths for every control in `AXReceiverProfile`. Each component has an exact AX role plus a stable identifier, exact title, or subrole; expected actions are checked too. Resolution follows direct-child paths only and requires exactly one match at each step. Relative track-header and region scans have explicit depth/result/node bounds. A setter is allowed only when both the profile marks it `AXValue`-settable and Accessibility reports the value attribute settable; every setter reads back exactly, subject only to the profile's explicit numeric tolerance.

The real fixture must capture and approve selectors/read-back endpoints for:

1. a stopped transport and any fixture-specific safe-state indicators;
2. a stable project identity and a bounded track-header inventory;
3. New Tracks menu/dialog, Software Instrument choice, a set-and-read-back track count of exactly one, and Create;
4. the selected fresh header's exact rename control and read-back;
5. Quick Sampler selection, visible component read-back, its native sample-import panel, the copied `sample.wav` path field, confirm action, and loaded-sample basename read-back;
6. root key, playback mode, gain, and pan controls, each with a named fixture calibration and write/read-back proof;
7. the native MIDI import panel, the copied `notes.mid` path field, and confirm action; and
8. a region endpoint that exposes the **owning exact token**, note count, source path, and profiled playhead position. If that association is not exposed, MIDI import remains disabled.

No Logic selector, label, version string, or profile digest has been invented in source. The only selector data included today is a private synthetic fixture used by pure fake-driver tests; it is not shipped in the approval policy and cannot match a real Logic process.

## Receiver transaction invariants

After no-mutation preflight, the adapter captures the project identity and baseline track inventory. It rejects a pre-existing payload token. It then opens only profile-defined controls to create exactly one Software Instrument track, confirms that the count increased by one and every baseline identity remains present, and will rename only the **single selected, demonstrably new** header. The name is `PRISM-<UUID> • <channel>`; the original UUID remains the `TrackIdentity.token` used by the existing transaction protocol.

Before sample loading, root/mode/mix mapping, MIDI import, verification, and receipt, the adapter re-enumerates tracks and requires all of the following:

- unchanged project identity;
- exact baseline identities still present;
- exactly one extra track;
- exactly one exact token display name; and
- that token track is the only selected header.

It never falls back to selected, last, indexed, similarly named, or existing tracks. Failure after Create intentionally leaves the token-tagged track for manual inspection. The driver interface has no delete, save, close, overwrite, or arbitrary UI command operation.

Sample and MIDI panels receive only `sample.wav` and `notes.mid` URLs previously hash-validated by `BundleValidator`, resolved within the selected bundle root, and checked against fixed profile basenames. Region verification requires exactly one token-owned region with the validated note count, the same local `notes.mid` path, and the profile's captured playhead-position read-back.

## Calibration fields and v1/v2 boundary

`ReceiverCalibrationField` names independent approvals for `originalImport`, `rootKey`, `playbackMode`, `gain`, `pan`, `output`, `cutItself`, and `midiPlacement`. `ProfiledLogicAdapter.requireCalibrationFields(_:)` lets a future typed v2 adapter require the exact subset its plan needs after it has entered an approved session. This is a capability check only; it does not create AU controls or claim an unproven mapping.

The existing v1 `ValidatedTransfer` path remains closed when its exporter emits any `mappingRequirements`, `unsupportedFeatures`, or `exactTransferSupported=false` blocker. In particular, the legacy `gainPanControlCalibration` requirement is not converted into proof by this receiver. v1 `cutItself=true` also stops before Create because no current UI mapping is implemented. A future v2 plan may use this backend only after its own validated plan requests every required profile calibration and real-host fixture evidence covers it. There are deliberately no fabricated Quick Sampler schemas, `.aupreset` files, AU preset controls, or third-party-AU fake buttons.

## Tests and host boundary

`ReceiverProfileSelfTests.run(transfer:)` is a no-ARGV pure fake-driver test entry point for the parent-owned `SelfTestRunner`. It proves that wrong Logic version, missing Accessibility, no approved digest, and ambiguous selectors perform zero mutations; a wrong newly created token or old selected track cannot reach sample writes; a setter read-back failure leaves the new token track and never deletes it; and the calibrated synthetic sequence preserves all receiver stages and action order.

These tests do **not** validate Logic itself. This Linux/shared environment cannot compile or exercise `ApplicationServices`, and no real Logic fixture, AX permission, macOS build, or host mutation was attempted here. A physical Mac with an authorized, disposable Logic project must capture selectors and pass the real-host acceptance gates before any profile/digest is added to `shipping`.
