#pragma once
#include "engine/Engine.h"
#include <juce_audio_processors/juce_audio_processors.h>
namespace prism::transfer {
struct AUInstrumentTransferResult {
    bool ok = false;
    juce::File directory, manifestFile, presetFile, midiFile;
    juce::String token, error;
    juce::StringArray unsupportedFeatures;
};
// Capture/validate live native ClassInfo before calling this writer. The Swift
// receiver independently parses the preset and verifies all three AU identities.
AUInstrumentTransferResult writeAUInstrumentTransfer(const Document&, int channel,
    const juce::PluginDescription&, const juce::File& nativePreset,
    std::uint32_t type, std::uint32_t subtype, std::uint32_t manufacturer,
    const juce::File& outputRoot);
}
