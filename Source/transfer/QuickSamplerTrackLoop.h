#pragma once
#include <juce_core/juce_core.h>

namespace prism::transfer {

// Quick Sampler variant of the one-drag Logic handoff (0.1.15). C++ port of the companion's
// QuickSamplerTrackLoop.swift (branch claude/logic-track-loop-0.1.16), verified live in Logic 11.0.1 on
// 2026-11-09: a Quick Sampler track with the sample, root key, Classic/One Shot mode and the MIDI.
// The channel strip comes from a Logic-saved Quick Sampler strip (QuickSamplerTemplate.h); its blob is the
// Quick Sampler .pst chunk stream, pointed at a durable copy of the channel's own WAV. PCM is never altered.

struct WavInfo { int frames = 0, sampleRate = 0, bits = 0, channels = 0; juce::int64 fileSize = 0; };

// Minimal RIFF/WAVE reader (PCM or float). False + `error` when the file is not usable.
bool readWavInfo(const juce::MemoryBlock& wav, WavInfo& info, juce::String& error);

// The Quick Sampler channel strip for `sampleFile` (absolute path, as Logic stores it). `bookmarkPlist` is the
// binary property list {CFileRef_Bookmark, CSFPS_FileIndex, CFileRef_URL} Logic writes (empty = no bookmark).
juce::MemoryBlock buildQuickSamplerChannelStrip(const juce::File& sampleFile, const WavInfo& wav, int rootKey,
                                                bool oneShot, const juce::MemoryBlock& bookmarkPlist,
                                                juce::String& error);

#if JUCE_MAC
// macOS: Logic's bookmark plist for a file (NSURL bookmark data). Empty on failure.
juce::MemoryBlock makeQuickSamplerBookmarkPlist(const juce::File& sampleFile);
#endif

} // namespace prism::transfer
