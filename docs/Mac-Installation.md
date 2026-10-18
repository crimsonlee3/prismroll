# Install PrismRoll 0.1.2 on macOS

Use **PrismRoll-v0.1.2-macOS-Installer.pkg** for normal installation. Quit Logic, double-click the package and follow Apple's Installer wizard. macOS requests administrator approval. You do not need Terminal commands, CMake, JUCE or Xcode to install the compiled package.

The package installs `PrismRoll.component` and `PrismRoll MIDI FX.component` into `/Library/Audio/Plug-Ins/Components` for all users. Existing system-wide copies are backed up in `/Library/Audio/Plug-Ins/PrismRoll-Backups` before replacement. The installer does not modify Logic projects, remove per-user copies, quit apps automatically, delete plugin caches or change security settings.

The development package is not Developer ID-signed or notarized. The included plugin binaries are ad-hoc signed. If macOS blocks the downloaded package, normal user approval may be available under System Settings → Privacy & Security → Open Anyway. Do not disable Gatekeeper or System Integrity Protection. Managed Macs may require an administrator's approved installation process.

After installation, reopen Logic. Load **AU Instruments → PrismRoll Project → PrismRoll** on a Software Instrument track. A new instance opens with a blank pattern and one Sampler channel. Use **Rack** to load a sample/instrument or explicitly load the optional slide demo. For a Logic-native instrument, insert **PrismRoll MIDI FX** in its MIDI FX slot before the instrument instead.

If the entries are missing, open Logic Pro → Settings → Plug-in Manager and rescan PrismRoll Project. A restart may be needed for newly installed AU discovery. If validation fails, preserve the error details. If there is also an older manually installed per-user PrismRoll component, it may conflict with the system installation; do not discard it without a backup.

The source ZIP and `Build-Mac.command` are developer alternatives, not the normal installation path. `scripts/package-macos.sh` also retains a legacy per-user copy script for developers. End users should use the native PKG. The native builder is `scripts/build-pkg.sh` and the main Mac workflow compiles and packages the same source revision.

A universal package must contain both arm64 and x86_64 in both Audio Unit binaries. Build-server compilation, native tests and Apple AU validation are separate checks from an actual Logic session. The host behavior still needs testing on the intended Mac. Start with a new test project and keep monitoring volume conservative until playback is accepted.
