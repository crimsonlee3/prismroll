# PrismRoll 0.1.12 — Logic test

## Install

Save your Logic project, then quit **Logic Pro** and **PrismRoll Logic Transfer** completely. Double-click `PrismRoll-v0.1.12-macOS-Installer.pkg` and follow the installer. No Terminal commands are needed. Reopen Logic and load PrismRoll on a software-instrument track.

This is an unsigned development installer with ad-hoc-signed application/plugin binaries, not a notarized release. If macOS blocks the downloaded installer, use the normal **System Settings → Privacy & Security → Open Anyway** route after attempting to open this specific file. Do not disable Gatekeeper globally.

## First: octave buttons

Use a copy of your test project. Select one or more notes in PrismRoll. The piano-roll header now has **−12** and **+12** buttons, immediately to the left of the loop control. Click **+12** three times: the selected notes should move up three octaves. Click **−12** to move down one octave. Undo should reverse one click at a time.

With no notes selected, these controls transpose all notes in the active channel. They edit MIDI note pitches; they do not change the channel's separate pitch setting. At the MIDI pitch limits, notes cannot move beyond the supported range.

## Then: repeated keyboard jumps

Click inside PrismRoll's piano-roll grid. Select your notes and press **Option+Shift+Up** three times, releasing the arrow after each press. Each press should move those notes up twelve semitones, without requiring another mouse click. Test **Option+Shift+Down** in the same way. Confirm that Logic's tracks or regions do not change during these presses.

The alternative is included in both FL and Logic shortcut profiles. Existing FL custom mappings are preserved: if you previously assigned Option+Shift+Up or Down to another action, that assignment is not overwritten. Use the octave buttons, or configure the desired action under **Helpers → Configure shortcuts**. Ctrl/Cmd+Up/Down remain compatibility aliases, but macOS or Logic may intercept them before PrismRoll receives them. Do not use those aliases as the main acceptance test.

Click a Logic control outside PrismRoll afterward. Logic should still receive its own shortcuts normally. This update does not install global keyboard hooks or change macOS hotkeys.

## Logic Transfer companion

Quit the companion first, then use PrismRoll's existing **Send instrument to Logic** route with a supported third-party Audio Unit. The companion should open the transfer instead of showing the macOS “cannot open the specified document or URL” error. Repeat with the companion already running. If it rejects a transfer, report the reason shown inside its window.

The package includes the previous cold-launch/warm-launch document-opening fix. It does **not** turn ordinary MIDI dragging into automatic instrument creation. Third-party transfer still uses a matching AU preset plus MIDI; the sample fallback remains sample-to-Quick-Sampler followed by MIDI. Full one-gesture Logic track creation is not claimed by this update.

## Pitch direction

Using the same instrument, click an upper piano key, then one an octave lower. The upper key should sound higher. The grid is intended to show higher MIDI pitches at the top and lower pitches at the bottom; this version retains that mapping.

## What to report

Please tell me whether the octave buttons work, whether repeated Option+Shift jumps stay inside PrismRoll, whether the companion opens both cold and warm, and whether upper piano keys actually sound higher. If something fails, a screenshot plus the exact shortcut or control used is enough to start diagnosing it.

Automated native/UI and macOS Launch Services checks are not a substitute for this final Logic-host acceptance test.
