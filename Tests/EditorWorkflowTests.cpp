#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool good, const char* why) { if (!good) throw std::runtime_error(why); }
namespace prism {
struct ProcessorTestAccess { static void drain(PrismProcessor& p) { p.timerCallback(); } };
struct EditorTestAccess {
    static void refresh(PrismEditor& e) { e.timerCallback(); }
    static juce::Point<float> point(PrismEditor& e, const Note& n) { return {58.0f + static_cast<float>((n.start - e.viewBeat) * e.zoomX) + 18.0f, 22.0f + (e.topPitch - n.pitch) * static_cast<float>(e.rowHeight) + e.rowHeight / 2.0f}; }
};
}
static std::vector<prism::Note> notes(prism::PrismProcessor& p) {
    const auto d = p.getDocument(); const auto* s = prism::sequence(d, d.channels[0].id); return s ? s->notes : std::vector<prism::Note>{};
}
static void fixture(prism::PrismProcessor& p) {
    p.edit([](prism::Document& d) {
        auto* s = prism::sequence(d, d.channels[0].id); s->notes.clear();
        for (int i = 0; i < 2; ++i) { prism::Note n; n.id = d.nextId++; n.start = i * 2.0; n.length = 1.0; n.pitch = 71; s->notes.push_back(n); }
    });
}
static juce::Component* roll(juce::Component& editor) {
    for (int i = 0; i < editor.getNumChildComponents(); ++i) if (editor.getChildComponent(i)->getHeight() > 300) return editor.getChildComponent(i);
    return nullptr;
}
static juce::MouseEvent event(juce::Component& c, juce::Point<float> point, juce::Point<float> down, int modifiers, bool dragged = false) {
    const auto now = juce::Time::getCurrentTime();
    return {juce::Desktop::getInstance().getMainMouseSource(), point, juce::ModifierKeys(modifiers), 1, 0, 0, 0, 0, &c, &c, now, down, now, 1, dragged};
}
static void testShortcutsAndStretch() {
    auto p = std::make_unique<prism::PrismProcessor>(); fixture(*p);
    std::unique_ptr<juce::AudioProcessorEditor> owner(p->createEditorIfNeeded()); auto& e = dynamic_cast<prism::PrismEditor&>(*owner);
    for (const int modifier : {juce::ModifierKeys::ctrlModifier, juce::ModifierKeys::commandModifier}) {
        check(e.keyPressed(juce::KeyPress('a', modifier, 'a')), "Select-all shortcut escaped the plugin");
        check(e.keyPressed(juce::KeyPress('c', modifier, 'c')), "Copy shortcut escaped the plugin");
        check(e.keyPressed(juce::KeyPress('x', modifier, 'x')), "Cut shortcut escaped the plugin");
        check(notes(*p).empty(), "Cut did not remove selected notes");
        check(e.keyPressed(juce::KeyPress('v', modifier, 'v')), "Paste shortcut escaped the plugin");
        check(notes(*p).size() == 2, "Copy/cut/paste lost or duplicated notes");
        check(e.keyPressed(juce::KeyPress('a', modifier, 'a')), "Repeat selection failed");
        check(e.keyPressed(juce::KeyPress(juce::KeyPress::backspaceKey)), "Backspace escaped the plugin");
        check(notes(*p).empty(), "Backspace did not delete the local selection");
        check(e.keyPressed(juce::KeyPress('z', modifier, 'z')), "Undo shortcut escaped the plugin");
        check(notes(*p).size() == 2, "Undo failed to restore the local notes");
    }
    const auto before = notes(*p); check(e.keyPressed(juce::KeyPress('a', juce::ModifierKeys::ctrlModifier, 'a')), "Stretch selection failed");
    check(e.perform(juce::ApplicationCommandTarget::InvocationInfo(prism::PrismEditor::stretchDoubleCommand)), "Double stretch action missing");
    auto doubled = notes(*p); check(doubled.size() == before.size(), "Stretch changed note count");
    check(std::abs(doubled[0].length - before[0].length * 2) < 1e-8 && std::abs((doubled[1].start - doubled[0].start) - (before[1].start - before[0].start) * 2) < 1e-8, "Stretch did not scale starts and lengths together");
    check(e.perform(juce::ApplicationCommandTarget::InvocationInfo(prism::PrismEditor::stretchHalfCommand)), "Half stretch action missing");
    check(std::abs(notes(*p)[0].length - before[0].length) < 1e-8, "Half stretch failed to recover duration");
    check(e.perform(juce::ApplicationCommandTarget::InvocationInfo(prism::PrismEditor::quickQuantiseCommandID)), "Quick quantize unavailable");
    p->editorBeingDeleted(owner.get()); owner.reset();
}
static void testEraseSweepAndClone() {
    auto p = std::make_unique<prism::PrismProcessor>(); fixture(*p);
    std::unique_ptr<juce::AudioProcessorEditor> owner(p->createEditorIfNeeded()); auto& e = dynamic_cast<prism::PrismEditor&>(*owner);
    auto* canvas = roll(e); check(canvas, "No piano-roll canvas");
    const auto initial = notes(*p);
    const auto start = prism::EditorTestAccess::point(e, initial[0]), end = prism::EditorTestAccess::point(e, initial[1]);
    canvas->mouseDown(event(*canvas, start, start, juce::ModifierKeys::rightButtonModifier));
    canvas->mouseDrag(event(*canvas, end, start, juce::ModifierKeys::rightButtonModifier, true));
    canvas->mouseUp(event(*canvas, end, start, 0, true));
    check(notes(*p).empty(), "Right-drag sweep missed notes along its path");
    p->undo(); check(notes(*p).size() == 2, "Erase sweep did not undo as one gesture"); prism::EditorTestAccess::refresh(e);
    const int alias = juce::ModifierKeys::leftButtonModifier | juce::ModifierKeys::altModifier;
    canvas->mouseDown(event(*canvas, start, start, alias));
    const auto copyEnd = start.translated(76.0f, 0.0f);
    canvas->mouseDrag(event(*canvas, copyEnd, start, alias, true)); canvas->mouseUp(event(*canvas, copyEnd, start, 0, true));
    check(notes(*p).size() > 2, "Alt-drag body copy did not create new notes");
    p->undo(); check(notes(*p).size() == 2, "Clone gesture could not be undone");
    p->editorBeingDeleted(owner.get()); owner.reset();
}
static void testRecordingAndCountIn() {
    auto p = std::make_unique<prism::PrismProcessor>(); p->setFollowHost(false);
    p->edit([](prism::Document& d) { prism::activePattern(d)->length = 4.0; });
    p->prepareToPlay(48000, 12000); juce::AudioBuffer<float> audio(2, 12000); juce::MidiBuffer midi;
    p->processBlock(audio, midi); p->setRecordCountInBars(1); p->setRecording(true); p->setLocalPlaying(true);
    midi.addEvent(juce::MidiMessage::noteOn(1, 57, 0.8f), 0); p->processBlock(audio, midi);
    midi.addEvent(juce::MidiMessage::noteOff(1, 57), 0); p->processBlock(audio, midi); prism::ProcessorTestAccess::drain(*p);
    check(notes(*p).empty(), "Count-in notes were recorded");
    for (int i = 2; i < 8; ++i) p->processBlock(audio, midi);
    check(p->getRecordCountInRemainingBeats() < 1e-6, "Four-beat count-in did not finish");
    midi.addEvent(juce::MidiMessage::noteOn(1, 64, 0.8f), 0); midi.addEvent(juce::MidiMessage::noteOn(10, 46, 0.25f), 0); p->processBlock(audio, midi);
    midi.addEvent(juce::MidiMessage::noteOff(1, 64), 0); midi.addEvent(juce::MidiMessage::allNotesOff(10), 0); p->processBlock(audio, midi); prism::ProcessorTestAccess::drain(*p);
    auto recorded = notes(*p); check(recorded.size() == 1 && recorded[0].pitch == 64 && recorded[0].color == 0, "Filtered recording included an unwanted MIDI channel or changed pitch");
    check(std::abs(recorded[0].start) < 1e-6 && std::abs(recorded[0].length - 0.5) < 1e-6, "Count-in compressed or shifted the captured note timing");
    // Two more loops while REC remains armed must not play the newly captured
    // note again. The one-shot native preview sample is already finished.
    for (int i = 0; i < 20; ++i) p->processBlock(audio, midi);
    check(audio.getMagnitude(0, audio.getNumSamples()) < 1e-6, "New take notes replayed through the live monitoring path during REC");
    p->setRecording(false); p->setLocalPlaying(false); p->processBlock(audio, midi); p->releaseResources();
    p->undo(); check(notes(*p).empty(), "One take did not undo as one transaction");
}
static void testFilesAndTyping(const juce::File& folder) {
    auto p = std::make_unique<prism::PrismProcessor>(); fixture(*p);
    p->edit([](prism::Document& d) { auto& n = prism::sequence(d, d.channels[0].id)->notes[1]; n.slide = true; n.modX = 0.7f; n.modY = 0.2f; });
    const auto score = folder.getChildFile("native-score.prismscore"); check(p->saveScore(score), "Native score save failed");
    const auto originalChannel = p->getDocument().channels[0].id;
    p->edit([](prism::Document& d) { prism::sequence(d, d.channels[0].id)->notes.clear(); });
    check(p->loadScore(score), "Native score load failed"); const auto restored = notes(*p);
    check(restored.size() == 2 && restored[1].slide && std::abs(restored[1].modX - 0.7f) < 1e-6 && p->getDocument().channels[0].id == originalChannel, "Score load changed the channel or lost native note properties");
    const auto drag = p->createMidiDragFile(); check(drag.existsAsFile(), "Drag MIDI did not prepare a temporary file");
    auto in = drag.createInputStream(); juce::MidiFile exported; check(in && exported.readFrom(*in), "Drag MIDI is not readable");
    check(exported.getNumTracks() == 1, "Single-channel drag added an empty conductor track");
    int onsets = 0;
    for (int i = 0; i < exported.getTrack(0)->getNumEvents(); ++i) { const auto& message = exported.getTrack(0)->getEventPointer(i)->message; check(!message.isTempoMetaEvent(), "Drag MIDI changes the DAW tempo"); if (message.isNoteOn()) ++onsets; }
    check(onsets == 1, "Drag MIDI did not omit unsupported native slide events");
    check(p->importMidi(drag) && notes(*p).size() == 1, "MIDI import did not load the dragged note sequence");
    std::unique_ptr<juce::AudioProcessorEditor> owner(p->createEditorIfNeeded()); auto& e = dynamic_cast<prism::PrismEditor&>(*owner);
    p->setFollowHost(false); p->prepareToPlay(48000, 64); juce::AudioBuffer<float> audio(2, 64); juce::MidiBuffer midi; p->processBlock(audio, midi);
    e.keyPressed(juce::KeyPress('x', 0, 'x')); p->processBlock(audio, midi); check(audio.getMagnitude(0, 64) < 1e-8, "Typing-to-piano is unexpectedly enabled by default");
    check(e.keyPressed(juce::KeyPress('a', juce::ModifierKeys::ctrlModifier, 'a')), "Local select shortcut not consumed");
    check(e.keyPressed(juce::KeyPress('c', juce::ModifierKeys::ctrlModifier, 'c')), "Local copy shortcut not consumed");
    p->processBlock(audio, midi); check(audio.getMagnitude(0, 64) < 1e-8, "An editing shortcut played a lower preview note");
    p->releaseResources(); p->editorBeingDeleted(owner.get()); owner.reset();
}
int main(int argc, char** argv) {
    try { juce::ScopedJuceInitialiser_GUI gui; const juce::File folder(argc > 1 ? argv[1] : "/tmp/PrismRoll-workflow-tests"); folder.createDirectory();
        testShortcutsAndStretch(); testEraseSweepAndClone(); testRecordingAndCountIn(); testFilesAndTyping(folder);
        std::cout << "EditorWorkflowTests: local shortcuts, cut/paste, undo, sweep erase, Alt copy, group stretch, quantize, four-beat count-in, MIDI input filter, staged recording, native scores, MIDI drag/import, and default-off typing passed\n"; return 0;
    } catch (const std::exception& e) { std::cerr << "EditorWorkflowTests FAILED: " << e.what() << '\n'; return 1; }
}
