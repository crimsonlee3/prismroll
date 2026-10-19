# Install PrismRoll 0.1.7 on macOS

Use **PrismRoll-v0.1.7-macOS-Installer.pkg** for normal installation. Quit Logic, double-click the package and follow Apple's Installer wizard. macOS requests administrator approval. You do not need Terminal commands, CMake, JUCE or Xcode to install the compiled package.

The package installs `PrismRoll.component` and `PrismRoll MIDI FX.component` into `/Library/Audio/Plug-Ins/Components` for all users. Existing system-wide copies are backed up in `/Library/Audio/Plug-Ins/PrismRoll-Backups` before replacement. The installer does not modify Logic projects, remove per-user copies, quit apps automatically, delete plugin caches or change security settings.

The development package is not Developer ID-signed or notarized. The included plugin binaries are ad-hoc signed. If macOS blocks the downloaded package, normal user approval may be available under System Settings → Privacy & Security → Open Anyway. Do not disable Gatekeeper or System Integrity Protection. Managed Macs may require an administrator's approved installation process.

After installation, reopen Logic. Load **AU Instruments → PrismRoll Project → PrismRoll** on a Software Instrument track. A new instance opens with a blank pattern and one Sampler channel. Use **Rack** to load a sample/instrument or explicitly load the optional slide demo. For a Logic-native instrument, insert **PrismRoll MIDI FX** in its MIDI FX slot before the instrument instead.

If the entries are missing, open Logic Pro → Settings → Plug-in Manager and rescan PrismRoll Project. A restart may be needed for newly installed AU discovery. If validation fails, preserve the error details. If there is also an older manually installed per-user PrismRoll component, it may conflict with the system installation; do not discard it without a backup.

The source ZIP and `Build-Mac.command` are developer alternatives, not the normal installation path. `scripts/package-macos.sh` also retains a legacy per-user copy script for developers. End users should use the native PKG. The native builder is `scripts/build-pkg.sh` and the main Mac workflow compiles and packages the same source revision.

A universal package must contain both arm64 and x86_64 in both Audio Unit binaries. Build-server compilation, native tests and Apple AU validation are separate checks from an actual Logic session. The host behavior still needs testing on the intended Mac. Start with a new test project and keep monitoring volume conservative until playback is accepted.

## Quick Sampler bridge calibration

The 0.1.7 PKG also installs **PrismRoll Logic Transfer.app** in Applications. No Terminal commands or background service are required. This first milestone validates a copied sample and its MIDI, then offers a read-only inspection of Logic. It does not yet create or change tracks automatically.

In a disposable Logic project, load a real clap/kick sample into a PrismRoll row and add a short pattern. Stop PrismRoll recording, right-click that row and choose **Send sample + MIDI to Logic helper...**. The generated preview tone is not eligible. The companion displays the sample, note count, duration and any unverified/unsupported settings. Select **Allow Accessibility** and use the normal macOS Settings interface to grant permission to **PrismRoll Logic Transfer** if prompted. This permission is distinct from Manus remote access and development updates may require reapproval.

Use **Inspect Logic** to record the exact Logic/macOS build and visible Accessibility controls. A useful Quick Sampler fixture has Logic's main window and a manually opened Quick Sampler window visible. Select **Save diagnostic** only if you want to provide that file for the next implementation step. Diagnostics can contain project and track names; use an empty test project and review the file before sharing. Nothing is uploaded automatically.

Automatic transfer stays unavailable until that exact-version fixture proves new-track identity, Quick Sampler configuration, correct MIDI placement and failure behavior. Do not use these calibration controls as evidence that an ordinary MIDI drag loads an instrument. Existing notes-only MIDI and source-sample drags remain unchanged.

## Channel pitch controls and editing fixes

Use the selected Rack channel's pitch setting to transpose its keyboard/preview/sequenced sound in integer semitones without rewriting piano-roll notes. Optional white-key mode maps C-based white-key degrees to the chosen Major/Natural-minor key; black keys are ignored in that mode. Default is transpose zero and mapping Off. Held notes on that row are released when changing the pitch setting, while other rows keep sounding.

COUNT 4/8 means four/eight quarter-note beats, not bars. From a stopped host grid position, arm PrismRoll REC then press Logic Play. Mid-beat arming waits only until the next quarter-note boundary before starting the clicks. Keep only one audible metronome on for comparison; the internal click now uses the host beat phase and Rack latency alignment. Hardware monitoring and real Logic timing still need local verification.

Notes-only MIDI export uses sounding pitches with source transpose/mapping baked once; keep destination pitch settings zero/off. The current calibration helper rejects nondefault channel pitch settings because the automatic v2 receiver is not implemented yet. It does not create matching Logic instrument tracks.
