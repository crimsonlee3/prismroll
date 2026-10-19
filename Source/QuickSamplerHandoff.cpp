#include "PluginProcessor.h"
#include "transfer/QuickSamplerTransfer.h"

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

bool PrismProcessor::sendSampleToLogicHelper(int channel) {
#if JUCE_MAC
    const juce::File app("/Applications/PrismRoll Logic Transfer.app");
    if (!app.isDirectory()) {
        setStatus("Install the 0.1.6 PKG to add the PrismRoll Logic Transfer companion in Applications.");
        return false;
    }
    auto manifest = prepareQuickSamplerTransfer(channel);
    if (!manifest.existsAsFile()) return false;
    std::weak_ptr<int> alive = lifetime;
    launchQuickSamplerTransferHelper(manifest, [this, alive](juce::String error) {
        if (alive.expired()) return;
        if (error.isNotEmpty()) setStatus("Could not open Logic Transfer helper: " + error);
        else setStatus("Opened Logic Transfer calibration. Check the sample and choose Inspect Logic; no tracks have been changed.");
    });
    return true;
#else
    juce::ignoreUnused(channel);
    setStatus("The Logic Transfer companion runs on macOS. Existing MIDI/sample dragging is unchanged.");
    return false;
#endif
}
} // namespace prism
