#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <iostream>
#include <cmath>
#include <stdexcept>

static void require(bool condition, const char* message) {
    if (!condition) throw std::runtime_error(message);
}
static double energy(const juce::AudioBuffer<float>& buffer, int channel) {
    double result = 0;
    for (int i = 0; i < buffer.getNumSamples(); ++i) result += std::abs(buffer.getSample(channel, i));
    return result;
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI initialize;
        const juce::File output(argc > 1 ? argv[1] : "/tmp/PrismRoll-smoke");
        output.createDirectory();
        prism::PrismProcessor p;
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
        canvas->mouseUp(click); editor.reset(); previewProcessor.releaseResources();
        std::cout << "ProcessorSmoke: playback, state, MIDI, stems, sparse outputs, native UI, quick actions, and stopped-transport note audition passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << "ProcessorSmoke FAILED: " << error.what() << '\n'; return 1; }
}
