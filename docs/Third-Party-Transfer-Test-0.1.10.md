# PrismRoll 0.1.10 — third-party instrument transfer test

## Install

Quit **Logic Pro** and **PrismRoll Logic Transfer** before updating. Double-click the new PKG and follow macOS Installer. The package installs both PrismRoll Audio Units and the matching Logic Transfer companion. No Terminal commands are required. This development package is ad-hoc signed, not Developer ID-signed or notarized; approve it using the normal macOS interface if needed. Do not disable Gatekeeper.

## Primary test: the instrument, chosen sound and MIDI

1. Open a fresh **Untitled** Logic test project. This experimental setup path targets the captured **English Logic Pro 11.0.1** interface; do not use it in an existing song. Stop playback, put the playhead at **bar 1**, and leave the beginning of the Tracks window visible.
2. Load PrismRoll in the Instrument slot. In the Rack, choose **Load Instrument** and select the **Audio Unit** version of your third-party instrument. Start with Skykeys or Scorch, choose a distinctive sound in its editor, and enter a short chord phrase in PrismRoll. Do not add native slides, portamento or private per-note expression for this first transfer test.
3. Right-click that Rack channel and choose **Send instrument + MIDI to Logic helper**. The helper should open automatically and identify the same installed Audio Unit, the captured preset and the note count. A VST3 instance cannot be silently converted to an AU preset; load its AU edition instead.
4. In the helper, enable the experimental test checkbox and click **1. Create matching AU + restore captured preset**. Approve the companion's local Accessibility permission if macOS asks, then retry in a fresh blank project if the first attempt stopped. Leave the mouse and keyboard idle while it creates one new track, selects the exact AU and invokes Logic's native preset loader.
5. The helper should report **restoreAppliedNeedsUserAudioCheck**, not claim that sound has already been proven. Inspect the new token-named track: it must contain the intended third-party instrument, not Studio Grand. Open that instrument and check the chosen sound.
6. If the new instrument editor covers the Tracks area, close or move that editor. Drag the helper's **MIDI** tile onto that exact new track at bar 1. Mute the original PrismRoll source track while checking the new track so you do not hear both instruments at once. Play the new track and compare the notes, pitch and chosen sound with PrismRoll. Rack channel gain, pan and mixer output assignments are not automatically reproduced by this basic AU receiver; adjust those separately when comparing levels.

**If setup stops:** copy the stage/status text. A partially created new track is intentionally left for inspection; the receiver never saves the project or deletes existing tracks. Use a fresh blank test project for another automatic attempt. The manual fallback is to load the named Audio Unit, use its host Settings menu → Load Setting to load the revealed `instrument.aupreset`, then drag the same MIDI tile onto it. Dropping a preset file onto Logic's arrangement is not a supported promise of instrument-track creation.

The preset contains the captured native AU state, not the third-party plug-in binary or its external sound libraries. Those must remain installed on your Mac.

## Sample fallback remains available

The existing guided sample-first, MIDI-second path is retained. Drag the helper's copied WAV into the empty track-header area, choose Quick Sampler, then drag its MIDI to that track. This is separate from the AU preset path. One drag that creates the matching instrument and places MIDI is still the intended later refinement, not the default claim for this build.

## GUI checks

- **Rack:** four visible bars should appear as four sets of sixteen switches, separated by gaps, with smaller four-step beat subdivisions. Cells shrink to fit rather than forming one continuous undifferentiated line.
- **Channel menu:** Load Sample and Load Instrument come first, followed by Rename, Duplicate, Delete and Pitch Settings.
- **Slice:** while holding the mouse, move the cut line horizontally; hold **Shift** for a vertical cut on the selected snap grid. **Alt** temporarily bypasses snap. The cut should occur only on release and Undo should restore the original notes.
- **Channel transpose:** drag the numeric semitone value vertically or double-click to type it. All pitch-dialog controls should remain readable. Cancel must leave the channel unchanged.

## Verification boundary

Mac compilation, native regression tests and Apple AU validation are build checks, not proof of real Logic compatibility. This first user test establishes whether the matching AU is created and its sound restored in your actual Logic session. Report those two results separately from whether MIDI dragging succeeds.
