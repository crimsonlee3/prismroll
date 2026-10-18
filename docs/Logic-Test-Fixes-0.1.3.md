# PrismRoll 0.1.3 — Logic test update

This development update addresses the latest Logic test feedback. It remains a partial implementation of the manual-based FL piano-roll and Channel Rack requirements, not a finished or 99%-verified recreation.

## Hosted plugin windows

The user located the previously hidden instrument window through macOS Show All Windows, establishing a detached-window/focus problem rather than a missing instrument. Native instrument editors now open as child panels inside PrismRoll's host-owned editor, not separate desktop windows. Closing a panel releases the native editor; Show plugin window recreates it. Large instrument interfaces receive scrollbars rather than a generic replacement. The vendor's instrument instance and preset remain loaded while its editor is closed.

This arrangement is covered by instrument-editor ownership/recreation regressions using a test instrument. Actual Skykeys and UADx Ravel native views still require testing in the user's Logic installation; their proprietary binaries and presets are not included in CI.

## MIDI recording and unwanted notes

PrismRoll captures an immutable copy of the incoming host MIDI, once per callback. Generated sequencer MIDI is not allowed to re-enter the recorder or a later callback chunk. MIDI FX forwards a live onset once rather than emitting the same ingress event again as generated output.

MIDI input defaults to **channel 1**, matching the green performer notes in the supplied screenshot. Choose another channel or All channels under Menu → Options when your keyboard uses different channels or MPE. The choice affects new input/recording; it does not erase existing purple notes. Note properties identify MIDI channel/color explicitly. The screenshot's one-Rack-channel arrangement rules out those purple notes being ghosts from another Rack row. RecordingEngine preserves incoming pitch and does not have a lower-note generation path. Their exact source remains unproven.

Apple documents that Logic's MIDI click object generates MIDI note events with configurable channel/note/velocity and output port. An audible audio metronome alone is not proof that those notes enter PrismRoll: a MIDI click output/loopback, existing region or another routed MIDI source would be needed. Channel filtering helps when the unwanted source uses a different channel; it cannot distinguish two sources already merged onto the same MIDI channel. See [Apple's MIDI click documentation](https://support.apple.com/guide/logicpro/midi-click-objects-lgcp554d8a3b/mac).

Freshly captured take notes appear in the piano roll, but are excluded from sequencer playback while REC remains armed. Existing accompaniment still plays. Turn REC off to make the new notes eligible for pattern replay; this prevents the growing take from becoming a second live-monitoring layer during recording. Completed takes remain one undo transaction. Sustain, all-notes-off and all-sound-off input are handled explicitly.

**Recommended workflow:** use Logic Play/cycle and its audio metronome, leave Logic Record off, and arm PrismRoll REC. Do not simultaneously record/replay the same part in a Logic MIDI region and PrismRoll. A plugin cannot reliably distinguish physical keyboard MIDI from region playback once Logic merges them into the same input stream.

## Four-beat count-in

COUNT beside REC cycles Off → 4 beats → 8 beats. When armed during playback, the count-in waits for the next four-beat bar boundary before counting; when armed while stopped, it waits for playback. Use Logic's metronome for the audible clicks. Early keyboard notes can still be monitored, but are not captured during pre-roll. Recording timestamps after the gate keep their actual musical position; they are not compressed to remove the pre-roll. This initial count-in uses four-beat bars; variable-meter count-in and an internal audio click remain future work.

## Editing and menus

The root piano-roll menu now organizes File, Edit, Tools, View, Helpers, Select and Options. Enabled actions use implemented operations; unavailable advanced FL tools are labelled unavailable, not presented as working. File includes native `.prismscore` save/open and standard MIDI import/export. Native scores preserve slide/expression fields and do not replace the loaded instrument. Proprietary FL `.fsc` import/export is not supported.

Undo/Redo and Quantize have visible buttons. Quick quantize uses current snap; the dialog supplies settings. Ctrl and Command aliases for core local edits are handled synchronously in the editor, and cut is implemented. Direct shortcut consumption is tested; macOS/Logic global menu interception still needs real-host verification. Text fields retain their own editing. Typing keyboard to piano is explicitly off by default and opt-in, with repeat suppression and separate recordable typed input rather than unconditional lower-note preview.

Ctrl/Command-drag selects notes; Shift-drag copies. The requested Alt-drag-copy alias works on note bodies when enabled. Alt edge-resizing and empty-grid placement still bypass snap. Right-button sweep deletion hits notes along the drag path and is a single undo gesture. A visible Slide toggle sits in the piano-roll header. Native slide sound remains specific to the internal sampler, not arbitrary hosted instruments.

Selected notes have a group stretch handle. It scales note starts and lengths together relative to the selection's left edge; half/double-duration menu actions are also available. Pattern length grows before normalization when stretching beyond the existing end, avoiding truncation. This differs from moving notes or extending every note by an equal duration.

## Drag MIDI to Logic

Drag the **DRAG MIDI** handle from PrismRoll onto the desired Logic instrument track. It prepares a private temporary `.mid` behind the scenes, with no save dialog or folder visit. Current-channel drag export contains one note track and no tempo meta-event, so it does not intentionally change Logic's tempo. A temporary cache retains files through asynchronous host import, then expires old generated files on a later drag.

MIDI carries notes, not the instrument or its preset. Load the matching instrument on the destination Logic track. Do not leave both the Rack pattern and imported region playing the same part unless you want doubled playback. Native sample slides/expression cannot be preserved as ordinary MIDI; use audio/bounce for those sounds. This update does not implement automatic Logic track creation, preset migration, or a coordinated split-all-and-disable-Rack operation.

## Slide, portamento and legato scope

The visible Slide control creates silent slide-controller notes that ramp overlapping voices in the same sampler/color group; duration is controlled by the slide note. The Portamento toggle creates ordinary played sampler notes with a short pitch transition from the preceding same-color voice. Rack channel menu → Sampler portamento time controls that transition (default 100 ms, range 1–2000 ms). The portamento prototype preserves ordinary polyphony and starts an independent note voice/envelope; it does not yet implement a monophonic, no-retrigger legato envelope mode. Quick legato adjusts note lengths to meet subsequent notes; it is not itself a pitch-bend command. Native slide/portamento behavior is not imposed on arbitrary hosted AU/VST3 instruments. Use their own glide/mono/legato controls until explicit compatible MIDI/MPE routing is implemented. Exact FL engine parity and every advanced menu option remain on the full feature backlog.

## Shortcut assignment

Menu → Helpers → Configure shortcuts opens a plugin-owned action selector and press-to-assign field. Bind stores the captured combination in the per-user mapping differences; an explicit warning says the key's old assignment will be replaced. Helpers → Reset keyboard mappings asks before restoring defaults. Search, full profile import/export, per-action reset and a richer conflict resolver remain on the original shortcut-editor backlog. When Typing keyboard to piano is on, unmodified piano keys take precedence over single-key tools, as FL documents; turn it off to use P/B/C/D/E/S/O as tools.

Count-in does not move Logic's playhead backwards or add a DAW pre-roll; AU APIs do not give this editor that transport-control operation. Notes retain their actual pattern phase after the four audible host beats, so a take begun after counting through the first bar can begin in the second pattern bar. Set COUNT off if you already arrange a count-in with Logic. A launch-origin/pre-roll workflow that starts the recorded score at a chosen bar remains a separate integration requirement.
