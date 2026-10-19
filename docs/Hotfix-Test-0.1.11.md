# PrismRoll 0.1.11 — helper opening hotfix

Save your Logic project and quit both **Logic Pro** and **PrismRoll Logic Transfer** before installing this update. Closing the helper's window is not the same as quitting it; use **Quit PrismRoll Logic Transfer** or Command-Q. Double-click the native PKG and follow Installer. No Terminal commands are needed.

## Retest the third-party handoff

Open Logic, load your PrismRoll instrument, and use the same channel's **Send instrument + MIDI to Logic** action. The companion should open and display the actual matching AU/preset and MIDI payload, rather than macOS's generic “cannot open the specified document or URL” alert. Send it again with the companion already running; it should update the displayed handoff.

Opening a document never creates a Logic track by itself. Use the companion's explicit instrument/preset setup action and its MIDI drag tile for the existing two-step workflow. One-drag automatic instrument creation is not newly claimed by this hotfix. If a payload or installed AU does not validate, the companion should show a specific rejection reason inside its window; report that text rather than the old generic macOS alert.

## Pitch direction

Higher pitches must be above lower pitches. The current screen-to-pitch and pitch-to-screen mappings already implement that order, so this hotfix does not reverse the display blindly. A new regression checks exact authored pitch IDs after canvas clicks, hit-testing after viewport changes, and the MIDI emitted by upper and lower piano keys. The automated check does not replace hearing the actual loaded instrument in Logic.

Click a higher key and a lower key on the left of the roll with the same instrument and preset. The higher key must play the higher pitch. If your real instrument still does the reverse, report the plugin/preset and the two displayed note names; that would identify a playback/mapping discrepancy rather than justify flipping the correct grid.

This is a development package with ad-hoc-signed binaries; the PKG is unsigned and not notarized.
