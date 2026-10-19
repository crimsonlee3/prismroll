#pragma once

#include "engine/Engine.h"
#include <juce_core/juce_core.h>

namespace juce { class PluginDescription; }

namespace prism::transfer {

/** Files produced by one explicit, manual channel-transfer export. No file in
    this bundle is a Logic track-creation instruction. */
struct ChannelTransferBundle {
    bool ok = false;
    juce::File directory, manifestFile, midiFile, nativeNotesFile, childStateFile, auPresetFile;
    juce::String token, error;
    juce::StringArray warnings;
};

/**
    Writes a self-contained, versioned payload for one PrismRoll channel.

    parentMidiScoreFile, when supplied, is copied to the fixed `notes.mid`
    bundle asset; otherwise a conventional notes-only SMF is encoded locally.
    A sample channel requires sampleAudioReference from the processor's actual
    durable createSampleDragFile result; sourcePath is never used as an asset
    name or silently treated as durable.
*/
ChannelTransferBundle writeChannelTransferBundle (const Document& document,
                                                   int channel,
                                                   const juce::MemoryBlock& childState,
                                                   const juce::File& targetDirectory,
                                                   const juce::PluginDescription* pluginDescription = nullptr,
                                                   const juce::File& parentMidiScoreFile = {},
                                                   const juce::File& sampleAudioReference = {});

} // namespace prism::transfer
