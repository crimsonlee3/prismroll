#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <array>
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool v, const char* m) { if (!v) throw std::runtime_error(m); }
namespace prism {
struct ProcessorTestAccess {
    static void install(PrismProcessor& p, std::shared_ptr<juce::AudioPluginInstance> child) {
        p.edit([&](Document& d) { p.instruments[0] = child; d.channels[0].destination = Destination::hosted; }, false);
    }
};
struct EditorTestAccess {
    static juce::Point<float> point(PrismEditor& e, const Note& n) { return {58.0f + static_cast<float>((n.start - e.viewBeat) * e.zoomX) + 10.0f, 22.0f + (e.topPitch - n.pitch) * static_cast<float>(e.rowHeight) + e.rowHeight / 2.0f}; }
};
}
class VelocityProbe final : public juce::AudioPluginInstance {
public:
    VelocityProbe() : AudioPluginInstance(BusesProperties().withOutput("Stereo", juce::AudioChannelSet::stereo(), true)) {}
    std::array<float, 64> received{}; int receivedCount = 0;
    const juce::String getName() const override { return "Velocity regression probe"; }
    void fillInPluginDescription(juce::PluginDescription& d) const override { d.name = getName(); d.isInstrument = true; }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& a, juce::MidiBuffer& m) override {
        a.clear(); for (const auto item : m) if (item.getMessage().isNoteOn() && receivedCount < static_cast<int>(received.size())) received[static_cast<std::size_t>(receivedCount++)] = item.getMessage().getFloatVelocity();
    }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    double getTailLengthSeconds() const override { return 0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return {}; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock&) override {}
    void setStateInformation(const void*, int) override {}
};
static void fixture(prism::PrismProcessor& p) {
    p.edit([](prism::Document& d) {
        auto* s = prism::sequence(d, d.channels[0].id); s->notes.clear();
        for (int i = 0; i < 2; ++i) { prism::Note n; n.id = d.nextId++; n.start = i * 0.5; n.length = 0.2; n.pitch = 60; n.velocity = i == 0 ? 0.2f : 0.8f; s->notes.push_back(n); }
    });
}
static double sampleEnergy(float velocity) {
    auto p = std::make_unique<prism::PrismProcessor>(); p->setFollowHost(false);
    auto sample = std::make_shared<prism::SampleData>(); sample->sampleRate = 48000; sample->rootKey = 60; sample->left.resize(4800); sample->right.resize(4800);
    for (int i = 0; i < 4800; ++i) sample->left[static_cast<std::size_t>(i)] = sample->right[static_cast<std::size_t>(i)] = static_cast<float>(0.2 * std::sin(i * 0.017));
    p->edit([sample, velocity](prism::Document& d) { d.channels[0].sample = sample; auto* s = prism::sequence(d, d.channels[0].id); s->notes.clear(); prism::Note n; n.id = d.nextId++; n.velocity = velocity; n.start = 0; n.length = 0.5; s->notes.push_back(n); });
    p->prepareToPlay(48000, 256); juce::AudioBuffer<float> a(2, 256); juce::MidiBuffer m; p->processBlock(a, m); p->setLocalPlaying(true);
    double energy = 0; for (int b = 0; b < 12; ++b) { p->processBlock(a, m); for (int f = 0; f < a.getNumSamples(); ++f) energy += std::abs(a.getSample(0, f)); }
    p->releaseResources(); return energy;
}
static void testHostedAndPreview() {
    auto p = std::make_unique<prism::PrismProcessor>(); fixture(*p); auto probe = std::make_shared<VelocityProbe>(); prism::ProcessorTestAccess::install(*p, probe);
    p->setFollowHost(false); p->prepareToPlay(48000, 256); juce::AudioBuffer<float> a(2, 256); juce::MidiBuffer m; p->processBlock(a, m); p->setLocalPlaying(true);
    for (int b = 0; b < 75; ++b) p->processBlock(a, m);
    check(probe->receivedCount == 2, "Scheduled notes were duplicated or omitted");
    check(std::abs(probe->received[0] - 0.2f) < 0.009f && std::abs(probe->received[1] - 0.8f) < 0.009f, "Hosted instrument did not receive distinct piano-roll velocities");
    p->setLocalPlaying(false); p->processBlock(a, m);
    std::unique_ptr<juce::AudioProcessorEditor> owner(p->createEditorIfNeeded()); auto& e = dynamic_cast<prism::PrismEditor&>(*owner);
    juce::Component* canvas = nullptr; for (int i = 0; i < e.getNumChildComponents(); ++i) if (e.getChildComponent(i)->getHeight() > 300) canvas = e.getChildComponent(i);
    check(canvas != nullptr, "Piano-roll component missing"); const auto d = p->getDocument(); const auto first = prism::sequence(d, d.channels[0].id)->notes[0]; const auto pt = prism::EditorTestAccess::point(e, first); const auto t = juce::Time::getCurrentTime();
    juce::MouseEvent click(juce::Desktop::getInstance().getMainMouseSource(), pt, juce::ModifierKeys(juce::ModifierKeys::leftButtonModifier), 1, 0, 0, 0, 0, canvas, canvas, t, pt, t, 1, false);
    canvas->mouseDown(click); p->processBlock(a, m); canvas->mouseUp(click); p->processBlock(a, m);
    check(probe->receivedCount == 3 && std::abs(probe->received[2] - 0.2f) < 0.009f, "Note-click preview ignored the edited note's velocity");
    p->editorBeingDeleted(owner.get()); owner.reset(); p->releaseResources();
}
int main() {
    try { juce::ScopedJuceInitialiser_GUI gui; const double low = sampleEnergy(0.2f), high = sampleEnergy(0.8f); check(low > 0.01 && std::abs(high / low - 4.0) < 0.01, "Native sampler velocity does not affect actual playback gain"); testHostedAndPreview(); std::cout << "VelocityTests: native sample gain, hosted MIDI onset velocities and edited-note audition passed\n"; return 0; }
    catch (const std::exception& e) { std::cerr << "VelocityTests FAILED: " << e.what() << '\n'; return 1; }
}
