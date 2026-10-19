#include "transfer/QuickSamplerTransfer.h"
#include "transfer/QuickSamplerTransferV2.h"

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
    document.sessionId = "quick-sampler-v2-test";
    Channel channel;
    channel.id = 9102;
    channel.name = "V2 Immutable Source";
    channel.destination = Destination::sample;
    channel.gain = 0.8f;
    channel.pan = 0.0f;
    channel.transposeSemitones = 2;
    auto sample = std::make_shared<SampleData>();
    sample->sampleRate = 48000.0;
    sample->rootKey = 57;
    sample->sourcePath = "/not/exported/or/followed.wav";
    sample->left = { -1.25f, -0.5f, 0.0f, 0.5f, 1.25f };
    sample->right = { 1.25f, 0.5f, 0.0f, -0.5f, -1.25f };
    channel.sample = sample;
    document.channels.push_back (channel);

    Pattern pattern;
    pattern.id = document.activePattern;
    pattern.name = "V2 pattern";
    pattern.length = 4.0;
    Sequence notes;
    notes.channelId = channel.id;
    Note note;
    note.id = 1;
    note.start = 0.0;
    note.length = 1.0;
    note.pitch = 64;
    note.color = 2;
    note.velocity = 0.75f;
    note.releaseVelocity = 0.25f;
    notes.notes.push_back (note);
    pattern.sequences.push_back (notes);
    document.patterns.push_back (pattern);
    return document;
}

juce::var json (const juce::File& file) {
    const auto parsed = juce::JSON::parse (file.loadFileAsString());
    check (! parsed.isVoid(), "V2 manifest was not JSON");
    return parsed;
}

void checkPcm (const juce::File& file, const SampleData& expected) {
    juce::AudioFormatManager formats;
    formats.registerBasicFormats();
    auto reader = std::unique_ptr<juce::AudioFormatReader> (formats.createReaderFor (file));
    check (reader != nullptr && reader->usesFloatingPointData && reader->numChannels == 2
           && reader->lengthInSamples == static_cast<juce::int64> (expected.left.size()), "V2 did not preserve floating-point PCM layout");
    juce::AudioBuffer<float> decoded (2, static_cast<int> (expected.left.size()));
    check (reader->read (&decoded, 0, decoded.getNumSamples(), 0, true, true), "Cannot read V2 sample.wav");
    for (int frame = 0; frame < decoded.getNumSamples(); ++frame) {
        check (decoded.getSample (0, frame) == expected.left[static_cast<std::size_t> (frame)]
               && decoded.getSample (1, frame) == expected.right[static_cast<std::size_t> (frame)], "V2 normalized or changed source PCM");
    }
}

int firstNotePitch (const juce::File& midiFile) {
    juce::MidiFile midi;
    auto input = std::unique_ptr<juce::FileInputStream> (midiFile.createInputStream());
    check (input != nullptr && midi.readFrom (*input) && midi.getNumTracks() == 1, "V2 MIDI cannot be read");
    const auto* track = midi.getTrack (0);
    for (int i = 0; i < track->getNumEvents(); ++i)
        if (track->getEventPointer (i)->message.isNoteOn()) return track->getEventPointer (i)->message.getNoteNumber();
    return -1;
}

juce::File testBakedPitchAndImmutableSource (const juce::File& folder) {
    const auto document = fixtureDocument();
    const auto originalPitch = document.patterns[0].sequences[0].notes[0].pitch;
    const auto originalTranspose = document.channels[0].transposeSemitones;
    const auto originalScale = document.channels[0].scaleMapping;
    const auto originalLeft = document.channels[0].sample->left;
    const auto originalPath = document.channels[0].sample->sourcePath;
    const auto plan = writeQuickSamplerTransferPlanV2 (document, 0, folder.getChildFile ("baked"));
    check (plan.ok, "V2 pitch-baked plan was not written: see error");
    juce::String error;
    check (validateQuickSamplerTransferPlanV2 (plan.directory, error), "Fresh V2 plan did not validate");
    check (! validateQuickSamplerTransferBundle (plan.directory, error), "V1 validator was incorrectly claimed to accept V2 manifest");
    check (firstNotePitch (plan.midiFile) == 66, "V2 did not bake channelPitch transpose into MIDI exactly once");
    checkPcm (plan.sampleFile, *document.channels[0].sample);
    check (document.patterns[0].sequences[0].notes[0].pitch == originalPitch
           && document.channels[0].transposeSemitones == originalTranspose
           && document.channels[0].scaleMapping == originalScale
           && document.channels[0].sample->left == originalLeft
           && document.channels[0].sample->sourcePath == originalPath, "V2 mutated raw authored document or SampleData");

    const auto manifest = json (plan.manifestFile);
    check (static_cast<int> (manifest["schemaVersion"]) == 2 && manifest["pitchPolicy"]["policy"].toString() == "baked-sounding-midi-v1"
           && static_cast<int> (manifest["pitchPolicy"]["transposeSemitones"]) == 2
           && static_cast<int> (manifest["source"]["sampleRootKey"]) == 57
           && static_cast<bool> (manifest["exactTransferSupported"]) == false, "V2 source pitch/root or profile-gated exactness metadata is wrong");
    QuickSamplerTransferHeaderV2 header;
    check (quickReadHeader (plan.manifestFile, header, error) && header.schemaVersion == 2 && ! header.exactTransferSupported,
           "V2 public quickReadHeader did not safely expose schema-2 header");
    return plan.directory;
}

void testCalibrationAndSourceAttributes (const juce::File& folder) {
    auto plain = fixtureDocument();
    plain.channels[0].sampleMode = SampleMode::gated;
    plain.channels[0].portamentoSeconds = 0.3; // Inactive: no portamento notes.
    const auto plainPlan = writeQuickSamplerTransferPlanV2 (plain, 0, folder.getChildFile ("plain-classic"));
    check (plainPlan.ok && plainPlan.unsupportedFeatures.isEmpty()
           && plainPlan.calibrationRequirements.contains ("sampleModeControlCalibration"),
           "Plain Classic notes or an inactive custom glide time incorrectly blocked both transfer paths");
    check (json (plainPlan.manifestFile)["source"]["playbackMode"].toString() == "gated",
           "Classic support must preserve its requested mode, not silently convert it to One Shot");
    auto document = fixtureDocument();
    auto& channel = document.channels[0];
    channel.gain = 0.8f; // Defaults remain a profile/calibration requirement, not a malformed plan.
    channel.pan = 0.0f;
    channel.outputPair = 1;
    channel.cutItself = true;
    channel.sampleMode = SampleMode::gated;
    channel.portamentoSeconds = 0.3;
    auto& notes = document.patterns[0].sequences[0].notes;
    notes[0].portamento = true;
    notes[0].finePitch = 0.25f;
    Note slide = notes[0];
    slide.id = 2;
    slide.start = 2.0;
    slide.pitch = 48;
    slide.slide = true;
    notes.push_back (slide);
    const auto plan = writeQuickSamplerTransferPlanV2 (document, 0, folder.getChildFile ("flags"));
    check (plan.ok && plan.calibrationRequirements.contains ("gainControlCalibration")
           && plan.calibrationRequirements.contains ("panControlCalibration")
           && plan.calibrationRequirements.contains ("rootKeyControlCalibration")
           && plan.calibrationRequirements.contains ("originalImportCalibration")
           && plan.calibrationRequirements.contains ("sampleModeControlCalibration")
           && plan.calibrationRequirements.contains ("outputPairControlCalibration")
           && plan.calibrationRequirements.contains ("cutItselfControlCalibration"), "Default gain/pan did not remain calibration requirements");
    check (! plan.unsupportedFeatures.contains ("gatedPlaybackMode") && plan.unsupportedFeatures.contains ("nativeSlide")
           && plan.unsupportedFeatures.contains ("portamento") && plan.unsupportedFeatures.contains ("noteExpression")
           && plan.unsupportedFeatures.contains ("channelPortamentoSeconds"), "V2 lost real unsupported semantic flags");
    const auto manifest = json (plan.manifestFile);
    check (manifest["source"]["playbackMode"].toString() == "gated" && static_cast<bool> (manifest["source"]["cutItself"])
           && static_cast<int> (manifest["source"]["nativeSlideNoteCount"]) == 1
           && static_cast<int> (manifest["source"]["portamentoNoteCount"]) == 1
           && static_cast<int> (manifest["source"]["noteExpressionCount"]) == 1
           && static_cast<int> (manifest["channelMix"]["prismRollOutputPair"]) == 1,
           "V2 unsupported states did not retain source attributes");
}

void testIgnoredPitchAndDefenses (const juce::File& folder) {
    auto mapped = fixtureDocument();
    mapped.channels[0].scaleMapping = prism::ScaleMapping::major;
    mapped.channels[0].scaleRoot = 11;
    mapped.channels[0].transposeSemitones = 0;
    mapped.patterns[0].sequences[0].notes[0].pitch = 61; // strict black-key mapping is intentionally unsounded
    const auto mappedPlan = writeQuickSamplerTransferPlanV2 (mapped, 0, folder.getChildFile ("ignored"));
    check (mappedPlan.ok && mappedPlan.warnings.contains ("bakedPitchOutOfRangeIgnored"), "Unplayable source pitch was not explicitly reported");
    check (firstNotePitch (mappedPlan.midiFile) == -1, "Unplayable mapped pitch was clamped/wrapped instead of omitted");

    const auto tampered = writeQuickSamplerTransferPlanV2 (fixtureDocument(), 0, folder.getChildFile ("tamper"));
    check (tampered.ok, "Cannot create V2 tamper fixture");
    const char byte = '\x55';
    check (tampered.sampleFile.appendData (&byte, 1), "Cannot tamper V2 sample");
    juce::String error;
    check (! validateQuickSamplerTransferPlanV2 (tampered.directory, error) && error.containsIgnoreCase ("SHA"), "V2 hash tampering was accepted");

    const auto traversal = writeQuickSamplerTransferPlanV2 (fixtureDocument(), 0, folder.getChildFile ("traversal"));
    check (traversal.ok, "Cannot create V2 traversal fixture");
    const auto unsafe = traversal.manifestFile.loadFileAsString().replaceFirstOccurrenceOf ("\"path\": \"sample.wav\"", "\"path\": \"../outside.wav\"");
    check (traversal.manifestFile.replaceWithText (unsafe), "Cannot write V2 traversal manifest");
    check (! validateQuickSamplerTransferPlanV2 (traversal.directory, error) && error.containsIgnoreCase ("fixed"), "V2 path traversal was accepted");

    auto preview = fixtureDocument();
    auto previewSample = std::make_shared<SampleData> (*preview.channels[0].sample);
    previewSample->isPreviewTone = true;
    preview.channels[0].sample = previewSample;
    const auto output = folder.getChildFile ("preview-rejected");
    const auto rejected = writeQuickSamplerTransferPlanV2 (preview, 0, output);
    check (! rejected.ok && ! output.exists() && rejected.error.containsIgnoreCase ("Preview"), "V2 generated preview tone bundle");
}
} // namespace

int main (int argc, char** argv) {
    try {
        const auto folder = argc > 1 ? juce::File (argv[1])
                                     : juce::File::getSpecialLocation (juce::File::tempDirectory).getChildFile ("PrismRoll-quick-sampler-v2-tests");
        check (folder.createDirectory().wasOk(), "Cannot create V2 test folder");
        const auto fixture = testBakedPitchAndImmutableSource (folder);
        check (folder.getChildFile ("fixture-path.txt").replaceWithText (fixture.getFullPathName() + "\n"), "Cannot publish V2 fixture path for Mac validation");
        testCalibrationAndSourceAttributes (folder);
        testIgnoredPitchAndDefenses (folder);
        std::cout << "QuickSamplerTransferV2Tests: immutable V2 plan, baked source pitch, requirements, and hardened validation passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "QuickSamplerTransferV2Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
