# Native Logic Pro drag research: AU/preset plus notes

**Answer:** the public documentation does **not** demonstrate a macOS Logic Pro track-header drop target that accepts either a standard `.aupreset`, a `.cst` channel-strip setting, or a Logic `.patch` and then creates a new software-instrument track with the identified third-party AU, restores its preset, and places MIDI notes. Treat that exact one-drag workflow as **unproven, not as a supported implementation contract**. The current MIDI drag is correctly interpreted as MIDI, so it cannot carry the rack's AU state; Logic’s documented Standard MIDI payload is events, timing/channel assignments, track names, markers, tempo, and copyright—not AU identity or AU state. [1]

This is not a claim that Logic cannot restore an AU or that no native workflow exists. Logic **does** automatically configure a track when the user selects a Logic Library patch: Apple defines a patch as the instrument, effects, Smart Controls, and routing for a track; a software-instrument patch includes an instrument plug-in and effects, and choosing the patch applies those settings to the selected compatible track. That is the demonstrated automatic AU/instrument-loading path, but it is a Library selection applied to a track, not an external-file drop which also deposits notes. [2]

## What Logic for Mac documents as drag inputs

Apple’s Mac guide limits “create track by drag” to **audio files, regions, and Apple Loops** dropped below existing tracks. An audio file creates an audio track; a region or Apple Loop creates the corresponding audio or software-instrument track. The special instrument-creation drop flow accepts audio files, audio/MIDI regions, and Apple Loops, but the resulting software-instrument choices are specifically **Quick Sampler, Alchemy, Drum Machine Designer, or Sampler**. For a dragged MIDI region, Logic first bounces it through the current track processing and uses the resulting audio in the selected sample-based instrument. This is real automatic plug-in insertion, but it is not an arbitrary-AU/preset resolver. [3] [4]

Apple separately documents Finder/All Files Browser `.mid` drops into the Tracks area. The release point sets the position and destination of the first imported MIDI track. When opening an SMF as a project, Logic can create software-instrument tracks and assign an appropriate GarageBand instrument by default, but the guide does not say it reads or honors an AU identifier/preset from the MIDI file. The documented SMF contents do not contain one. That distinction explains a default such as Studio Grand: it is a host choice, not an instrument assignment transported by PrismRoll’s note payload. [1]

The Mac Library lists **plug-in presets (`.pst`), channel-strip settings (`.cst`), Sampler instruments (`.exs`)**, plus Environment instruments/programs/banks. Its documented UI requires the corresponding item to be selected; for a plug-in preset, the user focuses the existing plug-in slot. Apple describes loading a plug-in setting from that slot’s Library focus, the plug-in Settings menu, or a Load Setting dialog. It does not document a Finder/plug-in-originated `.aupreset`, `.cst`, or `.patch` drop to a track header as a create-track operation. [5] [6]

## The three state formats are not a combined transfer format

An **`.aupreset`** is an Audio Unit state preset, not a track recipe. Apple’s Audio Unit technical note defines it as a stored `kAudioUnitProperty_ClassInfo` property list. The host first locates an AU state preset and restores it by setting that class-info property on an Audio Unit. For on-disk discovery, Apple says `.aupreset` files must be under Audio Presets folders organized by manufacturer and Audio Unit name to associate each preset with its AU. No MIDI regions, Logic track type, channel-strip routing, or create-track action are part of that contract. [7]

The AU identity needed to find an Audio Unit is an `AudioComponentDescription`: component **type**, **subtype**, and **manufacturer** four-character codes, with flags/mask. Public code confirms how an `.aupreset` producer commonly serializes this idea: `aupreset-generator` writes `type` (`aumu`), `subtype`, `manufacturer`, `name`, `version`, and a vendor state blob into an XML property list. This is useful evidence that a preset can identify a specific AU and state, but it is **not evidence that Logic accepts that file on a track-header drop**. It also cannot add MIDI notes by itself. [8] [9]

A **`.cst`** is Logic’s channel-strip setting. Apple says settings are specific to the channel-strip type and documents loading them from the Setting button or Library into a channel strip. A software-instrument `.cst` may therefore be a sensible *state* carrier for an instrument channel strip, but Apple does not document the file’s schema or any external-drag create-track behavior. The available public `toneparse` project calls `.cst`/`.patch` handling experimental and reverse-engineers binary chunks; it is not an Apple format specification or proof of interoperability. Its readme observes that a `.patch` is a folder with `data.plist` and a main `.cst`. [6] [10]

A Logic **Library patch** is the widest of the three: Apple says it can contain one or more channel-strip settings, routing, Smart Control/controller metadata, and—for software-instrument tracks—an instrument plug-in and effects. Apple’s stated content still does not include MIDI regions. It proves automatic instrument restoration *when the patch is chosen in Logic*, not automatic placement of notes or a Mac Finder-drag entry point. [2]

## Direct answer to the proposed `.aupreset` / channel-strip-setting drag

1. **Standard `.aupreset` drag:** **not demonstrated.** The standard gives Logic/AU enough state to restore a preset *after* an appropriate AU instance is selected or located through the preset system. There is no Apple evidence that dropping it on a blank track/header instantiates that AU, creates a software-instrument track, and adds a MIDI region. Do not implement this as a promised feature.

2. **Logic `.cst` or `.patch` drag:** **not demonstrated for macOS track creation.** Loading from Logic’s own Setting/Library UI is supported; Library patches demonstrably select an instrument plug-in on an existing compatible track. No official Mac documentation found shows an external `.cst`/`.patch` drag as an accepted track-header target, much less one that also imports notes. A `.cst` generator would additionally rely on an undocumented/observed binary format and version-sensitive host behavior.

3. **One native drag carrying arbitrary third-party AU + preset + notes:** **no evidence found.** None of the three state carriers is documented as including both regions and a track-creation instruction. The absence of documentation is not a proof that an undocumented Finder behavior can never exist; it is the reason a Mac acceptance test is required before any claim is made.

## Comparison: established products keep the payload boundary

**MASCHINE** is a strong comparison because it exposes a polished MIDI Dragger. Its official manual explicitly says the selected Pattern is rendered to a **MIDI file** and may be dropped on the OS target or directly into a host MIDI channel. A MASCHINE Pattern internally belongs to a Group and can include notes plus modulation, but the drag export is stated to be a MIDI file. The manual does not claim that its sound, sampled instrument, or plug-in configuration is instantiated in the DAW by that MIDI drop. [11]

**Blue Cat PatchWork** supports richer plug-in-rack state, but its documented drops occur **inside PatchWork’s own slots**. It accepts plug-ins moved between slots, Finder `.component`/VST files, and its saved `.plgnfo` files onto those slots; it can also host multiple synths in one PatchWork instance and save/recall PatchWork presets. This establishes a different, viable product boundary: one host-visible rack AU owns its internal instruments and state. It does not show PatchWork dragging a combined rack/pattern object to Logic to create a new Logic track with notes. [12]

The comparison matters because it shows that the desired *sound-state* convenience is feasible in a rack product, while an external MIDI drag still remains MIDI. It does not establish a hidden Logic payload that PrismRoll can emit.

## Implication for PrismRoll and the next validation

Read-only source inspection confirms the present drag calls JUCE `performExternalDragDropOfFiles` with the result of `createMidiDragFile` / `createMidiDragFileForChannels`; the MIDI exporter writes a `juce::MidiFile`. It is therefore correctly on the same host-facing side of the boundary as MASCHINE’s MIDI Dragger. No PrismRoll implementation source was modified and no build was launched for this research.

The practical result is **not** “only MIDI is possible.” It is: a reliable native-Language workflow has two separate operations—apply a known Logic patch/channel-strip state, then import or drag notes—or a project/template-level asset that already contains track state and regions. Neither has been evidenced as the requested single external drag.

Before adding `.aupreset`, `.cst`, or `.patch` export code, run a focused Mac matrix with a known installed third-party AU and a known preset: drop each file from Finder and from PrismRoll onto (a) empty track-header space, (b) a blank software-instrument track, (c) a populated software-instrument track, and (d) the Library/Setting controls. Capture whether Logic accepts the type, creates a track, identifies the exact AU, restores parameter/sample state, and places notes. Only a result that succeeds at all five should justify a single-drag claim. If it fails, retain MIDI drag as notes-only and expose a deliberately separate Logic-patch/template workflow rather than implying a standard has track-header semantics it does not document.

**Open unknowns:** the test matrix has not been run because this was read-only Linux research with no Mac/Logic control; Apple has not published a Mac external-drag type list that explicitly says “reject `.aupreset`/`.cst`/`.patch`”; and public reverse-engineering cannot establish Logic-version compatibility for authoring `.cst`/`.patch` files.

## References

[1]: https://support.apple.com/guide/logicpro/standard-midi-files-lgcpdf6a3851/mac "Standard MIDI files in Logic Pro for Mac"

[2]: https://support.apple.com/guide/logicpro/patches-overview-lgcp2bc4b02f/mac "Logic Pro for Mac patches overview"

[3]: https://support.apple.com/guide/logicpro/create-tracks-using-drag-and-drop-lgcpd1e675e5/mac "Create tracks using drag and drop in Logic Pro for Mac"

[4]: https://support.apple.com/guide/logicpro/insert-a-plug-track-drag-drop-lgcp7641a0e8/mac "Insert an instrument plug-in on a track using drag and drop in Logic Pro for Mac"

[5]: https://support.apple.com/guide/logicpro/choose-presets-and-other-files-in-the-library-lgcp82c0cc3a/mac "Choose presets and other files in the Library in Logic Pro for Mac"

[6]: https://support.apple.com/guide/logicpro/work-with-channel-strip-settings-lgcp35966da6/mac "Work with channel strip settings in Logic Pro for Mac"

[7]: https://developer.apple.com/library/archive/technotes/tn2157/_index.html "Audio Units how to correctly save and restore Audio Unit presets"

[8]: https://developer.apple.com/documentation/audiotoolbox/audiocomponentdescription "Audio Component Description"

[9]: https://github.com/mkuron/aupreset-generator/blob/master/aupreset_generator/aupreset.py "Public Audio Unit preset generator source"

[10]: https://github.com/vian21/toneparse "Experimental Logic Pro CST and patch parser"

[11]: https://docs.native-instruments.com/online-guides/maschine-mk3-manual/en/working-with-patterns-and-clips "MASCHINE working with patterns and clips"

[12]: https://www.bluecataudio.com/Doc/Product_PatchWork/ "Blue Cat PatchWork user manual"
