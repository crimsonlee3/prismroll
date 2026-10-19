#include "PluginProcessor.h"
#include <iostream>
#include <stdexcept>
static void check(bool value, const char* message) { if (!value) throw std::runtime_error(message); }
namespace prism {
struct ProcessorTestAccess {
    static void install(PrismProcessor& p, int row, const std::shared_ptr<juce::AudioPluginInstance>& instance) {
        p.edit([&](Document& d) { d.channels[static_cast<std::size_t>(row)].destination = Destination::hosted; p.instruments[static_cast<std::size_t>(row)] = instance; });
    }
    static juce::AudioPluginInstance* child(const PrismProcessor& p, int row) { return p.instruments[static_cast<std::size_t>(row)].get(); }
};
}
class Child final : public juce::AudioPluginInstance {
public:
    explicit Child(const juce::String& n) : AudioPluginInstance(BusesProperties().withOutput("Stereo", juce::AudioChannelSet::stereo(), true)), name(n) {}
    const juce::String getName() const override { return name; }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& audio, juce::MidiBuffer&) override { audio.clear(); }
    double getTailLengthSeconds() const override { return 0; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    bool isMidiEffect() const override { return false; }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return {}; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock& data) override { data.replaceAll(name.toRawUTF8(), static_cast<size_t>(name.getNumBytesAsUTF8())); }
    void setStateInformation(const void*, int) override {}
    void fillInPluginDescription(juce::PluginDescription& d) const override { d.name = name; d.isInstrument = true; }
private:
    juce::String name;
};
int main() {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        auto p = std::make_unique<prism::PrismProcessor>();
        p->addChannel(); p->addChannel();
        auto first = std::make_shared<Child>("First"), second = std::make_shared<Child>("Second"), third = std::make_shared<Child>("Third");
        prism::ProcessorTestAccess::install(*p, 0, first); prism::ProcessorTestAccess::install(*p, 1, second); prism::ProcessorTestAccess::install(*p, 2, third);
        p->edit([](prism::Document& d) {
            auto alternate = *prism::activePattern(d); alternate.id = d.nextId++; d.patterns.push_back(alternate);
            for (auto& pattern : d.patterns) for (auto& seq : pattern.sequences) { prism::Note n; n.id = d.nextId++; n.pitch = 60; seq.notes.push_back(n); }
        });
        p->setActiveChannel(2);
        const auto original = p->getDocument(); const auto removed = original.channels[1].id;
        check(p->removeChannel(1), "Could not delete a valid middle channel");
        auto d = p->getDocument(); check(d.channels.size() == 2 && d.channels[1].id == original.channels[2].id, "Deletion changed the wrong channels");
        check(prism::ProcessorTestAccess::child(*p, 0) == first.get() && prism::ProcessorTestAccess::child(*p, 1) == third.get(), "Remaining hosted instances were not kept aligned");
        check(p->getActiveChannel() == 1, "Active channel did not follow a moved Rack row");
        for (const auto& pattern : d.patterns) for (const auto& seq : pattern.sequences) check(seq.channelId != removed, "Deleted row left a sequence in another pattern");
        p->undo(); d = p->getDocument();
        check(d.channels.size() == 3 && d.channels[1].id == removed, "Undo did not restore the deleted row");
        check(prism::ProcessorTestAccess::child(*p, 1) == second.get() && prism::ProcessorTestAccess::child(*p, 2) == third.get(), "Undo restored a silent/wrong hosted instrument");
        check(p->getActiveChannel() == 2, "Undo lost the previous active channel");
        for (const auto& pattern : d.patterns) check(pattern.sequences.size() == 3, "Undo did not restore notes in every pattern");
        p->redo(); check(p->getDocument().channels.size() == 2 && prism::ProcessorTestAccess::child(*p, 1) == third.get(), "Redo lost hosted-owner mapping");
        check(!p->removeChannel(-1) && !p->removeChannel(5), "Invalid deletion was accepted");
        check(p->removeChannel(1) && p->removeChannel(0), "Could not delete remaining Rack channels");
        check(p->getDocument().channels.empty(), "Last-channel deletion left stale data");
        p->undo(); check(p->getDocument().channels.size() == 1 && prism::ProcessorTestAccess::child(*p, 0) == first.get(), "Undo of last-channel deletion lost the instrument");
        std::cout << "ChannelDeleteTests: per-pattern deletion, stable neighboring owners, runtime-aware Undo/Redo and empty Rack passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << "ChannelDeleteTests FAILED: " << error.what() << '\n'; return 1; }
}
