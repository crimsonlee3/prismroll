# PrismRoll 0.1.1 — fixes from the first Logic test

The first interactive Logic test of 0.1.0 exposed glitchy audio, unusable velocity dragging, tools hidden behind the plugin window, confusing demo channels, difficulty shortening and zooming notes, decimal snap labels, a BPM button that cycled values, and an unhelpful instrument file chooser. It also exposed a missing core requirement: keyboard MIDI recording into PrismRoll's own piano roll. Passing Apple AU validation did not establish these interaction requirements.

## Confirmed source defects

The velocity lane's click rectangle used `removeFromBottom(0)`, producing an empty rectangle. Visible velocity stems therefore had no clickable lane. The old resize minimum also enforced the snap value even while Option/Alt was held.

Every published document edit cleared sample voices and reset the scheduler. The scheduler independently treated each revision as a seek. Drag gestures could therefore repeatedly restart sounding samples; fresh latency buffers also discarded delay history. These are plugin defects, not evidence that the user's audio interface or Logic buffer settings are wrong.

Transform dialogs were independent top-level windows, not contained in the AU editor. Their values were captured only at destruction, making correctness depend on callback ordering.

## Changes in this build

Velocity stems use the painted lane's geometry and are directly clickable/draggable. Gestures use one undo transaction. Right-edge resizing has a cursor cue, Option/Alt bypasses snap, finer grids and snap-off are available, and new notes remember the last resized duration. Separate horizontal and vertical zoom controls are visible.

Compatible document edits preserve sample position, in-flight slide state and latency history. Note velocity/pan changes ramp rather than restarting the voice. Deleted or muted voices release; replacing a sample clears old raw-pointer voices before their owners retire. Sample replacement is safe, not a promise of a seamless crossfade. Short attack/release envelopes reduce abrupt voice-edge clicks, and non-finite source samples are sanitized. No hard limiter was added to conceal the underlying problems.

Tool dialogs are owned child components of the editor. Values are captured before applying results, and Cancel does not edit the document. Snap labels match the musical menu names rather than displaying decimal beat values. Local BPM is typed and validated; Host BPM is read-only and follows the reported host tempo. Tools and exports are grouped in menus rather than unrelated toolbar buttons.

New instances open with one Sampler and a blank pattern. A quiet original sine preview makes piano-key audition audible before loading a sample. The multi-channel slide example is an explicit, undoable Load slide demo action. Existing saved projects retain their notes, samples and names.

The Channel Rack uses a more FL-familiar compact organization: enable LEDs, actual pan/volume drag controls, output numbers, channel-name buttons, selection indicators and small steps grouped in fours. The artwork is independently drawn; this is not a claim of 99% visual or behavioral parity.

## Keyboard recording

Record arms PrismRoll's own capture engine. In Host mode, arm and start Logic transport. Arming does not toggle Logic's Record button. In Local mode, the editor can start its own transport when arming. Incoming MIDI is overdubbed into the selected Rack channel; held notes retain the channel selected at note-on.

Capture includes MIDI pitch, velocity, release velocity, MIDI channel/color, sample-offset timing, chords and CC64 sustain. Notes are completed on key/pedal release or transport stop and then appended on the message thread. Notes crossing a pattern boundary are split into loop-fitting pieces. A bounded lock-free queue prevents the audio thread from editing project data; overload is reported rather than hidden. One armed take has an undo checkpoint.

Capture records incoming MIDI, which can include notes from a Logic MIDI region as well as the keyboard. It is not exclusively a hardware-input detector. Recording in Logic alone still writes Logic's region, not PrismRoll's internal document; arm PrismRoll to record into its roll.

## Instrument selection

The macOS Instrument menu lists registered AU instruments by name/vendor without instantiating every plugin during discovery. Selection goes through the asynchronous host loader. Generic AU/VST3 browsing opens conventional system or user plugin directories, not an arbitrary session folder. MIDI/stem exports are explicitly separate from loading an instrument.

Logic's private built-in instruments are not offered as internally hostable plugins. To drive them, use the MIDI FX AU before the instrument on its Logic track. Internal hosting belongs to the PrismRoll instrument AU; the MIDI FX interface disables that audio-hosting path.

## Test and observation boundaries

Run headless engine and recording tests, processor comparison against uninterrupted reference audio during edits, sample replacement/deletion safety checks, and actual JUCE mouse-event tests for velocity and short-note resizing. Verify dialog containment/cancellation, processor-to-document recording and one-take undo. The Mac runner must compile the new universal binaries, run tests and Apple validation, and build/install the native double-click PKG from those binaries.

Mac remote control continued to return an authorization error. The assistant has not watched the user's screen, listened to their audio, inspected their Logic session or changed the interface/buffer settings. A screenshot and an audio-bearing screen recording were requested. This is a targeted correction, not a claim that every reported distortion or host-specific issue is resolved. Hardware recording, host focus, offline bounce, third-party plugin compatibility and full FL parity still need real Logic acceptance testing.
