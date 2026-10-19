# Per-channel transpose and white-key scale mapping

**User request:** 2026-10-19 11:43 JST. Added functionality, not implemented in the supplied 0.1.6 code. The user wants a Logic-track-inspector-like pitch control on each Rack instrument so their physical keyboard can stay in a familiar fingering while that individual instrument sounds in another key. This is NOT the existing selected-note octave/semitone editing shortcut.

## Musical distinction to preserve

A chromatic transpose moves every note by a constant number of semitones; it does not change a major chord into a minor chord. A C-major shape moved down one semitone becomes B **major**, not B minor. Playing an A-minor shape and moving it up two semitones produces B minor. To play C-major white-key shapes and hear a B-minor result requires a separate degree-based **white-key scale mapping** mode.

Concert tuning (e.g. A = 440 Hz), audio sample rate (e.g. 44.1 kHz), sample root note and musical key are different settings. Transpose must not change the audio sample rate or silently rewrite a sample's root metadata. Presets and one-shot files are not all inherently tuned to C.

## User-facing controls

Add a compact per-row setting or FL-familiar channel-settings inspector with:

- **Transpose**: signed integer semitones, default 0, initially -24 to +24 (two octaves); type a value, use a drag/step control and reset easily. Show `-12 st`, `+2 st`, etc., not a decimal or Hz label. An octave convenience action may set ±12 without duplicating the note-edit command.
- **White-key mode**: Off by default. When enabled, choose target root and target scale (initially Major/Natural minor) so C-based white-key degree shapes can map to the chosen key. Root B / Minor maps a played C–E–G shape to B–D–F#. Make black-key behavior explicit; do not silently substitute an untested quantizer.

Keep each channel independent: changing a pad does not transpose the kick, bass, other hosted instrument or the whole project. Existing pan/volume/output/step cells remain aligned and recognizable. Scale guides in the piano roll are display helpers, not this sounding-input transform.

## Signal-flow and authored-data contract

Implement one host-neutral pitch-transform definition shared by native samples, hosted AU/VST3 MIDI and external receiver/MIDI FX routing. Apply it **exactly once** to physical keyboard notes, typing-keyboard input, click/key audition and sequenced playback on the target row. Transform corresponding native slide/portamento targets consistently while preserving their voice/group semantics; do not turn a slide control into a new trigger.

By default keep authored and recorded source notes unchanged in the piano roll. Record raw source pitches from the immutable ingress snapshot, then play them through the current channel transform. Do not record an already-transposed pitch and transpose it again on replay. A future explicit Bake action may edit notes, but must not be the implicit behavior of the knob. Show that channel playback is transposed/mapped so the visible-source/sounding-target distinction is discoverable.

For samples, calculate pitch relative to the ORIGINAL sample root. Transpose does not rewrite rootKey, PCM, gain, velocity, envelope, timing or sampleRate. For hosted instruments/Logic receivers, output transformed MIDI pitches; do not assume every instrument has a native transpose parameter.

## Held notes and real-time safety

`HeldMidiKey` currently tracks source channel ownership/keyDown, not the emitted target pitch. Extend or complement bounded runtime routing so note-off, sustain cleanup, channel changes and panic release the same **actual destination pitch/channel/voice** that received note-on. Changing transpose while a key is held must not cause note-off to address the new pitch and leave the old one hanging. Define a safe change policy (release affected old voices before switching; require retrigger for new pitch) rather than silently retargeting live MIDI notes.

Test repeated notes and simultaneous source keys. Degree mapping can be non-bijective if black keys pass through or snap, so two keys can map to one MIDI pitch. Define reference counts/retrigger policy or compatible per-voice routing; never let releasing one physical key accidentally hang or prematurely terminate another. Out-of-range MIDI notes must be explicitly rejected/handled consistently, not blindly wrapped or clamp-collided. Preserve velocity, MIDI channel, release/pedal behavior and timing. No allocation, locks, file I/O or UI calls in the audio callback.

## State, Undo and transfers

Add per-channel serializable fields with legacy defaults (transpose 0, mapping Off), validation and undoable UI changes. Keep source assets and hosted preset state unchanged. Extend both sample-specific and generic transfer schemas to carry these requirements.

Every transfer route must choose ONE policy:

1. Bake sounding pitches into exported MIDI and reset destination transform to zero/off; OR
2. Export raw authored notes and recreate the matching verified Logic track/receiver transformation.

Never apply both or omit the source transform. For a standalone notes-only MIDI drag, offer an accurately labeled authored versus sounding-pitch choice, with a clear default. For matching Quick Sampler/AU track creation, include source transform, verify destination equivalence and preserve the user's intended key. An exact-request helper must stop if it cannot realize the transform; silently loading the right preset in the wrong key is a failure. Private slide attributes and scale mapping still require their own compatibility gates.

## Entry points

`Source/engine/Engine.h`: Channel data/CompiledEvent. `Engine.cpp`: scheduler compilation and native sampler pitch/slide handling. `Source/PluginProcessor.*`: live/preview MIDI, recording snapshot, held-key routing, serialization and receiver output. `Source/PluginEditor.*`: row settings and status. `Source/transfer/ChannelTransfer.*`, `QuickSamplerTransfer.*`, `ScoreFiles.cpp`, Swift helper schema/transaction mapping: export/restore without double transposition.

Do not bury implementation inside one editor mouse callback: keyboard, sequencer, audition, MIDI FX and export must agree.

## Acceptance tests

- Live C–E–G at transpose -1 emits B–D#–F#; A–C–E at +2 emits B–D–F#.
- White-key target B/Natural minor emits B–D–F# from C–E–G, with explicit octave/register policy and tested black-key handling.
- Click audition and sequencer produce the same transformed notes as live keyboard, including appropriate native sample/slide targets.
- Keyboard recording stores raw source pitches and replays with one transform, not two.
- Other rows remain unchanged; old projects restore with zero/off; save/reopen and Undo/Redo are correct.
- Change transpose with held keys/pedal, repeated Note Repeater input and mapped-pitch collisions: no stuck notes, wrong releases or duplicate monitoring.
- Validate MIDI bounds, velocities, zero-duration events, count-in/loop boundaries, bounce and helper exports.
- MIDI-only, Quick Sampler, same-AU and same-VST3 fallback destinations audibly match the intended sounding pitches, with no source/destination transform duplication.

Treat this as a queued product feature. The current installed 0.1.5 baseline and supplied 0.1.6 development code do not expose this per-channel control yet.
