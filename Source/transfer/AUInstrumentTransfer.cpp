#include "transfer/AUInstrumentTransfer.h"
#include <juce_cryptography/juce_cryptography.h>
#include <cmath>
#include <limits>
namespace prism::transfer {
namespace {
juce::var object() { return juce::var(new juce::DynamicObject); }
juce::var strings(const juce::StringArray& input) {
    juce::Array<juce::var> output; for (auto& text : input) output.add(text); return output;
}
bool atomic(const juce::File& file, const void* bytes, std::size_t count) {
    juce::TemporaryFile tmp(file);
    return count > 0 && tmp.getFile().replaceWithData(bytes, count) && tmp.overwriteTargetFileWithTemporary();
}
juce::var asset(const juce::File& file) {
    auto result = object(); auto* out = result.getDynamicObject();
    out->setProperty("file", file.getFileName()); out->setProperty("bytes", file.getSize());
    out->setProperty("sha256", juce::SHA256(file).toHexString()); return result;
}
}
AUInstrumentTransferResult writeAUInstrumentTransfer(const Document& doc, int index,
    const juce::PluginDescription& plugin, const juce::File& preset,
    std::uint32_t type, std::uint32_t subtype, std::uint32_t manufacturer,
    const juce::File& root) {
    AUInstrumentTransferResult result;
    auto fail = [&](juce::String message) { result.error = std::move(message); return result; };
    if (!juce::isPositiveAndBelow(index, static_cast<int>(doc.channels.size()))) return fail("Invalid channel");
    const auto& channel = doc.channels[static_cast<std::size_t>(index)];
    if (channel.destination != Destination::hosted || plugin.pluginFormatName != "AudioUnit" || !plugin.isInstrument)
        return fail("Use the Audio Unit version of the instrument; VST3 state cannot become an AU preset");
    if (type != 0x61756d75u || subtype == 0 || manufacturer == 0) return fail("An exact AU music-device identity is required");
    const auto* pattern = activePattern(doc); const auto* score = sequence(doc, channel.id);
    if (!pattern || !score || !std::isfinite(pattern->length) || pattern->length <= 0 || pattern->length > 16384 || score->notes.size() > 100000)
        return fail("Missing or oversized pattern");
    if (!preset.existsAsFile() || preset.isSymbolicLink() || preset.getSize() <= 0 || preset.getSize() > 64 * 1024 * 1024)
        return fail("Native AU preset is missing, symlinked or oversized");
    juce::MemoryBlock state; if (!preset.loadFileAsData(state)) return fail("Cannot read captured preset");
    const auto path = root.getFullPathName().replaceCharacter('\\', '/');
    if (!juce::File::isAbsolutePath(path) || path.contains("/../") || path.endsWith("/..") || root.isSymbolicLink()) return fail("Unsafe output directory");
    if (root.createDirectory().failed()) return fail("Cannot create AU transfer storage");
    result.token = juce::Uuid().toString(); result.directory = root.getChildFile(result.token);
    if (result.directory.exists() || result.directory.createDirectory().failed()) return fail("Cannot create a unique transfer directory");
    result.presetFile = result.directory.getChildFile("instrument.aupreset");
    result.midiFile = result.directory.getChildFile("notes.mid"); result.manifestFile = result.directory.getChildFile("manifest.json");
    if (!atomic(result.presetFile, state.getData(), state.getSize())) return fail("Cannot persist native preset");
    juce::MidiMessageSequence events;
    int count = 0;
    for (const auto& note : score->notes) {
        if (note.muted || note.velocity <= 0.0f) continue;
        if (note.slide) { result.unsupportedFeatures.addIfNotAlreadyThere("nativeSlideNotes"); continue; }
        if (note.portamento) result.unsupportedFeatures.addIfNotAlreadyThere("nativePortamentoNotes");
        if (std::abs(note.pan) > 0.000001f || std::abs(note.finePitch) > 0.000001f
            || std::abs(note.modX - 0.5f) > 0.000001f || std::abs(note.modY) > 0.000001f)
            result.unsupportedFeatures.addIfNotAlreadyThere("perNoteExpression");
        if (!std::isfinite(note.start) || !std::isfinite(note.length) || !std::isfinite(note.velocity) || !std::isfinite(note.releaseVelocity)
            || !std::isfinite(note.pan) || !std::isfinite(note.finePitch) || !std::isfinite(note.modX) || !std::isfinite(note.modY)
            || note.start < 0 || note.length <= 0 || note.start > 16384 || note.length > 16384)
            return fail("Invalid note timing or velocity");
        const int pitch = channelPitch(channel, note.pitch); if (pitch < 0) continue;
        const auto on = static_cast<double>(std::llround(note.start * ticksPerQuarter));
        const auto off = std::max(on + 1, static_cast<double>(std::llround((note.start + note.length) * ticksPerQuarter)));
        const int midiChannel = juce::jlimit(1, 16, note.color + 1);
        const auto velocity = static_cast<juce::uint8>(juce::jlimit(1, 127, static_cast<int>(std::lround(juce::jlimit(0.0f, 1.0f, note.velocity) * 127.0f))));
        auto begin = juce::MidiMessage::noteOn(midiChannel, pitch, velocity);
        auto end = juce::MidiMessage::noteOff(midiChannel, pitch, juce::jlimit(0.0f, 1.0f, note.releaseVelocity));
        begin.setTimeStamp(on); end.setTimeStamp(off); events.addEvent(begin); events.addEvent(end); ++count;
    }
    auto end = juce::MidiMessage::endOfTrack();
    end.setTimeStamp(std::max(pattern->length * ticksPerQuarter, events.getEndTime())); events.addEvent(end);
    events.sort(); events.updateMatchedPairs();
    juce::MidiFile midi; midi.setTicksPerQuarterNote(static_cast<int>(ticksPerQuarter)); midi.addTrack(events);
    juce::MemoryOutputStream output; if (!midi.writeTo(output, 0) || !atomic(result.midiFile, output.getData(), output.getDataSize())) return fail("Cannot write MIDI");
    auto manifest = object(); auto* out = manifest.getDynamicObject();
    out->setProperty("format", "prismroll-au-instrument-transfer"); out->setProperty("schemaVersion", 1);
    out->setProperty("token", result.token); out->setProperty("sourcePrismRollVersion", "0.1.12");
    out->setProperty("midiPitchPolicy", "sounding-pitch-baked-once");
    auto channelJson = object(); auto* c = channelJson.getDynamicObject();
    c->setProperty("name", juce::String::fromUTF8(channel.name.c_str())); c->setProperty("id", juce::String(static_cast<juce::int64>(channel.id)));
    c->setProperty("gain", channel.gain); c->setProperty("pan", channel.pan); c->setProperty("outputPair", channel.outputPair);
    if (!std::isfinite(channel.gain) || !std::isfinite(channel.pan) || channel.gain < 0 || channel.gain > 1 || channel.pan < -1 || channel.pan > 1)
        return fail("Invalid channel gain or pan");
    out->setProperty("channel", channelJson);
    auto instrument = object(); auto* i = instrument.getDynamicObject();
    i->setProperty("name", plugin.name); i->setProperty("manufacturer", plugin.manufacturerName); i->setProperty("format", "AudioUnit");
    i->setProperty("typeUInt32", static_cast<juce::int64>(type)); i->setProperty("subtypeUInt32", static_cast<juce::int64>(subtype));
    i->setProperty("manufacturerUInt32", static_cast<juce::int64>(manufacturer)); out->setProperty("plugin", instrument);
    auto time = object(); auto* t = time.getDynamicObject(); t->setProperty("lengthBeats", pattern->length); t->setProperty("beatsPerBar", 4.0); out->setProperty("pattern", time);
    auto files = object(); files.getDynamicObject()->setProperty("preset", asset(result.presetFile)); files.getDynamicObject()->setProperty("midi", asset(result.midiFile)); out->setProperty("assets", files);
    juce::StringArray warnings {"External instrument libraries must remain installed; third-party plug-in binaries are not copied.",
        "Native AU capture is not proof that Logic restored the sound. Verify the chosen preset and resulting audio."};
    if (channel.muted) result.unsupportedFeatures.addIfNotAlreadyThere("sourceChannelMuted");
    if (channel.solo) warnings.add("Source solo is not transferred to Logic.");
    if (count == 0) warnings.add("The score contains no playable MIDI notes.");
    out->setProperty("warnings", strings(warnings)); out->setProperty("unsupportedFeatures", strings(result.unsupportedFeatures));
    const auto text = juce::JSON::toString(manifest, true); if (!atomic(result.manifestFile, text.toRawUTF8(), static_cast<std::size_t>(text.getNumBytesAsUTF8()))) return fail("Cannot write manifest");
    result.ok = true; return result;
}
}
