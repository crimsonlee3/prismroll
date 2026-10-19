#include "transfer/QuickSamplerTransfer.h"

#include <juce_audio_basics/juce_audio_basics.h>
#include <juce_audio_formats/juce_audio_formats.h>
#include <juce_cryptography/juce_cryptography.h>

#include <cmath>
#include <iostream>
#include <stdexcept>
#include <vector>

using namespace prism;
using namespace prism::transfer;

namespace {
void check (bool value, const char* message) { if (! value) throw std::runtime_error (message); }

Document fixtureDocument() {
    Document document;
    document.sessionId = "quick-sampler-test";
    Channel channel;
    channel.id = 7001;
    channel.name = "Immutable PCM";
    channel.destination = Destination::sample;
    channel.gain = 0.8f;
    channel.pan = 0.0f;
    auto sample = std::make_shared<SampleData>();
    sample->sampleRate = 48000.0;
    sample->rootKey = 60;
    sample->sourcePath = "/replaced/later/source.wav";
    sample->left = { -0.75f, -0.25f, 0.0f, 0.125f, 0.75f, 1.25f, -1.25f, 0.5f };
    sample->right = { 0.75f, 0.25f, 0.0f, -0.125f, -0.75f, -1.25f, 1.25f, -0.5f };
    channel.sample = sample;
    document.channels.push_back (channel);

    Pattern pattern;
    pattern.id = document.activePattern;
    pattern.name = "Four bars";
    pattern.length = 16.0;
    Sequence sequence;
    sequence.channelId = channel.id;
    Note first;
    first.id = 1;
    first.start = 1.25;
    first.length = 0.5;
    first.pitch = 64;
    first.color = 4;
    first.velocity = 0.73f;
    first.releaseVelocity = 0.21f;
    sequence.notes.push_back (first);
    Note last;
    last.id = 2;
    last.start = 12.0;
    last.length = 1.0;
    last.pitch = 36;
    last.color = 0;
    last.velocity = 0.5f;
    last.releaseVelocity = 0.1f;
    sequence.notes.push_back (last);
    pattern.sequences.push_back (sequence);
    document.patterns.push_back (pattern);
    return document;
}

juce::var json (const juce::File& file) {
    const auto parsed = juce::JSON::parse (file.loadFileAsString());
    check (! parsed.isVoid(), "Manifest was not valid JSON");
    return parsed;
}

void checkPcm (const juce::File& file, const SampleData& expected) {
    juce::AudioFormatManager formats;
    formats.registerBasicFormats();
    auto reader = std::unique_ptr<juce::AudioFormatReader> (formats.createReaderFor (file));
    check (reader != nullptr, "sample.wav is unreadable");
    check (reader->usesFloatingPointData && reader->numChannels == 2 && reader->sampleRate == expected.sampleRate
           && reader->lengthInSamples == static_cast<juce::int64> (expected.left.size()), "sample.wav descriptor changed PCM layout");
    juce::AudioBuffer<float> decoded (2, static_cast<int> (expected.left.size()));
    check (reader->read (&decoded, 0, decoded.getNumSamples(), 0, true, true), "sample.wav cannot be decoded");
    for (int frame = 0; frame < decoded.getNumSamples(); ++frame) {
        check (decoded.getSample (0, frame) == expected.left[static_cast<std::size_t> (frame)]
               && decoded.getSample (1, frame) == expected.right[static_cast<std::size_t> (frame)], "sample.wav did not preserve immutable PCM exactly");
    }
}

juce::File testPcmAndMidi (const juce::File& folder) {
    const auto document = fixtureDocument();
    const auto beforeLeft = document.channels[0].sample->left;
    const auto beforeRight = document.channels[0].sample->right;
    const auto beforeSourcePath = document.channels[0].sample->sourcePath;
    const auto bundle = writeQuickSamplerTransferBundle (document, 0, folder.getChildFile ("round-trip"));
    check (bundle.ok && bundle.sampleFile.existsAsFile() && bundle.midiFile.existsAsFile() && bundle.manifestFile.existsAsFile(), "Quick Sampler bundle assets are missing");
    juce::String error;
    check (validateQuickSamplerTransferBundle (bundle.directory, error), "Fresh Quick Sampler bundle did not validate");
    checkPcm (bundle.sampleFile, *document.channels[0].sample);
    check (document.channels[0].sample->left == beforeLeft && document.channels[0].sample->right == beforeRight
           && document.channels[0].sample->sourcePath == beforeSourcePath, "Quick Sampler export mutated source SampleData");

    const auto manifest = json (bundle.manifestFile);
    check (manifest["format"].toString() == "prismroll-quick-sampler-transfer" && static_cast<int> (manifest["schemaVersion"]) == 1
           && manifest["sample"]["file"].toString() == "sample.wav" && manifest["midi"]["file"].toString() == "notes.mid",
           "Quick Sampler manifest did not use the fixed typed contract");
    check (static_cast<juce::int64> (manifest["pattern"]["lengthTicks"]) == 153600
           && static_cast<juce::int64> (manifest["midi"]["endTick"]) == 153600
           && static_cast<juce::int64> (manifest["midi"]["noteCount"]) == 2,
           "Manifest did not preserve four-bar MIDI duration");
    check (! static_cast<bool> (manifest["exactTransferSupported"]), "Uncalibrated gain/pan mapping was claimed exact");

    juce::MidiFile midi;
    auto input = std::unique_ptr<juce::FileInputStream> (bundle.midiFile.createInputStream());
    check (input != nullptr && midi.readFrom (*input) && midi.getTimeFormat() == 9600 && midi.getNumTracks() == 1, "notes.mid is not one format-0-compatible track");
    const auto* track = midi.getTrack (0);
    int onsets = 0, offs = 0;
    bool eot = false;
    for (int event = 0; event < track->getNumEvents(); ++event) {
        const auto& message = track->getEventPointer (event)->message;
        check (! message.isTempoMetaEvent() && ! message.isTimeSignatureMetaEvent() && ! message.isProgramChange(), "notes.mid unexpectedly has global or program state");
        if (message.isNoteOn()) {
            ++onsets;
            if (message.getNoteNumber() == 64) {
                check (message.getChannel() == 5 && std::abs (message.getFloatVelocity() - 0.73f) < 0.02f && message.getTimeStamp() == 12000.0,
                       "notes.mid lost first note channel, velocity, or start tick");
            }
        }
        if (message.isNoteOff()) {
            ++offs;
            if (message.getNoteNumber() == 64) {
                check (message.getChannel() == 5 && std::abs (message.getFloatVelocity() - 0.21f) < 0.02f && message.getTimeStamp() == 16800.0,
                       "notes.mid lost first note release velocity or off tick");
            }
        }
        if (message.isEndOfTrackMetaEvent()) {
            eot = true;
            check (message.getTimeStamp() == 153600.0, "End-of-track did not retain four-bar trailing silence");
        }
    }
    check (onsets == 2 && offs == 2 && eot, "notes.mid did not contain ordinary notes and one End-of-track");
    return bundle.directory;
}

void testSourcePathIsIgnored (const juce::File& folder) {
    const auto original = fixtureDocument();
    auto replaced = original;
    auto sample = std::make_shared<SampleData> (*original.channels[0].sample);
    sample->sourcePath = "/some/new/path/after-the-snapshot.wav";
    replaced.channels[0].sample = sample;
    const auto first = writeQuickSamplerTransferBundle (original, 0, folder.getChildFile ("first"));
    const auto second = writeQuickSamplerTransferBundle (replaced, 0, folder.getChildFile ("second"));
    check (first.ok && second.ok, "PCM source-path comparison bundles failed");
    check (juce::SHA256 (first.sampleFile).toHexString() == juce::SHA256 (second.sampleFile).toHexString(),
           "Replacing sourcePath changed copied immutable PCM");
    checkPcm (second.sampleFile, *original.channels[0].sample);
}

void testUnsupportedFeatures (const juce::File& folder) {
    auto document = fixtureDocument();
    auto& channel = document.channels[0];
    channel.sampleMode = SampleMode::gated;
    channel.cutItself = true;
    channel.gain = 0.42f;
    channel.pan = -0.3f;
    channel.outputPair = 1;
    auto& notes = document.patterns[0].sequences[0].notes;
    notes[0].portamento = true;
    notes[0].finePitch = 0.5f;
    notes[0].pan = 0.1f;
    notes[1].slide = true;
    const auto bundle = writeQuickSamplerTransferBundle (document, 0, folder.getChildFile ("unsupported"));
    check (bundle.ok && bundle.warnings.contains ("gatedPlaybackMode") && bundle.warnings.contains ("cutItself")
           && bundle.warnings.contains ("nativeSlide") && bundle.warnings.contains ("portamento")
           && bundle.warnings.contains ("finePitch") && bundle.warnings.contains ("noteExpression")
           && bundle.warnings.contains ("gainPanControlCalibration"), "Unsupported Quick Sampler state was not surfaced as warnings");
    const auto manifest = json (bundle.manifestFile);
    check (! static_cast<bool> (manifest["exactTransferSupported"])
           && static_cast<juce::int64> (manifest["midi"]["noteCount"]) == 1,
           "Native slide was silently represented as an ordinary MIDI note");
}

void testFailureSafetyAndTampering (const juce::File& folder) {
    auto preview = fixtureDocument();
    auto previewSample = std::make_shared<SampleData> (*preview.channels[0].sample);
    previewSample->isPreviewTone = true;
    preview.channels[0].sample = previewSample;
    const auto rejectedFolder = folder.getChildFile ("preview-must-not-create");
    const auto rejected = writeQuickSamplerTransferBundle (preview, 0, rejectedFolder);
    check (! rejected.ok && ! rejectedFolder.exists() && rejected.error.containsIgnoreCase ("Preview"), "Preview tone was exported or created output files");

    const auto targetFile = folder.getChildFile ("not-a-directory");
    check (targetFile.replaceWithText ("do not replace"), "Cannot create failure-safety fixture");
    const auto failed = writeQuickSamplerTransferBundle (fixtureDocument(), 0, targetFile);
    check (! failed.ok && targetFile.loadFileAsString() == "do not replace", "Failure changed caller-owned output path");

    const auto tampered = writeQuickSamplerTransferBundle (fixtureDocument(), 0, folder.getChildFile ("tamper"));
    check (tampered.ok, "Cannot create tampering fixture");
    const char byte = '\x7f';
    check (tampered.sampleFile.appendData (&byte, 1), "Cannot tamper sample.wav");
    juce::String error;
    check (! validateQuickSamplerTransferBundle (tampered.directory, error) && error.containsIgnoreCase ("SHA-256"), "Sample hash tampering was accepted");

    const auto missing = writeQuickSamplerTransferBundle (fixtureDocument(), 0, folder.getChildFile ("missing"));
    check (missing.ok && missing.sampleFile.deleteFile(), "Cannot create missing-asset fixture");
    check (! validateQuickSamplerTransferBundle (missing.directory, error) && error.containsIgnoreCase ("missing"), "Missing sample.wav was accepted");

    const auto traversal = writeQuickSamplerTransferBundle (fixtureDocument(), 0, folder.getChildFile ("traversal"));
    check (traversal.ok, "Cannot create traversal fixture");
    const auto unsafeManifest = traversal.manifestFile.loadFileAsString().replaceFirstOccurrenceOf ("\"path\": \"sample.wav\"", "\"path\": \"../outside.wav\"");
    check (traversal.manifestFile.replaceWithText (unsafeManifest), "Cannot tamper manifest file path");
    check (! validateQuickSamplerTransferBundle (traversal.directory, error) && error.containsIgnoreCase ("fixed"), "Manifest path traversal was accepted");

    const auto malformed = writeQuickSamplerTransferBundle (fixtureDocument(), 0, folder.getChildFile ("malformed-midi"));
    check (malformed.ok, "Cannot create malformed-MIDI fixture");
    const juce::MemoryBlock invalidMidi ("not-midi", 8);
    check (malformed.midiFile.replaceWithData (invalidMidi.getData(), invalidMidi.getSize()), "Cannot tamper notes.mid");
    auto mutableManifest = json (malformed.manifestFile);
    auto* fileEntries = mutableManifest.getDynamicObject()->getProperty ("files").getArray();
    check (fileEntries != nullptr, "Malformed-MIDI fixture has no file list");
    for (auto& entry : *fileEntries) {
        auto* entryObject = entry.getDynamicObject();
        if (entryObject != nullptr && entryObject->getProperty ("path").toString() == "notes.mid") {
            entryObject->setProperty ("bytes", static_cast<juce::int64> (malformed.midiFile.getSize()));
            entryObject->setProperty ("sha256", juce::SHA256 (malformed.midiFile).toHexString());
        }
    }
    check (malformed.manifestFile.replaceWithText (juce::JSON::toString (mutableManifest, true)), "Cannot update malformed-MIDI integrity metadata");
    check (! validateQuickSamplerTransferBundle (malformed.directory, error) && error.containsIgnoreCase ("notes.mid"), "Malformed MIDI with matching hash was accepted");

    const auto symlinked = writeQuickSamplerTransferBundle (fixtureDocument(), 0, folder.getChildFile ("symlink"));
    check (symlinked.ok, "Cannot create symlink validation fixture");
    const auto outside = folder.getChildFile ("outside.wav");
    check (outside.replaceWithText ("not a transferred sample"), "Cannot create outside symlink target");
    check (symlinked.sampleFile.deleteFile() && outside.createSymbolicLink (symlinked.sampleFile, false), "Cannot create malicious sample symlink");
    check (! validateQuickSamplerTransferBundle (symlinked.directory, error) && error.containsIgnoreCase ("symbolic"), "Outside symlink was accepted as a bundle asset");
}
} // namespace

int main (int argc, char** argv) {
    try {
        const auto folder = argc > 1 ? juce::File (argv[1])
                                     : juce::File::getSpecialLocation (juce::File::tempDirectory).getChildFile ("PrismRoll-quick-sampler-transfer-tests");
        check (folder.createDirectory().wasOk(), "Cannot create test folder");
        const auto validFixture = testPcmAndMidi (folder);
        check (folder.getChildFile ("fixture-path.txt").replaceWithText (validFixture.getFullPathName() + "\n"),
               "Cannot publish valid Quick Sampler fixture path");
        testSourcePathIsIgnored (folder);
        testUnsupportedFeatures (folder);
        testFailureSafetyAndTampering (folder);
        std::cout << "QuickSamplerTransferTests: immutable PCM, format-0 MIDI trailing silence, semantic warnings, rollback, and integrity validation passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "QuickSamplerTransferTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
