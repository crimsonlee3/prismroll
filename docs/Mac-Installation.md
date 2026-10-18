# Installing the PrismRoll macOS development package

This guide applies to **`PrismRoll-v0.1.0-macOS-development.zip`**, a development AU package containing:

- `PrismRoll.component` — the instrument AU
- `PrismRoll MIDI FX.component` — the MIDI FX AU
- `Install-PrismRoll.command` — a noninteractive local installer
- A copy of the project `README.md` and this guide

> **Development status:** packaging is not Audio Unit validation. The packaging script does not run `auval`, and the presence of a ZIP does not claim that Logic validation passed. Run and record validation separately in the intended macOS environment.

## Install

1. **Quit Logic manually** before replacing plug-ins. The installer deliberately does not quit or open Logic, delete plug-in caches, or launch any rescan.
2. Extract the ZIP in a normal writable folder, keeping its top-level `PrismRoll-v0.1.0-macOS-development` folder intact.
3. Run the installer. In Terminal, use `bash` explicitly:

   ```bash
   cd /path/to/PrismRoll-v0.1.0-macOS-development
   bash ./Install-PrismRoll.command
   ```

   This is also the preferred route if macOS prevents double-clicking the downloaded `.command` file because of quarantine or another launch restriction. The installer does not use `sudo` and does not ask for input.
4. Open Logic manually. In **Plug-in Manager**, rescan and validate the Audio Units as appropriate for the machine.
5. In Logic, load **PrismRoll** in an Instrument slot. To test the MIDI FX target, put **PrismRoll MIDI FX** in a MIDI FX slot before a Logic instrument.

## What the installer changes

The installer copies both component bundles with macOS `ditto`, preserving bundle metadata, to:

```text
~/Library/Audio/Plug-Ins/Components/
```

It **never replaces an existing component first**. If either destination already exists, it is copied to a collision-safe timestamped backup before replacement, for example:

```text
~/Library/Audio/Plug-Ins/PrismRoll-Backups/PrismRoll.component.20260131-142530
~/Library/Audio/Plug-Ins/PrismRoll-Backups/PrismRoll MIDI FX.component.20260131-142530
```

If a backup name already exists, the installer adds `-1`, `-2`, and so on. Retain a backup until the replacement has been tested in Logic. To restore one, quit Logic, move the current component aside, and copy the chosen backup back to `~/Library/Audio/Plug-Ins/Components/` with `ditto`.

The installer **does not** disable Gatekeeper, change `spctl`, remove quarantine attributes, alter global security settings, use `sudo`, or delete Audio Unit caches. It also does not automatically quit or launch Logic.

## Signing and macOS security

The package script verifies the copied component bundles with `codesign`. If verification of a copied bundle fails, it reapplies a **local ad-hoc signature** (`codesign --sign -`) and verifies again.

An ad-hoc signature is **not** a Developer ID signature and is **not** notarization. It does not establish a publisher identity. These are unsigned/not-notarized development artifacts from the perspective of macOS distribution policy. Depending on macOS version, host behavior, managed-device policy, and local security configuration, the components may be blocked or may not validate. This package intentionally provides no blanket security override. Use the organization’s approved review/allow-list process, build from reviewed source, or obtain a properly Developer ID-signed and notarized release when that is required.

## Architecture labels: verify the actual binaries

`macOS development` is intentionally not an architecture claim. Do **not** label an archive “Universal” merely because it was intended to be built that way. It is universal only when **both** component executables report both `arm64` and `x86_64`:

```bash
lipo -archs "PrismRoll-v0.1.0-macOS-development/Components/PrismRoll.component/Contents/MacOS/PrismRoll"
lipo -archs "PrismRoll-v0.1.0-macOS-development/Components/PrismRoll MIDI FX.component/Contents/MacOS/PrismRoll MIDI FX"
```

Use the output to label the package accurately:

| Actual `lipo -archs` output for both executables | Accurate label |
|---|---|
| Includes `arm64` and `x86_64` | Universal macOS (Apple silicon and Intel) |
| Includes only `arm64` | Apple silicon only |
| Includes only `x86_64` | Intel Mac only |
| Anything else or an inspection failure | Investigate; do not claim universal support |

## Producing the package in CI or locally

After the AU targets have been built, invoke the script with the CMake build directory and an output directory:

```bash
bash scripts/package-macos.sh build-macos dist
```

Its primary expected Release paths are:

```text
build-macos/PrismRoll_artefacts/Release/AU/PrismRoll.component
build-macos/PrismRollMidi_artefacts/Release/AU/PrismRoll MIDI FX.component
```

The script also recognizes common single-config layouts; set `CMAKE_BUILD_TYPE` if packaging a non-Release single-config build. Set `BUILD_COMMIT` in CI to place the source commit identifier in `MANIFEST.txt`.

The result is both a self-contained directory and a ZIP:

```text
dist/PrismRoll-v0.1.0-macOS-development/
dist/PrismRoll-v0.1.0-macOS-development.zip
```

The ZIP is created with macOS `ditto --keepParent` so the package folder and the executable permission on `Install-PrismRoll.command` are retained. Upload the ZIP artifact rather than bare `.component` directories, which can lose bundle metadata or executable permissions when transferred.
