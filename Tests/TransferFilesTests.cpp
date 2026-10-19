#include "PluginProcessor.h"
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool value, const char* message) { if (!value) throw std::runtime_error(message); }
static juce::File writeFixture(const juce::File& directory, const juce::String& name) {
    const auto file = directory.getChildFile(name + "-" + juce::Uuid().toString() + ".wav");
    std::unique_ptr<juce::FileOutputStream> stream(file.createOutputStream());
    check(stream != nullptr, "Cannot create source audio fixture");
    juce::WavAudioFormat wav;
    std::unique_ptr<juce::AudioFormatWriter> writer(wav.createWriterFor(stream.release(), 48000.0, 2, 24, {}, 0));
    check(writer != nullptr, "Cannot create source WAV writer");
    juce::AudioBuffer<float> pcm(2, 1024);
    for (int frame = 0; frame < pcm.getNumSamples(); ++frame) {
        pcm.setSample(0, frame, 0.125f);
        pcm.setSample(1, frame, 0.0625f);
    }
    check(writer->writeFromAudioSampleBuffer(pcm, 0, pcm.getNumSamples()), "Cannot write source WAV fixture");
    return file;
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const auto directory = argc > 1 ? juce::File(argv[1]) : juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("PrismRoll-transfer-file-tests");
        check(directory.createDirectory().wasOk(), "Cannot create test output folder");
        auto processor = std::make_unique<prism::PrismProcessor>();
        processor->setFollowHost(false);
        const auto original = writeFixture(directory, "808-source");
        check(processor->loadSample(0, original), "Sample fixture failed to load");
        auto document = processor->getDocument();
        check(document.channels[0].cutItself, "Clearly named new 808 did not default to Cut itself");
        check(processor->createSampleDragFile(0) == original, "Sample drag did not use available original source file");
        processor->edit([](prism::Document& d) {
            for (int row = 1; row <= 2; ++row) {
                auto channel = d.channels[0]; channel.id = d.nextId++; channel.name = "Row " + std::to_string(row);
                d.channels.push_back(channel);
                prism::activePattern(d)->sequences.push_back({channel.id, {}});
            }
            for (int row = 0; row < 3; ++row) {
                auto* seq = prism::sequence(d, d.channels[static_cast<std::size_t>(row)].id);
                seq->notes.clear(); prism::Note note; note.id = d.nextId++; note.pitch = row == 1 ? 90 : 36 + row * 12;
                note.start = 0.5; note.length = 0.5; note.velocity = row == 0 ? 0.25f : 0.75f; seq->notes.push_back(note);
            }
        });
        const auto clap = writeFixture(directory, "clap-source");
        check(processor->loadSample(1, clap), "Clap fixture failed to load");
        document = processor->getDocument();
        check(!document.channels[1].cutItself, "Ordinary newly loaded clap unexpectedly became monophonic");
        const auto midiFile = processor->createMidiDragFileForChannels({2, 0, 2, -1});
        check(midiFile.existsAsFile(), "Subset MIDI drag failed");
        juce::MidiFile midi;
        std::unique_ptr<juce::FileInputStream> input(midiFile.createInputStream());
        check(input != nullptr && midi.readFrom(*input), "Subset MIDI file is not readable");
        check(midi.getNumTracks() == 2, "Subset drag includes an unselected/empty/conductor track");
        int onsets = 0;
        for (int track = 0; track < midi.getNumTracks(); ++track) {
            const auto* events = midi.getTrack(track);
            for (int index = 0; index < events->getNumEvents(); ++index) {
                const auto& message = events->getEventPointer(index)->message;
                check(!message.isTempoMetaEvent() && !message.isProgramChange(), "Drag file unexpectedly changes host tempo/program");
                if (!message.isNoteOn()) continue;
                ++onsets;
                check(message.getNoteNumber() == (track == 0 ? 36 : 60), "Subset drag leaked another channel or reordered Rack tracks");
                check(std::abs(message.getFloatVelocity() - (track == 0 ? 0.25f : 0.75f)) < 0.02f, "Subset MIDI drag lost velocity");
            }
        }
        check(onsets == 2, "Subset MIDI onsets were duplicated");
        processor->edit([](prism::Document& d) {
            auto embedded = std::make_shared<prism::SampleData>(*d.channels[0].sample);
            embedded->sourcePath = "/not-present/prismroll-embedded-sample.wav";
            d.channels[0].sample = embedded;
        });
        const auto cached = processor->createSampleDragFile(0);
        check(cached.existsAsFile() && cached != original, "Embedded sample was not materialized as a drag WAV");
        juce::AudioFormatManager formats; formats.registerBasicFormats();
        std::unique_ptr<juce::AudioFormatReader> reader(formats.createReaderFor(cached));
        check(reader != nullptr && reader->sampleRate == 48000.0 && reader->lengthInSamples == 1024, "Cached sample drag changed duration or rate");
        juce::AudioBuffer<float> cachedPcm(2, 1024);
        check(reader->read(&cachedPcm, 0, 1024, 0, true, true), "Cached sample drag cannot decode");
        check(std::abs(cachedPcm.getSample(0, 30) - 0.125f) < 0.00001f && std::abs(cachedPcm.getSample(1, 30) - 0.0625f) < 0.00001f,
              "Source-sample drag normalized or mixed the original PCM");
        processor->setLoopMode(prism::PrismProcessor::LoopMode::custom); processor->setLoopRange(0.0, 8.0);
        juce::MemoryBlock state; processor->getStateInformation(state);
        auto restored = std::make_unique<prism::PrismProcessor>(); restored->setStateInformation(state.getData(), static_cast<int>(state.getSize()));
        const auto recalled = restored->getDocument();
        check(recalled.channels[0].cutItself && !recalled.channels[1].cutItself, "Project recall lost per-channel Cut itself state");
        check(restored->getLoopMode() == prism::PrismProcessor::LoopMode::custom && restored->getLoopEnd() == 8.0,
              "Project recall lost independent loop settings");
        std::cout << "TransferFilesTests: selected named MIDI tracks, original/embedded sample dragging, unchanged source PCM, self-cut defaults and state recall passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << "TransferFilesTests FAILED: " << error.what() << '\n'; return 1; }
}
