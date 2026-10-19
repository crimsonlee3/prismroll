#include "PluginProcessor.h"
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool value, const char* detail) { if (!value) throw std::runtime_error(detail); }
static juce::File writeTone(const juce::File& folder, const juce::String& name, double frequency, int metadataRoot = -1) {
    const int rate = 24000, frames = rate * 2;
    juce::AudioBuffer<float> pcm(2, frames);
    for (int i = 0; i < frames; ++i) {
        const float v = static_cast<float>(0.25 * std::sin(2.0 * 3.14159265358979323846 * frequency * i / rate));
        pcm.setSample(0, i, v); pcm.setSample(1, i, v);
    }
    juce::StringPairArray metadata;
    if (metadataRoot >= 0) metadata.set("MidiUnityNote", juce::String(metadataRoot));
    const auto file = folder.getChildFile(name);
    if (file.existsAsFile()) check(file.deleteFile(), "Could not replace owned fixture");
    juce::WavAudioFormat wav;
    std::unique_ptr<juce::AudioFormatWriter> writer(wav.createWriterFor(file.createOutputStream().release(), rate, 2, 24, metadata, 0));
    check(writer != nullptr && writer->writeFromAudioSampleBuffer(pcm, 0, frames), "Fixture WAV write failed");
    writer.reset();
    return file;
}
int main(int argc, char** argv) {
    juce::ScopedJuceInitialiser_GUI init;
    try {
        const auto folder = argc > 1 ? juce::File(argv[1]) : juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("prism-root-control-fixtures");
        check(folder.createDirectory(), "Fixture directory unavailable");
        prism::PrismProcessor p;
        p.prepareToPlay(24000, 256);
        const auto embedded = writeTone(folder, "embedded.wav", 220.0, 72);
        check(p.loadSample(0, embedded), "Embedded sample load failed");
        auto d = p.getDocument();
        check(d.channels[0].sample->rootKey == 72, "Explicit WAV root must beat waveform pitch");
        const auto source = d.channels[0].sample;
        check(p.duplicateChannel(0), "Sample duplicate failed");
        check(p.setSampleRoot(1, 48), "Duplicate manual root failed");
        d = p.getDocument();
        check(d.channels[0].sample == source && d.channels[0].sample->rootKey == 72, "Manual root leaked into original channel");
        check(d.channels[1].sample->rootKey == 48 && d.channels[1].sample->left == source->left, "Manual root changed PCM");
        p.undo(); check(p.getDocument().channels[1].sample->rootKey == 72, "Root change Undo failed");
        p.redo(); check(p.getDocument().channels[1].sample->rootKey == 48, "Root change Redo failed");
        check(!p.setSampleRoot(1, 128) && !p.setSampleRoot(1, -1), "Invalid MIDI roots must be rejected");
        juce::MemoryBlock state; p.getStateInformation(state);
        prism::PrismProcessor restored; restored.setStateInformation(state.getData(), static_cast<int>(state.getSize()));
        check(restored.getDocument().channels[1].sample->rootKey == 48, "Manual root not persisted");
        const auto plain = writeTone(folder, "plain-tone.wav", 220.0);
        check(p.loadSample(0, plain), "Waveform sample load failed");
        check(p.getDocument().channels[0].sample->rootKey == 57, "Unmapped steady 220 Hz audio should detect MIDI 57");
        check(p.setSampleRoot(0, 60), "Explicit override failed");
        check(p.detectSampleRoot(0), "Re-detection failed");
        check(p.getDocument().channels[0].sample->rootKey == 57, "Re-detection did not replace manual mapping on explicit request");
        p.setRecording(true);
        check(!p.setSampleRoot(0, 60) && !p.detectSampleRoot(0), "Root edits must not change an armed take");
        p.setRecording(false);
        p.releaseResources(); restored.releaseResources();
        std::cout << "SampleRootControlTests: embedded-root precedence, waveform auto-detection, manual root, immutable PCM, duplicate isolation, undo/redo and project recall passed\n";
        return 0;
    } catch (const std::exception& e) { std::cerr << "SampleRootControlTests: " << e.what() << '\n'; return 1; }
}
