# Core shortcuts, routing, bounce and track-export specification

We should make **one FL-style Piano Roll/Channel Rack the main authoring interface**, with two sound destinations: instruments/samples hosted inside the Rack, and Logic instruments left on their own tracks with a lightweight MIDI FX receiver. Mixing and exporting must be first-class workflows, not features added after the editor is finished.

These are proposed product requirements based on the requested workflow and documented host capabilities. The custom plugin, receiver and export paths have not been implemented or tested. This document refines the earlier feature inventory and architecture; it does not remove the full Piano Roll target.

## Design constraint: recognizable FL appearance and behavior

The target is a close, familiar recreation of the FL Piano Roll and Channel Rack experience, not a newly styled sequencer merely inspired by FL. Use the user's supplied demo and a pinned FL reference build for visual and behavioral comparison. Keep the toolbar hierarchy and density, ruler, left piano keyboard, grid shading, note shapes and colors, selection/hover feedback, ghost-note treatment, lower event lane, scrolling/zoom controls and Rack row/step layout as close to that reference as practicable. Only small independently authored branding/icon details and necessary host-integration controls should depart from it; do not redesign the interface into a generic plugin, browser app or hardware-themed instrument.

Use independently written code and authored assets rather than copying Image-Line source, branding or extracted proprietary artwork. The present intent is personal testing rather than sale; that is not a conclusion that every IP consideration disappears. No extended commercialization/legal work is required to specify or prototype these engineering requirements, and no blanket legal-clearance claim is made.

The full manual-based Piano Roll inventory remains the feature target. Track each item explicitly as implemented, under test, planned or constrained by the host/instrument; do not omit core behavior under the label of an MVP or declare full parity after implementing only a grid and a few tools. Platform-dependent features must retain a visible requirement and explanation rather than silently vanish. An engineering proof can be small, but it is not the finished first usable version or a replacement for the requested feature set.

Treat the manual as the functional checklist, not a complete pixel/gesture specification. Match undocumented visual details and interaction thresholds through reference observation and user testing. Both appearance and working behavior must pass acceptance; neither compensates for failure of the other.

## 1. FL-default shortcuts, with a real shortcut editor

Use the official FL mappings as the default, including their macOS equivalents. For example, **Alt/Option+A opens Arpeggiate**, **Alt/Option+U opens the Chopper**, and **Ctrl/Command+U performs Quick Chop**. Alt+A is not the Chop shortcut. Also include Alt/Option+S for Strum, Alt/Option+Q for Quantizer, Alt/Option+R for Randomizer, Ctrl/Command+L for Quick Legato, Ctrl/Command+G for Glue and Ctrl/Command+B for duplication. The complete command set comes from the pinned FL reference version and its menus, not just these examples. [1] [2]

The proposed **Shortcuts** settings screen has searchable action names, a press-to-assign field, conflict warnings, reset-this-action/reset-all controls, and import/export of shortcut profiles. Ship an FL macOS profile and an FL Windows profile; macOS should default to the documented FL macOS bindings rather than silently replacing them with Logic bindings.

Keep stable command IDs separate from key combinations. A Chop menu item, toolbar action and keyboard shortcut must invoke the same command and share selection, preview and undo behavior. JUCE's command/key-mapping framework supports editable mappings, defaults and saved differences layered over those defaults. [3]

Keyboard behavior is contextual: Piano Roll, Rack, text field and hosted-plugin editor are different targets. Do not chop notes while someone types a preset name, and do not steal a child synth's typing shortcuts. FL itself documents context-sensitive shortcuts and the effect of typing-keyboard-to-piano mode. Modifier mouse gestures—snap bypass, copying, axis locks and related muscle-memory actions—need their own default/profile requirements, not merely keyboard command remapping. [1]

The plugin can handle keys delivered to its focused UI; it cannot guarantee overriding commands intercepted first by Logic or macOS. Provide a visible conflict/help policy and test both docked and floating editors. Preserve the requested FL-like appearance and interaction hierarchy; a general hardware-style aesthetic must not override this project's explicit visual reference.

### FL interaction fidelity is a release gate

The user's priority is working inside the Piano Roll as they would in FL, not merely seeing a similar grid. Default framework gestures must not replace FL-style behavior just because they are easier to implement. The reference is a pinned FL build and explicit tool/settings profile; where the manual does not specify exact behavior, compare an identical gesture sequence against that reference before declaring parity.

**Note interaction:** specify and test pointer-down, drag, release, double-click and right-click behavior for the active tool. Include placement, deletion, moving, edge resizing, clone-dragging, snap bypass and modifier ordering. Match the resulting notes and selection state, not only the screen position. Note audition must follow the reference's relevant tool/preview settings rather than making every click sound unconditionally.

**Selection and highlighting:** distinguish hover, selected notes, active channel, sounding notes and the keyboard pitch being previewed. Test single-note targeting, selection rectangles, additive selection, deselection, groups, overlapping notes and edits to an existing selection. Piano Roll and property lanes must agree about which notes are selected.

**Ghost channels:** show other channels' notes from our shared pattern document, preserve their timing and visible distinction from editable foreground notes, and implement the documented ghost-channel interactions through the command system. A ghost is not an accidentally editable copy. This does not imply that an AU can read arbitrary Logic regions; stock-instrument lanes represented in our document can have ghosts without querying the host's region database.

**Audible preview:** clicking or holding a Piano Roll keyboard key and previewing a note must reach that channel's actual instrument/sample, including the Logic-stock receiver destination. Releasing a held key, leaving the control, losing focus or changing the destination must clean up note-offs without stuck notes. Preview is transient monitoring, not an automatic insertion or recording of notes. Test while transport is stopped as well as playing; the intended Logic receiver configuration must prove that preview requests can be serviced when stopped. Do not substitute a generic built-in beep or require a physical MIDI keyboard to audition drawn notes.

**Editing feel:** test zoom/scroll anchoring, keyboard/grid alignment, note-edge hit areas, selection feedback, velocity edits, snap behavior and ghost-channel switching. Shortcuts, toolbar tools and mouse gestures must invoke the same underlying editing operations. The first playable Piano Roll should include these basic interaction paths and audible preview before expanding the hosted-instrument catalog or polishing export interfaces.

Acceptance uses matched phrases and repeatable actions in FL and our editor. Record the resulting note data, selection/highlighting and audition behavior, then have the user compare the working Mac/Logic build. A feature checkbox or similar screenshot alone is not acceptance. These are requirements; no interaction-parity or stopped-transport receiver tests have passed yet.

### Slide notes are a core version-one sampler requirement

The internal one-shot/sample voice engine must implement slide events, not replace them with ordinary retriggered notes or a decorative triangle. A slide starts when its event overlaps a sounding ordinary note, reaches its target over the slide-note duration, and does not create a new sounding voice. The sample playback position must continue through the pitch transition. Only notes of the same channel and color group are affected. For a chord, the topmost note supplies the reference interval so the chord moves together rather than every voice collapsing onto one pitch; the pitch offset remains after the slide event. If the original note ends early, its slide terminates early. Slide-note properties also define targets for the corresponding native voice-parameter ramps. Portamento remains a distinct note-transition behavior. [18]

The Piano Roll must expose slide mode with the familiar S shortcut, visible slide-note markers, editable durations/properties and undoable operations. Test isolated slide silence, upward/downward slides, duration-dependent speed, sample-position continuity, overlapping/color-separated chords, chained slides, original-note-end truncation, parameter ramps, project recall and rendered audio. Preserve slide data in the document and report loss on standard MIDI export. Generic hosted synths and Logic instruments do not automatically accept native FL slide semantics; unsupported mappings must be explicit, not falsely presented as full sampler-slide parity.

## 2. One Rack, with explicit destination types

Every channel row has a stable ID, pattern data and a destination. The proposed destination selector distinguishes **Hosted Instrument**, **Sample Player** and **Logic Track Receiver**. Reordering a row must not change its instrument, output or export identity.

Hosted instruments and dropped samples live inside the main AU instrument/VST3 instrument instance. Each receives its own scheduled MIDI. Its audio returns through the Rack mixer to a chosen parent output. There is no separate full Rack instance per hosted instrument. JUCE's plugin-host example and processor graph are useful public references for this internal hosting boundary. [4] [5]

Logic stock instruments remain in Logic because Apple does not expose them for ordinary third-party hosting. An external-destination Rack row represents a musical lane assigned to a receiver; it is not a claim that Alchemy has been loaded inside our Rack. The Unify developer describes this same hosting restriction. [6]

A small **Piano Roll MIDI FX** view can also use the common editor/engine directly on a Logic instrument track. That provides the piano-roll-only workflow without requiring the whole Rack. The central Rack plus receiver is the multi-channel workflow, not a requirement for every simple single-instrument use.

## 3. Logic receivers must survive offline bounce

The supported host topology is:

```text
Main Rack editor ── versioned pattern updates ──> Receiver's cached lane
                                                  │
Logic region / MIDI keyboard ──> Receiver MIDI FX ──┘
                                        │
                                        v
                             Logic stock instrument
                                        │
                                        v
                              Its Logic mixer strip
```

Logic documents MIDI FX processing on software-instrument channel strips before the instrument's audio path. Receiver output can therefore drive the instrument immediately below it without routing the audio through the main Rack. [7]

**Do not stream each playback note from the main Rack to the receiver.** A bounce may render tracks in a different order, render faster than real time, or omit the main Rack's audio path. Instead, synchronize immutable pattern data outside rendering. Each receiver keeps its own project-persisted playback snapshot and schedules events using its local host musical position and render context. No running editor, network service, virtual MIDI connection or processing-order assumption is required during rendering. This is our proposed design; Apple documents the relevant AU timing, state and offline interfaces, not this custom composite implementation. [8] [9]

The receiver state includes a plugin-generated Rack/session identifier, lane ID, revision, notes/controllers, loop rules, explicit timeline/launch origin and deterministic seed where needed. A group ID alone is insufficient after reopening a project. All active receivers should show their bound row and revision, with an explicit **Ready for bounce / Unsynchronized** status. A synchronization/readiness operation must confirm that they have the current committed data before relying on it in a bounce.

Rendering must handle a start in the middle of a phrase, tempo changes, seeks, cycle wrap, note chase and note-off cleanup. A receiver must work if the main Rack is closed, not processing, or excluded from the bounce. AU/Logic offline rendering makes this a meaningful testable target, not a guarantee before our receiver passes the tests. [9] [10]

For hosted Rack rows, incoming keyboard MIDI is routed to the selected internal row. For Logic-stock rows, live keyboard targeting initially follows Logic's selected/record-enabled instrument-track routing; the receiver handles what reaches its own strip. Clicking a central Rack row must not be advertised as automatically selecting or record-enabling a Logic track through AU APIs. Define and test this live-monitoring interaction explicitly. Keep pattern playback, live-through and recording modes separate to avoid duplicate notes.

**A normal bounce produces audio, not an editable MIDI track.** If the receiver emits the stored notes correctly during rendering, the Logic instrument produces the sound that is bounced. Keeping editable note data is a separate MIDI print/export operation. Native instruments must be rendered by Logic; the main Rack cannot privately render a Logic instrument it does not host. [7] [10]

## 4. Separate mixing without dismantling the Rack

The primary mixing path is a **multi-output instrument configuration** with a predeclared bank of output buses. A proposed **Mix / Export** control opens a workflow panel; the first action is **Separate Mixer Outputs**.

The user selects rows, assigns each to a distinct available stereo pair or an intentional group bus, and receives a readable assignment list. Reserve a sensible maximum output topology before implementing the wrapper; support grouping when the Rack has more rows than available outputs. Rows must remain audible and their routing explicit if the host activates only the main output.

In Logic, the first output pair uses the main instrument strip. Additional pairs become **Aux channel strips when the user clicks the instrument strip's Add (+) control**. These Auxes have their own mixing and processing paths. They do not contain separate Piano Roll/MIDI arrangement regions. [11]

This solves the mixing roadblock while keeping the Rack editable: route kick, snare and bass to different output pairs, create the corresponding Logic Auxes, then mix them separately. Stock Logic-instrument rows already produce sound through their own Logic instrument strips; they are not duplicated into Rack audio outputs.

Each internal sound is routed once by default. When a row is separated to an Aux output, do not also include it in a summed main output unless an explicitly labelled monitoring mode requests that. Preserve row identity, routing and gain/pan through project recall. Account for latency across parallel hosted instruments and report the parent latency correctly.

We cannot promise that the plugin automatically creates or names Logic Auxes through ordinary AU interfaces. The core can provide output assignment, guided setup and a reusable Logic template; host-specific automation is a separate capability to prove. PatchWork demonstrates nested audio routing and multiple outputs, but not unrestricted Logic project editing. [12]

## 5. Export editable MIDI tracks when composition moves into Logic

The second action is **Export MIDI Tracks**. It is different from Separate Mixer Outputs.

Offer **drag this row's MIDI**, **export selected rows as individual MIDI files**, and **export a multitrack Standard MIDI File**. Provide Export to Folder and Reveal in Finder as fallbacks. Files must be complete before a drag starts and remain available long enough for the destination to copy them. JUCE supports external file drag-and-drop and writing Standard MIDI Files. [13] [14]

The export dialog specifies pattern/range, repeat count or explicit duration, common timeline origin, row selection and controller inclusion. Export the resulting notes after Chop, Strum and other committed transformations. Where playback applies non-destructive timing rules, provide a clearly labelled option to bake the performed timing into the file. Every row must align to the same chosen origin rather than silently shifting its first note to zero.

Preserve standard note timing, duration, velocity and representable controller/pitch data. Provide a loss report for native per-note expression or instrument behavior not representable by the chosen MIDI format. Preserve the full original data in our project document; MIDI is an interchange copy, not its replacement.

Include tempo/meter metadata only where the engine actually owns or has obtained the relevant map. A plugin's current-block tempo is not the whole Logic tempo map. Do not invent a map, overwrite the destination tempo silently, or claim exact arrangement export without an explicit source for placement and timing.

**MIDI does not contain the synth or its preset.** The assisted Logic workflow is to create/select destination software-instrument tracks, load the corresponding instruments, restore vendor-compatible presets where possible, and drop/import the MIDI. Logic supports SMF formats 0 and 1; opening a multitrack MIDI file as a new project can create generic instrument tracks, but does not reconstruct our original child instruments. Current-project drop behavior must be tested at the intended target. [15]

A hosted VST3's opaque state is not automatically an AU preset for the same product. Logic needs a compatible AU version on an independent native track. If the vendor supports a cross-format preset, use it; otherwise retain the sound through a stem or our own instrument wrapper. An internal sample map likewise does not automatically become a Logic Sampler program. Exporting samples/mappings aids reconstruction but is not exact conversion.

For stock-instrument receivers, Logic provides a particularly useful native path: insert **Record MIDI to Track Here** after the receiver to print preceding MIDI-FX output into an editable region. After printing, switch the receiver to live-through or bypass its pattern generator so the stored pattern and printed region do not play twice. [16]

A one-click **Split into Native Logic Instrument Tracks**, including creating tracks and populating instrument slots, is not a general AU/VST3 capability. The honest core action is assisted export/import. A later Logic-specific adapter can reduce the host steps only if a supported mechanism is demonstrated. [8] [17]

## 6. Render stems when preserving the sound matters most

The third action is **Render Audio Stems**. Render each hosted Rack row or output group from the same start position, with a common range, chosen sample format, latency alignment and configurable effect tails. Add a reference mix and a manifest of row names, sources, routing and rendering settings.

The export should state whether stems include channel processing and whether shared effects are separate returns or deliberately included. Nonlinear shared effects mean individually rendered stems are not always mathematically identical to the full mix; avoid claiming otherwise. Random or non-offline-compatible child plugins require explicit warnings and a real-time fallback where supported.

For internal samples, offer managed asset copying or a portable sample package with the MIDI and mapping information. For licensed third-party content, copying/distribution must follow the relevant license. Missing plugins or samples should preserve the row and notes as a visible placeholder, not erase them.

Drag rendered files onto Logic audio tracks for independent mixing. Native Logic-stock rows are rendered on their Logic tracks using Logic's bounce workflow, not the Rack's private renderer. Stems preserve an audio result; they are not editable MIDI or an automatic reconstruction of the instrument.

All handoffs are nondestructive by default. Once imported/printed audio or MIDI is confirmed, offer **Stop Source Playback for Transferred Rows/Range**. Do not delete the original notes automatically, and do not disable an entire Rack when only one lane has been transferred.

## 7. What we should lock before broad implementation

The core contracts are: FL-default configurable commands and modifier gestures; one document shared by Piano Roll and Rack; one main instrument-hosting Rack; track-local stock-instrument receivers; offline-safe local scheduling and persisted receiver data; fixed multi-output mixing; separate MIDI and stem handoffs; explicit lost-feature reporting; and protection against doubled playback during transfer.

The **Mix / Export** panel therefore exposes three honest choices: **Separate Mixer Outputs**, **Export MIDI Tracks**, and **Render Audio Stems**. It does not use one vague “Split” switch for three different results. The naming can be refined, but the distinctions should stay.

Before the full UI build, run a small architecture proof with a dropped sample, two hosted instruments, one stock Logic instrument/receiver and at least two active output pairs. The required tests are:

- Invoke the FL-default Arpeggiate/Chop shortcuts, remap them, reopen the plugin and verify the profile; check text-entry and child-editor focus.
- Edit one pattern through Piano Roll and Rack without duplicate source data; undo a multi-note transform as one transaction.
- Play and record the MIDI keyboard on internal and receiver destinations without unintended layers or stuck notes.
- Bounce from the beginning and mid-song, with the editor closed and the main Rack audio path excluded; compare timeline behavior with live playback.
- Exercise tempo changes, seeks, cycle boundaries and multiple buffer sizes; save/reopen the main Rack and receivers in varying initialization orders.
- Separate audio output pairs and verify independent Logic mixing without double-routing or silent lost rows.
- Drag/export MIDI with correct alignment, print receiver output with Logic's recording command, and switch source playback off without destroying the editable source.
- Export aligned stems with tails, reload missing-asset placeholders, and verify the documented preset/format limits.

These are acceptance gates, not completed tests. They should shape the data model, state format, output topology and command registry from the start. Passing a small proof before broad feature development is not reducing the requested feature set; it prevents routing and export decisions from forcing a later rewrite.

## References

[1]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/basics_shortcuts.htm "FL Studio keyboard and mouse shortcuts"
[2]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll_menu.htm "FL Studio Piano Roll menu and tool shortcuts"
[3]: https://docs.juce.com/master/classjuce_1_1KeyPressMappingSet.html "JUCE configurable key mappings"
[4]: https://github.com/juce-framework/JUCE/tree/master/extras/AudioPluginHost "JUCE AudioPluginHost public source"
[5]: https://docs.juce.com/master/classjuce_1_1AudioProcessorGraph.html "JUCE processor graph"
[6]: https://forums.pluginguru.com/questions-about-unify-v1-0/using-logic-instruments-with-unify/ "Unify developer on hosting Logic stock instruments"
[7]: https://support.apple.com/guide/logicpro/use-midi-plug-ins-lgcef1c11e8f/mac "Logic Pro for Mac MIDI-plugin signal flow"
[8]: https://developer.apple.com/documentation/audiotoolbox/auaudiounit "Apple Audio Unit processing, state and host interfaces"
[9]: https://developer.apple.com/documentation/audiotoolbox/auaudiounit/isrenderingoffline "Apple Audio Unit offline rendering flag"
[10]: https://support.apple.com/guide/logicpro/bounce-in-place-overview-lgcpe2a9f868/mac "Logic Pro for Mac Bounce in Place overview"
[11]: https://support.apple.com/guide/logicpro/use-multi-output-instruments-lgcp4ff5d47e/mac "Logic Pro multi-output instruments and Aux channel strips"
[12]: https://www.bluecataudio.com/Doc/Product_PatchWork/ "PatchWork nested-host routing and preset workflows"
[13]: https://docs.juce.com/master/classjuce_1_1DragAndDropContainer.html "JUCE external file drag-and-drop"
[14]: https://docs.juce.com/master/classjuce_1_1MidiFile.html "JUCE Standard MIDI File support"
[15]: https://support.apple.com/guide/logicpro/standard-midi-files-lgcpdf6a3851/mac "Logic Pro Standard MIDI File import behavior"
[16]: https://support.apple.com/guide/logicpro/record-midi-to-track-lgcp423beea5/mac "Logic Pro recording MIDI FX output to tracks"
[17]: https://steinbergmedia.github.io/vst3_doc/vstinterfaces/classSteinberg_1_1Vst_1_1IComponent.html "VST3 component interface and state boundary"
[18]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm "FL Studio native slide-note and color-group semantics"
