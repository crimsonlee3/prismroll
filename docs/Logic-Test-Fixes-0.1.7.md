# Logic test fixes — 0.1.7 development

This implementation is on `manus/fixes-0.1.7`, separate from the frozen `codex-handoff-0.1.6` snapshot. Both continue the same native project. The user explicitly requested implementation here as well as an up-to-date Codex brief.

## Scope

Implement actual FL-familiar Paint, Slice with visible cut line, Mute/audition/delete behavior and tool-cursor persistence—not just toolbar icons. Clicking an existing note must set the duration of the next pencil/paint note. Extend visible Rack step cells across multiple bars, retaining navigation for patterns that cannot fit legibly.

Add per-channel integer-semitone transpose for physical keyboard, typing keyboard, click preview, sequenced native samples and hosted/receiver MIDI. Keep authored/recorded notes unchanged and apply the channel transform once on playback. Optional white-key Major/Natural-minor mapping handles the different C-shape-to-minor requirement. Initial mapped mode ignores black keys explicitly; default is Off. Sample root, tuning and sample rate are not changed. Existing selected-note octave shortcuts remain separate.

Repair count-in phase on each host start, including arming at a noninteger host beat. Align the first click to the next quarter-note grid boundary; exact-grid starts have no extra waiting beat. The count remains four/eight **beats**, not bars. Click accents use host bar phase. The audio-only click shares internal Rack latency alignment and does not become recorded MIDI. These changes do not control Logic's global transport/metronome or hardware latency.

## Transfer limits

Notes-only MIDI export bakes sounding pitches once, so destination transpose/mapping should be zero/off. Native scores keep authored pitches. The generic prototype payload preserves raw pitches plus source transform metadata. The calibration-only sample helper's old v1 schema rejects nonzero transpose/mapping instead of creating a wrong-key claim. A v2 automatic Quick Sampler/AU receiver is still needed; do not advertise it as implemented by this fix build.

## Validation

Status at creation: implementation in progress; no 0.1.7 binary/installer is validated yet. Require engine, real processor MIDI, held-key/pedal/preview cleanup, recorded-source-pitch, MIDI export, host-count phase, genuine GUI gestures and Rack-cell hit tests, then compile/validate both macOS Audio Units and the PKG. Real Logic focus, metronome and third-party preset behavior still need the user's local test.
