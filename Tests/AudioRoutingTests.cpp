#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <array>
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool good, const char* message) { if (!good) throw std::runtime_error(message); }
static double energy(const juce::AudioBuffer<float>& b) {
    double sum = 0; for (int i = 0; i < b.getNumSamples(); ++i) sum += std::abs(b.getSample(0, i)); return sum;
}
namespace prism {
// The test fixture is intentionally not an external plugin or a shipping synth.
struct ProcessorTestAccess {
    static void drain(PrismProcessor& p) { p.timerCallback(); }
    static void install(PrismProcessor& p, int row, std::shared_ptr<juce::AudioPluginInstance> child) {
        p.edit([&](Document& d) { p.instruments[static_cast<std::size_t>(row)] = child; d.channels[static_cast<std::size_t>(row)].destination = Destination::hosted; }, false);
    }
    static std::size_t windows(const PrismProcessor& p) { return p.instrumentWindows.size(); }
    static juce::DocumentWindow* window(PrismProcessor& p, std::size_t index) { return p.instrumentWindows[index].get(); }
};
}
class ProbeInstrument final : public juce::AudioPluginInstance {
public:
    ProbeInstrument() : AudioPluginInstance(BusesProperties().withOutput("Output", juce::AudioChannelSet::stereo(), true)) {}
    std::array<std::array<bool, 128>, 16> held{};
    int editorsCreated = 0, totalOnsets = 0;
    const juce::String getName() const override { return "Routing test instrument"; }
    void fillInPluginDescription(juce::PluginDescription& d) const override { d.name = getName(); d.isInstrument = true; d.pluginFormatName = "Test"; }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& b, juce::MidiBuffer& midi) override {
        b.clear();
        for (const auto item : midi) {
            const auto m = item.getMessage(); const int c = std::clamp(m.getChannel() - 1, 0, 15);
            if (m.isAllNotesOff() || m.isAllSoundOff()) held[static_cast<std::size_t>(c)].fill(false);
            else if (m.isNoteOn()) { held[static_cast<std::size_t>(c)][static_cast<std::size_t>(m.getNoteNumber())] = true; ++totalOnsets; }
            else if (m.isNoteOff()) held[static_cast<std::size_t>(c)][static_cast<std::size_t>(m.getNoteNumber())] = false;
        }
    }
    bool hasEditor() const override { return true; }
    juce::AudioProcessorEditor* createEditor() override { ++editorsCreated; auto* e = new juce::GenericAudioProcessorEditor(*this); e->setSize(260, 160); return e; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    double getTailLengthSeconds() const override { return 0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return ""; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock&) override {}
    void setStateInformation(const void*, int) override {}
};
class Clock final : public juce::AudioPlayHead {
public:
    juce::int64 sample = 0;
    double jitter = 0;
    bool playing = false;
    juce::Optional<PositionInfo> getPosition() const override {
        PositionInfo p; p.setTimeInSamples(sample); p.setPpqPosition(static_cast<double>(sample) * 120.0 / (60.0 * 48000.0) + jitter);
        p.setBpm(120); p.setIsPlaying(playing); return p;
    }
};
static juce::File makeClap(const juce::File& folder) {
    juce::AudioBuffer<float> pcm(2, 4096); std::uint32_t seed = 193193;
    for (int i = 0; i < pcm.getNumSamples(); ++i) {
        seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
        const float noise = static_cast<float>(seed & 65535) / 32768.0f - 1.0f;
        const auto value = 0.35f * noise * static_cast<float>(std::exp(-static_cast<double>(i) / 900.0));
        pcm.setSample(0, i, value); pcm.setSample(1, i, value);
    }
    const auto file = folder.getChildFile("known-clap.wav"); file.deleteFile();
    juce::WavAudioFormat format; auto stream = std::unique_ptr<juce::FileOutputStream>(file.createOutputStream());
    check(stream != nullptr, "Cannot create test clap");
    auto* owned = stream.release();
    std::unique_ptr<juce::AudioFormatWriter> writer(format.createWriterFor(owned, 48000, 2, 24, {}, 0));
    if (!writer) delete owned;
    check(writer && writer->writeFromAudioSampleBuffer(pcm, 0, pcm.getNumSamples()), "Cannot write test clap");
    return file;
}
static void testClapPcmAndClock(const juce::File& fixture) {
    auto p = std::make_unique<prism::PrismProcessor>();
    check(p->loadSample(0, fixture), "Known clap did not load");
    p->edit([](prism::Document& d) { prism::Note n; n.id = d.nextId++; n.pitch = d.channels[0].sample->rootKey; n.start = 0; n.length = 0.23; prism::sequence(d, d.channels[0].id)->notes = { n }; });
    Clock clock; p->setPlayHead(&clock); p->setFollowHost(true); p->prepareToPlay(48000, 64);
    juce::AudioBuffer<float> b(2, 64); juce::MidiBuffer midi;
    for (int i = 0; i < 3; ++i) p->processBlock(b, midi);
    const auto doc = p->getDocument(); const auto source = doc.channels[0].sample;
    check(source && source->sourcePath == fixture.getFullPathName().toStdString(), "Wrong source sample adopted");
    clock.playing = true;
    double total = 0; double maxError = 0;
    const int attack = std::min(256, static_cast<int>(std::ceil(48000.0 * 0.003)));
    const float scale = 0.8f * doc.channels[0].gain * std::sqrt(0.5f);
    for (int block = 0; block < 160; ++block) {
        clock.jitter = block == 0 ? 0 : ((block & 1) ? 0.0004 : -0.0004);
        p->processBlock(b, midi); total += energy(b);
        for (int i = 0; i < 64; ++i) {
            const int frame = block * 64 + i;
            const float expected = frame < static_cast<int>(source->left.size()) ? source->left[static_cast<std::size_t>(frame)] * scale * std::min(1.0f, static_cast<float>(frame) / attack) : 0.0f;
            maxError = std::max(maxError, static_cast<double>(std::abs(b.getSample(0, i) - expected)));
            check(std::isfinite(b.getSample(0, i)), "Non-finite sequenced clap audio");
        }
        clock.sample += 64;
    }
    check(total > 0.1, "Sequenced clap is silent");
    check(maxError < 0.00003, "Sequenced clap does not reproduce its source PCM, or PPQ jitter retriggered it");
    check(energy(b) < 0.000001, "Clap acquired a synthetic or stale tail after PCM ended");
    // A genuine backward sample-clock seek must restart the source exactly once.
    clock.sample = 0; clock.jitter = 0; p->processBlock(b, midi);
    check(energy(b) > 0.001, "Real transport seek did not replay the clap");
    p->releaseResources(); p->setPlayHead(nullptr);
}
static void testGraphOrdering(const juce::File& fixture) {
    auto p = std::make_unique<prism::PrismProcessor>(); p->setFollowHost(false); p->prepareToPlay(48000, 64);
    for (int i = 0; i < 11; ++i) p->edit([i](prism::Document& d) { d.channels[0].name = "Older edit " + std::to_string(i); }, false);
    juce::AudioBuffer<float> b(2, 64); juce::MidiBuffer midi; p->processBlock(b, midi);
    check(p->loadSample(0, fixture), "Clap load failed after queue overflow");
    p->processBlock(b, midi); prism::ProcessorTestAccess::drain(*p); p->processBlock(b, midi);
    p->audition(60, true); p->processBlock(b, midi);
    const auto loaded = p->getDocument().channels[0].sample;
    const float scale = 0.8f * p->getDocument().channels[0].gain * std::sqrt(0.5f);
    double maxError = 0;
    for (int i = 0; i < 64; ++i) {
        const auto expected = loaded->left[static_cast<std::size_t>(i)] * scale * static_cast<float>(i) / 144.0f;
        maxError = std::max(maxError, static_cast<double>(std::abs(b.getSample(0, i) - expected)));
    }
    check(maxError < 0.00003, "An older overflow snapshot replaced the newly loaded clap");
    p->audition(60, false); p->releaseResources();
}
static void testHostedChordAndEditors() {
    auto p = std::make_unique<prism::PrismProcessor>(); auto child = std::make_shared<ProbeInstrument>();
    prism::ProcessorTestAccess::install(*p, 0, child);
    p->edit([](prism::Document& d) { auto* seq = prism::sequence(d, d.channels[0].id); for (int pitch : { 57, 64, 69 }) { prism::Note n; n.id = d.nextId++; n.pitch = pitch; n.start = 0; n.length = 1; seq->notes.push_back(n); } });
    p->setFollowHost(false); p->setLocalPlaying(false); p->prepareToPlay(48000, 64);
    juce::AudioBuffer<float> b(2, 64); juce::MidiBuffer midi; p->processBlock(b, midi); p->setLocalPlaying(true); p->processBlock(b, midi);
    for (int pitch : { 57, 64, 69 }) check(child->held[0][static_cast<std::size_t>(pitch)], "Hosted instrument did not receive every chord note");
    check(child->totalOnsets == 3, "Chord onsets were duplicated");
    std::unique_ptr<juce::AudioProcessorEditor> mainEditor(p->createEditorIfNeeded());
    p->openInstrumentEditor(0); check(child->getActiveEditor() != nullptr, "Instrument editor not created");
    check(prism::ProcessorTestAccess::windows(*p) == 1, "Wrong initial editor window count");
    auto* window = prism::ProcessorTestAccess::window(*p, 0);
    check(!window->isOnDesktop() && window->getParentComponent() == mainEditor.get(), "Hosted editor escaped the Logic-owned PrismRoll view");
    window->closeButtonPressed(); check(!window->isVisible() && child->getActiveEditor() == nullptr, "Instrument editor did not close and release its native view");
    p->openInstrumentEditor(0); check(window->isVisible(), "Closed instrument editor did not reopen");
    p->openInstrumentEditor(0); check(child->editorsCreated == 2 && prism::ProcessorTestAccess::windows(*p) == 1, "Reopen failed to recreate the native editor or created a duplicate window");
    p->setLocalPlaying(false); p->processBlock(b, midi);
    for (int pitch : { 57, 64, 69 }) check(!child->held[0][static_cast<std::size_t>(pitch)], "Hosted chord hung after transport stop");
    p->releaseResources();
    p->editorBeingDeleted(mainEditor.get()); mainEditor.reset();
}
static void testKeyboardRowRelease() {
    auto p = std::make_unique<prism::PrismProcessor>(); p->addChannel();
    auto first = std::make_shared<ProbeInstrument>(), second = std::make_shared<ProbeInstrument>();
    prism::ProcessorTestAccess::install(*p, 0, first); prism::ProcessorTestAccess::install(*p, 1, second);
    p->setMidiInputChannel(0);
    p->setFollowHost(false); p->prepareToPlay(48000, 64);
    juce::AudioBuffer<float> b(2, 64); juce::MidiBuffer midi; p->processBlock(b, midi);
    p->setActiveChannel(0); midi.addEvent(juce::MidiMessage::noteOn(2, 69, 0.8f), 0); p->processBlock(b, midi);
    check(first->held[1][69], "Keyboard note-on went to wrong Rack row");
    p->setActiveChannel(1); midi.addEvent(juce::MidiMessage::noteOff(2, 69), 0); p->processBlock(b, midi);
    check(!first->held[1][69], "Keyboard release after a channel switch went to the wrong instrument");
    p->releaseResources();
}
static void testSamplerReleases() {
    auto p = std::make_unique<prism::PrismProcessor>(); p->setFollowHost(false); p->prepareToPlay(48000, 64);
    juce::AudioBuffer<float> b(2, 64); juce::MidiBuffer midi; p->processBlock(b, midi);
    p->audition(60, true); p->processBlock(b, midi); check(energy(b) > 0.00001, "Preview tone did not start");
    p->audition(60, false); for (int i = 0; i < 6; ++i) p->processBlock(b, midi);
    check(energy(b) < 0.000001, "Mouse preview ignored release in one-shot mode");
    p->audition(60, true); p->audition(60, false);
    for (int i = 0; i < 6; ++i) p->processBlock(b, midi);
    check(energy(b) < 0.000001, "Same-block quick preview release was reordered before onset");
    midi.addEvent(juce::MidiMessage::noteOn(1, 60, 0.8f), 0); p->processBlock(b, midi);
    midi.addEvent(juce::MidiMessage::controllerEvent(1, 64, 127), 0); p->processBlock(b, midi);
    midi.addEvent(juce::MidiMessage::noteOff(1, 60), 0); p->processBlock(b, midi);
    check(energy(b) > 0.00001, "Sustain failed to hold a released key");
    midi.addEvent(juce::MidiMessage::controllerEvent(1, 64, 0), 0); for (int i = 0; i < 6; ++i) p->processBlock(b, midi);
    check(energy(b) < 0.000001, "Pedal-up left a native keyboard voice ringing");
    p->releaseResources();
}
static void testRenameAndRack(const juce::File& folder) {
    auto p = std::make_unique<prism::PrismProcessor>();
    std::unique_ptr<juce::AudioProcessorEditor> editor(p->createEditor());
    auto* native = dynamic_cast<prism::PrismEditor*>(editor.get()); check(native != nullptr, "Wrong editor type");
    const auto stableId = p->getDocument().channels[0].id;
    check(native->perform(juce::ApplicationCommandTarget::InvocationInfo(prism::PrismEditor::renameChannelCommand)), "Rename command failed");
    juce::AlertWindow* dialog = nullptr;
    for (int i = 0; i < editor->getNumChildComponents(); ++i) if (auto* a = dynamic_cast<juce::AlertWindow*>(editor->getChildComponent(i))) dialog = a;
    check(dialog && dialog->getParentComponent() == editor.get(), "Rename dialog escaped the plugin");
    auto* field = dialog->getTextEditor("channelName"); check(field != nullptr, "Rename text field missing");
    field->setText("Clap test", false); dialog->exitModalState(1);
    struct EndLoop : juce::Timer { void timerCallback() override { stopTimer(); juce::MessageManager::getInstance()->stopDispatchLoop(); } } end;
    end.startTimer(100); juce::MessageManager::getInstance()->runDispatchLoop();
    check(p->getDocument().channels[0].name == "Clap test" && p->getDocument().channels[0].id == stableId, "Rename changed identity or failed to apply");
    p->undo(); check(p->getDocument().channels[0].name == "Sampler", "Rename could not be undone");
    const juce::Point<float> point(125, 12); const auto now = juce::Time::getCurrentTime();
    editor->mouseDown(juce::MouseEvent(juce::Desktop::getInstance().getMainMouseSource(), point, juce::ModifierKeys(juce::ModifierKeys::leftButtonModifier), 1, 0, 0, 0, 0, editor.get(), editor.get(), now, point, now, 1, false));
    const auto image = editor->createComponentSnapshot(editor->getLocalBounds(), true, 1);
    const auto file = folder.getChildFile("Rack-012-Preview.png"); file.deleteFile();
    auto out = std::unique_ptr<juce::FileOutputStream>(file.createOutputStream()); juce::PNGImageFormat png;
    check(out && png.writeImageToStream(image, *out), "Rack preview write failed");
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File folder(argc > 1 ? argv[1] : "/tmp/PrismRoll-routing-tests"); folder.createDirectory();
        const auto fixture = makeClap(folder);
        testClapPcmAndClock(fixture); testGraphOrdering(fixture); testHostedChordAndEditors(); testKeyboardRowRelease(); testSamplerReleases(); testRenameAndRack(folder);
        std::cout << "AudioRoutingTests: source PCM, PPQ jitter, real seek, snapshot freshness, chord MIDI, editor reopen, keyboard release, sustain, and rename passed\n";
        return 0;
    } catch (const std::exception& e) { std::cerr << "AudioRoutingTests FAILED: " << e.what() << '\n'; return 1; }
}
