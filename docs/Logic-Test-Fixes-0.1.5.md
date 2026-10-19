# Logic test fixes — PrismRoll 0.1.5 development update

## Reported issues and target behavior

Two-bar Logic cycle playback must repeat a chord placed exactly at the first beat with no deliberate silent padding, even when the authored PrismRoll pattern is four bars long. Ordinary loop boundaries must not issue All Sound Off or discard sample/plug-in tails. Count-in pickup must accept an on-time key at the downbeat, preserve live monitoring across capture start, and clamp a slightly early held key to the first beat rather than silently dropping it.

The editor gains explicit Follow DAW / Whole Pattern / Custom loop controls and a horizontal position slider. A custom internal loop follows Logic tempo/transport but does not move Logic's cycle locators. The authored score stays intact. Quantize grid selection gains an explicit musical-division picker alongside the slider and strength control.

The Rack length extends through 1, 2, 4 and 8 bars with paged access to all steps, a fill-every-two-steps hi-hat action, and independent multi-row selection for MIDI dragging. Logic's Note Repeater should continue to pass physical repeated note-on/off events through recording without duplicates or extra click notes.

## When another Logic track is selected

A temporary loss of host timing must not switch a running sequencer to the stopped local transport. This can be covered by processor tests. If Logic suspends the Audio Unit itself, no callback code can produce sound while it is not called. Apple documents that inactive tracks may have their plug-ins unloaded and provides a per-project setting to disable dynamic loading: File > Project Settings > General > deselect “Only load plug-ins needed for project playback.” This is a diagnostic/workaround, not a confirmed diagnosis of this user's project.[1] A MIDI region or appropriate track monitoring can also keep a track relevant to playback, but avoid feeding duplicate note data into PrismRoll.

## MIDI and instrument transfer

Dragging ordinary MIDI creates notes, not a Scorch instance, its preset, or a Quick Sampler sample assignment. Dropping onto a Logic track that already contains the intended instrument preserves that track's instrument; dropping into empty track space lets Logic choose a default instrument. The portable AU/VST3 drag workflow is not a host track-creation API.[2]

For a sample, Apple's supported workflow is an audio-file drag into Quick Sampler's Optimized or Original drop zone, or onto the track-header area to create a sampler track. Then drag the MIDI onto that configured track.[3] “Optimized” changes tuning, loudness, length and loop settings, so it is not a bit-identical transfer of PrismRoll's sampler behavior. A future one-action instrument/preset migration requires a dedicated Logic bridge or template workflow, not a misleading promise about .mid files.

## Verification status

Implementation and native/Mac regression results are recorded during the build. A successful AU validator run is not proof of behavior with every third-party plug-in or of complete FL parity.

## References

[1]: https://support.apple.com/en-us/101962 "Apple: About dynamic plug-in loading in Logic Pro for Mac"
[2]: https://forum.juce.com/t/midi-generation-on-daw-track/45102 "JUCE: MIDI generation on a DAW track and host API limitations"
[3]: https://support.apple.com/en-us/102041 "Apple: Edit and play single samples with Quick Sampler"
[4]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm "Image-Line: Piano roll navigation and time selection"

## Recording pickup and monitoring

The pre-count gate opens at its exact sample boundary. A physical key pressed within 60 ms before that boundary and still held is captured once at the first beat; earlier warm-up notes and notes released before the boundary are not added. The same input note is monitored only once. Starting the sequencer after the pre-count no longer wipes live keyboard voices or sends a second all-sound-off at the boundary. Interface buffers and a hosted instrument's own latency still apply to audible response; this is not a zero-latency promise.

A brief missing host position preserves the last valid playing state, tempo, clock and declared cycle instead of falling into stopped local playback. If Logic completely suspends processing or deactivates the track, the plug-in cannot render audio until Logic calls it again; use the documented project-loading setting as a diagnostic.

## Cut itself for native samples

Right-click a sample channel and toggle **Cut itself**. A new note fades older voices on that same channel over the existing short anti-click ramp, across pitches and note colors. Other Rack channels remain independent. Slide-control events do not retrigger or choke the base voice, and native portamento retains the preceding pitch. This is a native sampler behavior; set mono/choke options inside a third-party instrument for its own voices.

Newly loaded samples whose filename contains “808” default to Cut itself on. Other newly loaded samples remain polyphonic. The flag is saved with the project and undoable from the channel menu. Older saved projects missing the flag preserve their previous polyphony; enable it explicitly on an existing 808 channel after updating. No hidden waveform normalization or hard limiter is added; adjust Rack/mixer gain for appropriate headroom, including the user's preferred roughly -18 dBFS working level where appropriate.

## Follow-up feedback in this build

The piano-roll header has clickable Pencil, Paint, Slice, Delete, Select, Mute, Playback and Zoom icons with highlighted active mode and FL key tooltips. The Chopper dialog is Option/Alt+U; Command/Control+U remains FL-style immediate Quick Chop. Live visual tool previews are being added so division/strength changes can be inspected on the notes before Apply; Cancel must leave the authored pattern and playback untouched, and Apply must be one undoable edit. Tool cursors must identify their active editing mode while preserving resize/stretch cursors at handles.

The Rack gains Delete channel in its context menu. Deletion removes that row’s sequences across patterns, preserves neighboring row/instrument ownership, and can be undone with the same hosted instrument restored—not just its name. Undo/Redo now retain runtime instrument owners with their data snapshots.

The hosted-loader investigation found a concrete replacement bug: a fresh instrument could be given a previous instrument’s saved state. The corrected loader separates fresh loads from same-instrument project recall and checks/re-enables a usable output bus before final preparation. Native/fake-host regressions will cover these mechanisms; compatibility of every user-installed instrument still requires Logic testing. If Logic itself suspends an empty instrument track when another track is selected, a plug-in cannot process audio while the host gives it no callbacks; keep an active region on the PrismRoll track for that host-specific case.

The complete-channel transfer recognizer and payload writer are implemented as a prototype foundation. They carry source kind, exact plugin description/state or durable sample reference, MIDI and native note attributes. This is not an already-working automatic Logic track importer; a Logic companion and real-Mac validation are the next stage. VST3 state is never mislabeled as an interchangeable AU preset.

### Final implementation details

Chopper and quantize controls now regenerate the visible notes from one original GUI-only snapshot. Audio/recording data stays unchanged until Apply. If another recording or external edit changes the pattern during preview, Apply refuses to overwrite it. Option/Alt+U opens Chopper; Command/Control+U applies immediate Quick Chop. Pencil/paint/slice/delete/select/mute/playback/zoom use distinct cached vector cursors, while applicable note edges retain the horizontal resize cursor.

Fresh hosted loads clear incompatible prior state; project recall alone restores matching saved state. The loader negotiates and enables a usable mono/stereo main output after state restoration, prepares for the actual supported block capacity, and cancels obsolete asynchronous loads. Deletion and Undo/Redo also invalidate stale pending load callbacks.
