#include "PluginProcessor.h"
#include "transfer/QuickSamplerTransfer.h"
#include <iostream>
#include <stdexcept>
static void check(bool value, const char* text) { if (!value) throw std::runtime_error(text); }
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        auto p = std::make_unique<prism::PrismProcessor>();
        check(p->getDocument().channels[0].sample->isPreviewTone, "New instance did not mark its generated preview tone");
        check(!p->prepareQuickSamplerTransfer().existsAsFile(), "Generated preview tone was exported as a loaded sample");
        juce::MemoryBlock blank; p->getStateInformation(blank);
        auto restored = std::make_unique<prism::PrismProcessor>(); restored->setStateInformation(blank.getData(), static_cast<int>(blank.getSize()));
        check(restored->getDocument().channels[0].sample->isPreviewTone, "Preview-tone provenance was lost on state recall");
        const juce::File folder(argc > 1 ? argv[1] : "/tmp/PrismRoll-handoff-tests"); folder.createDirectory();
        const auto wavFile = folder.getChildFile("clap-fixture.wav"); wavFile.deleteFile();
        { auto out = wavFile.createOutputStream(); juce::WavAudioFormat wav;
          std::unique_ptr<juce::AudioFormatWriter> writer(wav.createWriterFor(out.release(), 48000, 1, 24, {}, 0));
          juce::AudioBuffer<float> buffer(1, 4096); buffer.clear(); buffer.setSample(0, 0, 0.2f);
          check(writer && writer->writeFromAudioSampleBuffer(buffer, 0, buffer.getNumSamples()), "Cannot write fixture clap"); }
        check(p->loadSample(0, wavFile), "Cannot load fixture clap");
        p->edit([](prism::Document& d) { prism::Note n; n.id = d.nextId++; n.start = 0; n.length = 0.25; n.velocity = 0.5f; prism::sequence(d, d.channels[0].id)->notes.push_back(n); });
        check(!p->getDocument().channels[0].sample->isPreviewTone, "Real sample retained preview-tone marker");
        p->setRecording(true); check(!p->prepareQuickSamplerTransfer().existsAsFile(), "Transfer exported an incomplete armed recording"); p->setRecording(false);
        const auto before = p->getDocument(); const auto manifest = p->prepareQuickSamplerTransfer();
        check(manifest.existsAsFile(), "Processor did not prepare a sample/MIDI handoff");
        juce::String error; check(prism::transfer::validateQuickSamplerTransferBundle(manifest.getParentDirectory(), error), "Processor handoff failed bundle validation");
        check(p->getDocument().revision == before.revision && p->getDocument().channels[0].sample == before.channels[0].sample, "Preparing handoff modified the project");
        const auto json = juce::JSON::parse(manifest); check(json["format"].toString() == "prismroll-quick-sampler-transfer", "Incorrect handoff type");
        check(manifest.getParentDirectory().getChildFile("sample.wav").existsAsFile(), "Self-contained sample missing");
        manifest.getParentDirectory().deleteRecursively();
        std::cout << "QuickSamplerHandoffTests: preview-tone rejection/recall, loaded-sample package, no project edits and recording guard passed\n"; return 0;
    } catch (const std::exception& e) { std::cerr << "QuickSamplerHandoffTests FAILED: " << e.what() << '\n'; return 1; }
}
