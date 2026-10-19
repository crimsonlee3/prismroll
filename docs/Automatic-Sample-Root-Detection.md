# Automatic sample root detection

Status: implementation requirement, not a shipped or tested detector. The current `PrismProcessor::loadSample` assigns MIDI note 60 to every newly loaded sample; it does not yet analyze pitch.

## Intended user experience

Dropping a pitched one-shot or 808 into PrismRoll should establish its root automatically, show the chosen root clearly, and allow a manual override or Detect root action. Loading must not require the user to retune every sample. Existing saved root settings and explicit overrides must survive reload and export.

For an 808 with an opening pitch drop, the default audio-analysis result should represent the dominant stable body, not the first transient or an instantaneous high attack pitch. A first-note option may be useful for deliberately multi-note material, but should not silently replace the stable-body policy.

## Verified host behavior

Apple documents that Quick Sampler Optimized import can set tuning, loudness, length and loop points; Original retains original tuning, loudness and length. Therefore Optimized must not be presented as merely a root-key setter. [1]

Apple's Read Root Key From setting applies to Optimized loading. File/Analysis tries file-header root metadata first and then analyzes the longest detected note. Filename/Analysis tries filename information first, then analysis. Analysis Only uses the longest detected note; if pitch cannot be detected, it falls back to C3. The user's specific settings and the cause of E3 in the screenshot are not established by the screenshot alone. [2]

Image-Line defines a sample's root as the MIDI note at which it plays at its recorded pitch. Edison's Autodetect is documented for monophonic single-pitch sounds, and FL can read sample root-note metadata. Pitch detection is not the same as forcing every sample to C. [3]

## Detection and mapping policy

1. Preserve an existing explicit root or saved mapping. Do not re-analyze and overwrite a project during recall.
2. Prefer valid embedded root metadata by default, since it may express an intentional keyboard mapping. Offer explicit waveform re-detection if metadata is suspected wrong.
3. Interpret filenames only when they contain an unambiguous note token; unrelated numbers such as sample variant, BPM or sample rate must not become root notes. A pitch-class label without an octave cannot prove an absolute root mapping by itself.
4. For unmapped pitched audio, analyze multiple windows rather than a single FFT peak. Estimate the fundamental using a periodicity/harmonic-aware method, reject noise/silence windows, and identify a sufficiently stable sustained pitch region. Low-frequency 808s require windows long enough to contain several cycles. Choose a stable duration-supported region rather than blindly choosing the beginning or loudest overtone.
5. Return a confidence/ambiguity result. Claps, hats and broadband noise often have no useful tonal root. Retain a conventional trigger mapping and show that pitch was not reliably detected instead of reporting a fabricated root.
6. Store the mapping as numeric MIDI note identity. FL and Logic octave labels differ, so text such as C3/C5 must never be used as the transfer identity. Record detected pitch/cents separately from any requested tuning correction; loading should not silently normalize, trim, retune or rewrite source PCM.
7. Apply analysis outside the audio callback, with bounded input and cancellation on row replacement. Do not introduce detector work into playback or recording timing.

## Quick Sampler transfer

The helper must carry PrismRoll's accepted numeric root mapping with the unchanged copied sample and the MIDI. For a preservation transfer, the destination must use that accepted mapping rather than independently re-detect and potentially choose another note or octave. Root detection should happen once as part of establishing the source instrument, not become an uncontrolled second transformation during export.

An optional Optimized destination strategy can use Logic's analysis, but must be labeled as a potentially sound-changing strategy. It is not equivalent to exact source-sound preservation. Verify its resulting mapping and account for any MIDI compensation explicitly; never apply compensation twice.

A baseline test does not require editing filters, envelopes or modulation. Root mapping and Classic/One Shot behavior still matter because they can change pitch and note-release behavior even when those knobs are untouched.

## Required acceptance cases

Use synthetic fixtures for algorithm unit tests and separately supplied real WAVs for actual sample acceptance. Cover a steady pitched sine, a harmonic-rich bass, an 808 with a short high-pitched attack followed by stable low body, long pitch sweeps with no stable root, silence, noisy clap and hi-hat, ambiguous octave/harmonic candidates, contradictory metadata/filename hints, stereo channel phase differences, and multiple sample rates. Synthetic passes are not evidence of accuracy on the user's real 808.

Test that root changes do not modify PCM or authored piano-roll notes, that manual settings survive save/reload, and that source and destination play the same MIDI phrase at matching pitch. Keep held-note releases safe if the root is edited during playback. Real Quick Sampler import and playback remain separate actual-host verification gates.

## References

[1]: https://support.apple.com/en-us/102041 "Apple: Edit and play single samples with Quick Sampler"
[2]: https://support.apple.com/guide/logicpro/sampler-settings-lgcpe384fe15/mac "Apple: Sampler settings and Read Root Key From"
[3]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/plugins/Edison_14.htm "Image-Line: Edison sample properties and root-note autodetection"
