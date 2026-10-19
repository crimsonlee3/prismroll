# PrismRoll Logic Transfer (macOS companion)

`PrismRoll Logic Transfer` is a separate native AppKit helper (`im.prismroll.logic-transfer`), not a redesign of the PrismRoll plug-in. It targets **macOS 11+**, uses no external Swift packages, and has no service, launch agent, network upload, browser action, global event tap, AppleScript, or background watcher.

## Current milestone: validation and calibration capture

This build is deliberately **non-mutating** toward Logic. It can:

- load an explicitly opened local transfer directory or `manifest.json` (including app open-URL/file events);
- verify relative paths, symlink/traversal escape, file count/size, byte count and SHA-256 for every declared file;
- open a bounded PCM WAV with `AVAudioFile`, check metadata and duration;
- parse bounded SMF format 0 / one-track MIDI with VLQ and running status, requiring paired positive notes and EOT exactly at the declared pattern length; and
- after an explicit local macOS Accessibility grant, make a **read-only** 4-second/6,000-node AX capture of the running `com.apple.logic10` process for an exact Logic profile fixture.

It **does not** invoke `AXUIElementPerformAction`, set AX values, synthesize `CGEvent`s, use AppleScript, create a Logic track, import a sample/MIDI file, save a project, overwrite anything, or delete a track. The UI’s **Create Quick Sampler track** control is intentionally disabled. It becomes eligible only after a real Logic/macOS/UI-language fixture proves selectors and read-back for the target build.

The helper’s local **Accessibility** permission (System Settings → Privacy & Security → Accessibility) is distinct from any Manus remote-session permission. The permission prompt is requested only when the user clicks **Allow Accessibility**. A signed app update or an ad-hoc development build can require Accessibility approval again.

## Exporter contract (version 1)

The C++ exporter and helper share this strict JSON payload, stored as `manifest.json` beside the local assets:

```json
{
  "format": "prismroll-quick-sampler-transfer",
  "schemaVersion": 1,
  "token": "550e8400-e29b-41d4-a716-446655440000",
  "channel": { "id": "opaque-channel-id", "name": "Glass Pluck" },
  "pattern": { "lengthBeats": 4, "lengthTicks": 38400 },
  "sample": {
    "file": "sample.wav", "rootKey": 60, "sampleRate": 44100,
    "frames": 44100, "channels": 2, "durationSeconds": 1,
    "playbackMode": "oneShot", "cutItself": false, "gain": 0.8, "pan": 0
  },
  "midi": {
    "file": "notes.mid", "format": 0, "tracks": 1,
    "ticksPerQuarter": 9600, "noteCount": 12, "endTick": 38400
  },
  "files": [
    { "path": "sample.wav", "bytes": 123456, "sha256": "64-lowercase-hex-digits" },
    { "path": "notes.mid", "bytes": 512, "sha256": "64-lowercase-hex-digits" }
  ],
  "recommendedTarget": "quickSampler",
  "importMode": "original",
  "insertAt": "playhead",
  "exactTransferSupported": false,
  "warnings": [],
  "unsupportedFeatures": [],
  "mappingRequirements": ["gainPanControlCalibration"]
}
```

`files` must contain exactly the fixed assets `sample.wav` and `notes.mid` (total at most 768 MiB; one asset at most 512 MiB). The helper verifies all declared assets, but requires matching `sample.file` and `midi.file` entries. It rejects absolute paths, `.`/`..`, backslash traversal, symbolic links, non-PCM WAV, non-format-0/one-track/9600-PPQ MIDI, tempo/SysEx/system/non-note MIDI, unpaired/zero-length notes, and an EOT that differs from `pattern.lengthTicks`.

`unsupportedFeatures` and `mappingRequirements` are hard exact-transfer gates. The exporter includes names such as `nativeSlide`, `portamento`, `expression`, or `cutItself` when present; gain/pan currently produce the `gainPanControlCalibration` mapping requirement. The helper never approximates these behaviors. It accepts only Quick Sampler **Original** import intent (which preserves source tuning, loudness, and length) and `insertAt: "playhead"` in v1.

The WAV is verified and read as copied; the helper **never normalizes PCM**. The preview/preflight shows the exported gain and pan requirements (including the exporter’s normal baseline values, such as gain `0.8` and pan `0` when supplied). It also does not select an ordinary-drums/default/factory Quick Sampler setting: no instrument selector has been profiled or invoked in this milestone.

## Build and test on macOS

The packaging/CI owner creates the `.app`; these sources have no package manager dependency. From repository root, a direct universal compile is:

```bash
SDK=$(xcrun --sdk macosx --show-sdk-path)
mkdir -p MacHelper/build/universal
xcrun --sdk macosx swiftc -swift-version 5 -target arm64-apple-macos11.0 \
  -sdk "$SDK" -framework AppKit -framework ApplicationServices -framework CryptoKit \
  -framework AVFoundation -framework AudioToolbox MacHelper/Sources/*.swift \
  -o MacHelper/build/universal/PrismRollLogicTransfer-arm64
xcrun --sdk macosx swiftc -swift-version 5 -target x86_64-apple-macos11.0 \
  -sdk "$SDK" -framework AppKit -framework ApplicationServices -framework CryptoKit \
  -framework AVFoundation -framework AudioToolbox MacHelper/Sources/*.swift \
  -o MacHelper/build/universal/PrismRollLogicTransfer-x86_64
lipo -create MacHelper/build/universal/PrismRollLogicTransfer-arm64 \
  MacHelper/build/universal/PrismRollLogicTransfer-x86_64 \
  -output MacHelper/build/universal/PrismRollLogicTransfer
MacHelper/build/universal/PrismRollLogicTransfer --self-test
```

The macOS CI cross-validation command is headless and does not initialize `NSApplication`:

```bash
MacHelper/build/universal/PrismRollLogicTransfer --validate /absolute/path/to/transfer-bundle
```

It prints a single JSON result. `ok: true` and exit status `0` mean the local payload is structurally valid, even if `unsupportedFeatures`, `mappingRequirements`, or `exactTransferSupported: false` make `exactTransferEligible: false`; current builds always report `calibrationRequired: true`. Exit status is nonzero only for malformed, missing, unsafe, tampered, or invalid WAV/MIDI payloads. `--self-test` generates its WAV/MIDI fixtures in a temporary directory; it has no GUI or Accessibility prompt.

## User workflow

1. In PrismRoll, explicitly export/send the local transfer bundle. The plug-in may open its `manifest.json` with the installed helper.
2. In the helper, use **Open transfer bundle** or allow the app-open event. Confirm the source/sample/MIDI preview.
3. Click **Check transfer** to see the non-mutating planned destination: a new Quick Sampler track, root key, Original mode, note count, pattern length, and unsupported-feature gate.
4. Click **Allow Accessibility** only if you want to contribute a real, local Logic fixture. Then press **Inspect Logic** while the target Logic build is running.
5. Read the acknowledgement that diagnostics can contain visible track/project names. Only then is **Save diagnostic…** enabled; it saves a local JSON file and does not upload it.

The next phase requires an exact fixture for the current Logic version, macOS version, and UI language. A future adapter must implement the token-proven transaction protocol in `TransferTransaction.swift`: `validate → createUniqueNewTrack → proveIdentity → loadSample → mapRootAndMode → importMIDI → verify → receipt`. It hard-aborts on a wrong token, never falls back to selected/last/existing tracks, journals cancellation, and exposes no automatic-delete method. It does **not** require a made-up one-atomic-Undo claim.

## References

- [Logic bridge safety research](../docs/transfer-research/logic-bridge.md)
- [Logic Instrument-and-Notes Transfer Architecture](../docs/Logic-Instrument-and-Notes-Transfer-Architecture.md)
- [Apple: Quick Sampler](https://support.apple.com/en-us/102041)
- [Apple: Accessibility UI automation API](https://developer.apple.com/documentation/applicationservices/axuielement)
