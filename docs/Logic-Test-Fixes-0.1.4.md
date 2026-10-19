# PrismRoll 0.1.4 — four-bar pre-count and piano-roll workflow fixes

## Recording should start at pattern bar one

The reported workflow is valid: choose COUNT 4, arm PrismRoll REC, then press Logic Play. Version 0.1.3 only gated incoming MIDI. It did not generate a click or hold the pattern transport, and it kept absolute host phase after counting. Its earlier local test used a one-bar pattern, which accidentally wrapped the four-beat offset back to zero and missed the four-bar failure.

The new acceptance case uses a sixteen-quarter-beat pattern and a fake real host transport, not a one-bar loop. Before host Play there is no count progression. On host Play, four quarter-beat clicks should sound from the Rack AU's main stereo output while the internal pattern stays at bar one and its recorded capture remains disabled. At the exact end of the fourth beat, pattern playback and recording start at internal beat zero. A note played at host beat four must have score start zero and keep its true duration. Sub-block boundaries and a nonzero host start must preserve the same behavior. Stopping and restarting with REC off returns to normal host-phase playback so a recorded first-bar note does not retain a count-in gap.

Logic's playhead and other Logic tracks still advance during this internal pre-count; the plugin cannot rewind or suspend the DAW through an AU transport callback. The audible click is audio-only and is never sent to the MIDI recorder or as metronome MIDI notes. The MIDI FX component has no audio output: its visual pre-count uses Logic's audible metronome, with the same pattern-relative recording start. Use one audible click source to avoid doubled clicks. Full host-wide Logic pre-roll coordinated with Logic Record is a separate integration path, not claimed here.

## Keyboard transposition and musical controls

Image-Line documents Shift+Up/Down to move piano-roll selections by semitone and Ctrl/Cmd+Up/Down to transpose an octave [1]. The requested optional Logic-style profile uses Option+Up/Down for semitones and Shift+Option+Up/Down for octaves [2]. These are local piano-roll editing operations and must be undoable. They do not install global keyboard hooks or replace Logic's shortcuts while Logic has focus.

Tool timing divisions should use recognizable straight/triplet musical labels rather than raw decimal beat values. Strength remains a percentage slider because it is a relative amount, not a rhythmic rate. The editor also needs normalized marquee rectangles for all four drag directions, four complete visible bars on first opening, external sample-file drops onto rows or empty Rack space, and a subtly differentiated Rack tint with a discoverable +ADD button.

## Instrument transfer and slides

Standard MIDI drag carries notes, timing and supported MIDI metadata, not the complete AU/VST instrument instance or its preset. Drop onto an existing Logic instrument track with the desired instrument already loaded to avoid Logic choosing its default instrument for a newly created track. Automatic recreation of a Logic channel strip/Quick Sampler with the Rack instrument state is not claimed; that would require a separate host-specific session/preset transfer route.

FL itself limits its special slide/portamento flags to native FL instruments; the manual says VST instruments require pitch automation instead [3]. PrismRoll's native sampler can interpret its slide notes directly. Arbitrary hosted instruments would need explicit pitch-bend-range matching, or negotiated MPE/per-note expression support for independent polyphonic slides. Global pitch bend moves every held note on its MIDI channel and is not a drop-in equivalent to independent FL slides. No universal hosted-instrument slide support is claimed in this update.

## References

[1]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/basics_shortcuts.htm "Image-Line official keyboard and mouse shortcuts"
[2]: https://promixacademy.com/blog/logic-pro-piano-roll-shortcuts/ "Logic piano-roll transpose shortcuts"
[3]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm "Image-Line piano roll, slides and portamento"

## Velocity painting and instrument response

The velocity lane should accept left-drag sweeps even when the initial click is between stems. Every crossed onset should take the interpolated pointer-height velocity; one sweep should be one undo transaction. Note-click audition should use that note's stored velocity instead of a fixed 0.8 preview value. Scheduled note-on velocities and actual sampler gain are covered by a dedicated regression fixture, not just by checking the drawn stem height.

MIDI note velocity describes the onset of a note. Editing a held note's stored velocity does not universally change a third-party instrument's already-sounding voice; restart playback or audition the edited note to hear its new onset. Instruments/presets can map velocity to volume, timbre, both, or neither. PrismRoll should send correct MIDI velocity but cannot force a preset to respond to it. Sampler live-edit gain smoothing remains supported.

## Transport and regression coverage

The pre-count clock is temporary: normal stop/restart and a genuine host seek return playback to Logic's actual timeline. A declared Logic cycle wrap preserves the pattern-relative capture clock instead of repeating the count-in or relocating newly captured notes. Repeated Play during a pending pre-count starts a new full count. The custom pre-count remains an internal Rack/MIDI FX function, not a global Logic count-in.

Focused regressions cover four-bar pre-count, nonzero host start, exact partial-buffer boundaries at 120 and 100 BPM, cancellation/rearming, direct host seeking, declared cycle wraps, and 3/4 display metadata. Separate real-editor regressions cover four full visible bars on opening/resizing, discrete 1/2/4/8/16-bar fit, both transpose profiles, all marquee directions, horizontal and vertical velocity gestures, one-gesture undo, WAV file drops, and musical tool labels. Test results and AU validation are recorded by the macOS package pipeline; they do not constitute testing every third-party instrument or full FL parity.
