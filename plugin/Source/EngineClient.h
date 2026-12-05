#pragma once
#include <JuceHeader.h>

/** Options sent with each transcription job. */
struct JobOptions
{
    juce::String engine { "auto" };      // auto | muscriptor | classic
    juce::String modelSize { "medium" }; // small | medium | large
    double bpmHint = 0.0;                // DAW tempo, 0 = unknown
    bool alignToDaw = true;
    float quantize = 0.0f;               // 0..1
    bool estimateVelocity = true;
    juce::StringArray instruments;       // optional MuScriptor restriction
};

struct PartInfo
{
    juce::String name, instrument;
    juce::File midi, stem;
    int notes = 0, lowNote = 0, highNote = 0, program = 0;
    bool isDrum = false;
};

struct JobResult
{
    bool ok = false;
    juce::String error;
    juce::File input, outputDir, allParts;
    double bpm = 0, detectedBpm = 0;
    bool usedDawTempo = false;
    int beatsPerBar = 0;
    juce::String key, relativeKey, engineUsed;
    float keyConfidence = 0;
    juce::StringArray warnings;
    juce::Array<PartInfo> parts;

    static JobResult fromJson (const juce::var& v);
};

/** Talks to the local TrueMIDI engine (Python server on 127.0.0.1:8765) on a background thread.
    Starts the engine if it isn't running. State is polled by the UI; no callbacks cross threads. */
class EngineClient : private juce::Thread
{
public:
    enum class Status { unknown, starting, ready, busy, sleeping, offline };

    EngineClient();
    ~EngineClient() override;

    void submit (const juce::File& input, const JobOptions& options);
    /** Saves a Hugging Face token in the engine (unlocks the MuScriptor model download). */
    void saveHfToken (const juce::String& token);
    /** Stops the engine now to free memory; it starts again on the next job. */
    void stopEngine();

    struct Snapshot
    {
        Status status = Status::unknown;
        bool jobRunning = false;
        float progress = 0;
        juce::String message;
        bool muscriptorInstalled = false;
        int resultVersion = 0;
        JobResult result;
        int tokenState = 0; // 0 none, 1 saving, 2 saved, 3 failed
        juce::String tokenMessage;
    };
    Snapshot getSnapshot() const;

    static juce::File engineFolder();
    static juce::File launcherScript();

private:
    void run() override;
    bool checkHealth();
    bool ensureRunning();
    void runJob (const juce::File& input, const JobOptions& options);
    void runTokenSave (const juce::String& token);
    void setStatus (Status s, const juce::String& msg = {});

    static juce::var request (const juce::String& path, const juce::String& postJson, int timeoutMs, int* statusCode = nullptr);

    mutable juce::CriticalSection lock;
    Snapshot state;
    bool hasPending = false;
    juce::File pendingInput;
    JobOptions pendingOptions;
    juce::String pendingToken;
    bool pendingStop = false;
    juce::WaitableEvent wake;
    juce::uint32 lastLaunchAttempt = 0;
};
