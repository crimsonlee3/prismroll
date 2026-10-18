# PrismRoll 0.1.2 — second Logic test corrections

The user reported that loaded samples and instruments auditioned correctly when clicking notes, but a clap in the step sequencer and an A–E–A chord in the piano roll produced harsh or incorrect sequenced audio. They also reported that a hosted instrument editor could not reopen after closing, notes sometimes kept ringing, Rack labels did not align with knobs, zoom and menu labels contained garbled characters, and channel rename was missing.

## Confirmed editor and document defects

Closing a hosted editor hid its window without releasing its editor. Reopening created another window and called `createEditorIfNeeded()` again. JUCE explicitly returns null when an active editor already exists, producing an empty/invisible result. The corrected path reuses and brings forward the existing per-instrument window, with no duplicate editor. Obsolete windows are released when their instruments are replaced. JUCE's public AudioPluginHost example and its active-editor implementation informed this lifecycle correction.

The document publication bridge retained an older overflow plan even after successfully queuing a newer plan. Its timer could later publish the older plan, reverting playback to an old sample or instrument graph while the UI displayed the latest document. A newer publication now supersedes its older pending overflow plan; the audio consumer rejects non-monotonic revisions.

## Sequenced audio and releases

The scheduler formerly treated very small PPQ differences as transport seeks. With one-shot voices, repeated chase/onset events could accumulate old sample tails instead of reproducing one source. The processor now uses a continuous host sample timeline to condition rounded PPQ readings when available. True sample-position jumps and significant musical-position changes are still honored. The scheduler/engine must also handle actual discontinuities safely when a sample clock is unavailable.

Keyboard releases were routed to whichever Rack row was selected at release, not the row that received the onset. Held-key routing now stores the onset channel identity and forwards release and sustain to the relevant rows. MIDI colors/channels are distinguished. Mouse audition and keyboard voices must release promptly even when the underlying sample channel uses one-shot mode; scheduled drum one-shots should still retain their natural tails.

Default sampler modulation should be neutral rather than applying an arbitrary filter/level trim to every newly loaded clap. Original sample PCM at its root pitch, known velocity/pan/gain and a documented short edge envelope is the reference—not merely whether the callback produces nonzero audio. Native slides, musical sample pitch changes and intentional one-shot tails remain supported.

## Rack workflow corrections

Pan, volume, output, sample and instrument labels are individually aligned with their control columns. Rack title/menu controls occupy a separate header row. Warm red/gray steps retain a compact FL-familiar organization; this is not a new Acustica-style theme.

Zoom buttons use native-drawn magnifier plus/minus and axis marks, not Unicode minus text. Menus and built-in labels use ASCII or explicit UTF-8 conversion; stored user channel names keep Unicode support. The channel menu includes Rename..., and double-clicking a name opens an editor-owned rename dialog with undo and stable channel identity.

Sample browsing remembers a separate per-user sample folder. Without a remembered valid folder, it starts at `~/Music/Samples`, `~/Music`, or home, depending on what exists. It does not presume where all of the user's sample libraries are located.

## Regression gates and remaining uncertainty

The follow-up suite checks sequenced output against a deterministic loaded clap's actual PCM, playback under PPQ jitter and a genuine seek, overflow-plan freshness, all three chord MIDI note-ons delivered simultaneously to a deterministic hosted test instrument, repeated close/reopen without duplicate editors, releases after changing rows, mouse/keyboard/pedal release, rename apply/undo, and a screenshot of the real native Rack. Existing engine, MIDI recording and processor/UI regressions must also pass.

A hosted test instrument verifies the MIDI bridge; it is not a claim that every third-party synth preset is polyphonic or compatible. The source-PCM fixture tests a real WAV loading path but is not the user's actual clap file. These tests target concrete source defects and reproducible failure mechanisms. Real Logic playback with the original instrument/preset and clap remains the acceptance check. No screen/audio access, buffer-setting change or external MIDI-device inspection is implied.
