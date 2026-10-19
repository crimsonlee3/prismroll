#include "PluginProcessor.h"
#include "transfer/AUInstrumentTransfer.h"
#if JUCE_MAC
#include "transfer/NativeAUPreset.h"
#endif
namespace prism {
#if JUCE_MAC
void launchQuickSamplerTransferHelper(const juce::File&, std::function<void(juce::String)>);
#endif
juce::File PrismProcessor::prepareAUInstrumentTransfer(int channel) {
#if JUCE_MAC
    if (isRecording()) { setStatus("Stop recording before capturing the AU and its notes."); return {}; }
    if (channel < 0) channel = getActiveChannel();
    const auto snapshot = getDocument();
    if (!juce::isPositiveAndBelow(channel, static_cast<int>(snapshot.channels.size()))
        || snapshot.channels[static_cast<std::size_t>(channel)].destination != Destination::hosted) {
        setStatus("Select a hosted Audio Unit instrument channel."); return {};
    }
    const auto generic = createChannelTransferBundle(channel);
    if (!generic.isDirectory()) return {};
    const auto manifest = juce::JSON::parse(generic.getChildFile("manifest.json"));
    const auto source = manifest["source"];
    if (source["kind"].toString() != "au") { setStatus("Load the Audio Unit version in PrismRoll. VST3 presets cannot be converted to AU."); return {}; }
    auto xml = juce::parseXML(source["plugin"]["pluginDescriptionXml"].toString());
    juce::PluginDescription description;
    if (!xml || !description.loadFromXml(*xml)) { setStatus("The captured AU description is invalid."); return {}; }
    transfer::ComponentIdentity identity; juce::String error;
    if (!transfer::componentIdentityFromPluginDescription(description, identity, error)) { setStatus(error); return {}; }
    const auto preset = generic.getChildFile("child-au.aupreset"); juce::MemoryBlock bytes;
    if (!preset.loadFileAsData(bytes) || !transfer::validateNativeAUPreset(bytes, identity).valid) {
        setStatus("Exact AU preset validation failed. No Logic handoff was started."); return {};
    }
    const auto after = getDocument();
    if (after.revision != snapshot.revision || !juce::isPositiveAndBelow(channel, static_cast<int>(after.channels.size()))
        || after.channels[static_cast<std::size_t>(channel)].id != snapshot.channels[static_cast<std::size_t>(channel)].id) {
        setStatus("The channel changed during capture; retry the transfer."); return {};
    }
    const auto root = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory).getChildFile("PrismRoll/AU Instrument Transfers");
    const auto result = transfer::writeAUInstrumentTransfer(snapshot, channel, description, preset,
        identity.type, identity.subtype, identity.manufacturer, root);
    if (!result.ok) { setStatus("AU transfer preparation failed: " + result.error); return {}; }
    setStatus("Captured matching Audio Unit preset + sounding MIDI. Logic creation and sound restoration must still be tested.");
    return result.manifestFile;
#else
    juce::ignoreUnused(channel); setStatus("Native Audio Unit transfer requires macOS."); return {};
#endif
}
bool PrismProcessor::sendInstrumentToLogicHelper(int channel) {
#if JUCE_MAC
    const juce::File app("/Applications/PrismRoll Logic Transfer.app");
    if (!app.isDirectory()) { setStatus("Install the matching 0.1.11 PKG to add the Logic Transfer companion."); return false; }
    const auto manifest = prepareAUInstrumentTransfer(channel); if (!manifest.existsAsFile()) return false;
    std::weak_ptr<int> alive = lifetime;
    launchQuickSamplerTransferHelper(manifest, [this, alive](juce::String error) {
        if (alive.expired()) return;
        setStatus(error.isEmpty() ? "Opened the AU + MIDI transfer. Use the helper's instrument/preset action, then drag MIDI to that track."
                                  : "Could not open the transfer helper: " + error);
    }); return true;
#else
    juce::ignoreUnused(channel); setStatus("The Logic AU transfer helper runs on macOS."); return false;
#endif
}
}
