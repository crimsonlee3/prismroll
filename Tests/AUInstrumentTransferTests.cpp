#include "PluginProcessor.h"
#include "transfer/AUInstrumentTransfer.h"
#include <juce_cryptography/juce_cryptography.h>
#include <iostream>
#include <limits>
#include <stdexcept>
static void check(bool value, const char* message) { if (!value) throw std::runtime_error(message); }
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const auto folder = argc > 1 ? juce::File(argv[1]) : juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("PrismRoll-AU-Transfer-Tests");
        check(folder.createDirectory().wasOk(), "Cannot create fixture storage");
        auto d = prism::makeInitialDocument(); auto& c = d.channels.front(); c.destination = prism::Destination::hosted; c.transposeSemitones = -12;
        auto* seq = prism::sequence(d, c.id); prism::Note n; n.id = d.nextId++; n.pitch = 60; n.start = 0; n.length = 1; n.velocity = 0.6f; seq->notes = {n};
        juce::PluginDescription plugin; plugin.pluginFormatName = "AudioUnit"; plugin.name = "Transfer fixture"; plugin.manufacturerName = "PrismRoll Test"; plugin.isInstrument = true;
        const auto preset = folder.getChildFile("fixture.aupreset");
        check(preset.replaceWithText("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>type</key><integer>1635085685</integer><key>subtype</key><integer>1413829460</integer><key>manufacturer</key><integer>1349677933</integer><key>name</key><string>PrismRoll Transfer Fixture</string><key>version</key><integer>0</integer><key>data</key><data>AAECAw==</data></dict></plist>"), "Cannot create native preset fixture");
        const auto result = prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, preset, 0x61756d75u, 1413829460u, 1349677933u, folder.getChildFile("bundles"));
        check(result.ok && result.unsupportedFeatures.isEmpty(), "Basic AU transfer writer failed");
        const auto manifest = juce::JSON::parse(result.manifestFile);
        check(manifest["format"].toString() == "prismroll-au-instrument-transfer" && manifest["midiPitchPolicy"].toString() == "sounding-pitch-baked-once", "Wrong helper manifest contract");
        check(manifest["assets"]["preset"]["sha256"].toString() == juce::SHA256(result.presetFile).toHexString(), "Preset digest does not match copied bytes");
        check(manifest["assets"]["midi"]["sha256"].toString() == juce::SHA256(result.midiFile).toHexString(), "MIDI digest does not match copied bytes");
        check(result.presetFile.loadFileAsString() == preset.loadFileAsString(), "Native preset was changed during transfer");
        juce::MidiFile midi; auto input = result.midiFile.createInputStream(); check(input && midi.readFrom(*input), "Cannot read emitted MIDI");
        check(midi.getNumTracks() == 1 && midi.getTimeFormat() == prism::ticksPerQuarter, "MIDI has wrong track count or beat timing");
        int onsets = 0; for (int i = 0; i < midi.getTrack(0)->getNumEvents(); ++i) {
            const auto& event = midi.getTrack(0)->getEventPointer(i)->message;
            if (event.isNoteOn()) { check(event.getNoteNumber() == 48 && event.getTimeStamp() == 0, "Channel transpose was missing or applied twice"); ++onsets; }
            check(!event.isTempoMetaEvent(), "MIDI transfer unexpectedly changes Logic tempo");
        }
        check(onsets == 1 && seq->notes.front().pitch == 60, "Source notes changed or MIDI duplicated");
        plugin.pluginFormatName = "VST3";
        check(!prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, preset, 0x61756d75u, 1413829460u, 1349677933u, folder).ok, "VST3 state silently accepted as AU");
        plugin.pluginFormatName = "AudioUnit";
        seq->notes.front().portamento = true;
        auto flagged = prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, preset, 0x61756d75u, 1413829460u, 1349677933u, folder.getChildFile("bundles"));
        check(flagged.ok && flagged.unsupportedFeatures.contains("nativePortamentoNotes"), "Private portamento was silently presented as portable");
        seq->notes.front().portamento = false; seq->notes.front().pan = std::numeric_limits<float>::quiet_NaN();
        check(!prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, preset, 0x61756d75u, 1413829460u, 1349677933u, folder.getChildFile("bundles")).ok, "Nonfinite expression accepted");
        check(!prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, preset, 0x61756d75u, 0, 1349677933u, folder).ok, "Missing exact AU subtype accepted");
        check(!prism::transfer::writeAUInstrumentTransfer(d, 0, plugin, folder.getChildFile("absent.aupreset"), 0x61756d75u, 1413829460u, 1349677933u, folder).ok, "Missing native preset accepted");
        check(folder.getChildFile("fixture-path.txt").replaceWithText(result.manifestFile.getFullPathName()), "Cannot publish Swift interop fixture path");
        std::cout << "AUInstrumentTransferTests: copied native preset, hashes, sounding MIDI, raw-score isolation, wrong-format rejection and private-expression limits passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << "AUInstrumentTransferTests FAILED: " << error.what() << '\n'; return 1; }
}
