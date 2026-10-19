# Logic Transfer 0.1.13 — AU file-location hotfix

The reported 0.1.12 SKY Keys transfer passed exact installed-AU/preset/MIDI validation but stopped with “Validated AU asset URLs are not inside the selected validated transfer directory.” This was a receiver preflight bug, before its track-creation stage.

The AU format deliberately places `instrument.aupreset` and `notes.mid` directly in the validated transfer directory. The old receiver compared each file's parent directory against `root + "/"` as a strict descendant. A direct child's parent equals the root, so the valid flat bundle was rejected.

The corrected preflight compares canonical path components to the root plus each exact fixed filename. This accepts the intended direct children and rejects neighboring-prefix directories, outside files, wrong names and nested substitutes. Existing plain-file, SHA-256, native preset numeric identity, MIDI and installed AU registry checks remain in place before Logic operations. Native regression cases exercise the production path check, including spaces, Unicode, trailing slashes and escaping symlinks.

## Install and retry

This is a **companion-only hotfix**. Keep PrismRoll's 0.1.12 Audio Units installed. Save and quit Logic and quit PrismRoll Logic Transfer, then double-click `PrismRoll-Logic-Transfer-v0.1.13-Hotfix.pkg`. It updates only `/Applications/PrismRoll Logic Transfer.app` and retains a protected backup of an existing matching app. It does not alter Audio Units, projects or transfer bundles.

Reopen a blank Untitled Logic test project, then right-click the SKY Keys channel in PrismRoll and choose **Send instrument + MIDI to Logic helper…**. The helper title should show **0.1.13**. Enable the experimental action and try **1. Create matching AU + restore captured preset** again. If it advances, drag **2 Drag MIDI notes** to the newly created matching track. If it stops, report the new Shared transfer status rather than repeatedly requesting tracks.

There is no need to move the preset/MIDI files or recapture the source instrument just to bypass the old path check. Keep the transfer's three files together. The test still requires the receiver's captured English Logic Pro 11.0.1 surface, Accessibility approval and a blank test project. This fix does not prove later Logic menu/preset restoration or audible matching; those stages require the user's real Logic acceptance test.

The installer is an unsigned development package with an ad-hoc-signed universal companion. It is not notarized. No Terminal commands are needed.
