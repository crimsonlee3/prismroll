#include "PluginProcessor.h"
#include "transfer/AUInstrumentTransfer.h"
#include "transfer/LogicPatchWriter.h"
#include "transfer/LogicTrackLoop.h"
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
juce::File PrismProcessor::createLogicPatchDragFile(int channel) {
#if JUCE_MAC
    if (isRecording()) { setStatus("Stop recording before dragging the instrument to Logic."); return {}; }
    if (channel < 0) channel = getActiveChannel();
    const auto snapshot = getDocument();
    if (!juce::isPositiveAndBelow(channel, static_cast<int>(snapshot.channels.size()))
        || snapshot.channels[static_cast<std::size_t>(channel)].destination != Destination::hosted) {
        setStatus("Select a channel hosting an Audio Unit instrument."); return {};
    }
    const auto generic = createChannelTransferBundle(channel);
    if (!generic.isDirectory()) return {};
    const auto manifest = juce::JSON::parse(generic.getChildFile("manifest.json"));
    const auto source = manifest["source"];
    if (source["kind"].toString() != "au") { setStatus("Load the Audio Unit version of this instrument in PrismRoll. VST3 state cannot become a Logic patch."); return {}; }
    auto xml = juce::parseXML(source["plugin"]["pluginDescriptionXml"].toString());
    juce::PluginDescription description;
    if (!xml || !description.loadFromXml(*xml)) { setStatus("The captured AU description is invalid."); return {}; }
    transfer::ComponentIdentity identity; juce::String error;
    if (!transfer::componentIdentityFromPluginDescription(description, identity, error)) { setStatus(error); return {}; }
    juce::MemoryBlock bytes;
    if (!generic.getChildFile("child-au.aupreset").loadFileAsData(bytes) || !transfer::validateNativeAUPreset(bytes, identity).valid) {
        setStatus("Exact AU preset validation failed; no patch was made."); return {};
    }
    const auto channelName = juce::String::fromUTF8(snapshot.channels[static_cast<std::size_t>(channel)].name.c_str());
    const auto folder = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory)
                            .getChildFile("PrismRoll/Logic Patch Drags").getChildFile(juce::Uuid().toDashedString());
    const auto result = transfer::writeLogicInstrumentPatch(bytes, description.name, identity.type, identity.subtype,
                                                            identity.manufacturer, channelName.isNotEmpty() ? channelName : description.name, folder);
    if (!result.ok) { setStatus("Could not make the Logic patch: " + result.error); return {}; }
    setStatus("Patch ready: drop it below Logic's tracks to create a new " + description.name + " track. Then drag MIDI onto that track.");
    return result.patchBundle;
#else
    juce::ignoreUnused(channel); setStatus("Logic patch drag requires macOS."); return {};
#endif
}
// 0.1.15 one drag: the rack row itself is dragged into Logic. Builds the green-loop CAF (exact AU + ClassInfo
// state + the channel's MIDI) that the companion's verified 0.1.16 route uses, entirely inside PrismRoll.
juce::File PrismProcessor::createLogicTrackLoopDragFile(int channel) {
#if JUCE_MAC
    if (isRecording()) { setStatus("Stop recording before dragging the channel to Logic."); return {}; }
    if (channel < 0) channel = getActiveChannel();
    const auto snapshot = getDocument();
    if (!juce::isPositiveAndBelow(channel, static_cast<int>(snapshot.channels.size()))
        || snapshot.channels[static_cast<std::size_t>(channel)].destination != Destination::hosted) {
        setStatus("Select a channel hosting an Audio Unit instrument."); return {};
    }
    const auto generic = createChannelTransferBundle(channel);
    if (!generic.isDirectory()) return {};
    const auto manifest = juce::JSON::parse(generic.getChildFile("manifest.json"));
    const auto source = manifest["source"];
    if (source["kind"].toString() != "au") { setStatus("Load the Audio Unit version of this instrument in PrismRoll. VST3 state cannot go into a Logic track."); return {}; }
    auto xml = juce::parseXML(source["plugin"]["pluginDescriptionXml"].toString());
    juce::PluginDescription description;
    if (!xml || !description.loadFromXml(*xml)) { setStatus("The captured AU description is invalid."); return {}; }
    transfer::ComponentIdentity identity; juce::String error;
    if (!transfer::componentIdentityFromPluginDescription(description, identity, error)) { setStatus(error); return {}; }
    juce::MemoryBlock preset;
    if (!generic.getChildFile("child-au.aupreset").loadFileAsData(preset) || !transfer::validateNativeAUPreset(preset, identity).valid) {
        setStatus("Exact AU preset validation failed; nothing was dragged."); return {};
    }
    const auto channelName = juce::String::fromUTF8(snapshot.channels[static_cast<std::size_t>(channel)].name.c_str());
    const auto trackName = channelName.isNotEmpty() ? channelName : description.name;
    auto cst = transfer::buildLogicInstrumentRootCst(preset, description.name, identity.type, identity.subtype, identity.manufacturer, error);
    if (cst.isEmpty()) { setStatus("Could not build the Logic channel strip: " + error); return {}; }
    cst = transfer::setChannelStripTrackName(cst, trackName);
    const double bpm = getActualTempo() > 0.0 ? getActualTempo() : 120.0;
    juce::MemoryBlock midi;
    const auto midiFile = createMidiDragFile(channel, false);
    if (!midiFile.existsAsFile() || !midiFile.loadFileAsData(midi)) midi = transfer::emptyOneBarMidiFile(bpm);   // instrument only
    const int rate = getSampleRate() > 0.0 ? static_cast<int>(std::lround(getSampleRate())) : 48000;
    const auto loop = transfer::buildLogicTrackLoop(cst, midi, rate, bpm, error);
    if (loop.isEmpty()) { setStatus("Could not build the Logic track file: " + error); return {}; }
    const auto dir = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory)
                         .getChildFile("PrismRoll/LogicTracks").getChildFile(juce::Uuid().toDashedString());
    if (!dir.createDirectory()) { setStatus("Cannot prepare the Logic track folder."); return {}; }
    const auto safe = juce::File::createLegalFileName(trackName).substring(0, 120);
    const auto file = dir.getChildFile((safe.isNotEmpty() ? safe : juce::String("PrismRoll track")) + ".caf");
    if (!file.replaceWithData(loop.getData(), loop.getSize())) { setStatus("Cannot write the Logic track file."); return {}; }
    setStatus("Drop it in Logic's empty area BELOW the last track: new " + description.name + " track with this sound + MIDI.");
    return file;
#else
    juce::ignoreUnused(channel); setStatus("Logic track drag requires macOS."); return {};
#endif
}
bool PrismProcessor::sendInstrumentToLogicHelper(int channel) {
#if JUCE_MAC
    const juce::File app("/Applications/PrismRoll Logic Transfer.app");
    if (!app.isDirectory()) { setStatus("Install the matching 0.1.12 PKG to add the Logic Transfer companion."); return false; }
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
