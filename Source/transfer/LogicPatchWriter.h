#pragma once
#include <juce_core/juce_core.h>
#include <cstdint>

namespace prism::transfer {

// Builds a Logic Pro instrument patch (.patch bundle) that holds one third-party
// Audio Unit instrument and its native ClassInfo state, using a Logic-saved
// template (Logic Pro 11.0.1). Dragging the bundle below Logic's track headers
// creates a new instrument track with that AU and state; this route was verified
// in Logic 11.0.1 with a Logic-saved patch. Patches produced here still need
// per-AU confirmation in Logic before being called a verified transfer.
struct LogicPatchResult {
    bool ok = false;
    juce::String error;
    juce::File patchBundle;
};

// Pure byte step (all platforms): returns the #Root.cst bytes, or an empty block
// with `error` set. `aupresetXml` must be an XML property list.
juce::MemoryBlock buildLogicInstrumentRootCst(const juce::MemoryBlock& aupresetXml,
                                              const juce::String& pluginName,
                                              std::uint32_t type, std::uint32_t subtype,
                                              std::uint32_t manufacturer,
                                              juce::String& error);

// macOS only: writes "<patchName>.patch/{#Root.cst,data.plist}" inside `directory`.
// Never overwrites an existing bundle; a unique name is chosen instead.
LogicPatchResult writeLogicInstrumentPatch(const juce::MemoryBlock& aupresetXml,
                                           const juce::String& pluginName,
                                           std::uint32_t type, std::uint32_t subtype,
                                           std::uint32_t manufacturer,
                                           const juce::String& patchName,
                                           const juce::File& directory);

} // namespace prism::transfer
