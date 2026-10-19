#pragma once

#include "engine/Engine.h"
#include <juce_core/juce_core.h>

namespace prism::transfer {

/** A self-contained, manually imported Logic Quick Sampler payload.
    `sampleFile` and `midiFile` are immutable bundle assets; neither references
    SampleData::sourcePath or any external source asset. */
struct QuickSamplerTransferBundle {
    bool ok = false;
    juce::File directory, manifestFile, sampleFile, midiFile;
    juce::String token, error;
    juce::StringArray warnings;
};

/**
    Writes a version-1 `prismroll-quick-sampler-transfer` bundle for one loaded
    internal sample channel. This is a non-realtime filesystem operation; call
    it only with a stable document snapshot, never from the audio thread.

    The bundle contains exactly `sample.wav`, `notes.mid`, and `manifest.json`.
    Unsupported PrismRoll semantics are never silently mapped: they are listed
    in `warnings` and the manifest's `unsupportedFeatures` array. A successful
    result may therefore have `exactTransferSupported == false` in its manifest.
*/
QuickSamplerTransferBundle writeQuickSamplerTransferBundle (const Document& snapshot,
                                                             int channel,
                                                             const juce::File& targetDirectory);

/** Validates the fixed-name assets, manifest schema, SHA-256/size integrity,
    in-bundle non-symlink paths, and the constrained format-0 note MIDI file. */
bool validateQuickSamplerTransferBundle (const juce::File& bundleDirectory,
                                         juce::String& error);

} // namespace prism::transfer
