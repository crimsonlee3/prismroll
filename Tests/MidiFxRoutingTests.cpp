#include "PluginProcessor.h"
#include <iostream>
#include <stdexcept>

static void check(bool v, const char* message) { if (!v) throw std::runtime_error(message); }
namespace prism { struct ProcessorTestAccess { static void drain(PrismProcessor& p) { p.timerCallback(); } }; }
int main() {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        auto p = std::make_unique<prism::PrismProcessor>(); p->setFollowHost(false); p->setMidiInputChannel(1);
        p->edit([](prism::Document& d) { prism::Note n; n.id = d.nextId++; n.pitch = 60; n.start = 0; n.length = 0.1; prism::sequence(d, d.channels[0].id)->notes.push_back(n); });
        p->prepareToPlay(48000, 64); juce::AudioBuffer<float> audio(2, 16384); juce::MidiBuffer midi; p->processBlock(audio, midi); midi.clear();
        p->setRecording(true); p->setLocalPlaying(true);
        midi.addEvent(juce::MidiMessage::noteOn(1, 74, 0.8f), 8300);
        midi.addEvent(juce::MidiMessage::noteOff(1, 74), 9200);
        midi.addEvent(juce::MidiMessage::noteOn(10, 46, 0.3f), 8300);
        p->processBlock(audio, midi);
        int live = 0, generated = 0, unwanted = 0;
        for (const auto packet : midi) { const auto m = packet.getMessage(); if (!m.isNoteOn()) continue; if (m.getNoteNumber() == 74) ++live; if (m.getNoteNumber() == 60) ++generated; if (m.getChannel() == 10) ++unwanted; }
        check(live == 1, "MIDI FX emitted the keyboard onset twice"); check(generated == 1, "MIDI FX emitted the pattern onset twice"); check(unwanted == 0, "MIDI FX forwarded the excluded channel");
        prism::ProcessorTestAccess::drain(*p); auto d = p->getDocument(); const auto* s = prism::sequence(d, d.channels[0].id);
        check(s && s->notes.size() == 2, "MIDI FX recorder captured output events or excluded input");
        check(s->notes[1].pitch == 74 && s->notes[1].color == 0, "MIDI FX capture changed input pitch/channel");
        p->setRecording(false); p->setInputMonitoring(false); midi.clear();
        midi.addEvent(juce::MidiMessage::noteOn(1, 80, 0.8f), 100);
        p->processBlock(audio, midi);
        for (const auto packet : midi) check(!packet.getMessage().isNoteOn() || packet.getMessage().getNoteNumber() != 80, "Input monitoring off still forwards the live key");
        p->setInputMonitoring(true); p->setLocalPlaying(false);
        p->edit([](prism::Document& d) { d.channels[0].transposeSemitones = 2; prism::sequence(d, d.channels[0].id)->notes.clear(); });
        midi.clear(); p->processBlock(audio, midi); midi.clear();
        midi.addEvent(juce::MidiMessage::noteOn(1, 69, 0.8f), 100);
        p->processBlock(audio, midi);
        int mapped = 0, raw = 0;
        for (const auto packet : midi) if (packet.getMessage().isNoteOn()) {
            if (packet.getMessage().getNoteNumber() == 71) ++mapped;
            if (packet.getMessage().getNoteNumber() == 69) ++raw;
        }
        check(mapped == 1 && raw == 0, "MIDI FX forwarded raw or double-transposed live notes");
        p->edit([](prism::Document& d) { d.channels[0].transposeSemitones = -12; });
        midi.clear(); p->processBlock(audio, midi);
        bool released = false;
        for (const auto packet : midi) if (packet.getMessage().isNoteOff() && packet.getMessage().getNoteNumber() == 71) released = true;
        check(released, "MIDI FX transpose change failed to release the original output pitch");
        p->releaseResources(); std::cout << "MidiFxRoutingTests: single-pass keyboard monitoring, immutable multi-chunk ingress, source-only recording, MIDI channel filtering, monitoring off and channel transpose passed\n"; return 0;
    } catch (const std::exception& e) { std::cerr << "MidiFxRoutingTests FAILED: " << e.what() << '\n'; return 1; }
}
