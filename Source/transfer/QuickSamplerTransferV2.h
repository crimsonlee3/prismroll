#pragma once

#include "engine/Engine.h"
#include <juce_core/juce_core.h>

namespace prism::transfer {

/**
    Version-2 Quick Sampler handoff result.  V2 is a typed immutable plan, not
    a Quick Sampler preset or an instruction to select/mutate a target track.
    The bundle still has exactly three files: manifest.json, sample.wav, and
    notes.mid.  The WAV and MIDI are copied, self-contained assets.
*/
struct QuickSamplerTransferPlanV2 {
    bool ok = false;
    juce::File directory, manifestFile, sampleFile, midiFile;
    juce::String token, error;
    juce::StringArray warnings;
    juce::StringArray unsupportedFeatures;
    juce::StringArray calibrationRequirements;
};

/** A deliberately small, non-authoritative header useful to a local chooser.
    Call validateQuickSamplerTransferPlanV2 before trusting any other field or
    opening an asset. */
struct QuickSamplerTransferHeaderV2 {
    juce::String format;
    int schemaVersion = 0;
    juce::String token;
    bool exactTransferSupported = false;
};

/**
    Writes schema 2 using a private V1-compatible clone solely to obtain its
    proven copied PCM and constrained SMF writer.  The authored Document,
    SampleData, and raw source notes are not changed.  Per-channel sounding
    pitch is baked once with channelPitch() into that clone's MIDI notes.
*/
QuickSamplerTransferPlanV2 writeQuickSamplerTransferPlanV2 (const Document& snapshot,
                                                              int channel,
                                                              const juce::File& targetDirectory);

/** Validates schema 2 itself.  This function deliberately does not call, or
    claim compatibility with, the V1 manifest validator. */
bool validateQuickSamplerTransferPlanV2 (const juce::File& bundleDirectory,
                                         juce::String& error);

/** Reads only format/schema/token/exactness from a fixed manifest location.
    It rejects paths outside a bundle but is not a substitute for validation. */
bool quickReadHeader (const juce::File& directoryOrManifest,
                      QuickSamplerTransferHeaderV2& header,
                      juce::String& error);

} // namespace prism::transfer
