#pragma once
#include <juce_core/juce_core.h>

namespace prism::transfer {

// One-drag Logic handoff (0.1.15): a CAF "Apple Loop" carrying a channel strip (.cst: the exact AU + its
// ClassInfo state) and the channel's notes as a Standard MIDI File. Dropped in Logic's arrange area below
// the last track, Logic 11.0.1 creates a new software-instrument track with that AU/state and the notes as
// a MIDI region. C++ port of the companion's LogicTrackLoop.swift (branch claude/logic-track-loop-0.1.16,
// docs/Logic-Track-Loop-0.1.16.md), verified live there with SKY Keys, Serum 2, Scorch 2, Pandora, Ravel.
// Pure byte functions: nothing here touches Logic, a project or a track.

// Sets the strip's file-name block (UCuA kind 6), which Logic shows as the new track's name.
juce::MemoryBlock setChannelStripTrackName(const juce::MemoryBlock& cst, const juce::String& trackName);

// Builds the .caf loop. `bpm` <= 0 uses the MIDI file's first tempo (or 120). Empty block + `error` on failure.
juce::MemoryBlock buildLogicTrackLoop(const juce::MemoryBlock& cst, const juce::MemoryBlock& smf,
                                      int sampleRate, double bpm, juce::String& error);

// A one-bar SMF with no notes (for an instrument-only drag).
juce::MemoryBlock emptyOneBarMidiFile(double bpm);

} // namespace prism::transfer
