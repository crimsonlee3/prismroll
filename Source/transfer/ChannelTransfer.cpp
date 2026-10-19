#include "transfer/ChannelTransfer.h"

#include <juce_audio_basics/juce_audio_basics.h>
#include <juce_audio_processors/juce_audio_processors.h>
#include <algorithm>
#include <cmath>
#include <optional>

#if JUCE_MAC
 #include <CoreFoundation/CoreFoundation.h>
#endif

namespace prism::transfer {
namespace {
constexpr std::size_t maxStateBytes = 64u * 1024u * 1024u;

juce::var object() { return juce::var (new juce::DynamicObject); }
double finiteCopy (double value, double fallback) { return std::isfinite (value) ? value : fallback; }
float finiteCopy (float value, float fallback) { return std::isfinite (value) ? value : fallback; }
juce::String idText (Id value) { return juce::String (static_cast<juce::uint64> (value)); }

bool atomicWrite (const juce::File& file, const void* bytes, std::size_t size) {
    juce::TemporaryFile temporary (file);
    const bool written = size == 0 ? temporary.getFile().create().wasOk()
                                  : bytes != nullptr && temporary.getFile().replaceWithData (bytes, size);
    return written && temporary.overwriteTargetFileWithTemporary();
}
bool atomicText (const juce::File& file, const juce::String& text) {
    juce::TemporaryFile temporary (file);
    return temporary.getFile().replaceWithText (text) && temporary.overwriteTargetFileWithTemporary();
}
bool safeOutputRoot (const juce::File& root) {
    const auto path = root.getFullPathName().replaceCharacter ('\\', '/');
    return juce::File::isAbsolutePath (path) && ! path.contains ("/../") && ! path.endsWith ("/..");
}

std::optional<juce::PluginDescription> descriptionFor (const Channel& channel,
                                                        const juce::PluginDescription* explicitDescription,
                                                        juce::String& xml) {
    if (explicitDescription != nullptr) {
        auto element = explicitDescription->createXml();
        if (! element) return std::nullopt;
        xml = element->toString();
        return *explicitDescription;
    }
    if (channel.pluginDescription.empty()) return std::nullopt;
    xml = juce::String::fromUTF8 (channel.pluginDescription.c_str());
    auto element = juce::XmlDocument::parse (xml);
    juce::PluginDescription description;
    if (! element || ! description.loadFromXml (*element)) return std::nullopt;
    return description;
}

juce::var descriptorJson (const juce::PluginDescription& description, const juce::String& xml) {
    auto result = object();
    result.getDynamicObject()->setProperty ("pluginDescriptionXml", xml);
    result.getDynamicObject()->setProperty ("pluginFormatName", description.pluginFormatName);
    result.getDynamicObject()->setProperty ("fileOrIdentifier", description.fileOrIdentifier);
    result.getDynamicObject()->setProperty ("name", description.name);
    result.getDynamicObject()->setProperty ("manufacturerName", description.manufacturerName);
    result.getDynamicObject()->setProperty ("version", description.version);
    result.getDynamicObject()->setProperty ("uniqueId", juce::String (description.uniqueId));
    result.getDynamicObject()->setProperty ("isInstrument", description.isInstrument);
    return result;
}

juce::var noteJson (const Note& note) {
    auto result = object(); auto* out = result.getDynamicObject();
    out->setProperty ("id", idText (note.id));
    out->setProperty ("startBeats", finiteCopy (note.start, 0.0));
    out->setProperty ("lengthBeats", finiteCopy (note.length, 0.0));
    out->setProperty ("pitch", note.pitch); out->setProperty ("color", note.color);
    out->setProperty ("velocity", finiteCopy (note.velocity, 0.8f));
    out->setProperty ("releaseVelocity", finiteCopy (note.releaseVelocity, 0.0f));
    out->setProperty ("pan", finiteCopy (note.pan, 0.0f));
    out->setProperty ("finePitch", finiteCopy (note.finePitch, 0.0f));
    out->setProperty ("modX", finiteCopy (note.modX, 0.5f));
    out->setProperty ("modY", finiteCopy (note.modY, 0.0f));
    out->setProperty ("slide", note.slide); out->setProperty ("portamento", note.portamento); out->setProperty ("muted", note.muted);
    return result;
}

juce::var nativeNotesJson (const Document& document, const Channel& channel) {
    auto result = object(); auto* out = result.getDynamicObject();
    out->setProperty ("format", "prismroll-native-notes"); out->setProperty ("schemaVersion", 1);
    out->setProperty ("channelId", idText (channel.id));
    auto channelState = object(); auto* state = channelState.getDynamicObject();
    state->setProperty ("gain", finiteCopy (channel.gain, 0.8f)); state->setProperty ("pan", finiteCopy (channel.pan, 0.0f));
    state->setProperty ("portamentoSeconds", std::max (0.0, finiteCopy (channel.portamentoSeconds, 0.0)));
    state->setProperty ("cutItself", channel.cutItself);
    state->setProperty ("transposeSemitones", channel.transposeSemitones);
    state->setProperty ("scaleMapping", static_cast<int> (channel.scaleMapping));
    state->setProperty ("scaleRoot", channel.scaleRoot);
    state->setProperty ("midiPitchPolicy", "raw-authored-reapply-source-transform-once");
    if (channel.sample != nullptr) {
        state->setProperty ("sampleRoot", channel.sample->rootKey);
        state->setProperty ("sampleRate", finiteCopy (channel.sample->sampleRate, 44100.0));
        state->setProperty ("playbackMode", channel.sampleMode == SampleMode::gated ? "gated" : "oneShot");
    }
    out->setProperty ("channel", channelState);
    juce::Array<juce::var> notes;
    if (const auto* nativeSequence = prism::sequence (document, channel.id)) for (const auto& note : nativeSequence->notes) notes.add (noteJson (note));
    out->setProperty ("notes", notes); return result;
}

bool writeLocalMidi (const Document& document, const Channel& channel, const juce::File& file, bool& lossy) {
    juce::MidiFile midi; midi.setTicksPerQuarterNote (static_cast<int> (ticksPerQuarter)); juce::MidiMessageSequence track;
    track.addEvent (juce::MidiMessage::textMetaEvent (3, juce::String::fromUTF8 (channel.name.c_str())));
    if (const auto* source = sequence (document, channel.id)) for (const auto& note : source->notes) {
        if (note.muted) continue;
        if (note.slide) { lossy = true; continue; }
        if (note.portamento || note.finePitch != 0.0f || note.pan != 0.0f || note.modX != 0.5f || note.modY != 0.0f) lossy = true;
        const auto start = std::max (0.0, finiteCopy (note.start, 0.0));
        const auto length = std::max (1.0 / ticksPerQuarter, finiteCopy (note.length, 0.0));
        const auto pitch = juce::jlimit (0, 127, note.pitch), midiChannel = juce::jlimit (1, 16, note.color + 1);
        auto on = juce::MidiMessage::noteOn (midiChannel, pitch, juce::jlimit (0.0f, 1.0f, finiteCopy (note.velocity, 0.8f)));
        auto off = juce::MidiMessage::noteOff (midiChannel, pitch, juce::jlimit (0.0f, 1.0f, finiteCopy (note.releaseVelocity, 0.0f)));
        on.setTimeStamp (start * ticksPerQuarter); off.setTimeStamp ((start + length) * ticksPerQuarter); track.addEvent (on); track.addEvent (off);
    }
    track.updateMatchedPairs(); midi.addTrack (track);
    juce::TemporaryFile temporary (file); std::unique_ptr<juce::FileOutputStream> stream (temporary.getFile().createOutputStream());
    if (! stream || ! midi.writeTo (*stream, 0)) return false;
    stream->flush(); stream.reset(); return temporary.overwriteTargetFileWithTemporary();
}

std::optional<std::array<std::uint32_t, 3>> auIdentity (const juce::String& identifier) {
    if (! identifier.startsWith ("AudioUnit:")) return std::nullopt;
    const auto slash = identifier.indexOfChar ('/'); if (slash < 0) return std::nullopt;
    juce::StringArray parts; parts.addTokens (identifier.substring (slash + 1), ",", "");
    if (parts.size() != 3) return std::nullopt;
    std::array<std::uint32_t, 3> result {};
    for (int index = 0; index < 3; ++index) {
        const auto value = parts[index].trim(); if (value.getNumBytesAsUTF8() != 4) return std::nullopt;
        const auto* text = reinterpret_cast<const unsigned char*> (value.toRawUTF8()); std::uint32_t code = 0;
        for (int byte = 0; byte < 4; ++byte) { if (text[byte] < 0x20 || text[byte] > 0x7e) return std::nullopt; code = (code << 8) | text[byte]; }
        result[static_cast<std::size_t> (index)] = code;
    }
    return result;
}

#if JUCE_MAC
bool writeValidatedAuPreset (const juce::MemoryBlock& state, const juce::PluginDescription& description, const juce::File& file) {
    const auto expected = auIdentity (description.fileOrIdentifier); if (! expected) return false;
    auto data = CFDataCreate (kCFAllocatorDefault, static_cast<const UInt8*> (state.getData()), static_cast<CFIndex> (state.getSize()));
    if (data == nullptr) return false;
    CFErrorRef error = nullptr; const auto plist = CFPropertyListCreateWithData (kCFAllocatorDefault, data, kCFPropertyListImmutable, nullptr, &error);
    CFRelease (data); if (error != nullptr) CFRelease (error);
    if (plist == nullptr || CFGetTypeID (plist) != CFDictionaryGetTypeID()) { if (plist != nullptr) CFRelease (plist); return false; }
    const auto dict = static_cast<CFDictionaryRef> (plist); const CFStringRef keys[] { CFSTR ("type"), CFSTR ("subtype"), CFSTR ("manufacturer") };
    bool valid = true;
    for (int index = 0; index < 3 && valid; ++index) {
        const auto number = CFDictionaryGetValue (dict, keys[index]); std::int32_t value = 0;
        valid = number != nullptr && CFGetTypeID (number) == CFNumberGetTypeID()
             && CFNumberGetValue (static_cast<CFNumberRef> (number), kCFNumberSInt32Type, &value)
             && static_cast<std::uint32_t> (value) == (*expected)[static_cast<std::size_t> (index)];
    }
    CFErrorRef writeError = nullptr; const auto encoded = valid ? CFPropertyListCreateData (kCFAllocatorDefault, plist, kCFPropertyListXMLFormat_v1_0, 0, &writeError) : nullptr;
    if (writeError != nullptr) CFRelease (writeError); CFRelease (plist);
    if (encoded == nullptr) return false;
    const bool written = atomicWrite (file, CFDataGetBytePtr (encoded), static_cast<std::size_t> (CFDataGetLength (encoded))); CFRelease (encoded); return written;
}
#else
bool writeValidatedAuPreset (const juce::MemoryBlock&, const juce::PluginDescription&, const juce::File&) { return false; }
#endif

ChannelTransferBundle fail (ChannelTransferBundle result, const juce::String& error, bool removeBundle) {
    if (removeBundle && result.directory.exists()) result.directory.deleteRecursively();
    result.error = error; return result;
}
} // namespace

ChannelTransferBundle writeChannelTransferBundle (const Document& document, int channel, const juce::MemoryBlock& childState,
                                                   const juce::File& targetDirectory, const juce::PluginDescription* pluginDescription,
                                                   const juce::File& parentMidiScoreFile, const juce::File& sampleAudioReference) {
    ChannelTransferBundle result;
    if (channel < 0 || channel >= static_cast<int> (document.channels.size())) return fail (result, "Invalid channel index", false);
    if (! safeOutputRoot (targetDirectory)) return fail (result, "Unsafe output directory", false);
    if (childState.getSize() > maxStateBytes) return fail (result, "Child state exceeds 64 MB", false);
    const auto& sourceChannel = document.channels[static_cast<std::size_t> (channel)];
    juce::String descriptionXml; std::optional<juce::PluginDescription> description;
    juce::String kind;
    if (sourceChannel.destination == Destination::sample) {
        kind = "sample";
        if (! sampleAudioReference.existsAsFile() || ! juce::File::isAbsolutePath (sampleAudioReference.getFullPathName()))
            return fail (result, "Sample export requires a durable absolute audio reference", false);
    } else {
        description = descriptionFor (sourceChannel, pluginDescription, descriptionXml);
        if (! description) return fail (result, "Hosted channel requires a valid PluginDescription", false);
        if (description->pluginFormatName == "AudioUnit") kind = "au";
        else if (description->pluginFormatName == "VST3") kind = "vst3";
        else return fail (result, "Only AudioUnit and VST3 hosted channels are transferable", false);
    }
    if (! targetDirectory.createDirectory().wasOk()) return fail (result, "Cannot create output directory", false);
    result.token = juce::Uuid().toString().toLowerCase();
    const auto leaf = "prismroll-transfer-" + result.token;
    result.directory = targetDirectory.getChildFile (leaf);
    if (! result.directory.isAChildOf (targetDirectory) || result.directory.exists() || ! result.directory.createDirectory().wasOk())
        return fail (result, "Cannot create transfer bundle directory", false);
    result.manifestFile = result.directory.getChildFile ("manifest.json"); result.midiFile = result.directory.getChildFile ("notes.mid");
    result.nativeNotesFile = result.directory.getChildFile ("native-notes.json"); result.childStateFile = result.directory.getChildFile ("childState.bin");
    result.auPresetFile = result.directory.getChildFile ("child-au.aupreset");
    bool lossyMidi = false;
    if (parentMidiScoreFile != juce::File()) {
        juce::MemoryBlock score;
        if (! parentMidiScoreFile.existsAsFile() || parentMidiScoreFile.getSize() > static_cast<juce::int64> (maxStateBytes) || ! parentMidiScoreFile.loadFileAsData (score)
            || ! atomicWrite (result.midiFile, score.getData(), score.getSize())) return fail (result, "Cannot copy parent MIDI score", true);
    } else if (! writeLocalMidi (document, sourceChannel, result.midiFile, lossyMidi)) return fail (result, "Cannot encode notes.mid", true);
    if (! atomicWrite (result.childStateFile, childState.getData(), childState.getSize())) return fail (result, "Cannot write child state", true);
    if (! atomicText (result.nativeNotesFile, juce::JSON::toString (nativeNotesJson (document, sourceChannel), true))) return fail (result, "Cannot write native note sidecar", true);
    bool nativeAu = false;
    if (kind == "au") { nativeAu = writeValidatedAuPreset (childState, *description, result.auPresetFile); if (! nativeAu) result.warnings.add ("NoNativeValidatedAU"); }
    if (kind == "vst3") result.warnings.add ("VST3 state is same-VST3 only; it is not convertible to Audio Unit.");
    if (lossyMidi) result.warnings.add ("notes.mid is ordinary MIDI only; native slides/expression are in native-notes.json.");
    auto manifest = object(); auto* root = manifest.getDynamicObject();
    root->setProperty ("format", "prismroll-channel-transfer"); root->setProperty ("schemaVersion", 1); root->setProperty ("token", result.token);
    root->setProperty ("sessionId", juce::String::fromUTF8 (document.sessionId.c_str())); root->setProperty ("channelId", idText (sourceChannel.id)); root->setProperty ("channelIndex", channel);
    root->setProperty ("createdUtc", juce::Time::getCurrentTime().toISO8601 (true)); root->setProperty ("midiScoreFile", "notes.mid");
    root->setProperty ("nativeNotesFile", "native-notes.json"); root->setProperty ("childStateFile", "childState.bin");
    root->setProperty ("logicLimit", "No .cst is generated and this bundle does not create a Logic track.");
    auto source = object(); auto* sourceObject = source.getDynamicObject(); sourceObject->setProperty ("kind", kind);
    if (kind == "sample") sourceObject->setProperty ("audioReferencePath", sampleAudioReference.getFullPathName());
    else { sourceObject->setProperty ("plugin", descriptorJson (*description, descriptionXml)); if (kind == "au") sourceObject->setProperty ("nativePresetFile", nativeAu ? "child-au.aupreset" : ""); else sourceObject->setProperty ("portability", "same-vst3-only"); }
    root->setProperty ("source", source); juce::Array<juce::var> warnings; for (const auto& warning : result.warnings) warnings.add (warning); root->setProperty ("warnings", warnings);
    if (! atomicText (result.manifestFile, juce::JSON::toString (manifest, true))) return fail (result, "Cannot write manifest", true);
    result.ok = true; return result;
}
} // namespace prism::transfer
