# Logic Transfer 0.1.14 — Create reply reconciliation

The user's 0.1.13 SKY Keys test created a new Logic software-instrument track containing PrismRoll, then stopped with `AXPress failed for Create: -25204`. The status retained only the preflight stage. The captured preset/MIDI path check and Accessibility gate had already passed. The helper had not reached the exact SKY Keys instrument-selection stage.

Apple documents that `AXUIElementPerformAction` can return `kAXErrorCannotComplete` when an action callback performs modal processing or does not reply before the AX timeout. It does not necessarily mean that the action failed [1]. Repeating a non-idempotent Create action could create another track, so this receiver does not retry it.

## Scoped correction

The AU and experimental sample receivers share a transaction-local Create attempt that dispatches once at most. The project-mutation-possible marker and requested-stage record are set immediately before dispatch, including when the reply is uncertain. Only success and `cannotComplete` enter read-only reconciliation. Other action errors stop conservatively, without a second Create press.

Only the unique, foreground verified New Tracks sheet's Create button receives a two-second reply timeout; this is not a system-wide timeout change. The subsequent polling has an eight-second observation target, with individual AX calls bounded by their existing timeouts. It requires the sheet to close, every original header identity to remain, and exactly one new header to appear. Duplicate identities, additional tracks or replaced originals cannot approve a destination. The captured Inspector's name-based selection proof also requires a unique destination name; ambiguous same-named tracks stop rather than risking an existing strip.

Only after the fresh selected-track proof passes does the AU route name that new track with its transfer token, select the exact registry-validated SKY Keys AU, and dispatch native preset loading. Standard MIDI remains a separate user drag. An inherited PrismRoll/default instrument, an AX reply, a renamed track or a preset label alone is never declared proof of a matching audible transfer.

The regression uses injected AX replies and typed snapshot fixtures to exercise the production policies. It simulates success and a physically effective Create with a lost reply, delayed readback, no effect, unsupported actions, duplicates, extra tracks, missing originals, an open sheet, unselected targets and ambiguous names. These are native policy tests, not a claim that CI ran Logic or SKY Keys.

## Install and test without Terminal

This is a **helper-only update**. Keep the PrismRoll 0.1.12 Audio Units installed. Save/quit Logic and quit PrismRoll Logic Transfer, then double-click `PrismRoll-Logic-Transfer-v0.1.14-Hotfix.pkg`. The updated helper title must show **0.1.14**. macOS may request approval again because this is an ad-hoc-signed development build.

Start a fresh blank **Untitled** Logic test project, with at most its initial PrismRoll track. Do not reuse a project containing the previous partial extra track for this automatic test. Send the SKY Keys channel from PrismRoll, enable the experimental action and click **1. Create matching AU + restore captured preset** once. Leave the keyboard and mouse idle while it observes Logic. There is no automatic deletion, save or project closure.

The new track should eventually have **SKY Keys** in its Instrument slot, not merely a PrismRoll instance. If preset setup reaches its awaiting-audio-check state, drag **2 Drag MIDI notes** onto that new track and compare playback with the source. If it stops, send the new **Shared transfer status** and the destination Instrument slot; do not repeatedly request additional tracks.

The existing English Logic Pro 11.0.1 capture/blank-project gates, exact AU identity, asset hashes and file checks remain. This update removes the reported premature Create-reply stop; later AU menu, preset and sound-state stages still need a real Logic acceptance test. The universal helper and unsigned development installer are not notarized.

## References

[1]: https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction "Apple: AXUIElementPerformAction and cannotComplete replies"
