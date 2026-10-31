# Next milestone: audible sampler instruments and AU counterparts

The user’s Logic test confirms that recorded WAV/melody loops play and visual arrangement timing looks correct. The photo shows green drum/MIDI regions and blue audio regions; it does not show instrument-inspector slots. The user reports that MIDI instrument slots are empty and the drum tracks are silent. This confirms the missing native-instrument-loading milestone, not a missing MIDI arrangement.

## Drum sampler choice

**Requested default: Quick Sampler, Optimized import, for FL drum/sample channels.** Do not replace third-party synths such as Kontakt with Quick Sampler.

Optimized import can automatically adjust tuning, loudness, sample length and loop points. This is accepted as the starting workflow, but the converter must check the resulting MIDI root/tuning and playback behavior against the source, especially for pitched 808s. Preserve source MIDI placement and numeric pitch; do not copy octave labels between DAWs as though they were MIDI numbers. [1]

Use One Shot for full-length hit triggering where that matches the source. Use Classic/note-gated envelope behavior when required by the source; do not make every 808 a one-shot simply because it is a drum sample. Apple documents that One Shot plays the full sample from a note trigger while Classic stops on key release and supports looping. [1]

In this fixture, source 808, clap and kick roots are MIDI 60. The 808 volume envelope is enabled, whereas the inspected clap/kick volume envelopes are disabled. That is a reason to test an envelope-controlled 808 separately after the first one-shot pilot—not to infer playback mode from the filename alone.

## Plugin-format routing contract

For each source instrument/effect, identify source format, exact product/vendor, role, variant/version where known, original track/slot, and stable identity before choosing a target:

- **Source AU:** target the same compatible installed AU component.
- **Source VST3 or VST2:** target the registered AU counterpart of the same product; Logic does not load the VST binary directly.
- **Waves:** resolve the individual child product and variant before counterpart lookup, not only WaveShell.
- **Unknown/unmapped format or unavailable counterpart:** preserve source identity/state and report unresolved. Do not guess a different product or pretend it loaded.

FL Studio on macOS supports Audio Units as well as VST, so a Windows-VST-only assumption is incorrect. [2] AU matching needs manufacturer/type/subtype component identity and target installation/validation evidence; VST IDs are not interchangeable with AU IDs. Matching and actual native slot insertion are separate from restoring serialized preset/settings state.

Current implementation boundary: VST2/VST3 raw wrapper codes are recognized; unverified/missing wrapper codes remain explicit `unknown`, not assumed VST2. Intermediate `AuPlugin` devices have an existing AU parser path. Raw FL AU-wrapper decoding, installed-component lookup/crosswalk and native insertion still require test fixtures/implementation. No new AU-loading capability is claimed here.

## Minimal one-time Logic reference

Native Logic serialization is not documented sufficiently to insert Quick Sampler by naming an empty track. Existing public LogicProFormatWriter donors provide track/infrastructure records, but no verified playable Quick Sampler state. Capture one paired project on the user’s Logic version, not all 13 source channels:

1. Create a new empty Logic project with one software-instrument track. Set its instrument slot to No Plug-in. Save as `QuickSampler-empty.logicx`.
2. On that same channel, insert Quick Sampler. Load the provided `QuickSampler-reference-clap.wav` using **Optimized**, select **One Shot**, and check the intended MIDI root key. Trigger a note and confirm sound.
3. Save As `QuickSampler-loaded.logicx`, keeping the project/channel layout otherwise unchanged. Include/copy the used sample into the project if prompted; also include the WAV in the uploaded ZIP.
4. Close/reopen the loaded project and confirm it still plays. Zip both `.logicx` projects and the WAV, then upload the ZIP.

This differential supplies actual native plugin records and linked sample state. It is a one-time development reference, not a requirement to manually load/render samples for every converted project. Next pilot: an envelope-controlled 808. Later trials: vocals and matched third-party AU/VST source plugins.

## Acceptance

The generated project must open with Quick Sampler already instantiated and the correct packaged sample already loaded. Existing MIDI must play it without manual insertion. Root/pitch, velocity response, source-compatible envelope/one-shot behavior, sample bounds and save/reopen relinking must be checked on the Mac. Add `sampler_instantiated` and `sample_loaded` evidence separately from `midi_preserved`; a copied WAV or empty track is not a pass.

## References

[1]: https://support.apple.com/en-us/102041 "Apple: Edit and play single samples with Quick Sampler"
[2]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/plugins_supported.htm "Image-Line: Supported plugin standards"
