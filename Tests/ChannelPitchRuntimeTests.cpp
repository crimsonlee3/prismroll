#include "PluginProcessor.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

static void check(bool value, const char* message) { if (!value) throw std::runtime_error(message); }
namespace prism {
struct ProcessorTestAccess {
    static void install(PrismProcessor& p, int row, std::shared_ptr<juce::AudioPluginInstance> child) {
        p.edit([&](Document& d) { p.instruments[static_cast<std::size_t>(row)] = child; d.channels[static_cast<std::size_t>(row)].destination = Destination::hosted; }, false);
    }
    static void drain(PrismProcessor& p) { p.timerCallback(); }
};
}
class PitchProbe final : public juce::AudioPluginInstance {
public:
    PitchProbe() : AudioPluginInstance(BusesProperties().withOutput("Output", juce::AudioChannelSet::stereo(), true)) {}
    std::array<std::array<bool, 128>, 16> held{};
    std::vector<int> onsets;
    const juce::String getName() const override { return "Channel pitch probe"; }
    void fillInPluginDescription(juce::PluginDescription& d) const override { d.name = getName(); d.isInstrument = true; d.pluginFormatName = "Test"; }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& b, juce::MidiBuffer& midi) override {
        b.clear();
        for (const auto item : midi) {
            const auto m = item.getMessage(); const int color = std::clamp(m.getChannel() - 1, 0, 15);
            if (m.isAllNotesOff() || m.isAllSoundOff()) held[static_cast<std::size_t>(color)].fill(false);
            else if (m.isNoteOn()) { held[static_cast<std::size_t>(color)][static_cast<std::size_t>(m.getNoteNumber())] = true; onsets.push_back(m.getNoteNumber()); }
            else if (m.isNoteOff()) held[static_cast<std::size_t>(color)][static_cast<std::size_t>(m.getNoteNumber())] = false;
        }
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
struct Rig {
    std::unique_ptr<prism::PrismProcessor> p = std::make_unique<prism::PrismProcessor>();
    juce::AudioBuffer<float> audio{2, 256};
    void prepare() { p->setFollowHost(false); p->setMidiInputChannel(0); p->prepareToPlay(48000, 256); render(); }
    void render(juce::MidiBuffer input = {}) { p->processBlock(audio, input); }
    void key(int pitch, bool on, int color = 1) { juce::MidiBuffer m; m.addEvent(on ? juce::MidiMessage::noteOn(color, pitch, 0.8f) : juce::MidiMessage::noteOff(color, pitch), 0); render(m); }
    ~Rig() { p->releaseResources(); }
};
static std::shared_ptr<PitchProbe> install(Rig& rig, int row = 0) {
    auto probe = std::make_shared<PitchProbe>(); prism::ProcessorTestAccess::install(*rig.p, row, probe); return probe;
}
static void setPitch(Rig& r, int row, int transpose, prism::ScaleMapping mode = prism::ScaleMapping::off, int root = 0) {
    r.p->edit([=](prism::Document& d) { auto& c = d.channels[static_cast<std::size_t>(row)]; c.transposeSemitones = transpose; c.scaleMapping = mode; c.scaleRoot = root; });
}
static void requireHeld(const PitchProbe& probe, std::initializer_list<int> notes, bool expected, const char* why) {
    for (int pitch : notes) check(probe.held[0][static_cast<std::size_t>(pitch)] == expected, why);
}
static void testScheduledChord() {
    Rig r; auto child = install(r); setPitch(r, 0, 2);
    r.p->edit([](prism::Document& d) { for (int pitch : {57, 60, 64}) { prism::Note n; n.id = d.nextId++; n.pitch = pitch; n.start = 0; n.length = 0.5; prism::sequence(d, d.channels[0].id)->notes.push_back(n); } });
    r.prepare(); r.p->setLocalPlaying(true); r.render(); requireHeld(*child, {59, 62, 66}, true, "Scheduled A-minor did not transpose to B-minor once");
    requireHeld(*child, {57, 60, 64}, false, "Hosted sequencer also emitted untransposed notes");
    const auto d = r.p->getDocument(); const auto* seq = prism::sequence(d, d.channels[0].id);
    check(seq->notes[0].pitch == 57 && seq->notes[1].pitch == 60 && seq->notes[2].pitch == 64, "Channel transpose rewrote authored pitches");
    r.p->setLocalPlaying(false); r.render(); requireHeld(*child, {59, 62, 66}, false, "Stop failed to release transposed chord");
}
static void testKeyboardReleaseAndIsolation() {
    Rig r; r.p->addChannel(); auto a = install(r, 0), b = install(r, 1); setPitch(r, 0, -12); setPitch(r, 1, 12); r.prepare();
    r.p->setActiveChannel(0); r.key(60, true); requireHeld(*a, {48}, true, "Live keyboard transpose missing");
    r.p->setActiveChannel(1); r.key(60, false); requireHeld(*a, {48}, false, "Key release addressed new active row instead of original transformed destination");
    r.key(64, true); requireHeld(*b, {76}, true, "Other row transpose missing");
    r.p->setActiveChannel(0); r.key(67, true); requireHeld(*a, {55}, true, "First row note not held");
    setPitch(r, 0, 1); r.render(); requireHeld(*a, {55}, false, "Changing channel pitch left old hosted note hanging");
    requireHeld(*b, {76}, true, "Changing one row silenced another row");
    r.key(67, false); r.key(67, true); requireHeld(*a, {68}, true, "New key did not use updated transpose");
    r.key(67, false); r.p->setActiveChannel(1); r.key(64, false); requireHeld(*b, {76}, false, "Other row key stuck");
    // Changing an equivalent-pitch mode and receiving a same-frame new onset
    // must send old cleanup BEFORE the new onset, not kill it afterwards.
    setPitch(r, 0, 0); r.p->setActiveChannel(0); r.key(60, true);
    setPitch(r, 0, 0, prism::ScaleMapping::major, 0); r.key(60, true); requireHeld(*a, {60}, true, "Pitch-change cleanup killed the same-frame replacement onset");
    r.key(60, false); requireHeld(*a, {60}, false, "Rearticulated key stuck");
}
static void testPreviewAndWhiteKeys() {
    Rig r; auto child = install(r); setPitch(r, 0, 0, prism::ScaleMapping::naturalMinor, 11); r.prepare();
    for (int pitch : {60, 64, 67}) r.p->audition(pitch, true);
    r.render(); requireHeld(*child, {59, 62, 66}, true, "C-based preview shape did not map to B-minor");
    check(child->onsets.size() == 3, "White-key preview duplicated an onset");
    for (int pitch : {60, 64, 67}) r.p->audition(pitch, false);
    r.render(); requireHeld(*child, {59, 62, 66}, false, "Mapped preview notes ignored release");
    const auto before = child->onsets.size(); r.key(61, true); r.key(61, false); r.p->audition(61, true); r.p->audition(61, false); r.render();
    check(child->onsets.size() == before, "Strict white-key mode emitted an ignored black key");
    r.p->audition(60, true); r.render(); setPitch(r, 0, 12); r.render(); requireHeld(*child, {59}, false, "Pitch change left a preview sounding at its old pitch");
    r.p->audition(60, false); r.render();
    setPitch(r, 0, -24); r.render(); const auto count = child->onsets.size(); r.key(3, true); r.key(3, false);
    check(child->onsets.size() == count, "Out-of-range transpose wrapped/clamped into an audible note");
}
static std::vector<int> midiPitches(const juce::File& file) {
    auto in = file.createInputStream(); juce::MidiFile midi; check(in && midi.readFrom(*in, false), "Cannot read generated pitch MIDI");
    std::vector<int> pitches;
    for (int t = 0; t < midi.getNumTracks(); ++t) for (int i = 0; i < midi.getTrack(t)->getNumEvents(); ++i) {
        const auto m = midi.getTrack(t)->getEventPointer(i)->message; if (m.isNoteOn()) pitches.push_back(m.getNoteNumber());
    }
    return pitches;
}
static void testRecordingAndExport(const juce::File& folder) {
    Rig r; auto child = install(r); setPitch(r, 0, 2); r.prepare(); r.p->setRecording(true); r.p->setLocalPlaying(true);
    juce::MidiBuffer input; input.addEvent(juce::MidiMessage::noteOn(1, 69, 0.7f), 0); input.addEvent(juce::MidiMessage::noteOff(1, 69), 128); r.render(input);
    prism::ProcessorTestAccess::drain(*r.p); auto d = r.p->getDocument(); const auto* seq = prism::sequence(d, d.channels[0].id);
    check(seq && seq->notes.size() == 1 && seq->notes[0].pitch == 69, "Recorder stored mapped pitch instead of raw source pitch");
    check(child->onsets.size() == 1 && child->onsets[0] == 71, "Live monitor did not transform recorded source once");
    r.p->setRecording(false); r.p->setLocalPlaying(false); r.render();
    const auto file = folder.getChildFile("sounding-pitch.mid"); check(r.p->exportMidi(file, false, 0, 1, false), "Mapped MIDI export failed");
    check(midiPitches(file) == std::vector<int>{71}, "MIDI export omitted or doubled transpose");
    const auto score = folder.getChildFile("raw-source.prscore"); check(r.p->saveScore(score), "Native score export failed");
    const auto root = juce::JSON::parse(score.loadFileAsString()); check(static_cast<int>((*root["notes"].getArray())[0]["pitch"]) == 69, "Native score baked channel transpose into authored notes");
    r.p->undo(); check(prism::sequence(r.p->getDocument(), d.channels[0].id)->notes.empty(), "One-take Undo stopped working after channel transform");
}
static void testPersistenceAndUndo() {
    Rig r; setPitch(r, 0, -12, prism::ScaleMapping::naturalMinor, 11); juce::MemoryBlock state; r.p->getStateInformation(state);
    auto restored = std::make_unique<prism::PrismProcessor>(); restored->setStateInformation(state.getData(), static_cast<int>(state.getSize()));
    const auto c = restored->getDocument().channels[0]; check(c.transposeSemitones == -12 && c.scaleMapping == prism::ScaleMapping::naturalMinor && c.scaleRoot == 11, "Project recall lost channel pitch controls");
    r.p->undo(); check(r.p->getDocument().channels[0].transposeSemitones == 0, "Transpose is not undoable"); r.p->redo(); check(r.p->getDocument().channels[0].transposeSemitones == -12, "Transpose Redo failed");
    auto legacy = juce::JSON::parse(juce::String::fromUTF8(static_cast<const char*>(state.getData()), static_cast<int>(state.getSize())));
    auto* value = (*legacy["channels"].getArray())[0].getDynamicObject(); value->removeProperty("transposeSemitones"); value->removeProperty("scaleMapping"); value->removeProperty("scaleRoot");
    const auto text = juce::JSON::toString(legacy); restored->setStateInformation(text.toRawUTF8(), text.getNumBytesAsUTF8());
    const auto old = restored->getDocument().channels[0]; check(old.transposeSemitones == 0 && old.scaleMapping == prism::ScaleMapping::off && old.scaleRoot == 0, "Legacy project did not default to zero/off");
}
static void testTransferPitchSafeguard() {
    Rig r; r.p->edit([](prism::Document& d) { auto sample = std::make_shared<prism::SampleData>(); sample->sampleRate = 48000; sample->rootKey = 60; sample->left.assign(128, 0.1f); d.channels[0].sample = sample; d.channels[0].destination = prism::Destination::sample; });
    setPitch(r, 0, 2); check(r.p->prepareQuickSamplerTransfer(0) == juce::File{}, "Old Quick Sampler v1 schema silently accepted unsupported transpose");
    check(r.p->getStatus().containsIgnoreCase("transfer-v2"), "Transpose handoff blocker was not explained");
    const auto dir = r.p->createChannelTransferBundle(0); check(dir.isDirectory(), "Generic pitch metadata payload failed");
    const auto native = juce::JSON::parse(dir.getChildFile("native-notes.json").loadFileAsString());
    check(static_cast<int>(native["channel"]["transposeSemitones"]) == 2 && native["channel"]["midiPitchPolicy"].toString().contains("raw-authored"), "Generic payload lost source pitch policy");
    dir.deleteRecursively();
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui; const juce::File folder(argc > 1 ? argv[1] : "/tmp/PrismRoll-pitch-tests"); check(folder.createDirectory(), "Cannot create pitch fixture directory");
        testScheduledChord(); testKeyboardReleaseAndIsolation(); testPreviewAndWhiteKeys(); testRecordingAndExport(folder); testPersistenceAndUndo(); testTransferPitchSafeguard();
        std::cout << "ChannelPitchRuntimeTests: hosted sequence/live/preview transpose, B-minor white keys, row isolation, held destinations, raw recording, baked MIDI, state, Undo and transfer-v1 safeguards passed\n"; return 0;
    } catch (const std::exception& e) { std::cerr << "ChannelPitchRuntimeTests FAILED: " << e.what() << '\n'; return 1; }
}
