# Logic Bridge: a safe on-demand PrismRoll-to-Logic prototype

**Recommendation.** Build this as a **local, explicitly invoked macOS helper** that receives a PrismRoll channel manifest, creates one tagged Logic software-instrument track, configures that new track, and imports the notes. This is technically plausible through Apple’s documented Accessibility API and Logic’s documented UI workflows. It is **not** a documented Logic host API for creating tracks, loading arbitrary AUs, or grouping the complete sequence into one undo. Treat the bridge as a version-profiled UI automation with hard preflight and abort rules, not as a transparent extension of `.mid`.

The current “Studio Grand” result is explainable without dismissing the goal: Logic documents Standard MIDI files as MIDI events, track names, markers, tempo changes, and copyright data; that documented interchange data does not constitute a Logic AU instance/preset snapshot. Logic also documents that opening a MIDI file automatically creates software-instrument tracks and assigns a GarageBand instrument by default. The bridge must therefore carry **host state alongside notes**, create/configure the destination first, and then import the notes. [1]

## What is supported, and what is only a prototype hypothesis

A native Swift helper can use the documented `AXIsProcessTrustedWithOptions`, `AXUIElementCreateApplication`, attribute queries, and `AXUIElementPerformAction` APIs to inspect and press accessible Logic controls. Apple explicitly documents that a press can fail because an element is unsupported, invalid, busy, or not fully implemented, so every UI step needs a bounded wait and a read-back test. [2] [3] Apple’s UI-scripting guide also documents inspecting an application’s element hierarchy and targeting named controls, menus, buttons, and text fields rather than blindly issuing keystrokes. [4]

The Logic UI operations needed by the proposal are documented. A software-instrument track can be created in the **New Tracks** dialog and an instrument selected there before Create; Audio Units appear in the appropriate Audio Units submenu after installation; and Logic documents MIDI-file import with File > Import > MIDI File. [5] [6] [1] These facts establish a usable UI path, not a stable automation contract for every control name, menu layout, or plug-in window.

Logic’s documented Scripter API does **not** replace this bridge: Apple describes it as JavaScript for building MIDI-processing plug-ins. It is useful inside a channel for MIDI generation/processing, but the cited API surface is not a documented host-control API for creating tracks or inserting/loading an arbitrary AU. [7]

Do not make either blanket claim about Logic’s AppleScript dictionary. Apple documents how to inspect the dictionary of the *actual installed app* in Script Editor; an error there establishes only that that installed app has no scripting terminology. The prototype should inspect and record the target build’s dictionary during compatibility profiling, and use any verified Logic command only as an optional fast path. The main design does **not** depend on unverified `tell application "Logic Pro"` terminology. [8]

## Payload contract: notes plus state, not MIDI alone

PrismRoll should expose a one-shot drag/drop payload such as a signed local file promise or a `.prismroll-channel.json` manifest. The helper opens only after the user drops that payload on the helper or chooses **Send to Logic**. It has no launch agent, folder watcher, global event tap, network listener, or persistent AX observer.

```json
{
  "schema": "prismroll.logic-bridge/1",
  "importId": "4f6bc4aa-3102-4a0c-aad9-54e0d269e2bd",
  "displayName": "Glass Pluck",
  "notes": {
    "smfURL": "file:///…/4f6b…/notes.mid",
    "sha256": "…",
    "start": "playhead"
  },
  "target": {
    "kind": "au",
    "au": {
      "manufacturer": "PrismRoll",
      "componentName": "PrismRoll Rack",
      "menuPath": ["AU Instruments", "PrismRoll", "PrismRoll Rack", "Stereo"],
      "componentVersion": "1.2.0",
      "preset": {
        "kind": "logic-channel-strip|au-preset|vendor-adapter",
        "url": "file:///…/preset",
        "sha256": "…",
        "expectedName": "Glass Pluck v4"
      }
    }
  }
}
```

The `sample` alternative replaces `au` with a local source-audio URL and hash, requested Quick Sampler mode, `rootKey` (MIDI 0–127), `tuneCents`, forward/reverse playback, Flex/follow-tempo values where applicable, and an explicit `mono` intent. No pathname, menu label, or preset name is trusted until the helper validates it against the payload hash and the visible target UI. The manifest must never ask the helper to overwrite or copy anything into an existing Logic track.

For an AU target, the helper should require a component identity and expected channel format, not merely the display name. It finds the matching installed item in the **new track’s** Instrument menu and rejects zero or multiple matches. Selecting the desired AU in New Tracks, before the track is created, is preferred: it prevents the default-instrument path rather than replacing Studio Grand later. Logic documents both instrument selection while creating a software-instrument track and the installed-AU submenu. [5] [6]

Preset restoration needs a declared strategy, because it is not generic across third-party AUs. The first prototype should support only these bounded cases:

- A known Logic channel-strip/Library setting, selected by an exact visible name and verified after load; or
- A standard AU/Logic plug-in setting that appears in the target build’s documented plug-in-settings UI; or
- A PrismRoll-specific adapter whose target bundle ID, plug-in version, AX control names, and post-load read-back have been tested.

A missing, ambiguous, version-mismatched, license-gated, or non-accessible vendor preset is a **stop**, not a reason to click a similarly named setting. The documented fact that Logic can work with plug-in settings and channel-strip settings does not prove that an arbitrary vendor’s proprietary preset browser is scriptable. [9] [10]

## Exact destination-track identity and transaction state machine

The helper must not emulate the unsafe public pattern of “select the last track.” The comparable `logic-automator` project imports a MIDI file, moves selection down a fixed five times, and later deletes its assumed last track. Its author also warns that Logic UI changes make the code obsolete and reports import/menu failures. That is useful evidence that UI automation is possible, and equally strong evidence for rejecting ordinal-track heuristics. [11] [12]

Use the following state machine instead.

1. **Preflight without mutation.** Confirm one frontmost Logic Pro process and project window, no modal dialogs, no recording/playback, a compatible `(Logic version, macOS version, UI language)` profile, Accessibility authorization, manifest hashes, and the exact AU/preset/sample availability. Enumerate the accessible track headers to confirm that the random token below is absent. If any required AX element/action is unavailable, stop before Create.
2. **Mint an identity.** Generate 128 bits of cryptographic randomness and a human-readable token such as `PRISM-4F6BC4AA`. Do not derive it from the channel name. Retain the prior header snapshot only for verification, not for choosing a track.
3. **Create exactly one track.** Drive the documented New Tracks dialog: MIDI + Software Instrument, number of tracks = 1, target AU or Quick Sampler selected, then Create. Immediately rename the *selected newly created* header to `PRISM-4F6BC4AA • Glass Pluck` using its accessible rename control. Logic documents track creation and renaming; the AX profile must confirm the header’s selected state and name. [5] [13]
4. **Prove identity before each mutation.** Re-enumerate headers. There must be exactly one matching token, it must be the selected track, and the token must not have existed in the preflight snapshot. Re-find its associated channel-strip/instrument control through the AX tree. If that proof fails, stop; never fall back to selected track, index, “last track,” or matching display name.
5. **Configure and read back.** Load the exact AU and declared preset, or Quick Sampler and source audio. Confirm the visible component/preset/sample name or an adapter-specific state fingerprint after every modal UI closes. The same token proof is required before importing notes.
6. **Import notes and finish.** Generate or stage a one-track SMF from the notes manifest and use the compatibility-profiled import sequence at the playhead. Logic documents the import command and that a dragged MIDI file’s drop point determines the destination of its first track. A File > Import target-selection behavior is not sufficiently stated in the user guide to claim it is universal. Therefore, use it only after the exact-version fixture proves that a one-track SMF lands on the tagged selected track; otherwise, do not execute a production import. [1]
7. **Receipt, not cleanup.** Verify the new region is on the token track, rename it with the same token, return a receipt containing the token, Logic version, component, preset/state fingerprint, note count, and warnings. Leave the token in the project so the user can identify the result. Do not delete a track on failure.

The public `logic-pro-automation` scripts provide the right implementation style for the AX layer: they walk Logic’s accessible groups by role description and description, find a visible menu button, and explicitly show an alert when it is not visible, rather than pressing a fixed coordinate. [14] Coordinate fallback, a blind global keystroke stream, and automatic retry across an unexpected dialog are out of scope.

## Notes, AU state, and Quick Sampler behavior

**Notes.** The bridge can preserve note timing, MIDI channels, and event data by generating a format-0 one-track SMF. The source MIDI file is only the notes/event leg; it is deliberately paired with the AU/sample state leg. Import at the playhead is a documented Logic operation. The prototype must disable tempo/marker import unless the manifest explicitly asks for it, and must reject a multi-track SMF in the first release to avoid unintentionally creating or filling another track. [1]

**AU Rack channel.** After the token track is proved, choose the exact menu path only if every item is present. Wait for the AU editor to finish loading, then select the declared supported preset route and verify the loaded name/fingerprint. A channel-strip setting can contain more than the intended instrument, so the first release should use it only on the newly created empty token track and should warn when the payload declares effects, sends, I/O, or automation outside the agreed scope.

**Sample channel.** Create the token track with **Quick Sampler** selected as its instrument, then use the documented Quick Sampler audio-import UI for the hashed local audio source. Apple documents One Shot mode’s Root Key, Tune, forward/reverse Playback, Flex, Follow Tempo, and Flex Speed controls. Root key and those playback controls can therefore be mapped where the AX profile exposes the named control and the helper can read the selected value back. [15] [16]

Do not claim universal setting equivalence. `mono: true` is mapped only when this Quick Sampler version exposes a verified voice/mono control and the read-back confirms the intended one-voice behavior. A “one voice” setting, a mono mode, and legato/retrigger semantics are not automatically interchangeable. Similarly, the helper must reject unsupported loop, slice, reverse, Flex, or tempo options rather than approximate them. The payload receipt should say **applied**, **not exposed**, or **unsupported on this Logic profile** for each setting.

## First-use permissions and privacy boundary

Use a native AX implementation rather than AppleScript/System Events for the primary path. On first explicit use, call `AXIsProcessTrustedWithOptions` with the prompt option and present an explanation that the helper will control visible Logic UI only while this import runs. Apple documents that this call reports whether the current process is trusted and can asynchronously inform the user when it is not. The user enables/revokes the helper in **System Settings → Privacy & Security → Accessibility**. [3] [4]

An **Automation** grant is separate and should not be requested by the AX-first prototype. If a future optional AppleScript/JXA fast path sends Apple events to Logic or System Events, macOS asks the user to allow it and lists the decision under **Privacy & Security → Automation**. A sandboxed sender additionally needs the Apple-events entitlement to prompt other apps. Request it only for that optional path, name the recipient app in the UI, and work correctly without it. [17] [18]

The helper should receive the drag payload and sample/preset files through user-mediated drop/open access, use security-scoped access if sandboxed, and stage only per-run temporary copies. It should not scan the user’s disk, inspect unrelated projects, require Full Disk Access, or install a background service. No user Mac was changed, typed into, built on, or monitored while preparing this report.

## Safety contract and concrete prototype scope

**Non-negotiable contract.** One invocation handles one immutable manifest and one unique token. It never chooses an existing track by index, selection, name similarity, or “last track.” It performs no delete, replace, save, overwrite, or project-close action. It only mutates the token track it just created and only after token proof. Any unexpected dialog, focus loss, AX error, UI-language/profile mismatch, unverified preset, ambiguous AU, or missing read-back causes an immediate stop with the token and phase reported.

**Undo rule.** A series of UI operations is not automatically one Logic undo item, and neither the Apple documents nor the public automation code demonstrate a supported API for grouping track creation, AU/preset loading, sample import, and MIDI import into one undo. The prototype must therefore enforce this gate: on each supported Logic build, run the complete sequence first in a disposable fixture project and verify that **one Logic Undo** removes the entire tagged import. Only a passing, recorded fixture profile can enable a production run. If the current build creates several undo entries—as is plausible—the release must stop before modifying a production project rather than claim atomic undo. This is an intentional limitation, not an assertion that Logic automation is impossible.

A useful time-boxed prototype is a small, signed Swift app with: payload validation and SMF staging; a direct AX adapter for one English-language Logic build; an AU menu adapter for PrismRoll Rack; a known-good named PrismRoll preset; a Quick Sampler One Shot adapter for root key, tune, forward/reverse, Flex, and follow-tempo; token verification; per-step screenshots/AX receipts; and a disposable-project compatibility test. It should initially reject multitrack MIDI, vendor-private preset browsers, sample modes other than the tested mode, and all fields without read-back. Expanding coverage means adding tested adapters and version profiles, not broadening guesses.

**References**

[1]: https://support.apple.com/guide/logicpro/standard-midi-files-lgcpdf6a3851/mac "Standard MIDI files in Logic Pro for Mac"
[2]: https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction "AXUIElement Perform Action"
[3]: https://developer.apple.com/documentation/applicationservices/1459186-axisprocesstrustedwithoptions "AXIsProcessTrustedWithOptions"
[4]: https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/AutomatetheUserInterface.html "Automating the User Interface"
[5]: https://support.apple.com/guide/logicpro/create-tracks-lgcpff5da064/mac "Create tracks in a Logic Pro for Mac project"
[6]: https://support.apple.com/guide/logicpro/work-with-audio-units-in-logic-pro-for-mac-lgcp22a0dab0/mac "Work with Audio Units in Logic Pro for Mac"
[7]: https://support.apple.com/en-my/guide/logicpro/lgce3905a48c/10.7/mac/11.0 "Scripter API overview in Logic Pro"
[8]: https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/OpenaScriptingDictionary.html "Opening a Scripting Dictionary"
[9]: https://support.apple.com/guide/logicpro/work-with-plug-in-settings-lgcp4dcb0092/mac "Work with plug-in settings in Logic Pro for Mac"
[10]: https://support.apple.com/guide/logicpro/work-with-channel-strip-settings-lgcp35966da6/mac "Work with channel strip settings in Logic Pro for Mac"
[11]: https://github.com/gzinck/logic-automator/blob/main/logic.py "logic-automator Logic UI source"
[12]: https://github.com/gzinck/logic-automator "logic-automator README"
[13]: https://support.apple.com/guide/logicpro/rename-tracks-lgcp591273b9/mac "Rename tracks in Logic Pro for Mac"
[14]: https://github.com/geofftaylor/logic-pro-automation/blob/main/scripts/Set%20Tracks%20Command-Click%20Tool%20By%20Name.applescript "Logic Pro Accessibility AppleScript example"
[15]: https://support.apple.com/guide/logicpro/add-audio-to-quick-sampler-lgcpc1e3525a/mac "Add audio to Quick Sampler"
[16]: https://support.apple.com/guide/logicpro/one-shot-mode-lgcp35eefd58/mac "Quick Sampler One Shot mode in Logic Pro for Mac"
[17]: https://support.apple.com/en-uz/guide/mac-help/mchl108e1718/mac "Allow apps to automate and control other apps"
[18]: https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.automation.apple-events "Apple Events Entitlement"
