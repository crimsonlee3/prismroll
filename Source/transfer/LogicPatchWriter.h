#pragma once

#include <juce_core/juce_core.h>

#include <cstdint>

namespace prism::transfer {

/**
    Writes a Logic Pro Library patch (.patch bundle) that loads one third-party AU
    instrument with a given native state.

    This is NOT an invented schema. The container bytes come from a channel strip that
    Logic Pro 11.0.1 saved itself (LogicPatchTemplate.inc). Only these fields change:
      - the instrument UCuA block's plugin name, AU component codes, component version
        and the embedded XML .aupreset payload (plus its two length fields);
      - the patch-reference block's filename text;
      - data.plist's Channel_name.
    Everything else (header, smart-control and layer blocks, footer) is kept verbatim.

    Proven so far: a Logic-saved patch with this exact container, dragged from Finder
    below the track headers in Logic 11.0.1, creates a new track with the AU and preset.
    A PrismRoll-generated patch still needs its own real-Logic acceptance check.
*/
struct LogicPatchInstrument {
    juce::String pluginName;          // e.g. "SKY Keys" (truncated to 11 bytes in the block)
    std::uint32_t type = 0;           // 'aumu'
    std::uint32_t subtype = 0;
    std::uint32_t manufacturer = 0;
    std::uint32_t componentVersion = 0;
    juce::MemoryBlock aupresetXml;    // validated XML .aupreset (ClassInfo) for exactly this AU
};

struct LogicPatchResult {
    bool ok = false;
    juce::File patchBundle;
    juce::String error;
};

/** Builds #Root.cst bytes. Returns an empty block and sets error on failure. */
juce::MemoryBlock buildLogicInstrumentCst (const LogicPatchInstrument& instrument,
                                           const juce::String& patchFileName,
                                           juce::String& error);

/** Builds data.plist (XML property list) for a single-channel instrument patch. */
juce::String buildLogicPatchDataPlist (const juce::String& trackName);

/** Writes <directory>/<name>.patch/{#Root.cst,data.plist}. Never overwrites an existing patch:
    a numeric suffix is added instead. */
LogicPatchResult writeLogicInstrumentPatch (const juce::File& directory,
                                            const juce::String& trackName,
                                            const LogicPatchInstrument& instrument);

/** Parses JUCE's "major.minor.bugfix" AU version text into the packed AU version. */
std::uint32_t packAUVersion (const juce::String& versionText);

/** ~/Music/Audio Music Apps/Patches/Instrument/PrismRoll — patches here also show in Logic's Library. */
juce::File defaultLogicPatchDirectory();

} // namespace prism::transfer
