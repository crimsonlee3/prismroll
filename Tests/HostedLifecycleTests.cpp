#include "PluginProcessor.h"
#include <cmath>
#include <cstring>
#include <iostream>
#include <stdexcept>

static void check(bool condition, const char* message) {
    if (!condition) throw std::runtime_error(message);
}

namespace prism {
// This test target is a different executable from the existing processor tests.
// The processor deliberately grants this exact narrow shim access to loader seams.
struct ProcessorTestAccess {
    static bool configure(PrismProcessor& processor, juce::AudioPluginInstance& instance,
                          const std::vector<std::uint8_t>* state, juce::String& detail) {
        return processor.configureHostedInstance(instance, state, detail);
    }
    static bool commit(PrismProcessor& processor, int row, const juce::PluginDescription& description,
                       std::shared_ptr<juce::AudioPluginInstance> instance, bool projectRestore) {
        const auto document = processor.getDocument();
        return processor.commitHostedInstance(row, document.channels[static_cast<std::size_t>(row)].id,
            processor.pluginLoadGenerations[static_cast<std::size_t>(row)].load(std::memory_order_relaxed),
            description, std::move(instance), projectRestore
                ? PrismProcessor::PluginLoadMode::projectRestore : PrismProcessor::PluginLoadMode::fresh);
    }
    static void setSavedState(PrismProcessor& processor, const std::vector<std::uint8_t>& state) {
        processor.edit([&](Document& document) { document.channels[0].pluginState = state; }, false);
    }
};
}

class FakeInstrument final : public juce::AudioPluginInstance {
public:
    explicit FakeInstrument(bool monoOnlyInput)
        : AudioPluginInstance(BusesProperties().withOutput("Output", monoOnlyInput ? juce::AudioChannelSet::mono()
                                                                              : juce::AudioChannelSet::stereo(), false)),
          monoOnly(monoOnlyInput) {}

    bool monoOnly = false;
    bool held = false;
    bool rejectedState = false;
    int stateCalls = 0;
    int noteOns = 0;
    int lastNoteOnOffset = -1;
    int preparedBlockSize = 0;
    double preparedRate = 0.0;

    bool isBusesLayoutSupported(const BusesLayout& layout) const override {
        if (!layout.inputBuses.isEmpty() || layout.outputBuses.size() != 1) return false;
        const auto& output = layout.outputBuses[0];
        return output == juce::AudioChannelSet::mono()
            || (!monoOnly && output == juce::AudioChannelSet::stereo());
    }
    const juce::String getName() const override { return monoOnly ? "Mono lifecycle fake" : "Stereo lifecycle fake"; }
    void fillInPluginDescription(juce::PluginDescription& description) const override {
        description.name = getName(); description.fileOrIdentifier = monoOnly ? "test://mono" : "test://stereo";
        description.pluginFormatName = "HostedLifecycleTest"; description.isInstrument = true;
    }
    void prepareToPlay(double rate, int maximumBlockSize) override { preparedRate = rate; preparedBlockSize = maximumBlockSize; }
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& audio, juce::MidiBuffer& midi) override {
        audio.clear();
        for (const auto metadata : midi) {
            const auto message = metadata.getMessage();
            if (message.isNoteOn()) { held = true; ++noteOns; lastNoteOnOffset = metadata.samplePosition; }
            else if (message.isNoteOff() || message.isAllNotesOff() || message.isAllSoundOff()) held = false;
        }
        if (!held) return;
        for (int channel = 0; channel < audio.getNumChannels(); ++channel)
            for (int frame = 0; frame < audio.getNumSamples(); ++frame) audio.setSample(channel, frame, 0.125f);
    }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    double getTailLengthSeconds() const override { return 0.0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return {}; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock&) override {}
    void setStateInformation(const void* data, int size) override {
        static constexpr char expected[] = "restore-v1";
        ++stateCalls;
        rejectedState = size != static_cast<int>(sizeof(expected) - 1)
            || std::memcmp(data, expected, sizeof(expected) - 1) != 0;
    }
};

static juce::PluginDescription descriptionFor(const FakeInstrument& instrument) {
    juce::PluginDescription description;
    instrument.fillInPluginDescription(description);
    return description;
}

static double energy(const juce::AudioBuffer<float>& audio) {
    double result = 0.0;
    for (int channel = 0; channel < audio.getNumChannels(); ++channel)
        for (int frame = 0; frame < audio.getNumSamples(); ++frame) result += std::abs(audio.getSample(channel, frame));
    return result;
}

static void testFreshLoadDoesNotApplyPreviousChildStateAndRendersWhilePaused() {
    prism::PrismProcessor processor;
    processor.prepareToPlay(48000.0, 64);
    prism::ProcessorTestAccess::setSavedState(processor, { 0xde, 0xad, 0xbe, 0xef });

    auto child = std::make_shared<FakeInstrument>(false);
    juce::String detail;
    check(prism::ProcessorTestAccess::configure(processor, *child, nullptr, detail), "Fresh child configuration failed");
    check(child->stateCalls == 0 && !child->rejectedState, "Fresh replacement applied previous plug-in state");
    check(child->getBus(false, 0)->isEnabled() && child->getTotalNumOutputChannels() == 2,
          "Disabled stereo main output was not negotiated and enabled");
    check(std::abs(child->preparedRate - 48000.0) < 0.01 && child->preparedBlockSize == 8192,
          "Loader did not prepare the child with the actual processor capacity");

    check(prism::ProcessorTestAccess::commit(processor, 0, descriptionFor(*child), child, false), "Fresh child did not commit");
    check(processor.getDocument().channels[0].pluginState.empty(), "Fresh replacement retained old child state in the document");

    processor.setFollowHost(false); processor.setLocalPlaying(false); processor.setInputMonitoring(true); processor.setMidiInputChannel(0);
    juce::AudioBuffer<float> audio(2, 64); juce::MidiBuffer midi;
    processor.processBlock(audio, midi); // Adopt the committed render plan while the transport is paused.
    midi.addEvent(juce::MidiMessage::noteOn(1, 67, 0.75f), 9);
    processor.processBlock(audio, midi);
    check(child->noteOns == 1 && child->lastNoteOnOffset == 9, "Paused host callback did not deliver real MIDI to the hosted child");
    check(energy(audio) > 0.01, "Hosted stereo child was silent after main-bus negotiation");
    processor.releaseResources();
}

static void testProjectRestoreUsesExactStateAndNegotiatesMono() {
    prism::PrismProcessor processor;
    processor.prepareToPlay(44100.0, 128);
    const std::vector<std::uint8_t> savedState { 'r', 'e', 's', 't', 'o', 'r', 'e', '-', 'v', '1' };
    prism::ProcessorTestAccess::setSavedState(processor, savedState);

    auto child = std::make_shared<FakeInstrument>(true);
    juce::String detail;
    check(prism::ProcessorTestAccess::configure(processor, *child, &savedState, detail), "Project restore child configuration failed");
    check(child->stateCalls == 1 && !child->rejectedState, "Project restore supplied a wrong-format child state");
    check(child->getBus(false, 0)->isEnabled() && child->getTotalNumOutputChannels() == 1,
          "Disabled mono main output was not negotiated and enabled");
    check(prism::ProcessorTestAccess::commit(processor, 0, descriptionFor(*child), child, true), "Restored child did not commit");
    check(processor.getDocument().channels[0].pluginState == savedState, "Project restore unexpectedly discarded matching child state");

    processor.setFollowHost(false); processor.setLocalPlaying(false); processor.setInputMonitoring(true); processor.setMidiInputChannel(0);
    juce::AudioBuffer<float> audio(2, 128); juce::MidiBuffer midi;
    processor.processBlock(audio, midi);
    midi.addEvent(juce::MidiMessage::noteOn(1, 60, 1.0f), 11);
    processor.processBlock(audio, midi);
    check(child->noteOns == 1 && energy(audio) > 0.01,
          "Hosted mono child was not rendered to the stereo host callback after restore");
    processor.releaseResources();
}

static void testSuspensionIsReportedWithoutResumingTheChild() {
    prism::PrismProcessor processor;
    processor.prepareToPlay(44100.0, 64);
    FakeInstrument suspended(false);
    suspended.suspendProcessing(true);
    juce::String detail;
    check(prism::ProcessorTestAccess::configure(processor, suspended, nullptr, detail), "Suspended child should still configure");
    check(suspended.isSuspended() && detail.containsIgnoreCase("suspended"),
          "Loader silently resumed or failed to report a suspended child");
    processor.releaseResources();
}

int main() {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        testFreshLoadDoesNotApplyPreviousChildStateAndRendersWhilePaused();
        testProjectRestoreUsesExactStateAndNegotiatesMono();
        testSuspensionIsReportedWithoutResumingTheChild();
        std::cout << "HostedLifecycleTests: fresh/restore state, disabled main-bus negotiation, paused MIDI rendering, mono routing, and suspension reporting passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "HostedLifecycleTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
