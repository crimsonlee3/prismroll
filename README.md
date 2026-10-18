# PrismRoll — version-one development

PrismRoll is a native C++20/JUCE piano-roll and Channel Rack project targeting Logic's Audio Unit format and VST3 hosts. This **0.1.0 engineering build is the start of version one, not a finished FL Studio recreation**. The full manual feature inventory remains in `docs/manual-feature-inventory.json`, with the design contract in `docs/Core-Requirements.md`.

The editor uses independently authored dark piano-roll/Rack graphics, not a browser interface or copied Image-Line artwork. FL-like gestures, ghost notes, familiar default commands and audible preview are the acceptance targets. Exact visual/interaction parity still needs side-by-side testing against your FL build.

## Build and test on your Mac

Install Xcode or Apple's Command Line Tools and CMake. If you already use Homebrew, `brew install cmake ninja` supplies the build tools. This source package includes the checksum-pinned JUCE source archive; if you omit that archive, the first configuration downloads it.

Extract the source archive to a normal folder. In Terminal:

```bash
cd /path/to/PrismRoll
chmod +x Build-Mac.command
./Build-Mac.command
```

The script builds for your Mac's current CPU architecture, runs the test targets and copies development AUs into `~/Library/Audio/Plug-Ins/Components`. It applies local ad-hoc signing; these builds are not notarized release installers. Do not replace an existing plugin with the same name without keeping a backup.

In Logic, use the Instrument slot for **PrismRoll**, or put **PrismRoll MIDI FX** before a Logic instrument when testing the track-local piano-roll/MIDI workflow. Reopen Logic and use Plug-in Manager to rescan/validate if needed. The main AU supplies a stereo main output and fifteen optional stereo output pairs; enable additional Aux strips in Logic for separate mixing.

**No Mac AU binary or Logic validation is implied by a successful Linux build.** The AU targets and Mac script require testing on your Mac. The included GitHub Actions workflow is an optional build recipe; no repository was published and no Mac CI job was run as part of this source package.

## Try the slide engine first

The initial document has three channels sharing an original generated bass one-shot, with a held bass note and a slide event. Use local playback in the standalone app, or host-follow playback in your DAW. You can replace the generated sample with your own WAV/AIFF one-shot.

In the internal sampler, a slide does not start a second voice or restart the sample. It moves existing held voices in its channel/color group toward the slide target over the slide-note duration. Chords move relative to their topmost voice. Pitch, velocity and pan transitions are native voice operations. Standard note-off ends slide eligibility while one-shot audio can finish naturally.

The native engine carries Mod X/Y ramps too, but their current brightness/level mapping is **not an exact FL cutoff/resonance implementation**. The portamento flag is retained in the model; its complete voice-transition behavior is not yet implemented. Tempo changes during an already-running slide require additional parity work.

For newly loaded samples the initial root note is MIDI 60. The generated bass demo uses root MIDI 36. The UI uses FL octave labels (MIDI 60 = C5). Proper channel root-key controls and alternative octave-display options remain part of the full target.

## Initial implemented paths

The source contains the shared pattern/channel document, immutable playback compilation and a bounded publication/retirement bridge. The engine schedules notes at block sample offsets, loops patterns, renders polyphonic samples, and contains initial Quick Chop, Quantize, Strum, Arpeggiate and Quick Legato transforms. Transform settings and algorithms are early implementations, not the complete FL tool dialogs/preset ecosystem.

The native UI edits the common document, displays ghost channels and note properties, routes keyboard/note preview through the processor, and exposes configurable command mappings. Check the latest `docs/Build-Status.md` for precisely what was tested and what remains unfinished.

Shift-drag clones notes; Alt temporarily bypasses snapping. Ctrl/Cmd+B duplicates the selection (or all notes with no selection), Ctrl/Cmd+U performs immediate Quick Chop, and Ctrl/Cmd+L performs immediate Quick Legato. Alt/Option+A/U/S/Q opens the initial Arpeggiate/Chopper/Strum/Quantizer dialogs. Alt/Option+R reports that Randomizer is not implemented. P/B/C/D/E/T/Y/Z choose Draw/Paint/Slice/Delete/Select/Mute/Playback/Zoom tools; S and O select Slide and Portamento modes. The Rack's sixteen step cells represent one bar of sixteenth notes.

Hosted AU/VST3 instrument loading is implemented as a compatibility-test path. Scanning is not yet isolated in a helper process, so scan/load only trusted installed instruments and save your DAW project first. A failing child plugin can still crash or hang the host. Plugin loading, topology preparation and file operations are outside the audio callback.

The processor saves patterns, native note fields, embedded sample PCM and child plugin state. Its prepared graph includes parallel latency delay lines, currently bounded to 65,536 samples. Some host/instrument lifecycle combinations remain untested.

## Mixing and leaving the Rack

Route rows to separate advertised output pairs for live mixing. Unavailable outputs fall back to the main pair in this engineering build. The plugin does not create Logic Aux or instrument tracks automatically.

MIDI export writes named SMF tracks and ordinary note events. Native slide/expression events are retained in the project but are not silently converted into supposedly equivalent MIDI; the export status warns when these are omitted. Instrument presets are not included in a MIDI file, and VST3 state is not automatically portable to an AU instance.

Stem export currently renders **internal-sampler rows only**, aligned at the same pattern origin with a two-second tail. It uses the displayed local tempo, not a complete host tempo map. Hosted-instrument stems need isolated offline clones and further work; Logic-native instruments must be bounced by Logic.

The MIDI FX target is currently a **track-local editor/generator**. The shared central-Rack-to-many-receivers synchronization protocol, receiver bounce readiness and cross-instance audition are not yet implemented. Do not interpret this target as a completed central receiver system.

## Known real-time and musical limitations

Adopting an edited document currently stops/rechases sounding voices. Sustained sample playback can restart when editing during playback, and middle-of-note chase starts at the beginning of the sample rather than reconstructing its exact historical source position/slide state. Those are explicit remaining acceptance failures for seamless editing and exact mid-song bounce, not features to remove from the target.

Recording keyboard events into pattern data, sustain/controller capture, advanced per-channel looping/swing, choke groups, full envelopes, sample slicing/stretching, pattern event automation, scale/chord tools, score/script compatibility and the full FL tool set remain tracked requirements. GUI focus, Logic shortcut interception, AU validation, nested instrument support and offline bounce require host testing.

## Linux developer build

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel 3
ctest --test-dir build --output-on-failure
```

For engine-only tests without JUCE:

```bash
cmake -S . -B build-core -DPRISM_BUILD_PLUGINS=OFF
cmake --build build-core
ctest --test-dir build-core --output-on-failure
```

The processor/UI smoke test needs a GUI display; on headless Linux CMake uses `xvfb-run` when installed. AU builds are available only on macOS. A Linux VST3 binary cannot be loaded by Logic on a Mac.

## Source and dependency notes

JUCE is pinned to 8.0.12, commit `29396c22c93392d6738e021b83196283d6e4d850`. JUCE's own licensing terms apply; choose an appropriate commercial or open-source distribution path before releasing a product. No Image-Line code/assets, Stochas code or Helio code have been copied into this implementation. Those projects informed the earlier architecture research only.

This project is not affiliated with or endorsed by Image-Line, Apple, or Steinberg. Its current name is a working name, not a final product-brand decision.
