#include "PluginProcessor.h"
#include <AudioToolbox/AudioToolbox.h>
#include <algorithm>

namespace prism {
namespace {
juce::String fourCC(OSType code) {
    const juce::juce_wchar chars[4] = {
        static_cast<juce::juce_wchar>((code >> 24) & 255),
        static_cast<juce::juce_wchar>((code >> 16) & 255),
        static_cast<juce::juce_wchar>((code >> 8) & 255),
        static_cast<juce::juce_wchar>(code & 255)
    };
    return juce::String(chars, 4);
}
}
std::vector<juce::PluginDescription> PrismProcessor::getInstalledAUInstruments() const {
    std::vector<juce::PluginDescription> result;
    AudioComponentDescription query{};
    query.componentType = kAudioUnitType_MusicDevice;
    AudioComponent component = nullptr;
    while ((component = AudioComponentFindNext(component, &query)) != nullptr) {
        AudioComponentDescription metadata{};
        if (AudioComponentGetDescription(component, &metadata) != noErr) continue;
        // Do not recursively host this Rack inside itself.
        if (fourCC(metadata.componentManufacturer) == "Prsm") continue;
        CFStringRef rawName = nullptr;
        if (AudioComponentCopyName(component, &rawName) != noErr || !rawName) continue;
        auto fullName = juce::String::fromCFString(rawName);
        CFRelease(rawName);
        juce::PluginDescription description;
        description.name = fullName.containsChar(':') ? fullName.fromFirstOccurrenceOf(":", false, false).trim() : fullName.trim();
        description.manufacturerName = fullName.containsChar(':') ? fullName.upToFirstOccurrenceOf(":", false, false).trim() : fourCC(metadata.componentManufacturer);
        description.descriptiveName = fullName;
        description.pluginFormatName = "AudioUnit";
        description.category = "Synth";
        description.isInstrument = true;
        description.numInputChannels = 0;
        description.numOutputChannels = 2;
        description.fileOrIdentifier = "AudioUnit:Synths/" + fourCC(metadata.componentType) + "," + fourCC(metadata.componentSubType) + "," + fourCC(metadata.componentManufacturer);
        UInt32 version = 0;
        if (AudioComponentGetVersion(component, &version) == noErr)
            description.version = juce::String(static_cast<int>(version >> 16)) + "." + juce::String(static_cast<int>((version >> 8) & 255)) + "." + juce::String(static_cast<int>(version & 255));
        result.push_back(std::move(description));
    }
    std::sort(result.begin(), result.end(), [](const auto& a, const auto& b) {
        const auto vendor = a.manufacturerName.compareIgnoreCase(b.manufacturerName);
        return vendor == 0 ? a.name.compareIgnoreCase(b.name) < 0 : vendor < 0;
    });
    return result;
}
}
