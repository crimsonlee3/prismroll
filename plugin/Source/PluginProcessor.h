#pragma once
#include <JuceHeader.h>
#include "EngineClient.h"
#include "PreviewPlayer.h"

class TrueMIDIProcessor : public juce::AudioProcessor,
                          public juce::ChangeBroadcaster,
                          private juce::Timer
{
public:
    TrueMIDIProcessor();
    ~TrueMIDIProcessor() override;

    //==============================================================================
    void prepareToPlay (double sampleRate, int samplesPerBlock) override;
    void releaseResources() override;
    bool isBusesLayoutSupported (const BusesLayout&) const override;
    void processBlock (juce::AudioBuffer<float>&, juce::MidiBuffer&) override;

    juce::AudioProcessorEditor* createEditor() override;
    bool hasEditor() const override { return true; }

    const juce::String getName() const override { return "TrueMIDI"; }
    bool acceptsMidi() const override { return false; }
    bool producesMidi() const override { return false; }
    bool isMidiEffect() const override { return false; }
    double getTailLengthSeconds() const override { return 0.0; }

    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram (int) override {}
    const juce::String getProgramName (int) override { return {}; }
    void changeProgramName (int, const juce::String&) override {}

    void getStateInformation (juce::MemoryBlock&) override;
    void setStateInformation (const void*, int) override;

    //============================================================================== app logic
    /** Transcribe a file (audio or MIDI). */
    void transcribe (const juce::File& file);

    /** Manual recording: starts now, stops on stopRecording(). */
    void startRecording();
    void stopRecording();
    /** Armed: records while the DAW transport plays, stops (and transcribes) when it stops. */
    void setArmed (bool shouldArm);
    bool isArmed() const noexcept { return armed.load(); }
    bool isRecording() const noexcept { return recording.load(); }
    double getRecordedSeconds() const noexcept;
    double getHostBpm() const noexcept { return hostBpm.load(); }
    bool isHostPlaying() const noexcept { return hostPlaying.load(); }

    EngineClient::Snapshot getEngineSnapshot() const { return engine.getSnapshot(); }
    void saveHfToken (const juce::String& token) { engine.saveHfToken (token); }
    void stopEngine() { engine.stopEngine(); }
    const JobResult& getResult() const noexcept { return result; }
    juce::File getLastInput() const { return lastInput; }

    PreviewPlayer& getPreview() noexcept { return preview; }

    // options (message thread)
    JobOptions options;
    bool autoTranscribe = true;

    static juce::File outputRoot();

private:
    void timerCallback() override;
    bool openWriter();
    void closeWriter();
    void loadPreview();

    EngineClient engine;
    PreviewPlayer preview;
    JobResult result;
    int seenResultVersion = 0;
    juce::File lastInput, currentTake;

    // recording
    juce::TimeSliceThread writerThread { "TrueMIDI recorder" };
    std::unique_ptr<juce::AudioFormatWriter::ThreadedWriter> threadedWriter;
    juce::CriticalSection writerLock;
    std::atomic<juce::AudioFormatWriter::ThreadedWriter*> activeWriter { nullptr };
    std::atomic<bool> armed { false }, recording { false }, manualRecording { false },
                      stopRequested { false };
    std::atomic<juce::int64> recordedSamples { 0 };

    std::atomic<double> hostBpm { 0.0 };
    std::atomic<bool> hostPlaying { false };
    double currentSampleRate = 44100.0;

    JUCE_DECLARE_NON_COPYABLE_WITH_LEAK_DETECTOR (TrueMIDIProcessor)
};
