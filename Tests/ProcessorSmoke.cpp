#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <iostream>
#include <cmath>
#include <stdexcept>

namespace prism {
struct EditorTestAccess {
    static juce::Point<float> edge(const PrismEditor& e, const Note& n, float y) { return {static_cast<float>(58.0 + (n.start + n.length - e.viewBeat) * e.zoomX - 2.0), y}; }
};
}

static void require(bool condition, const char* message) {
    if (!condition) throw std::runtime_error(message);
}
static double energy(const juce::AudioBuffer<float>& buffer, int channel) {
    double result = 0;
    for (int i = 0; i < buffer.getNumSamples(); ++i) result += std::abs(buffer.getSample(channel, i));
    return result;
}
static void testLiveEditContinuity() {
    prism::PrismProcessor reference, edited;
    auto sample = std::make_shared<prism::SampleData>();
    sample->sampleRate = 44100; sample->rootKey = 60;
    sample->left.resize(44100); sample->right.resize(44100);
    for (int frame = 0; frame < 44100; ++frame) {
        const auto value = 0.08f * static_cast<float>(std::sin(frame * 0.014));
        sample->left[static_cast<std::size_t>(frame)] = value;
        sample->right[static_cast<std::size_t>(frame)] = value;
    }
    auto seed = [sample](prism::Document& d) {
        d = prism::makeInitialDocument(); d.channels[0].sample = sample;
        d.channels[0].gain = 0.5f;
        auto* seq = prism::sequence(d, d.channels[0].id);
        prism::Note note; note.id = d.nextId++; note.start = 0; note.length = 4; note.pitch = 60;
        seq->notes = { note };
    };
    for (auto* p : { &reference, &edited }) {
        p->edit(seed); p->setFollowHost(false); p->setLocalPlaying(false);
        p->prepareToPlay(44100, 256);
    }
    juce::AudioBuffer<float> a(2, 256), b(2, 256); juce::MidiBuffer ma, mb;
    for (int block = 0; block < 4; ++block) { reference.processBlock(a, ma); edited.processBlock(b, mb); }
    reference.setLocalPlaying(true); edited.setLocalPlaying(true);
    double referenceEnergy = 0;
    for (int block = 0; block < 36; ++block) {
        if (block > 4) edited.edit([block](prism::Document& d) { d.channels[0].name = "Edit " + std::to_string(block); }, false);
        reference.processBlock(a, ma); edited.processBlock(b, mb);
        referenceEnergy += energy(a, 0);
        for (int channel = 0; channel < 2; ++channel) for (int frame = 0; frame < 256; ++frame) {
            require(std::isfinite(b.getSample(channel, frame)), "Non-finite output during live edits");
            require(std::abs(a.getSample(channel, frame) - b.getSample(channel, frame)) < 0.000001f,
                "Unrelated live edit restarted or interrupted the sample voice");
        }
    }
    require(referenceEnergy > 0.1, "Continuity reference must contain actual sounding audio");
    edited.edit([](prism::Document& d) { prism::sequence(d, d.channels[0].id)->notes[0].velocity = 0.35f; });
    double audible = 0;
    for (int block = 0; block < 8; ++block) { edited.processBlock(b, mb); audible += energy(b, 0); }
    require(audible > 0.001, "Velocity edit silenced the sounding sample");
    reference.releaseResources(); edited.releaseResources();
}
static void testRecordedDocument() {
    auto p = std::make_unique<prism::PrismProcessor>();
    p->setFollowHost(false); p->setLocalTempo(120); p->setLocalPlaying(true);
    p->prepareToPlay(44100, 512); p->setRecording(true);
    juce::AudioBuffer<float> audio(2, 512); juce::MidiBuffer midi;
    midi.addEvent(juce::MidiMessage::noteOn(1, 60, 0.65f), 100);
    p->processBlock(audio, midi);
    midi.clear(); midi.addEvent(juce::MidiMessage::noteOff(1, 60), 236);
    p->processBlock(audio, midi);
    p->setRecording(false); midi.clear(); p->processBlock(audio, midi);
    struct ExitLoop final : juce::Timer {
        void timerCallback() override { stopTimer(); juce::MessageManager::getInstance()->stopDispatchLoop(); }
    } exitLoop;
    exitLoop.startTimer(100);
    juce::MessageManager::getInstance()->runDispatchLoop();
    const auto d = p->getDocument(); const auto* seq = prism::sequence(d, d.channels[0].id);
    require(seq && seq->notes.size() == 1, "Incoming MIDI did not record into our piano roll");
    const auto& note = seq->notes.front();
    require(note.pitch == 60 && std::abs(note.velocity - 0.65f) < 0.01f, "Recorded pitch or velocity is wrong");
    const double expectedLength = (512.0 + 236.0 - 100.0) * 120.0 / (60.0 * 44100.0);
    require(std::abs(note.length - expectedLength) < 0.00001, "Recorded note duration lost sample offsets");
    p->undo(); const auto undone = p->getDocument();
    require(prism::sequence(undone, undone.channels[0].id)->notes.empty(), "One recorded take should be undoable");
    p->releaseResources();
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI initialize;
        testLiveEditContinuity();
        const juce::File output(argc > 1 ? argv[1] : "/tmp/PrismRoll-smoke");
        output.createDirectory();
        prism::PrismProcessor p;
        require(p.getDocument().channels.size() == 1, "New instance should start with one Sampler");
        require(prism::activePattern(p.getDocument())->sequences.front().notes.empty(), "New instance should have a blank pattern");
        p.loadDemo();
        require(p.getBusCount(false) == prism::outputPairs, "Expected sixteen logical output pairs");
        p.setFollowHost(false); p.setLocalTempo(120); p.setLocalPlaying(true);
        p.prepareToPlay(44100, 512);
        juce::AudioBuffer<float> audio(2, 512); juce::MidiBuffer midi;
        double audible = 0;
        for (int i = 0; i < 12; ++i) { p.processBlock(audio, midi); audible += energy(audio, 0) + energy(audio, 1); }
        require(audible > 0.01, "Default native sample is not audible");
        const auto before = p.getDocument();
        p.edit([](prism::Document& d) { d.channels[0].name = "State recall test"; });
        p.undo(); require(p.getDocument().channels[0].name == before.channels[0].name, "Undo failed");
        p.redo(); require(p.getDocument().channels[0].name == "State recall test", "Redo failed");
        juce::MemoryBlock state; p.getStateInformation(state); require(state.getSize() > 1000, "State was empty");
        prism::PrismProcessor restored;
        restored.setStateInformation(state.getData(), static_cast<int>(state.getSize()));
        require(restored.getDocument().channels[0].name == "State recall test", "State name did not restore");
        auto originalSeq = prism::sequence(p.getDocument(), before.channels[0].id);
        (void) originalSeq;
        const auto savedDocument = p.getDocument(); const auto restoredDocument = restored.getDocument();
        require(prism::sequence(savedDocument, savedDocument.channels[0].id)->notes.size()
            == prism::sequence(restoredDocument, restoredDocument.channels[0].id)->notes.size(), "State notes did not restore");
        require(restoredDocument.channels[0].sample && !restoredDocument.channels[0].sample->left.empty(), "Embedded sample did not restore");
        const auto mid = output.getChildFile("test.mid");
        require(p.exportMidi(mid), "MIDI export failed");
        juce::MidiFile parsed; std::unique_ptr<juce::FileInputStream> input(mid.createInputStream());
        require(input && parsed.readFrom(*input), "Exported MIDI does not parse");
        require(parsed.getNumTracks() == 4, "MIDI track count is wrong");
        output.getChildFile("stems").deleteRecursively(); // Generated test fixtures only.
        require(p.renderStems(output.getChildFile("stems"), 1), "Sampler stem export failed");
        juce::Array<juce::File> stems; output.getChildFile("stems").findChildFiles(stems, juce::File::findFiles, false, "*.wav");
        require(stems.size() == 3, "Expected one stem per row");
        juce::AudioFormatManager formats; formats.registerBasicFormats();
        std::unique_ptr<juce::AudioFormatReader> reader(formats.createReaderFor(stems[0]));
        require(reader && reader->numChannels == 2 && reader->lengthInSamples > 10000, "Rendered stem invalid");
        // Enable a sparse bus configuration: main, pair 2, pair 4.
        auto layout = p.getBusesLayout(); layout.outputBuses.set(1, juce::AudioChannelSet::stereo()); layout.outputBuses.set(3, juce::AudioChannelSet::stereo());
        require(p.setBusesLayout(layout), "Cannot activate sparse output buses");
        p.edit([](prism::Document& d) {
            for (auto& channel : d.channels) { channel.muted = true; channel.solo = false; }
            d.channels[0].muted = false; d.channels[0].outputPair = 3;
            for (auto& seq : prism::activePattern(d)->sequences) seq.notes.clear();
            auto* seq = prism::sequence(d, d.channels[0].id);
            prism::Note note; note.id = d.nextId++; note.start = 0; note.length = 4; note.pitch = 36; seq->notes.push_back(note);
        });
        p.prepareToPlay(44100, 512); juce::AudioBuffer<float> separated(6, 512);
        double mainEnergy = 0, sparseEnergy = 0;
        for (int i = 0; i < 20; ++i) { p.processBlock(separated, midi); if (i > 8) { mainEnergy += energy(separated, 0); sparseEnergy += energy(separated, 4); } }
        require(sparseEnergy > 0.01 && mainEnergy < 0.001, "Logical sparse output routing is wrong");
        p.releaseResources();
        // Paint the actual JUCE component, not an HTML mockup.
        prism::PrismProcessor previewProcessor;
        previewProcessor.loadDemo();
        std::unique_ptr<juce::AudioProcessorEditor> editor(previewProcessor.createEditor()); editor->setSize(1150, 780);
        const auto image = editor->createComponentSnapshot(editor->getLocalBounds(), true, 1.0f);
        juce::PNGImageFormat png; std::unique_ptr<juce::FileOutputStream> imageOutput(output.getChildFile("First-Build-Preview.png").createOutputStream());
        if (imageOutput) { imageOutput->setPosition(0); imageOutput->truncate(); }
        require(imageOutput && png.writeImageToStream(image, *imageOutput), "Native preview image failed");
        imageOutput.reset();
        auto* nativeEditor = dynamic_cast<prism::PrismEditor*>(editor.get());
        require(nativeEditor != nullptr, "Expected native PrismEditor");
        auto command = [&](const char* name) {
            juce::Array<juce::CommandID> ids; nativeEditor->getAllCommands(ids);
            for (auto id : ids) { juce::ApplicationCommandInfo info(id); nativeEditor->getCommandInfo(id, info);
                if (info.shortName == name) { require(nativeEditor->perform(juce::ApplicationCommandTarget::InvocationInfo(id)), "Command failed"); return; } }
            throw std::runtime_error(std::string("Missing command: ") + name);
        };
        const auto initialPreview = previewProcessor.getDocument();
        const auto initialCount = prism::sequence(initialPreview, initialPreview.channels[0].id)->notes.size();
        command("Quick chop");
        const auto chopped = previewProcessor.getDocument();
        require(prism::sequence(chopped, chopped.channels[0].id)->notes.size() > initialCount, "Quick chop did not apply without a selection");
        command("Undo"); command("Select all"); command("Duplicate");
        const auto duplicated = previewProcessor.getDocument();
        require(prism::sequence(duplicated, duplicated.channels[0].id)->notes.size() == initialCount * 2, "Duplicate command is not musical duplication");
        command("Undo");
        juce::Component* canvas = nullptr;
        for (int i = 0; i < editor->getNumChildComponents(); ++i) if (auto* c = editor->getChildComponent(i); c->getHeight() > 300) canvas = c;
        require(canvas != nullptr, "Piano roll component missing");
        const auto gestureTime = juce::Time::getCurrentTime();
        auto mouse = [&](juce::Point<float> point, juce::Point<float> origin, bool dragging, int modifiers = juce::ModifierKeys::leftButtonModifier) {
            return juce::MouseEvent(juce::Desktop::getInstance().getMainMouseSource(), point,
                juce::ModifierKeys(modifiers), 1.0f, 0.0f, 0.0f, 0.0f, 0.0f,
                canvas, canvas, gestureTime, origin, gestureTime, 1, dragging);
        };
        const auto velocityBefore = previewProcessor.getDocument();
        const auto firstNote = prism::sequence(velocityBefore, velocityBefore.channels[0].id)->notes.front();
        const juce::Point<float> velocityStart(60.0f, static_cast<float>(canvas->getHeight() - 80));
        const juce::Point<float> velocityEnd(60.0f, static_cast<float>(canvas->getHeight() - 24));
        canvas->mouseDown(mouse(velocityStart, velocityStart, false));
        canvas->mouseDrag(mouse(velocityEnd, velocityStart, true));
        canvas->mouseUp(mouse(velocityEnd, velocityStart, true));
        const auto velocityAfter = previewProcessor.getDocument();
        require(prism::sequence(velocityAfter, velocityAfter.channels[0].id)->notes.front().velocity < firstNote.velocity - 0.15f,
            "Direct velocity-lane dragging did not decrease velocity");
        command("Undo");
        const auto velocityUndo = previewProcessor.getDocument();
        require(std::abs(prism::sequence(velocityUndo, velocityUndo.channels[0].id)->notes.front().velocity - firstNote.velocity) < 0.00001f,
            "One velocity gesture must be one undo transaction");
        command("Select all");
        const auto revisionBeforeDialog = previewProcessor.getDocument().revision;
        command("Chopper");
        juce::AlertWindow* dialog = nullptr;
        for (int i = 0; i < editor->getNumChildComponents(); ++i)
            if (auto* alert = dynamic_cast<juce::AlertWindow*>(editor->getChildComponent(i))) dialog = alert;
        require(dialog && dialog->getParentComponent() == editor.get() && !dialog->isOnDesktop(),
            "Tool dialog must stay contained inside the plugin editor");
        dialog->exitModalState(0);
#if JUCE_MODAL_LOOPS_PERMITTED
        juce::MessageManager::getInstance()->runDispatchLoopUntil(25);
#endif
        require(previewProcessor.getDocument().revision == revisionBeforeDialog, "Cancelling a tool dialog changed the pattern");
        previewProcessor.setLocalPlaying(false); previewProcessor.prepareToPlay(44100, 512);
        juce::AudioBuffer<float> auditionAudio(2, 512); juce::MidiBuffer auditionMidi;
        // Drain earlier document revisions with transport stopped before preview.
        for (int i = 0; i < 12; ++i) previewProcessor.processBlock(auditionAudio, auditionMidi);
        const juce::Point<float> point(900.0f, 120.0f); const auto time = juce::Time::getCurrentTime();
        const juce::MouseEvent click(juce::Desktop::getInstance().getMainMouseSource(), point,
            juce::ModifierKeys(juce::ModifierKeys::leftButtonModifier), 1.0f, 0.0f, 0.0f, 0.0f, 0.0f,
            canvas, canvas, time, point, time, 1, false);
        canvas->mouseDown(click);
        previewProcessor.processBlock(auditionAudio, auditionMidi);
        require(energy(auditionAudio, 0) + energy(auditionAudio, 1) > 0.001, "Ordinary click-to-add did not audition while stopped");
        canvas->mouseUp(click);
        const auto createdDocument = previewProcessor.getDocument();
        const auto created = prism::sequence(createdDocument, createdDocument.channels[0].id)->notes.back();
        const auto edge = prism::EditorTestAccess::edge(*nativeEditor, created, 120.0f);
        const juce::Point<float> shorter(edge.x - 10.0f, edge.y);
        const int resizeMods = juce::ModifierKeys::leftButtonModifier | juce::ModifierKeys::altModifier;
        canvas->mouseDown(mouse(edge, edge, false, resizeMods));
        canvas->mouseDrag(mouse(shorter, edge, true, resizeMods));
        canvas->mouseUp(mouse(shorter, edge, true, resizeMods));
        const auto resizedDocument = previewProcessor.getDocument();
        const auto resized = prism::sequence(resizedDocument, resizedDocument.channels[0].id)->notes.back();
        require(resized.length > 0 && resized.length < 0.25, "Option-drag could not shorten a note below the snap grid");
        editor.reset(); previewProcessor.releaseResources();
        testRecordedDocument();
        std::cout << "ProcessorSmoke: continuous edits, playback, state, MIDI, stems, sparse outputs, native UI, velocity, owned dialogs, keyboard recording, and audition passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << "ProcessorSmoke FAILED: " << error.what() << '\n'; return 1; }
}
