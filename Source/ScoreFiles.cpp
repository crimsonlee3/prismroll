#include "PluginProcessor.h"
#include <algorithm>
#include <cmath>

namespace prism {
namespace {
juce::var scoreNote(const Note& n) {
    auto* o = new juce::DynamicObject;
    o->setProperty("start", n.start); o->setProperty("length", n.length);
    o->setProperty("pitch", n.pitch); o->setProperty("color", n.color);
    o->setProperty("velocity", n.velocity); o->setProperty("releaseVelocity", n.releaseVelocity);
    o->setProperty("pan", n.pan); o->setProperty("finePitch", n.finePitch);
    o->setProperty("modX", n.modX); o->setProperty("modY", n.modY);
    o->setProperty("slide", n.slide); o->setProperty("portamento", n.portamento); o->setProperty("muted", n.muted);
    return juce::var(o);
}
Note readScoreNote(const juce::var& v) {
    Note n;
    n.start = v["start"]; n.length = v["length"]; n.pitch = v["pitch"]; n.color = v["color"];
    n.velocity = v["velocity"]; n.releaseVelocity = v["releaseVelocity"];
    n.pan = v["pan"]; n.finePitch = v["finePitch"]; n.modX = v["modX"]; n.modY = v["modY"];
    n.slide = v["slide"]; n.portamento = v["portamento"]; n.muted = v["muted"];
    return n;
}
bool valid(const Note& n) {
    return std::isfinite(n.start) && std::isfinite(n.length) && n.start >= 0 && n.length >= 0
        && n.start + n.length <= 1000000.0 && n.pitch >= 0 && n.pitch < 128 && n.color >= 0 && n.color < 16
        && std::isfinite(n.velocity) && std::isfinite(n.releaseVelocity) && std::isfinite(n.pan)
        && std::isfinite(n.finePitch) && std::isfinite(n.modX) && std::isfinite(n.modY);
}
}
bool PrismProcessor::saveScore(const juce::File& file, int channel) {
    const auto d = getDocument();
    if (channel < 0) channel = activeChannel.load();
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return false;
    const auto* pattern = activePattern(d); const auto* seq = sequence(d, d.channels[static_cast<std::size_t>(channel)].id);
    if (!pattern || !seq) return false;
    auto* root = new juce::DynamicObject;
    root->setProperty("format", "PrismRollScore"); root->setProperty("schema", 1);
    root->setProperty("length", pattern->length); root->setProperty("name", juce::String::fromUTF8(pattern->name.c_str()));
    juce::Array<juce::var> notes; for (const auto& n : seq->notes) notes.add(scoreNote(n)); root->setProperty("notes", notes);
    juce::TemporaryFile temporary(file);
    if (!temporary.getFile().replaceWithText(juce::JSON::toString(juce::var(root), true)) || !temporary.overwriteTargetFileWithTemporary()) {
        setStatus("Cannot write native score."); return false;
    }
    setStatus("Saved PrismRoll score with slide and note properties; not an FL .fsc file."); return true;
}
bool PrismProcessor::loadScore(const juce::File& file, int channel) {
    if (file.getSize() <= 0 || file.getSize() > 32 * 1024 * 1024) { setStatus("Score file is empty or too large."); return false; }
    const auto root = juce::JSON::parse(file.loadFileAsString()); const auto* values = root["notes"].getArray();
    const double length = root["length"];
    if (!root.isObject() || root["format"].toString() != "PrismRollScore" || static_cast<int>(root["schema"]) != 1
        || !values || values->size() > 32768 || !std::isfinite(length) || length <= 0 || length > 1000000) {
        setStatus("Not a supported PrismRoll score. FL .fsc is not supported."); return false;
    }
    std::vector<Note> notes;
    for (const auto& v : *values) {
        const auto n = readScoreNote(v);
        if (!v.isObject() || !valid(n)) { setStatus("Score contains invalid note data."); return false; }
        notes.push_back(n);
    }
    const auto d = getDocument(); if (channel < 0) channel = activeChannel.load();
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return false;
    const auto channelId = d.channels[static_cast<std::size_t>(channel)].id;
    edit([&](Document& documentToEdit) {
        auto* pattern = activePattern(documentToEdit); auto* seq = sequence(documentToEdit, channelId);
        if (!pattern || !seq) return;
        pattern->length = std::max(pattern->length, length);
        for (auto& n : notes) { n.id = documentToEdit.nextId++; pattern->length = std::max(pattern->length, std::ceil((n.start + n.length) / 4.0) * 4.0); }
        seq->notes = notes;
    });
    setStatus("Opened score in the current piano roll; instrument assignment preserved. Undo restores the prior notes."); return true;
}
bool PrismProcessor::importMidi(const juce::File& file, int channel) {
    if (file.getSize() <= 0 || file.getSize() > 32 * 1024 * 1024) { setStatus("MIDI file is empty or too large."); return false; }
    auto in = file.createInputStream(); juce::MidiFile midi;
    if (!in || !midi.readFrom(*in, true) || midi.getTimeFormat() <= 0) {
        setStatus("Cannot import this MIDI file. This build supports beat-based MIDI, not SMPTE timecode."); return false;
    }
    std::vector<Note> notes;
    const double ppq = midi.getTimeFormat(); double end = 0;
    for (int trackIndex = 0; trackIndex < midi.getNumTracks(); ++trackIndex) {
        const auto* track = midi.getTrack(trackIndex);
        for (int i = 0; i < track->getNumEvents(); ++i) {
            const auto* event = track->getEventPointer(i); const auto& message = event->message;
            if (!message.isNoteOn()) continue;
            if (notes.size() == 32768) { setStatus("MIDI import exceeds this build's 32768-note limit."); return false; }
            Note n; n.start = message.getTimeStamp() / ppq;
            n.length = event->noteOffObject ? std::max(1.0 / ticksPerQuarter, (event->noteOffObject->message.getTimeStamp() - message.getTimeStamp()) / ppq) : 0.25;
            n.pitch = message.getNoteNumber(); n.color = message.getChannel() - 1; n.velocity = message.getFloatVelocity();
            if (event->noteOffObject) n.releaseVelocity = event->noteOffObject->message.getFloatVelocity();
            if (!valid(n)) { setStatus("MIDI file contains unsupported note timings."); return false; }
            end = std::max(end, n.start + n.length); notes.push_back(n);
        }
    }
    if (notes.empty()) { setStatus("MIDI file contains no note events."); return false; }
    const auto d = getDocument(); if (channel < 0) channel = activeChannel.load();
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return false;
    const auto channelId = d.channels[static_cast<std::size_t>(channel)].id;
    edit([&](Document& documentToEdit) {
        auto* pattern = activePattern(documentToEdit); auto* seq = sequence(documentToEdit, channelId);
        if (!pattern || !seq) return;
        pattern->length = std::max(pattern->length, std::ceil(end / 4.0) * 4.0);
        for (auto& n : notes) n.id = documentToEdit.nextId++;
        seq->notes = notes;
    });
    setStatus("Imported " + juce::String(static_cast<int>(notes.size())) + " MIDI notes into the current piano roll. Instrument and Logic tempo unchanged."); return true;
}
}
