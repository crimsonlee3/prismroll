#include "PluginProcessor.h"
#include "transfer/QuickSamplerTransfer.h"
#include "transfer/QuickSamplerTransferV2.h"

namespace prism {
#if JUCE_MAC
void launchQuickSamplerTransferHelper(const juce::File& manifest, std::function<void(juce::String)> completed);
#endif

juce::File PrismProcessor::prepareQuickSamplerTransfer(int channel) {
    if (isRecording()) { setStatus("Stop PrismRoll recording before preparing a sample transfer."); return {}; }
    if (channel < 0) channel = getActiveChannel();
    const auto snapshot = getDocument();
    const auto root = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory)
                          .getChildFile("PrismRoll/Quick Sampler Transfers");
    const auto result = transfer::writeQuickSamplerTransferBundle(snapshot, channel, root);
    if (!result.ok) { setStatus("Sample transfer preparation failed: " + result.error); return {}; }
    setStatus("Prepared copied sample + MIDI for the Logic helper. "
              "Automatic track creation requires Logic calibration.");
    return result.manifestFile;
}

juce::File PrismProcessor::prepareQuickSamplerTransferV2(int channel) {
    if (isRecording()) { setStatus("Stop PrismRoll recording before preparing a sample transfer."); return {}; }
    if (channel < 0) channel = getActiveChannel();
    const auto snapshot = getDocument();
    const auto root = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory)
                          .getChildFile("PrismRoll/Quick Sampler Transfers");
    const auto result = transfer::writeQuickSamplerTransferPlanV2(snapshot, channel, root);
    if (!result.ok) { setStatus("Sample v2 transfer preparation failed: " + result.error); return {}; }
    setStatus("Prepared copied sample + sounding-pitch MIDI. Matching-track creation requires a verified Logic receiver profile.");
    return result.manifestFile;
}

bool PrismProcessor::sendSampleToLogicHelper(int channel) {
#if JUCE_MAC
    const juce::File app("/Applications/PrismRoll Logic Transfer.app");
    if (!app.isDirectory()) {
        setStatus("Install the matching 0.1.8 development PKG to add the PrismRoll Logic Transfer companion in Applications.");
        return false;
    }
    auto manifest = prepareQuickSamplerTransferV2(channel);
    if (!manifest.existsAsFile()) return false;
    std::weak_ptr<int> alive = lifetime;
    launchQuickSamplerTransferHelper(manifest, [this, alive](juce::String error) {
        if (alive.expired()) return;
        if (error.isNotEmpty()) setStatus("Could not open Logic Transfer helper: " + error);
        else setStatus("Opened the sample-v2 transfer plan. No track is created without Check transfer, an approved Logic profile, and an explicit Create action.");
    });
    return true;
#else
    juce::ignoreUnused(channel);
    setStatus("The Logic Transfer companion runs on macOS. Existing MIDI/sample dragging is unchanged.");
    return false;
#endif
}
} // namespace prism
