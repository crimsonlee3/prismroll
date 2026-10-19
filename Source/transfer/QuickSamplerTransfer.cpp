#include "transfer/QuickSamplerTransfer.h"

#include <juce_audio_basics/juce_audio_basics.h>
#include <juce_audio_formats/juce_audio_formats.h>
#include <juce_cryptography/juce_cryptography.h>

#include <array>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <memory>
#include <vector>

namespace prism::transfer {
namespace {
constexpr int midiTicksPerQuarter = static_cast<int> (ticksPerQuarter);
constexpr std::uint32_t maxMidiTick = 0x0fffffffu;
constexpr std::size_t maxFrames = 64u * 1024u * 1024u;
constexpr std::size_t maxNotes = 100000u;
constexpr double maxPatternBeats = 16384.0;
constexpr double minSampleRate = 8000.0;
constexpr double maxSampleRate = 384000.0;
constexpr int wavBlockFrames = 4096;
constexpr const char* manifestName = "manifest.json";
constexpr const char* sampleName = "sample.wav";
constexpr const char* midiName = "notes.mid";

struct SampleDescriptor {
    std::size_t frames = 0;
    int channels = 0;
    double durationSeconds = 0.0;
};

struct MidiNote {
    std::uint32_t start = 0, end = 0;
    int pitch = 60, channel = 1;
    float velocity = 0.8f, releaseVelocity = 0.0f;
};

struct ExportPlan {
    const Channel* channel = nullptr;
    const SampleData* sample = nullptr;
    const Pattern* pattern = nullptr;
    SampleDescriptor descriptor;
    std::uint32_t patternTicks = 0;
    std::vector<MidiNote> midiNotes;
    juce::StringArray warnings;
    juce::StringArray unsupported;
    juce::StringArray mappingRequirements;
};

juce::var object() { return juce::var (new juce::DynamicObject); }

bool finite (double value) { return std::isfinite (value); }
bool finite (float value) { return std::isfinite (value); }

juce::String idText (Id value) { return juce::String (static_cast<juce::uint64> (value)); }

bool same (float value, float expected) { return std::abs (value - expected) <= 0.000001f; }

bool isUuidToken (const juce::String& token) {
    const juce::Uuid uuid (token);
    return ! uuid.isNull() && uuid.toString().toLowerCase() == token.toLowerCase();
}

bool safeOutputRoot (const juce::File& root) {
    const auto path = root.getFullPathName().replaceCharacter ('\\', '/');
    return juce::File::isAbsolutePath (path) && ! path.contains ("/../") && ! path.endsWith ("/..");
}

bool atomicText (const juce::File& file, const juce::String& text) {
    juce::TemporaryFile temporary (file);
    return temporary.getFile().replaceWithText (text) && temporary.overwriteTargetFileWithTemporary();
}

void addUnsupported (ExportPlan& plan, const juce::String& feature) {
    if (! plan.unsupported.contains (feature))
        plan.unsupported.add (feature);
    if (! plan.warnings.contains (feature))
        plan.warnings.add (feature);
}

bool roundedTick (double beats, std::uint32_t& tick) {
    if (! finite (beats) || beats < 0.0)
        return false;
    const auto scaled = beats * static_cast<double> (midiTicksPerQuarter);
    if (! finite (scaled) || scaled > static_cast<double> (maxMidiTick))
        return false;
    const auto rounded = std::round (scaled);
    if (rounded < 0.0 || rounded > static_cast<double> (maxMidiTick))
        return false;
    tick = static_cast<std::uint32_t> (rounded);
    return true;
}

bool validPcm (const std::vector<float>& values) {
    for (const auto value : values)
        if (! finite (value))
            return false;
    return true;
}

bool buildPlan (const Document& snapshot, int channelIndex, ExportPlan& plan, juce::String& error) {
    if (channelIndex < 0 || channelIndex >= static_cast<int> (snapshot.channels.size())) {
        error = "Invalid channel index";
        return false;
    }

    const auto& channel = snapshot.channels[static_cast<std::size_t> (channelIndex)];
    if (channel.destination != Destination::sample) {
        error = "Quick Sampler transfer requires an internal sample channel";
        return false;
    }
    if (channel.sample == nullptr) {
        error = "Internal sample channel has no loaded SampleData";
        return false;
    }
    if (! finite (channel.gain) || channel.gain < 0.0f || channel.gain > 1.0f
        || ! finite (channel.pan) || channel.pan < -1.0f || channel.pan > 1.0f
        || ! finite (channel.portamentoSeconds) || channel.portamentoSeconds < 0.0 || channel.portamentoSeconds > 2.0
        || channel.outputPair < 0 || channel.outputPair >= outputPairs) {
        error = "Channel contains values outside the supported document range";
        return false;
    }
    if (channel.transposeSemitones != 0 || channel.scaleMapping != ScaleMapping::off) {
        error = "Channel transpose/scale mapping requires the future transfer-v2 receiver. Use sounding-pitch MIDI plus the source sample for manual transfer.";
        return false;
    }

    const auto& sample = *channel.sample;
    if (sample.isPreviewTone) {
        error = "Preview-tone SampleData cannot be transferred as a loaded sample";
        return false;
    }
    const auto frames = std::max (sample.left.size(), sample.right.size());
    if (frames == 0 || frames > maxFrames) {
        error = "Sample frame count is empty or exceeds transfer limit";
        return false;
    }
    if (! finite (sample.sampleRate) || sample.sampleRate < minSampleRate || sample.sampleRate > maxSampleRate) {
        error = "Sample rate is outside the supported transfer range";
        return false;
    }
    if (sample.rootKey < 0 || sample.rootKey > 127) {
        error = "Sample root MIDI note is outside 0..127";
        return false;
    }
    if (! validPcm (sample.left) || ! validPcm (sample.right)) {
        error = "Sample PCM contains a non-finite value";
        return false;
    }

    const auto* pattern = activePattern (snapshot);
    if (pattern == nullptr || ! finite (pattern->length) || pattern->length <= 0.0 || pattern->length > maxPatternBeats) {
        error = "Active pattern length is outside the supported transfer range";
        return false;
    }
    std::uint32_t patternTicks = 0;
    if (! roundedTick (pattern->length, patternTicks) || patternTicks == 0) {
        error = "Pattern length cannot be represented by MIDI ticks";
        return false;
    }

    plan.channel = &channel;
    plan.sample = &sample;
    plan.pattern = pattern;
    plan.patternTicks = patternTicks;
    plan.descriptor.frames = frames;
    plan.descriptor.channels = sample.right.empty() ? 1 : 2;
    plan.descriptor.durationSeconds = static_cast<double> (frames) / sample.sampleRate;

    if (channel.sampleMode == SampleMode::gated)
        addUnsupported (plan, "gatedPlaybackMode");
    if (channel.cutItself)
        addUnsupported (plan, "cutItself");
    if (sample.rootKey != 60)
        addUnsupported (plan, "nonDefaultRootKey");
    // Gain/pan are preserved as source metadata only.  Quick Sampler's controls
    // have not been calibrated against PrismRoll, including at factory defaults.
    plan.mappingRequirements.add ("gainPanControlCalibration");
    if (! plan.warnings.contains ("gainPanControlCalibration"))
        plan.warnings.add ("gainPanControlCalibration");
    if (! same (channel.gain, 0.8f))
        addUnsupported (plan, "channelGain");
    if (! same (channel.pan, 0.0f))
        addUnsupported (plan, "channelPan");
    if (channel.muted)
        addUnsupported (plan, "channelMuted");
    if (channel.solo)
        addUnsupported (plan, "channelSolo");
    if (channel.outputPair != 0)
        addUnsupported (plan, "outputPair");
    if (std::abs (channel.portamentoSeconds - 0.1) > 0.000001)
        addUnsupported (plan, "channelPortamentoSeconds");

    const auto* source = sequence (snapshot, channel.id);
    if (source == nullptr)
        return true;
    if (source->notes.size() > maxNotes) {
        error = "Note count exceeds Quick Sampler transfer limit";
        return false;
    }

    for (const auto& note : source->notes) {
        if (! finite (note.start) || ! finite (note.length) || note.start < 0.0 || note.length <= 0.0
            || note.pitch < 0 || note.pitch > 127 || note.color < 0 || note.color >= 16
            || ! finite (note.velocity) || note.velocity < 0.0f || note.velocity > 1.0f
            || ! finite (note.releaseVelocity) || note.releaseVelocity < 0.0f || note.releaseVelocity > 1.0f
            || ! finite (note.pan) || note.pan < -1.0f || note.pan > 1.0f
            || ! finite (note.finePitch) || note.finePitch < -48.0f || note.finePitch > 48.0f
            || ! finite (note.modX) || note.modX < 0.0f || note.modX > 1.0f
            || ! finite (note.modY) || note.modY < 0.0f || note.modY > 1.0f) {
            error = "Note contains a non-finite or out-of-range value";
            return false;
        }
        const auto endBeats = note.start + note.length;
        if (! finite (endBeats) || endBeats > pattern->length + 0.0000001) {
            error = "Note extends beyond the active pattern";
            return false;
        }
        std::uint32_t start = 0, length = 0;
        if (! roundedTick (note.start, start) || ! roundedTick (note.length, length)) {
            error = "Note timing cannot be represented by MIDI ticks";
            return false;
        }
        length = std::max<std::uint32_t> (1, length);
        if (start > patternTicks || length > patternTicks - start) {
            error = "Rounded MIDI note timing exceeds the active pattern";
            return false;
        }
        if (note.muted)
            continue;
        if (note.slide) {
            addUnsupported (plan, "nativeSlide");
            continue; // A slide is a modulation event, not an ordinary MIDI note.
        }
        if (note.portamento)
            addUnsupported (plan, "portamento");
        if (! same (note.finePitch, 0.0f))
            addUnsupported (plan, "finePitch");
        if (! same (note.pan, 0.0f) || ! same (note.modX, 0.5f) || ! same (note.modY, 0.0f))
            addUnsupported (plan, "noteExpression");
        plan.midiNotes.push_back ({ start, static_cast<std::uint32_t> (start + length), note.pitch,
                                    note.color + 1, note.velocity, note.releaseVelocity });
    }

    return true;
}

bool writeSampleWav (const ExportPlan& plan, const juce::File& file, juce::String& error) {
    juce::TemporaryFile temporary (file);
    std::unique_ptr<juce::OutputStream> stream (temporary.getFile().createOutputStream());
    if (stream == nullptr) {
        error = "Cannot create sample.wav";
        return false;
    }

    juce::WavAudioFormat wav;
    auto options = juce::AudioFormatWriter::Options {}
                       .withSampleRate (plan.sample->sampleRate)
                       .withNumChannels (plan.descriptor.channels)
                       .withBitsPerSample (32)
                       .withSampleFormat (juce::AudioFormatWriter::Options::SampleFormat::floatingPoint);
    auto writer = wav.createWriterFor (stream, options);
    if (writer == nullptr) {
        error = "Cannot initialise sample.wav writer";
        return false;
    }

    juce::AudioBuffer<float> block (plan.descriptor.channels, wavBlockFrames);
    for (std::size_t base = 0; base < plan.descriptor.frames; base += wavBlockFrames) {
        const auto count = static_cast<int> (std::min<std::size_t> (wavBlockFrames, plan.descriptor.frames - base));
        for (int output = 0; output < plan.descriptor.channels; ++output) {
            const auto& input = output == 0
                              ? (plan.sample->left.empty() ? plan.sample->right : plan.sample->left)
                              : plan.sample->right;
            auto* destination = block.getWritePointer (output);
            for (int frame = 0; frame < count; ++frame) {
                const auto index = base + static_cast<std::size_t> (frame);
                destination[frame] = index < input.size() ? input[index] : 0.0f;
            }
        }
        if (! writer->writeFromAudioSampleBuffer (block, 0, count)) {
            error = "Cannot write sample.wav PCM";
            return false;
        }
    }
    writer.reset();
    stream.reset();
    if (! temporary.overwriteTargetFileWithTemporary()) {
        error = "Cannot commit sample.wav";
        return false;
    }
    return true;
}

bool writeMidi (const ExportPlan& plan, const juce::File& file, juce::String& error) {
    juce::MidiFile midi;
    midi.setTicksPerQuarterNote (midiTicksPerQuarter);
    juce::MidiMessageSequence track;
    for (const auto& note : plan.midiNotes) {
        auto on = juce::MidiMessage::noteOn (note.channel, note.pitch, note.velocity);
        auto off = juce::MidiMessage::noteOff (note.channel, note.pitch, note.releaseVelocity);
        on.setTimeStamp (static_cast<double> (note.start));
        off.setTimeStamp (static_cast<double> (note.end));
        track.addEvent (on);
        track.addEvent (off);
    }
    auto endOfTrack = juce::MidiMessage::endOfTrack();
    endOfTrack.setTimeStamp (static_cast<double> (plan.patternTicks));
    track.addEvent (endOfTrack);
    midi.addTrack (track);

    juce::TemporaryFile temporary (file);
    auto stream = std::unique_ptr<juce::FileOutputStream> (temporary.getFile().createOutputStream());
    if (stream == nullptr || ! midi.writeTo (*stream, 0)) {
        error = "Cannot write notes.mid";
        return false;
    }
    stream->flush();
    stream.reset();
    if (! temporary.overwriteTargetFileWithTemporary()) {
        error = "Cannot commit notes.mid";
        return false;
    }
    return true;
}

juce::var filesJson (const juce::File& sampleFile, const juce::File& midiFile) {
    juce::Array<juce::var> files;
    for (const auto& file : { sampleFile, midiFile }) {
        auto entry = object();
        entry.getDynamicObject()->setProperty ("path", file.getFileName());
        entry.getDynamicObject()->setProperty ("bytes", static_cast<juce::int64> (file.getSize()));
        entry.getDynamicObject()->setProperty ("sha256", juce::SHA256 (file).toHexString().toLowerCase());
        files.add (entry);
    }
    return files;
}

juce::var manifestJson (const ExportPlan& plan, const QuickSamplerTransferBundle& result) {
    auto manifest = object();
    auto* root = manifest.getDynamicObject();
    root->setProperty ("format", "prismroll-quick-sampler-transfer");
    root->setProperty ("schemaVersion", 1);
    root->setProperty ("token", result.token);

    auto channel = object();
    channel.getDynamicObject()->setProperty ("id", idText (plan.channel->id));
    channel.getDynamicObject()->setProperty ("name", juce::String::fromUTF8 (plan.channel->name.c_str()));
    root->setProperty ("channel", channel);

    auto pattern = object();
    pattern.getDynamicObject()->setProperty ("lengthBeats", plan.pattern->length);
    pattern.getDynamicObject()->setProperty ("lengthTicks", static_cast<juce::int64> (plan.patternTicks));
    root->setProperty ("pattern", pattern);

    auto sample = object();
    auto* sampleObject = sample.getDynamicObject();
    sampleObject->setProperty ("file", sampleName);
    sampleObject->setProperty ("rootKey", plan.sample->rootKey);
    sampleObject->setProperty ("sampleRate", plan.sample->sampleRate);
    sampleObject->setProperty ("frames", static_cast<juce::int64> (plan.descriptor.frames));
    sampleObject->setProperty ("channels", plan.descriptor.channels);
    sampleObject->setProperty ("durationSeconds", plan.descriptor.durationSeconds);
    sampleObject->setProperty ("playbackMode", plan.channel->sampleMode == SampleMode::gated ? "gated" : "oneShot");
    sampleObject->setProperty ("cutItself", plan.channel->cutItself);
    sampleObject->setProperty ("gain", plan.channel->gain);
    sampleObject->setProperty ("pan", plan.channel->pan);
    root->setProperty ("sample", sample);

    auto midi = object();
    auto* midiObject = midi.getDynamicObject();
    midiObject->setProperty ("file", midiName);
    midiObject->setProperty ("format", 0);
    midiObject->setProperty ("tracks", 1);
    midiObject->setProperty ("ticksPerQuarter", midiTicksPerQuarter);
    midiObject->setProperty ("noteCount", static_cast<juce::int64> (plan.midiNotes.size()));
    midiObject->setProperty ("endTick", static_cast<juce::int64> (plan.patternTicks));
    root->setProperty ("midi", midi);

    root->setProperty ("files", filesJson (result.sampleFile, result.midiFile));
    root->setProperty ("recommendedTarget", "quickSampler");
    root->setProperty ("importMode", "original");
    root->setProperty ("insertAt", "playhead");
    root->setProperty ("exactTransferSupported", plan.unsupported.isEmpty() && plan.mappingRequirements.isEmpty());
    juce::Array<juce::var> warnings, unsupported, mappingRequirements;
    for (const auto& warning : plan.warnings) warnings.add (warning);
    for (const auto& feature : plan.unsupported) unsupported.add (feature);
    for (const auto& requirement : plan.mappingRequirements) mappingRequirements.add (requirement);
    root->setProperty ("warnings", warnings);
    root->setProperty ("unsupportedFeatures", unsupported);
    root->setProperty ("mappingRequirements", mappingRequirements);
    return manifest;
}

QuickSamplerTransferBundle fail (QuickSamplerTransferBundle result, const juce::String& error, bool removeOwnedDirectory) {
    if (removeOwnedDirectory && result.directory.exists())
        result.directory.deleteRecursively (false);
    result.error = error;
    return result;
}

bool readUnsigned (const juce::var& value, juce::int64& result) {
    if (! (value.isInt() || value.isInt64()))
        return false;
    result = static_cast<juce::int64> (value);
    return result >= 0;
}

bool readFiniteDouble (const juce::var& value, double& result) {
    if (! (value.isInt() || value.isInt64() || value.isDouble()))
        return false;
    result = static_cast<double> (value);
    return finite (result);
}

bool requireString (const juce::DynamicObject* objectToRead, const juce::Identifier& property, const juce::String& expected) {
    return objectToRead != nullptr && objectToRead->getProperty (property).isString()
        && objectToRead->getProperty (property).toString() == expected;
}

bool stringArrayContains (const juce::Array<juce::var>* values, const juce::String& expected) {
    if (values == nullptr)
        return false;
    for (const auto& value : *values) {
        if (! value.isString())
            return false;
        if (value.toString() == expected)
            return true;
    }
    return false;
}

bool secureFixedAsset (const juce::File& directory, const juce::String& name, juce::File& file, juce::String& error) {
    if (name != sampleName && name != midiName) {
        error = "Manifest asset path is not a fixed bundle filename";
        return false;
    }
    file = directory.getChildFile (name);
    if (! file.isAChildOf (directory) || file.isSymbolicLink() || ! file.existsAsFile()) {
        error = "Bundle asset is missing, outside the bundle, or a symbolic link";
        return false;
    }
    return true;
}

std::uint16_t big16 (const std::uint8_t* bytes) {
    return static_cast<std::uint16_t> ((static_cast<std::uint16_t> (bytes[0]) << 8) | bytes[1]);
}

std::uint32_t big32 (const std::uint8_t* bytes) {
    return (static_cast<std::uint32_t> (bytes[0]) << 24) | (static_cast<std::uint32_t> (bytes[1]) << 16)
         | (static_cast<std::uint32_t> (bytes[2]) << 8) | bytes[3];
}

bool readVlq (const std::uint8_t* data, std::size_t& position, std::size_t end, std::uint32_t& value) {
    value = 0;
    for (int byte = 0; byte < 4; ++byte) {
        if (position >= end)
            return false;
        const auto next = data[position++];
        value = static_cast<std::uint32_t> ((value << 7) | (next & 0x7f));
        if ((next & 0x80) == 0)
            return true;
    }
    return false;
}

bool validateMidiFile (const juce::File& file, std::uint32_t expectedEndTick, std::size_t expectedNoteCount, juce::String& error) {
    constexpr std::size_t maxMidiBytes = 16u * 1024u * 1024u;
    if (file.getSize() < 22 || file.getSize() > static_cast<juce::int64> (maxMidiBytes)) {
        error = "notes.mid has an invalid size";
        return false;
    }
    juce::MemoryBlock bytes;
    if (! file.loadFileAsData (bytes) || bytes.getSize() < 22) {
        error = "Cannot read notes.mid";
        return false;
    }
    const auto* data = static_cast<const std::uint8_t*> (bytes.getData());
    const auto size = bytes.getSize();
    if (std::memcmp (data, "MThd", 4) != 0 || big32 (data + 4) != 6 || big16 (data + 8) != 0
        || big16 (data + 10) != 1 || big16 (data + 12) != midiTicksPerQuarter
        || std::memcmp (data + 14, "MTrk", 4) != 0) {
        error = "notes.mid is not the required format-0 one-track MIDI file";
        return false;
    }
    const auto trackBytes = static_cast<std::size_t> (big32 (data + 18));
    if (trackBytes != size - 22) {
        error = "notes.mid track length is malformed";
        return false;
    }

    std::size_t position = 22, noteCount = 0;
    const auto end = size;
    std::uint32_t tick = 0;
    std::uint8_t runningStatus = 0;
    std::array<std::array<unsigned int, 128>, 16> activeNotes {};
    bool sawEndOfTrack = false;

    while (position < end) {
        std::uint32_t delta = 0;
        if (! readVlq (data, position, end, delta) || delta > maxMidiTick - tick) {
            error = "notes.mid has an invalid event delta";
            return false;
        }
        tick += delta;
        if (position >= end) {
            error = "notes.mid is truncated";
            return false;
        }

        const auto first = data[position++];
        const bool usesRunningStatus = first < 0x80;
        const auto status = usesRunningStatus ? runningStatus : first;
        if (usesRunningStatus && (status < 0x80 || status >= 0xf0)) {
            error = "notes.mid has invalid running status";
            return false;
        }
        if (status == 0xff) {
            if (usesRunningStatus || position >= end || data[position++] != 0x2f) {
                error = "notes.mid contains unsupported meta data";
                return false;
            }
            std::uint32_t length = 0;
            if (! readVlq (data, position, end, length) || length != 0 || position != end || tick != expectedEndTick) {
                error = "notes.mid End-of-track is malformed or does not preserve pattern length";
                return false;
            }
            sawEndOfTrack = true;
            break;
        }
        if (status >= 0xf0 || ((status & 0xf0) != 0x80 && (status & 0xf0) != 0x90)) {
            error = "notes.mid contains an unsupported non-note event";
            return false;
        }
        const auto statusClass = static_cast<std::uint8_t> (status & 0xf0);
        const auto midiChannel = static_cast<unsigned int> (status & 0x0f);
        std::uint8_t pitch = 0, velocity = 0;
        if (usesRunningStatus) {
            pitch = first;
        } else {
            if (position >= end)
                return error = "notes.mid is truncated", false;
            pitch = data[position++];
        }
        if (position >= end)
            return error = "notes.mid is truncated", false;
        velocity = data[position++];
        if (pitch > 127 || velocity > 127) {
            error = "notes.mid has an out-of-range note byte";
            return false;
        }
        runningStatus = status;
        if (statusClass == 0x90) {
            if (velocity == 0) {
                error = "notes.mid uses zero-velocity note-on instead of normal note-off";
                return false;
            }
            ++activeNotes[midiChannel][pitch];
            ++noteCount;
        } else {
            if (activeNotes[midiChannel][pitch] == 0) {
                error = "notes.mid has an unmatched note-off";
                return false;
            }
            --activeNotes[midiChannel][pitch];
        }
    }

    if (! sawEndOfTrack || noteCount != expectedNoteCount) {
        error = "notes.mid is missing End-of-track or does not match manifest note count";
        return false;
    }
    for (const auto& channel : activeNotes)
        for (const auto active : channel)
            if (active != 0) {
                error = "notes.mid has notes still active at End-of-track";
                return false;
            }
    return true;
}

bool validateManifestAndAssets (const juce::File& directory, juce::String& error) {
    if (! directory.isDirectory() || directory.isSymbolicLink()) {
        error = "Bundle directory is missing or a symbolic link";
        return false;
    }
    const auto manifestFile = directory.getChildFile (manifestName);
    if (! manifestFile.isAChildOf (directory) || manifestFile.isSymbolicLink() || ! manifestFile.existsAsFile()) {
        error = "Bundle manifest is missing or a symbolic link";
        return false;
    }
    const auto manifest = juce::JSON::parse (manifestFile.loadFileAsString());
    const auto* root = manifest.getDynamicObject();
    if (! requireString (root, "format", "prismroll-quick-sampler-transfer")
        || ! root->getProperty ("schemaVersion").isInt() || static_cast<int> (root->getProperty ("schemaVersion")) != 1
        || ! root->getProperty ("token").isString() || ! isUuidToken (root->getProperty ("token").toString())
        || ! requireString (root, "recommendedTarget", "quickSampler")
        || ! requireString (root, "importMode", "original") || ! requireString (root, "insertAt", "playhead")
        || ! root->getProperty ("exactTransferSupported").isBool()
        || static_cast<bool> (root->getProperty ("exactTransferSupported"))
        || ! stringArrayContains (root->getProperty ("mappingRequirements").getArray(), "gainPanControlCalibration")
        || ! stringArrayContains (root->getProperty ("warnings").getArray(), "gainPanControlCalibration")
        || root->getProperty ("unsupportedFeatures").getArray() == nullptr) {
        error = "Bundle manifest has an invalid required identity field";
        return false;
    }

    const auto* channel = root->getProperty ("channel").getDynamicObject();
    if (channel == nullptr || ! channel->getProperty ("id").isString() || ! channel->getProperty ("name").isString()) {
        error = "Bundle manifest has invalid channel metadata";
        return false;
    }
    const auto* pattern = root->getProperty ("pattern").getDynamicObject();
    const auto* sample = root->getProperty ("sample").getDynamicObject();
    const auto* midi = root->getProperty ("midi").getDynamicObject();
    if (pattern == nullptr || sample == nullptr || midi == nullptr) {
        error = "Bundle manifest is missing a required descriptor";
        return false;
    }

    double patternBeats = 0.0, sampleRate = 0.0, durationSeconds = 0.0, gain = 0.0, pan = 0.0;
    juce::int64 lengthTicks = 0, sampleFrames = 0, sampleChannels = 0, midiFormat = 0, midiTracks = 0, ppqn = 0, noteCount = 0, endTick = 0;
    if (! readFiniteDouble (pattern->getProperty ("lengthBeats"), patternBeats) || patternBeats <= 0.0 || patternBeats > maxPatternBeats
        || ! readUnsigned (pattern->getProperty ("lengthTicks"), lengthTicks) || lengthTicks <= 0 || lengthTicks > maxMidiTick
        || ! requireString (sample, "file", sampleName) || ! sample->getProperty ("rootKey").isInt()
        || static_cast<int> (sample->getProperty ("rootKey")) < 0 || static_cast<int> (sample->getProperty ("rootKey")) > 127
        || ! readFiniteDouble (sample->getProperty ("sampleRate"), sampleRate) || sampleRate < minSampleRate || sampleRate > maxSampleRate
        || ! readUnsigned (sample->getProperty ("frames"), sampleFrames) || sampleFrames <= 0 || sampleFrames > static_cast<juce::int64> (maxFrames)
        || ! readUnsigned (sample->getProperty ("channels"), sampleChannels) || (sampleChannels != 1 && sampleChannels != 2)
        || ! readFiniteDouble (sample->getProperty ("durationSeconds"), durationSeconds) || durationSeconds <= 0.0
        || (! requireString (sample, "playbackMode", "oneShot") && ! requireString (sample, "playbackMode", "gated"))
        || ! sample->getProperty ("cutItself").isBool() || ! readFiniteDouble (sample->getProperty ("gain"), gain) || gain < 0.0 || gain > 1.0
        || ! readFiniteDouble (sample->getProperty ("pan"), pan) || pan < -1.0 || pan > 1.0
        || ! requireString (midi, "file", midiName) || ! readUnsigned (midi->getProperty ("format"), midiFormat) || midiFormat != 0
        || ! readUnsigned (midi->getProperty ("tracks"), midiTracks) || midiTracks != 1
        || ! readUnsigned (midi->getProperty ("ticksPerQuarter"), ppqn) || ppqn != midiTicksPerQuarter
        || ! readUnsigned (midi->getProperty ("noteCount"), noteCount) || noteCount > static_cast<juce::int64> (maxNotes)
        || ! readUnsigned (midi->getProperty ("endTick"), endTick) || endTick != lengthTicks) {
        error = "Bundle manifest contains an invalid sample, pattern, or MIDI descriptor";
        return false;
    }
    if (std::abs (durationSeconds - static_cast<double> (sampleFrames) / sampleRate) > 0.0000001) {
        error = "Bundle manifest sample duration descriptor is inconsistent";
        return false;
    }
    std::uint32_t expectedTicks = 0;
    if (! roundedTick (patternBeats, expectedTicks)
        || static_cast<juce::int64> (expectedTicks) != lengthTicks) {
        error = "Bundle manifest pattern beat/tick duration is inconsistent";
        return false;
    }

    const auto* files = root->getProperty ("files").getArray();
    if (files == nullptr || files->size() != 2) {
        error = "Bundle manifest must describe exactly sample.wav and notes.mid";
        return false;
    }
    bool seenSample = false, seenMidi = false;
    juce::File sampleFile, midiFile;
    for (const auto& entry : *files) {
        const auto* file = entry.getDynamicObject();
        juce::int64 expectedBytes = 0;
        if (file == nullptr || ! file->getProperty ("path").isString() || ! readUnsigned (file->getProperty ("bytes"), expectedBytes)
            || ! file->getProperty ("sha256").isString()) {
            error = "Bundle manifest has an invalid file integrity entry";
            return false;
        }
        const auto path = file->getProperty ("path").toString();
        juce::File asset;
        if (! secureFixedAsset (directory, path, asset, error))
            return false;
        if (asset.getSize() != expectedBytes || juce::SHA256 (asset).toHexString().toLowerCase() != file->getProperty ("sha256").toString().toLowerCase()) {
            error = "Bundle asset size or SHA-256 does not match manifest";
            return false;
        }
        if (path == sampleName) {
            if (seenSample) return error = "Bundle manifest repeats sample.wav", false;
            seenSample = true; sampleFile = asset;
        } else {
            if (seenMidi) return error = "Bundle manifest repeats notes.mid", false;
            seenMidi = true; midiFile = asset;
        }
    }
    if (! seenSample || ! seenMidi) {
        error = "Bundle manifest is missing a fixed asset";
        return false;
    }

    juce::AudioFormatManager formats;
    formats.registerBasicFormats();
    auto reader = std::unique_ptr<juce::AudioFormatReader> (formats.createReaderFor (sampleFile));
    if (reader == nullptr || reader->numChannels != sampleChannels || reader->lengthInSamples != sampleFrames) {
        error = "sample.wav does not match its manifest frame/channel descriptor";
        return false;
    }
    if (! reader->usesFloatingPointData || std::abs (reader->sampleRate - sampleRate) > 0.0001) {
        error = "sample.wav does not match its manifest sample rate";
        return false;
    }
    return validateMidiFile (midiFile, static_cast<std::uint32_t> (endTick), static_cast<std::size_t> (noteCount), error);
}
} // namespace

QuickSamplerTransferBundle writeQuickSamplerTransferBundle (const Document& snapshot, int channel, const juce::File& targetDirectory) {
    QuickSamplerTransferBundle result;
    if (! safeOutputRoot (targetDirectory))
        return fail (result, "Unsafe output directory", false);

    ExportPlan plan;
    if (! buildPlan (snapshot, channel, plan, result.error))
        return result;
    if (! targetDirectory.createDirectory().wasOk())
        return fail (result, "Cannot create output directory", false);

    result.token = juce::Uuid().toString().toLowerCase();
    result.directory = targetDirectory.getChildFile ("prismroll-quick-sampler-" + result.token);
    if (! result.directory.isAChildOf (targetDirectory) || result.directory.exists() || ! result.directory.createDirectory().wasOk())
        return fail (result, "Cannot create Quick Sampler transfer directory", false);
    result.manifestFile = result.directory.getChildFile (manifestName);
    result.sampleFile = result.directory.getChildFile (sampleName);
    result.midiFile = result.directory.getChildFile (midiName);

    if (! writeSampleWav (plan, result.sampleFile, result.error))
        return fail (result, result.error, true);
    if (! writeMidi (plan, result.midiFile, result.error))
        return fail (result, result.error, true);
    result.warnings = plan.warnings;
    if (! atomicText (result.manifestFile, juce::JSON::toString (manifestJson (plan, result), true)))
        return fail (result, "Cannot write manifest.json", true);
    if (! validateManifestAndAssets (result.directory, result.error))
        return fail (result, "Produced bundle did not validate: " + result.error, true);
    result.ok = true;
    return result;
}

bool validateQuickSamplerTransferBundle (const juce::File& bundleDirectory, juce::String& error) {
    error.clear();
    return validateManifestAndAssets (bundleDirectory, error);
}

} // namespace prism::transfer
