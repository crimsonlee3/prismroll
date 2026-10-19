# Sample transfer and Rack controls: 0.1.9 development

This development branch implements one shared sample-plus-MIDI payload with two execution routes. The guided route offers native user-operated audio and MIDI drags. The automatic route must execute track creation, sample loading, accepted-root/playback mapping and MIDI placement from that same payload. Guided dragging is a fallback and diagnostic baseline, not completion of the automatic route.

## Current source work

Rack context menus now include Duplicate channel, Sample root and Detect sample root again. Duplication copies sequences in all patterns with new identities. Hosted duplicates instantiate a separate instrument and restore its current state rather than sharing a running instrument. Root controls are undoable and do not edit original PCM or authored notes.

New sample loads preserve valid WAV MIDI-root metadata; otherwise a bounded waveform detector can suggest a stable sustained fundamental. Silence, noisy percussion, ambiguous sweeps and short material retain a conventional mapping rather than receive an invented pitch. Explicit manual root settings persist in project state. The detector's current minimum stable segment is conservative; real 808 acceptance remains necessary. Metadata from filenames and broader file-header formats are not yet implemented.

WAV remains the canonical transfer asset. On macOS, the existing JUCE Core Audio reader can decode supported compressed formats such as MP3 into PCM before packaging. MP3 source bytes are not renamed as WAV. The transfer writer produces a real PCM WAV and an independent Standard MIDI file. Actual codec acceptance must be checked on the Mac build; do not claim every MP3 variant is supported.

## Guided route

The helper's two drag tiles use the same validated, durable copied sample and MIDI. Drag the sample to Logic's empty track-header area below the last track, choose Quick Sampler Original, then drag MIDI onto the newly created track. Dropping the sample directly into a timeline lane can create an audio region instead. The root and playback mode must be checked at the destination; this guided path does not set those controls automatically. Original and Optimized are intentionally different choices, not synonyms.

## Automatic route

The source now includes an experimental native receiver for an explicit user-triggered transfer. Guided and automatic routes share the same validated payload. It is not admitted by fabricating a proven profile. It must operate against recognizable current Logic controls, preserve existing tracks, and report the exact failed stage if a control or destination cannot be verified. A partial new track on failure must not be represented as successful transfer. No automatic project save, delete, closure, or security-policy change is permitted.

Both routes are compiled together by the native helper build. The combined installer build also runs the plugin tests and Apple AU validation before the next user transfer test. Native/unit tests establish code behavior; they are not proof of real Logic track creation or correct audio. The acceptance test is one channel handoff resulting in a matching Quick Sampler instrument and correctly placed MIDI, with no separate instrument/sample setup by the user.

## Reference

Apple's documented sampler-track drag target and import modes: https://support.apple.com/en-us/101863
