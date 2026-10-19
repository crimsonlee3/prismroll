#include "transfer/ChannelTransfer.h"
#include <juce_audio_processors/juce_audio_processors.h>
#include <cmath>
#include <iostream>
#include <limits>
#include <stdexcept>

using namespace prism;
using namespace prism::transfer;

static void check (bool value, const char* message) { if (! value) throw std::runtime_error (message); }
static juce::File fixtureFile (const juce::File& folder, const juce::String& name) {
    auto file = folder.getChildFile (name); check (file.replaceWithText ("durable cached sample"), "Cannot write fixture"); return file;
}
static Document fakeSampleDocument() {
    Document d; d.sessionId = "test-session";
    Channel c; c.id = 99; c.destination = Destination::sample; c.gain = std::numeric_limits<float>::quiet_NaN();
    c.pan = -0.25f; c.cutItself = true; c.sampleMode = SampleMode::gated; c.portamentoSeconds = 0.35;
    auto sample = std::make_shared<SampleData>(); sample->rootKey = 47; sample->sampleRate = 48000.0; c.sample = sample;
    d.channels.push_back (c); Pattern p; p.id = d.activePattern; Sequence s; s.channelId = c.id;
    Note n; n.id = 1234567890123ULL; n.start = 1.25; n.length = 0.5; n.pitch = 67; n.color = 4; n.velocity = 0.73f;
    n.releaseVelocity = 0.21f; n.pan = -0.4f; n.finePitch = 0.13f; n.modX = 0.7f; n.modY = -0.2f;
    n.slide = true; n.portamento = true; s.notes.push_back (n); p.sequences.push_back (s); d.patterns.push_back (p); return d;
}
static juce::var json (const juce::File& file) { auto v = juce::JSON::parse (file.loadFileAsString()); check (! v.isVoid(), "Artifact is not complete JSON"); return v; }

static void testSampleRoundTrip (const juce::File& folder) {
    const auto audio = fixtureFile (folder, "safe-cache.wav"); const auto document = fakeSampleDocument();
    juce::MemoryBlock state ("child-state", 11);
    const auto bundle = writeChannelTransferBundle (document, 0, state, folder.getChildFile ("sample-output"), nullptr, {}, audio);
    check (bundle.ok && bundle.manifestFile.existsAsFile() && bundle.midiFile.existsAsFile() && bundle.childStateFile.existsAsFile(), "Sample bundle files missing");
    const auto manifest = json (bundle.manifestFile); check (static_cast<int> (manifest["schemaVersion"]) == 1 && manifest["source"]["kind"].toString() == "sample", "Manifest is not the versioned sample schema");
    check (manifest["source"]["audioReferencePath"].toString() == audio.getFullPathName(), "Manifest does not preserve durable sample reference");
    const auto native = json (bundle.nativeNotesFile); const auto* notes = native["notes"].getArray();
    check (notes != nullptr && notes->size() == 1, "Native sidecar did not round-trip notes"); const auto& n = notes->getReference (0);
    check (n["slide"] && n["portamento"] && n["id"].toString() == "1234567890123", "Exact native slide properties or ID lost");
    check (native["channel"]["cutItself"] && native["channel"]["playbackMode"].toString() == "gated", "Cut state or sample mode lost");
    check (std::abs (static_cast<double> (native["channel"]["gain"]) - 0.8) < 0.0001, "Nonfinite channel value was not normalized in a copy");
    check (document.channels[0].cutItself && std::isnan (document.channels[0].gain), "Writer mutated user document");
}
static void testVst3IsNotPortable (const juce::File& folder) {
    auto document = fakeSampleDocument(); document.channels[0].destination = Destination::hosted; document.channels[0].sample.reset();
    juce::PluginDescription d; d.name = "Example VST"; d.pluginFormatName = "VST3"; d.fileOrIdentifier = "/safe/Example.vst3";
    const auto bundle = writeChannelTransferBundle (document, 0, juce::MemoryBlock ("vst", 3), folder.getChildFile ("vst-output"), &d);
    check (bundle.ok, "VST3 bundle failed"); const auto manifest = json (bundle.manifestFile);
    check (manifest["source"]["kind"].toString() == "vst3" && manifest["source"]["portability"].toString() == "same-vst3-only", "VST3 state is labelled portable to AU");
    check (! bundle.auPresetFile.existsAsFile(), "VST3 unexpectedly produced AU preset");
}
static void testMalformedAuNeverGetsPreset (const juce::File& folder) {
    auto document = fakeSampleDocument(); document.channels[0].destination = Destination::hosted; document.channels[0].sample.reset();
    juce::PluginDescription d; d.name = "Example AU"; d.pluginFormatName = "AudioUnit"; d.fileOrIdentifier = "AudioUnit:Instrument/aumu,abcd,Acme";
    const auto bundle = writeChannelTransferBundle (document, 0, juce::MemoryBlock ("not-a-plist", 11), folder.getChildFile ("au-output"), &d);
    check (bundle.ok && ! bundle.auPresetFile.existsAsFile(), "Malformed AU state generated a native preset");
    check (bundle.warnings.contains ("NoNativeValidatedAU"), "Malformed AU state did not report native validation failure");
}
static void testTraversalRejected (const juce::File& folder) {
    auto document = fakeSampleDocument(); auto sample = std::make_shared<SampleData> (*document.channels[0].sample); sample->sourcePath = "../../outside/evil.wav"; document.channels[0].sample = sample;
    const auto audio = fixtureFile (folder, "safe.wav");
    const auto bundle = writeChannelTransferBundle (document, 0, {}, folder.getChildFile ("authorized-output"), nullptr, {}, audio);
    check (bundle.ok, "Authorized absolute output directory was rejected");
    check (bundle.directory.getParentDirectory() == folder.getChildFile ("authorized-output"), "Bundle escaped authorized output directory");
    check (! bundle.manifestFile.loadFileAsString().contains ("evil.wav") && ! bundle.directory.getChildFile ("evil.wav").exists(), "Unsafe source filename became an internal bundle path");
}
int main (int argc, char** argv) {
    try {
        const auto folder = argc > 1 ? juce::File (argv[1]) : juce::File::getSpecialLocation (juce::File::tempDirectory).getChildFile ("PrismRoll-channel-transfer-tests");
        check (folder.createDirectory().wasOk(), "Cannot create test folder"); testSampleRoundTrip (folder); testVst3IsNotPortable (folder); testMalformedAuNeverGetsPreset (folder); testTraversalRejected (folder);
        std::cout << "ChannelTransferTests: versioned sample/AU/VST3 bundles, native note sidecars, validation and path safety passed\n"; return 0;
    } catch (const std::exception& e) { std::cerr << "ChannelTransferTests FAILED: " << e.what() << '\n'; return 1; }
}
