# Logic Transfer 0.1.15 — exact destination instrument slot

## What the real Logic capture showed

The 0.1.14 receiver created one fresh software-instrument track, preserved the original PrismRoll track, and verified the new token-tagged name. It stopped before replacing the initial PrismRoll instrument with SKY Keys.

The user supplied a read-only post-failure capture from English Logic Pro 11.0.1. The selected Inspector editable track-name field and the destination Mixer strip's `AXLayoutItem` description both contained the full renamed `SKY Keys [PrismRoll …]` name. Its direct `AXTextField` with description `name` also contained that full name. A separate `AXStaticText` with description `label` still read `Inst 2`. The old helper wrongly required this static label to equal the new track name.

The same capture showed that the destination's `audio plug-in` button exposes `AXPress` plus the application-specific action `Name:Open plug-in menu with legacy plug-ins Target:0x0 Selector:(null)`, but not `AXShowMenu`. The older supplied instrument-menu capture also records the native root as **AU Instruments**, followed by **S.K.Y. Studios → SKY Keys → Stereo**, not the previously assumed `Audio Units` label.

These are findings from the user's real captures, not an assumption that a new track name means an instrument was installed. The full private capture and its token are not committed to the repository; the regressions project its relevant shape into synthetic identity fixtures.

## Scoped fix

The helper now requires the exact selected Inspector track-name readback, exactly one matching direct Mixer strip, that strip's exact `AXLayoutItem` description, and exactly one direct `name` text field with the same full value. It ignores the separate static `Inst 2` label as an identity source. Prefixes, truncated names, source-track strips, bus strips and ambiguous matches cannot approve an instrument destination. A bounded readback wait allows the name field to update after rename.

For menu opening, the helper uses only `AXShowMenu` if currently advertised, or the exact captured custom menu action if that action is freshly advertised by the verified destination instrument slot. It never substitutes `AXPress` to open the old instrument's editor, and does not guess a mouse coordinate. Apple documents that CopyActionNames returns the object's actions and PerformAction accepts the action string [1][2]; the established public AXSwift implementation likewise forwards action strings to the native API [3]. The custom action's serialized token is host-specific, not a claim of a universal Apple identifier.

After dispatching once, the helper requires exactly one new Inspector-Mixer-owned AX menu and a foreground Logic hit-test that resolves to that menu or one of its direct rows. An acknowledgement, a menu hidden elsewhere in the global AX tree, or the existing PrismRoll editor is not accepted as menu-opening proof. The receiver then follows only the exact direct **AU Instruments → registered manufacturer → registered instrument → Stereo** branch. It retains local Inspector identities during menu traversal rather than scanning all hidden instrument/effect submenus.

Menu opening actions may return `cannotComplete` during AppKit modal tracking; as with Create, the helper observes the postcondition without repeating the action. Other errors stop. The prior one-Create limit, fresh-track ownership proof, numerical AU identity, file and hash validation remain.

## No-Terminal installation and test

This updates **only PrismRoll Logic Transfer**. Keep the PrismRoll 0.1.12 Audio Units installed. Quit Logic Pro and the helper, then double-click **PrismRoll-Logic-Transfer-v0.1.15-Hotfix.pkg**. The helper title must show **0.1.15**. This is an ad-hoc-signed, unnotarized development update; macOS may require renewed permission approval.

Use a fresh blank **Untitled** Logic test project with its initial PrismRoll source track. Do not repeat Create in the project containing the previous partial extra track. Load SKY Keys inside PrismRoll, choose the preset and create notes, then send that channel to the helper. Enable the experimental action and click **1. Create matching AU + restore captured preset** once. Leave the mouse and keyboard idle while it runs.

The destination must contain **SKY Keys directly in Logic's Instrument slot**, with the captured preset—not another PrismRoll instance. Once instrument/preset setup reaches its reported user-check state, drag **2 Drag MIDI notes** onto the same new track. Mute the original PrismRoll track when comparing playback so you hear only the destination. The source may be retained as a backup; the new destination must not rely on it.

If the helper stops, send the new **Shared transfer status** and a screenshot of the destination Instrument slot. Leave that track selected and use **Inspect Logic → Save diagnostic…** if another capture is needed. Do not repeatedly click Create.

## Validation boundary

Native policy regressions exercise the actual unchanged-label capture shape, exact selected-strip identity, source/bus/ambiguous rejection, captured menu-action selection, refusal of editor-only actions, and new-visible versus hidden/existing menu proof. macOS CI compiles the universal helper, runs its self-tests, tests cold/warm document opening and installs the helper-only PKG. These tests do not run Logic or SKY Keys. The actual custom menu action, native preset restoration and audible match still require this user's Logic test; this release does not claim completed automatic MIDI placement or universal Logic compatibility.

## References

[1]: https://developer.apple.com/documentation/applicationservices/1462053-axuielementcopyactionnames "Apple: AXUIElementCopyActionNames"
[2]: https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction "Apple: AXUIElementPerformAction"
[3]: https://github.com/tmandry/AXSwift/blob/main/Sources/UIElement.swift "AXSwift: native Accessibility action names and performAction implementation"
