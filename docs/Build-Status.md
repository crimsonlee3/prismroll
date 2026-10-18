# First native build status

**Build:** PrismRoll 0.1.0 engineering build toward version one  
**Build environment:** Ubuntu Linux x86_64 sandbox  
**Framework:** JUCE 8.0.12, checksum-pinned source included  
**FL parity:** not accepted/verified  
**Mac AU/Logic validation:** not run

## What exists

A native C++20 plugin project with a shared pattern/channel data model, a polyphonic one-shot sampler, sample-accurate block event scheduling, immutable playback snapshots, bounded UI-to-audio publication and non-audio-thread retirement. The main instrument targets AU on macOS, VST3 and a standalone app. A separate macOS AU MIDI FX target uses the same editor as a track-local MIDI generator.

The independently drawn UI has a dark piano roll, shorter black keys with FL octave naming, rectangular notes, slide markers, ghost channels, a compact sixteen-step Channel Rack, a vertical velocity lane and a first-open viewport that includes the slide demo. Ordinary click-to-add, note clicks, keyboard keys and the audition tool send preview events through the actual processor.

Initial editing includes move, resize, Shift-drag clone, right-click delete, selection, slice, mute, zoom/scroll, property dialogs and undo/redo. Ctrl/Cmd+B duplicates musical notes rather than toggling the Rack. Ctrl/Cmd+U Quick Chop and Ctrl/Cmd+L Quick Legato are immediate actions; Alt/Option+A/U/S/Q open initial numeric transform dialogs. Shortcuts can be remapped and saved. Randomizer is explicitly unavailable. A sixteen-cell Rack row represents one bar of sixteenth notes.

The engine implements native sampler slide events: no standalone slide voice, no sample restart, duration-dependent pitch transition, color/channel isolation, chord-top reference and velocity/pan targets. Mod X/Y values ramp, but the present sound mapping is not FL filter/resonance parity. Portamento flags are saved but complete native transition rendering remains pending.

## Tests exercised

| Test area | Result and scope |
|---|---|
| C++ engine tests | Passed with assertions enabled, including in Release CMake builds |
| Engine sanitizers | AddressSanitizer, UndefinedBehaviorSanitizer and leak detection passed |
| Scheduling | Block boundaries, loop boundaries, pattern-end offs, stop, revision and bounded-event overflow |
| Sampler | Nonzero audio, panning, one-shot continuation and note-off slide eligibility |
| Slide behavior | Silent lone slide, channel/color isolation, chord reference, continuous sample position and expression targets |
| Transform model operations | Selection-restricted Chop/Quantize/Strum/Arpeggiate/Legato tests |
| Native processor playback | Original generated demo produced actual nonzero audio |
| Undo and redo | Note/document-state operations exercised |
| Project recall | Native notes, names and embedded sample PCM restored |
| Named SMF export | Four tracks including conductor track parsed successfully |
| Sample stems | One stereo WAV per sample row generated |
| Repeated exports | Two consecutive test runs passed; MIDI/stems are replaced through temporary files, not appended |
| Sparse audio buses | A non-contiguous enabled output layout routed the correct logical pair without leaking into main |
| Actual native UI | Real JUCE component painted to PNG, not a mockup |
| Quick command dispatch | Quick Chop with no selection and musical Duplicate exercised |
| Ordinary note audition | Synthetic mouse click added/auditioned a note through the processor while transport was stopped |
| Standalone/VST3 | Native Linux targets compiled; broad external-host validation not performed |
| macOS AU instrument/MIDI FX | Build targets configured; not compiled or validated on macOS here |
| Third-party instrument hosting | Loading/state/latency code implemented; broad plugin compatibility tests pending |

The source contains two test executables: the headless engine assertions and a processor/UI smoke test. A passed suite is not the same thing as FL interaction parity or Logic host acceptance. No recorded MIDI-keyboard capture, central receiver synchronization or Apple offline-bounce test is represented as passed.

## Blocking gaps for the intended complete version one

1. Compile and validate the AU Instrument and AU MIDI FX on the user's Mac; test Logic note preview while stopped, keyboard focus, transport, sparse outputs and bounce.
2. Preserve sounding sampler position/state through editing, seeks and mid-note playback starts. The current snapshot-adoption reset can retrigger sustained audio, and historical slide state is not exactly reconstructed on chase.
3. Implement live MIDI recording and controller/sustain capture, not merely keyboard monitoring/audition.
4. Complete central Rack-to-Logic receiver state synchronization, timeline origin, deterministic offline readiness and cross-instance preview. The current MIDI FX is a track-local editor, not that finished receiver system.
5. Complete FL tool dialogs, score presets, scale/chord/stamp workflows, detailed modifier/default-length gestures, advanced lower event lanes and all other tracked manual requirements.
6. Implement true portamento and full sampler/filter/envelope/choke/loop/swing behavior; refine tempo-map handling during slides and rendering.
7. Isolate plugin scanning; verify async AUv3 and nested AU/VST3 compatibility, plugin state lifecycle, complete latency handling and host automation boundaries.
8. Add isolated hosted-instrument offline render clones, richer per-row drag/MIDI export workflows and guided split-to-host-track workflows. This build does not create Logic tracks automatically.

## Mixing/export reality

The Rack has a main stereo output plus fifteen optional stereo pairs. The user must create/activate Logic Aux strips. Inactive outputs fall back to main in this build. MIDI export is intentionally lossy for native sampler slides/expression and displays a warning. Internal-sampler stems preserve slide audio, start at a shared origin and have a two-second tail; they use the displayed local tempo, not a complete host tempo map. Logic-native instruments require Logic's own bounce.

## Files to inspect

- `README.md`: Mac build/setup and current limitations.
- `Build-Mac.command`: builds/tests/copies locally signed development AUs on macOS.
- `docs/Core-Requirements.md`: agreed core workflow and slide acceptance contract.
- `docs/manual-feature-inventory.json`: all 125 researched requirements.
- `docs/Feature-Status.json`: requirement IDs remain tracked; none is marked verified FL parity.
- `docs/First-Build-Preview.png`: native UI render from the smoke test.
- `Tests/EngineTests.cpp` and `Tests/ProcessorSmoke.cpp`: repeatable assertions.

The next gate is a Mac/Logic test build and side-by-side FL interaction comparison, not publication or sale.
