#include "transfer/QuickSamplerTransferV2.h"
#include "transfer/QuickSamplerTransfer.h"

#include <juce_audio_basics/juce_audio_basics.h>
#include <juce_audio_formats/juce_audio_formats.h>
#include <juce_cryptography/juce_cryptography.h>

#include <array>
#include <cmath>
#include <cstdint>
#include <cstring>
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
constexpr const char* manifestName = "manifest.json";
constexpr const char* sampleName = "sample.wav";
constexpr const char* midiName = "notes.mid";
constexpr const char* formatName = "prismroll-quick-sampler-transfer";

const juce::StringArray requiredCalibrations {
    "gainControlCalibration", "panControlCalibration", "rootKeyControlCalibration",
    "originalImportCalibration", "sampleModeControlCalibration",
    "outputPairControlCalibration", "cutItselfControlCalibration"
};

juce::String sourcePrismRollVersion() {
   #if defined(JucePlugin_VersionString)
    return JucePlugin_VersionString;
   #elif defined(JUCE_APPLICATION_VERSION_STRING)
    return JUCE_APPLICATION_VERSION_STRING;
   #else
    // Unit-test and SDK-only targets do not include the generated plug-in
    // config header. Keep their emitted plan metadata aligned with 0.1.9.
    return "0.1.9";
   #endif
}

juce::var object() { return juce::var (new juce::DynamicObject); }
bool finite (double value) { return std::isfinite (value); }
bool finite (float value) { return std::isfinite (value); }
bool same (float a, float b) { return std::abs (a - b) <= 0.000001f; }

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

void addUnique (juce::StringArray& values, const juce::String& value) {
    if (! values.contains (value)) values.add (value);
}

void addUnsupported (juce::StringArray& warnings, juce::StringArray& unsupported, const juce::String& value) {
    addUnique (unsupported, value);
    addUnique (warnings, value);
}

juce::var strings (const juce::StringArray& values) {
    juce::Array<juce::var> result;
    for (const auto& value : values) result.add (value);
    return result;
}

const char* scaleName (ScaleMapping mapping) {
    switch (mapping) {
        case major: return "major";
        case naturalMinor: return "naturalMinor";
        case off: break;
    }
    return "off";
}

bool roundedTick (double beats, std::uint32_t& tick) {
    if (! finite (beats) || beats < 0.0) return false;
    const auto scaled = beats * static_cast<double> (midiTicksPerQuarter);
    if (! finite (scaled) || scaled > static_cast<double> (maxMidiTick)) return false;
    const auto rounded = std::round (scaled);
    if (rounded < 0.0 || rounded > static_cast<double> (maxMidiTick)) return false;
    tick = static_cast<std::uint32_t> (rounded);
    return true;
}

struct SourceSummary {
    int nativeSlideNotes = 0;
    int portamentoNotes = 0;
    int expressionNotes = 0;
    int ignoredPitchNotes = 0;
    juce::StringArray warnings;
    juce::StringArray unsupported;
};

bool sourcePlan (const Document& original, int channelIndex, Document& v1Clone,
                 SourceSummary& summary, juce::String& error) {
    if (channelIndex < 0 || channelIndex >= static_cast<int> (original.channels.size())) {
        error = "Invalid channel index";
        return false;
    }
    const auto& sourceChannel = original.channels[static_cast<std::size_t> (channelIndex)];
    if (sourceChannel.destination != Destination::sample || sourceChannel.sample == nullptr) {
        error = "Quick Sampler V2 requires an internal sample channel with SampleData";
        return false;
    }
    if (sourceChannel.sample->isPreviewTone) {
        error = "Preview-tone SampleData cannot be transferred as a loaded sample";
        return false;
    }

    v1Clone = original; // Deep document/note copy; SampleData remains immutable const shared data.
    auto& cloneChannel = v1Clone.channels[static_cast<std::size_t> (channelIndex)];
    cloneChannel.transposeSemitones = 0;
    cloneChannel.scaleMapping = off;
    cloneChannel.scaleRoot = 0;

    // Classic/gated playback is a mode-mapping requirement, not a private
    // note semantic. The experimental receiver applies and verifies the mode.
    if (cloneChannel.muted)
        addUnsupported (summary.warnings, summary.unsupported, "sourceChannelMuted");
    if (cloneChannel.solo)
        addUnsupported (summary.warnings, summary.unsupported, "sourceChannelSolo");

    auto* cloneSequence = sequence (v1Clone, cloneChannel.id);
    const auto* authoredSequence = sequence (original, sourceChannel.id);
    if (cloneSequence == nullptr || authoredSequence == nullptr)
        return true;
    if (cloneSequence->notes.size() != authoredSequence->notes.size()) {
        error = "Document note snapshot changed while preparing V2 export";
        return false;
    }

    for (std::size_t index = 0; index < cloneSequence->notes.size(); ++index) {
        auto& baked = cloneSequence->notes[index];
        const auto& authored = authoredSequence->notes[index];
        if (authored.muted)
            continue;
        if (authored.slide) {
            ++summary.nativeSlideNotes;
            addUnsupported (summary.warnings, summary.unsupported, "nativeSlide");
            continue; // V1 writer deliberately omits non-MIDI-native slide events.
        }
        if (authored.portamento) {
            ++summary.portamentoNotes;
            addUnsupported (summary.warnings, summary.unsupported, "portamento");
            if (std::abs (cloneChannel.portamentoSeconds - 0.1) > 0.000001)
                addUnsupported (summary.warnings, summary.unsupported, "channelPortamentoSeconds");
        }
        if (! same (authored.finePitch, 0.0f) || ! same (authored.pan, 0.0f)
            || ! same (authored.modX, 0.5f) || ! same (authored.modY, 0.0f)) {
            ++summary.expressionNotes;
            addUnsupported (summary.warnings, summary.unsupported, "noteExpression");
        }
        const auto soundingPitch = channelPitch (sourceChannel, authored.pitch);
        if (soundingPitch < 0) {
            // Strict scale mapping and out-of-range pitches have no sounding MIDI
            // event in the engine. Do not clamp/wrap or alter the authored note.
            baked.muted = true;
            ++summary.ignoredPitchNotes;
            addUnique (summary.warnings, "bakedPitchOutOfRangeIgnored");
        } else {
            baked.pitch = soundingPitch;
        }
    }
    return true;
}

juce::var sourceJson (const Channel& channel, const SourceSummary& summary) {
    auto source = object();
    auto* value = source.getDynamicObject();
    value->setProperty ("kind", "sample-pcm");
    value->setProperty ("sampleRootKey", channel.sample->rootKey);
    value->setProperty ("playbackMode", channel.sampleMode == SampleMode::gated ? "gated" : "oneShot");
    value->setProperty ("cutItself", channel.cutItself);
    value->setProperty ("portamentoSeconds", channel.portamentoSeconds);
    value->setProperty ("nativeSlideNoteCount", summary.nativeSlideNotes);
    value->setProperty ("portamentoNoteCount", summary.portamentoNotes);
    value->setProperty ("noteExpressionCount", summary.expressionNotes);
    return source;
}

juce::var pitchPolicyJson (const Channel& channel, const SourceSummary& summary) {
    auto pitch = object();
    auto* value = pitch.getDynamicObject();
    value->setProperty ("policy", "baked-sounding-midi-v1");
    value->setProperty ("transposeSemitones", channel.transposeSemitones);
    value->setProperty ("scaleMapping", scaleName (channel.scaleMapping));
    value->setProperty ("scaleRoot", channel.scaleRoot);
    value->setProperty ("ignoredOutOfRangeOrUnplayableNotes", summary.ignoredPitchNotes);
    return pitch;
}

juce::var mixJson (const Channel& channel) {
    auto mix = object();
    auto* value = mix.getDynamicObject();
    value->setProperty ("prismRollGain", channel.gain);
    value->setProperty ("prismRollPan", channel.pan);
    value->setProperty ("prismRollPanLaw", "prismroll-linear-pan-v1");
    value->setProperty ("prismRollOutputPair", channel.outputPair);
    value->setProperty ("muted", channel.muted);
    value->setProperty ("solo", channel.solo);
    return mix;
}

QuickSamplerTransferPlanV2 fail (QuickSamplerTransferPlanV2 result, const juce::String& error, bool removeDirectory) {
    if (removeDirectory && result.directory.exists()) result.directory.deleteRecursively (false);
    result.error = error;
    return result;
}

bool readUnsigned (const juce::var& value, juce::int64& result) {
    if (! (value.isInt() || value.isInt64())) return false;
    result = static_cast<juce::int64> (value);
    return result >= 0;
}

bool readFiniteDouble (const juce::var& value, double& result) {
    if (! (value.isInt() || value.isInt64() || value.isDouble())) return false;
    result = static_cast<double> (value);
    return finite (result);
}

bool requireString (const juce::DynamicObject* objectToRead, const juce::Identifier& property, const juce::String& expected) {
    return objectToRead != nullptr && objectToRead->getProperty (property).isString()
        && objectToRead->getProperty (property).toString() == expected;
}

bool stringArray (const juce::var& value, juce::StringArray& result, bool rejectDuplicates = true) {
    const auto* array = value.getArray();
    if (array == nullptr) return false;
    for (const auto& item : *array) {
        if (! item.isString() || item.toString().isEmpty() || item.toString().length() > 128) return false;
        if (rejectDuplicates && result.contains (item.toString())) return false;
        result.add (item.toString());
    }
    return true;
}

bool containsExactly (const juce::StringArray& actual, const juce::StringArray& expected) {
    if (actual.size() != expected.size()) return false;
    for (const auto& value : expected) if (! actual.contains (value)) return false;
    return true;
}

bool isHash (const juce::String& hash) {
    if (hash.length() != 64 || hash != hash.toLowerCase()) return false;
    for (auto character : hash)
        if (! ((character >= '0' && character <= '9') || (character >= 'a' && character <= 'f')))
            return false;
    return true;
}

bool secureFixedAsset (const juce::File& directory, const juce::String& name, juce::File& file, juce::String& error) {
    if (name != sampleName && name != midiName) {
        error = "V2 manifest asset path is not a fixed bundle filename";
        return false;
    }
    file = directory.getChildFile (name);
    if (! file.isAChildOf (directory) || file.isSymbolicLink() || ! file.existsAsFile()) {
        error = "V2 bundle asset is missing, outside the bundle, or a symbolic link";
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
    for (int count = 0; count < 4; ++count) {
        if (position >= end) return false;
        const auto next = data[position++];
        value = static_cast<std::uint32_t> ((value << 7) | (next & 0x7f));
        if ((next & 0x80) == 0) return true;
    }
    return false;
}

// This is intentionally the same narrow SMF language V1 emits: format 0,
// one exact track, note on/off only, and EOT exactly at pattern end.
bool validateMidi (const juce::File& file, std::uint32_t expectedEnd, std::size_t expectedNotes, juce::String& error) {
    constexpr std::size_t maxBytes = 16u * 1024u * 1024u;
    if (file.getSize() < 22 || file.getSize() > static_cast<juce::int64> (maxBytes))
        return error = "V2 notes.mid has an invalid size", false;
    juce::MemoryBlock bytes;
    if (! file.loadFileAsData (bytes) || bytes.getSize() < 22)
        return error = "Cannot read V2 notes.mid", false;
    const auto* data = static_cast<const std::uint8_t*> (bytes.getData());
    const auto size = bytes.getSize();
    if (std::memcmp (data, "MThd", 4) != 0 || big32 (data + 4) != 6 || big16 (data + 8) != 0
        || big16 (data + 10) != 1 || big16 (data + 12) != midiTicksPerQuarter
        || std::memcmp (data + 14, "MTrk", 4) != 0)
        return error = "V2 notes.mid is not required format-0 one-track MIDI", false;
    const auto trackBytes = static_cast<std::size_t> (big32 (data + 18));
    if (trackBytes != size - 22) return error = "V2 notes.mid track length is malformed", false;

    std::size_t position = 22, notes = 0;
    std::uint32_t tick = 0;
    std::uint8_t running = 0;
    std::array<std::array<unsigned int, 128>, 16> active {};
    bool eot = false;
    while (position < size) {
        std::uint32_t delta = 0;
        if (! readVlq (data, position, size, delta) || delta > maxMidiTick - tick)
            return error = "V2 notes.mid has an invalid event delta", false;
        tick += delta;
        if (position >= size) return error = "V2 notes.mid is truncated", false;
        const auto first = data[position++];
        const bool shorthand = first < 0x80;
        const auto status = shorthand ? running : first;
        if (shorthand && (status < 0x80 || status >= 0xf0)) return error = "V2 notes.mid has invalid running status", false;
        if (status == 0xff) {
            if (shorthand || position >= size || data[position++] != 0x2f) return error = "V2 notes.mid has unsupported meta data", false;
            std::uint32_t length = 0;
            if (! readVlq (data, position, size, length) || length != 0 || position != size || tick != expectedEnd)
                return error = "V2 notes.mid EOT is malformed or has wrong pattern duration", false;
            eot = true;
            break;
        }
        if (status >= 0xf0 || ((status & 0xf0) != 0x80 && (status & 0xf0) != 0x90))
            return error = "V2 notes.mid contains an unsupported non-note event", false;
        std::uint8_t pitch = shorthand ? first : 0, velocity = 0;
        if (! shorthand) { if (position >= size) return error = "V2 notes.mid is truncated", false; pitch = data[position++]; }
        if (position >= size) return error = "V2 notes.mid is truncated", false;
        velocity = data[position++];
        if (pitch > 127 || velocity > 127) return error = "V2 notes.mid has invalid note data", false;
        running = status;
        const auto channel = static_cast<unsigned int> (status & 0x0f);
        if ((status & 0xf0) == 0x90) {
            if (velocity == 0) return error = "V2 notes.mid uses zero-velocity note-on", false;
            ++active[channel][pitch]; ++notes;
        } else {
            if (active[channel][pitch] == 0) return error = "V2 notes.mid has unmatched note-off", false;
            --active[channel][pitch];
        }
    }
    if (! eot || notes != expectedNotes) return error = "V2 notes.mid count or EOT differs from manifest", false;
    for (const auto& channel : active) for (auto count : channel) if (count != 0)
        return error = "V2 notes.mid leaves notes active at EOT", false;
    return true;
}

bool forbiddenPlanField (const juce::DynamicObject* root) {
    if (root == nullptr) return true;
    static const std::array<const char*, 9> forbidden {
        "uiSelector", "selector", "command", "shellCommand", "appleScript",
        "targetTrack", "targetTrackName", "targetTrackIndex", "folderPath"
    };
    for (const auto* name : forbidden) if (root->hasProperty (name)) return true;
    return false;
}

bool validateV2ManifestAndAssets (const juce::File& directory, juce::String& error) {
    if (! directory.isDirectory() || directory.isSymbolicLink()) return error = "V2 bundle directory is missing or a symbolic link", false;
    const auto manifestFile = directory.getChildFile (manifestName);
    if (! manifestFile.isAChildOf (directory) || manifestFile.isSymbolicLink() || ! manifestFile.existsAsFile())
        return error = "V2 manifest is missing or a symbolic link", false;
    if (manifestFile.getSize() <= 0 || manifestFile.getSize() > 1024 * 1024)
        return error = "V2 manifest has an invalid size", false;
    const auto manifest = juce::JSON::parse (manifestFile.loadFileAsString());
    const auto* root = manifest.getDynamicObject();
    if (! requireString (root, "format", formatName) || ! root->getProperty ("schemaVersion").isInt()
        || static_cast<int> (root->getProperty ("schemaVersion")) != 2 || ! root->getProperty ("token").isString()
        || ! isUuidToken (root->getProperty ("token").toString()) || ! root->getProperty ("exactTransferSupported").isBool()
        || static_cast<bool> (root->getProperty ("exactTransferSupported")) || forbiddenPlanField (root))
        return error = "V2 manifest has invalid identity, unverified exactness, or forbidden command field", false;

    const auto* channel = root->getProperty ("channel").getDynamicObject();
    const auto* pattern = root->getProperty ("pattern").getDynamicObject();
    const auto* sample = root->getProperty ("sample").getDynamicObject();
    const auto* midi = root->getProperty ("midi").getDynamicObject();
    const auto* source = root->getProperty ("source").getDynamicObject();
    const auto* pitch = root->getProperty ("pitchPolicy").getDynamicObject();
    const auto* mix = root->getProperty ("channelMix").getDynamicObject();
    if (channel == nullptr || pattern == nullptr || sample == nullptr || midi == nullptr || source == nullptr || pitch == nullptr || mix == nullptr)
        return error = "V2 manifest is missing a typed plan object", false;
    if (! channel->getProperty ("id").isString() || ! channel->getProperty ("name").isString()
        || channel->getProperty ("id").toString().isEmpty() || channel->getProperty ("name").toString().isEmpty()
        || ! requireString (root, "requestedStrategy", "quickSampler-original-v2")
        || ! root->getProperty ("sourcePrismRollVersion").isString() || ! root->getProperty ("createdUtc").isString()
        || ! root->getProperty ("receiptSchemaVersion").isInt() || static_cast<int> (root->getProperty ("receiptSchemaVersion")) != 1)
        return error = "V2 manifest has invalid plan metadata", false;

    double patternBeats = 0.0, rate = 0.0, duration = 0.0, gain = 0.0, pan = 0.0, portamentoSeconds = 0.0, mixGain = 0.0, mixPan = 0.0;
    juce::int64 ticks = 0, frames = 0, channels = 0, midiFormat = 0, tracks = 0, ppqn = 0, noteCount = 0, endTick = 0, ignored = 0, outputPair = 0;
    if (! readFiniteDouble (pattern->getProperty ("lengthBeats"), patternBeats) || patternBeats <= 0 || patternBeats > maxPatternBeats
        || ! readUnsigned (pattern->getProperty ("lengthTicks"), ticks) || ticks <= 0 || ticks > maxMidiTick
        || ! requireString (sample, "file", sampleName) || ! sample->getProperty ("rootKey").isInt()
        || static_cast<int> (sample->getProperty ("rootKey")) < 0 || static_cast<int> (sample->getProperty ("rootKey")) > 127
        || ! readFiniteDouble (sample->getProperty ("sampleRate"), rate) || rate < minSampleRate || rate > maxSampleRate
        || ! readUnsigned (sample->getProperty ("frames"), frames) || frames <= 0 || frames > static_cast<juce::int64> (maxFrames)
        || ! readUnsigned (sample->getProperty ("channels"), channels) || (channels != 1 && channels != 2)
        || ! readFiniteDouble (sample->getProperty ("durationSeconds"), duration) || duration <= 0
        || (! requireString (sample, "playbackMode", "oneShot") && ! requireString (sample, "playbackMode", "gated"))
        || ! sample->getProperty ("cutItself").isBool() || ! readFiniteDouble (sample->getProperty ("gain"), gain) || gain < 0 || gain > 1
        || ! readFiniteDouble (sample->getProperty ("pan"), pan) || pan < -1 || pan > 1
        || ! requireString (midi, "file", midiName) || ! readUnsigned (midi->getProperty ("format"), midiFormat) || midiFormat != 0
        || ! readUnsigned (midi->getProperty ("tracks"), tracks) || tracks != 1
        || ! readUnsigned (midi->getProperty ("ticksPerQuarter"), ppqn) || ppqn != midiTicksPerQuarter
        || ! readUnsigned (midi->getProperty ("noteCount"), noteCount) || noteCount > static_cast<juce::int64> (maxNotes)
        || ! readUnsigned (midi->getProperty ("endTick"), endTick) || endTick != ticks)
        return error = "V2 sample, pattern, or MIDI descriptor is out of bounds", false;
    if (std::abs (duration - static_cast<double> (frames) / rate) > 0.0000001)
        return error = "V2 sample duration is inconsistent", false;
    std::uint32_t rounded = 0;
    if (! roundedTick (patternBeats, rounded) || static_cast<juce::int64> (rounded) != ticks)
        return error = "V2 pattern duration is inconsistent", false;

    if (! requireString (source, "kind", "sample-pcm") || ! source->getProperty ("sampleRootKey").isInt()
        || static_cast<int> (source->getProperty ("sampleRootKey")) != static_cast<int> (sample->getProperty ("rootKey"))
        || (! requireString (source, "playbackMode", "oneShot") && ! requireString (source, "playbackMode", "gated"))
        || source->getProperty ("playbackMode").toString() != sample->getProperty ("playbackMode").toString()
        || ! source->getProperty ("cutItself").isBool() || static_cast<bool> (source->getProperty ("cutItself")) != static_cast<bool> (sample->getProperty ("cutItself"))
        || ! readFiniteDouble (source->getProperty ("portamentoSeconds"), portamentoSeconds) || portamentoSeconds < 0 || portamentoSeconds > 2)
        return error = "V2 source attributes are invalid or lose sample state", false;
    for (const auto* countName : { "nativeSlideNoteCount", "portamentoNoteCount", "noteExpressionCount" }) {
        juce::int64 count = 0;
        if (! readUnsigned (source->getProperty (countName), count) || count > static_cast<juce::int64> (maxNotes))
            return error = "V2 source semantic count is invalid", false;
    }
    if (! requireString (pitch, "policy", "baked-sounding-midi-v1") || ! pitch->getProperty ("transposeSemitones").isInt()
        || static_cast<int> (pitch->getProperty ("transposeSemitones")) < -24 || static_cast<int> (pitch->getProperty ("transposeSemitones")) > 24
        || (! requireString (pitch, "scaleMapping", "off") && ! requireString (pitch, "scaleMapping", "major") && ! requireString (pitch, "scaleMapping", "naturalMinor"))
        || ! pitch->getProperty ("scaleRoot").isInt() || static_cast<int> (pitch->getProperty ("scaleRoot")) < 0 || static_cast<int> (pitch->getProperty ("scaleRoot")) > 11
        || ! readUnsigned (pitch->getProperty ("ignoredOutOfRangeOrUnplayableNotes"), ignored) || ignored > static_cast<juce::int64> (maxNotes))
        return error = "V2 pitch policy is invalid", false;
    if (! readFiniteDouble (mix->getProperty ("prismRollGain"), mixGain) || mixGain < 0 || mixGain > 1
        || ! readFiniteDouble (mix->getProperty ("prismRollPan"), mixPan) || mixPan < -1 || mixPan > 1
        || ! requireString (mix, "prismRollPanLaw", "prismroll-linear-pan-v1")
        || ! readUnsigned (mix->getProperty ("prismRollOutputPair"), outputPair) || outputPair >= outputPairs
        || ! mix->getProperty ("muted").isBool() || ! mix->getProperty ("solo").isBool()
        || std::abs (mixGain - gain) > 0.000001 || std::abs (mixPan - pan) > 0.000001)
        return error = "V2 channel mix is invalid or disagrees with source metadata", false;

    juce::StringArray calibrations, profiles, unsupported, warnings;
    if (! stringArray (root->getProperty ("calibrationRequirements"), calibrations) || ! containsExactly (calibrations, requiredCalibrations)
        || ! stringArray (root->getProperty ("profileRequirements"), profiles) || ! containsExactly (profiles, requiredCalibrations)
        || ! stringArray (root->getProperty ("unsupportedFeatures"), unsupported) || ! stringArray (root->getProperty ("warnings"), warnings))
        return error = "V2 requirements or status arrays are invalid", false;

    const auto* files = root->getProperty ("files").getArray();
    if (files == nullptr || files->size() != 2) return error = "V2 files must describe exactly sample.wav and notes.mid", false;
    bool gotSample = false, gotMidi = false;
    juce::File sampleFile, midiFile;
    for (const auto& item : *files) {
        const auto* entry = item.getDynamicObject();
        juce::int64 expectedBytes = 0;
        if (entry == nullptr || ! entry->getProperty ("path").isString() || ! readUnsigned (entry->getProperty ("bytes"), expectedBytes)
            || ! entry->getProperty ("sha256").isString() || ! isHash (entry->getProperty ("sha256").toString()))
            return error = "V2 file integrity entry is invalid", false;
        juce::File asset;
        const auto path = entry->getProperty ("path").toString();
        if (! secureFixedAsset (directory, path, asset, error)) return false;
        if (asset.getSize() != expectedBytes || juce::SHA256 (asset).toHexString().toLowerCase() != entry->getProperty ("sha256").toString())
            return error = "V2 asset SHA-256 or byte count does not match", false;
        if (path == sampleName) { if (gotSample) return error = "V2 repeats sample.wav", false; gotSample = true; sampleFile = asset; }
        else { if (gotMidi) return error = "V2 repeats notes.mid", false; gotMidi = true; midiFile = asset; }
    }
    if (! gotSample || ! gotMidi) return error = "V2 fixed assets are incomplete", false;

    juce::AudioFormatManager formats;
    formats.registerBasicFormats();
    auto reader = std::unique_ptr<juce::AudioFormatReader> (formats.createReaderFor (sampleFile));
    if (reader == nullptr || ! reader->usesFloatingPointData || reader->numChannels != channels || reader->lengthInSamples != frames
        || std::abs (reader->sampleRate - rate) > 0.0001)
        return error = "V2 sample.wav metadata disagrees with manifest", false;
    return validateMidi (midiFile, static_cast<std::uint32_t> (endTick), static_cast<std::size_t> (noteCount), error);
}
} // namespace

QuickSamplerTransferPlanV2 writeQuickSamplerTransferPlanV2 (const Document& snapshot, int channelIndex,
                                                             const juce::File& targetDirectory) {
    QuickSamplerTransferPlanV2 result;
    if (! safeOutputRoot (targetDirectory)) return fail (result, "Unsafe output directory", false);

    Document clone;
    SourceSummary source;
    if (! sourcePlan (snapshot, channelIndex, clone, source, result.error)) return result;

    // The battle-tested V1 writer is used only on a private transformed clone.
    // V1 neither sees nor mutates the authored document. Its V1 manifest is
    // immediately replaced atomically with a schema-2 plan and is never offered
    // to a V1 validator as though V1 accepted V2.
    const auto v1 = writeQuickSamplerTransferBundle (clone, channelIndex, targetDirectory);
    if (! v1.ok) return fail (result, v1.error, false);
    result.directory = v1.directory;
    result.manifestFile = v1.manifestFile;
    result.sampleFile = v1.sampleFile;
    result.midiFile = v1.midiFile;
    result.token = v1.token;

    auto manifest = juce::JSON::parse (result.manifestFile.loadFileAsString());
    auto* root = manifest.getDynamicObject();
    if (root == nullptr) return fail (result, "Internal V1 writer returned malformed manifest", true);
    const auto& channel = snapshot.channels[static_cast<std::size_t> (channelIndex)];
    root->setProperty ("schemaVersion", 2);
    root->setProperty ("createdUtc", juce::Time::getCurrentTime().toISO8601 (true));
    root->setProperty ("sourcePrismRollVersion", sourcePrismRollVersion());
    root->setProperty ("requestedStrategy", "quickSampler-original-v2");
    root->setProperty ("receiptSchemaVersion", 1);
    root->setProperty ("source", sourceJson (channel, source));
    root->setProperty ("pitchPolicy", pitchPolicyJson (channel, source));
    root->setProperty ("channelMix", mixJson (channel));
    root->setProperty ("profileRequirements", strings (requiredCalibrations));
    root->setProperty ("calibrationRequirements", strings (requiredCalibrations));
    root->setProperty ("mappingRequirements", juce::Array<juce::var>()); // Retained only for readers that display legacy fields.
    root->setProperty ("unsupportedFeatures", strings (source.unsupported));
    for (const auto& calibration : requiredCalibrations) addUnique (source.warnings, calibration);
    root->setProperty ("warnings", strings (source.warnings));
    // A manifest cannot prove an AX/profile calibration. It is always false
    // until a receiver supplies an approved profile for every requirement.
    root->setProperty ("exactTransferSupported", false);

    result.warnings = source.warnings;
    result.unsupportedFeatures = source.unsupported;
    result.calibrationRequirements = requiredCalibrations;
    if (! atomicText (result.manifestFile, juce::JSON::toString (manifest, true)))
        return fail (result, "Cannot atomically write V2 manifest", true);
    if (! validateV2ManifestAndAssets (result.directory, result.error))
        return fail (result, "Produced V2 bundle did not validate: " + result.error, true);
    result.ok = true;
    return result;
}

bool validateQuickSamplerTransferPlanV2 (const juce::File& bundleDirectory, juce::String& error) {
    error.clear();
    return validateV2ManifestAndAssets (bundleDirectory, error);
}

bool quickReadHeader (const juce::File& directoryOrManifest, QuickSamplerTransferHeaderV2& header, juce::String& error) {
    header = {};
    error.clear();
    const auto directory = directoryOrManifest.isDirectory() ? directoryOrManifest : directoryOrManifest.getParentDirectory();
    const auto manifest = directoryOrManifest.isDirectory() ? directory.getChildFile (manifestName) : directoryOrManifest;
    if (! directory.isDirectory() || directory.isSymbolicLink() || manifest.getFileName() != manifestName
        || ! manifest.isAChildOf (directory) || manifest.isSymbolicLink() || ! manifest.existsAsFile()) {
        error = "V2 header path is not a local non-symlink manifest in its bundle";
        return false;
    }
    const auto parsed = juce::JSON::parse (manifest.loadFileAsString());
    const auto* root = parsed.getDynamicObject();
    if (! requireString (root, "format", formatName) || ! root->getProperty ("schemaVersion").isInt()
        || static_cast<int> (root->getProperty ("schemaVersion")) != 2 || ! root->getProperty ("token").isString()
        || ! isUuidToken (root->getProperty ("token").toString()) || ! root->getProperty ("exactTransferSupported").isBool()) {
        error = "V2 header fields are invalid";
        return false;
    }
    header.format = root->getProperty ("format").toString();
    header.schemaVersion = static_cast<int> (root->getProperty ("schemaVersion"));
    header.token = root->getProperty ("token").toString();
    header.exactTransferSupported = static_cast<bool> (root->getProperty ("exactTransferSupported"));
    return true;
}

} // namespace prism::transfer
