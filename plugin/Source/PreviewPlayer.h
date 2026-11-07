#pragma once
#include <JuceHeader.h>

/** Plays the transcription back inside the plugin (simple built-in synth + drum sounds),
    optionally together with the original audio, with per-part mute. Audio-thread safe. */
class PreviewPlayer
{
public:
    enum class Source { midi, original, both };

    PreviewPlayer();

    void prepare (double sampleRate, int maxBlockSize);

    /** Message thread: load MIDI parts (one file each) and the original audio (may be invalid). */
    void load (const juce::Array<juce::File>& midiFiles, const juce::Array<bool>& isDrum,
               const juce::File& originalAudio);
    void clear();

    void setPlaying (bool shouldPlay);
    bool isPlaying() const noexcept { return playing.load(); }
    void setMuted (int part, bool muted);
    bool isMuted (int part) const;
    void setSource (Source s) noexcept { source.store ((int) s); }
    double getPositionSeconds() const noexcept { return position.load(); }
    double getLengthSeconds() const noexcept { return length.load(); }

    /** Audio thread: adds the preview into the buffer. */
    void render (juce::AudioBuffer<float>& buffer, int numSamples);

private:
    struct Part
    {
        juce::MidiMessageSequence events; // timestamps in seconds
        int next = 0;
        int channel = 1;
    };

    juce::SpinLock dataLock;
    std::vector<Part> parts;
    juce::AudioBuffer<float> original;
    std::array<std::atomic<bool>, 64> muted {};

    juce::Synthesiser synth;
    juce::MidiBuffer midiScratch;
    juce::AudioBuffer<float> scratch;

    std::atomic<bool> playing { false }, restartRequested { false };
    std::atomic<int> source { (int) Source::midi };
    std::atomic<double> position { 0 }, length { 0 };
    double sampleRate = 44100;
    juce::int64 originalPos = 0;
};
