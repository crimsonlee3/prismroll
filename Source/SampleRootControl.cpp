#include "PluginProcessor.h"
#include "sample/SampleRootDetector.h"

namespace prism {
bool PrismProcessor::setSampleRoot(int channel, int midiNote) {
    if (midiNote < 0 || midiNote > 127 || isRecording()) {
        setStatus(isRecording() ? "Stop recording before changing the sample root." : "Root note must be a MIDI note from 0 to 127.");
        return false;
    }
    const auto before = getDocument();
    if (channel < 0 || channel >= static_cast<int>(before.channels.size())) return false;
    const auto& source = before.channels[static_cast<std::size_t>(channel)];
    if (source.destination != Destination::sample || !source.sample) {
        setStatus("Sample root is available only on a loaded sampler channel.");
        return false;
    }
    if (source.sample->rootKey == midiNote) return true;
    // A published sample is immutable. A private copy preserves old snapshots,
    // neighboring duplicated rows and Undo; the original file is never edited.
    auto replacement = std::make_shared<SampleData>(*source.sample);
    replacement->rootKey = midiNote;
    bool changed = false;
    edit([&](Document& d) {
        if (channel < static_cast<int>(d.channels.size())) {
            auto& target = d.channels[static_cast<std::size_t>(channel)];
            if (target.id == source.id && target.sample == source.sample) {
                target.sample = replacement;
                changed = true;
            }
        }
    });
    if (!changed) { setStatus("Channel changed before the root could be applied."); return false; }
    const auto flName = juce::MidiMessage::getMidiNoteName(midiNote, true, true, 5);
    const auto logicName = juce::MidiMessage::getMidiNoteName(midiNote, true, true, 3);
    setStatus("Sample root " + flName + " (FL) / " + logicName + " (Logic), MIDI " + juce::String(midiNote) + ". Undo restores the previous root.");
    return true;
}
bool PrismProcessor::detectSampleRoot(int channel) {
    if (isRecording()) { setStatus("Stop recording before detecting the sample root."); return false; }
    const auto d = getDocument();
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return false;
    const auto& row = d.channels[static_cast<std::size_t>(channel)];
    if (row.destination != Destination::sample || !row.sample || row.sample->isPreviewTone) {
        setStatus("Load a real pitched sample before using Detect sample root."); return false;
    }
    const auto result = prism::sample::analyzeRoot(row.sample->left, row.sample->right, row.sample->sampleRate);
    if (!result.hasSuggestedRoot()) {
        setStatus("No reliable stable pitch found. Existing sample root retained; use Sample root... to choose it manually."); return false;
    }
    const auto currentDocument = getDocument();
    if (channel >= static_cast<int>(currentDocument.channels.size())
        || currentDocument.channels[static_cast<std::size_t>(channel)].id != row.id
        || currentDocument.channels[static_cast<std::size_t>(channel)].sample != row.sample) {
        setStatus("Sample changed while detecting its root."); return false;
    }
    if (!setSampleRoot(channel, result.midiNote)) return false;
    setStatus("Detected stable-body root " + juce::MidiMessage::getMidiNoteName(result.midiNote, true, true, 5)
        + " (FL), MIDI " + juce::String(result.midiNote) + ", " + juce::String(result.frequencyHz, 1)
        + " Hz. Source audio is unchanged; Sample root... overrides the mapping.");
    return true;
}
} // namespace prism
