#pragma once
#include <juce_audio_utils/juce_audio_utils.h>
#include <juce_audio_processors/juce_audio_processors.h>
#include "engine/Engine.h"
#include "recording/RecordingEngine.h"
#include <atomic>
#include <functional>
#include <mutex>
#include <set>

namespace prism {
template<class T, std::size_t Capacity> class SpscQueue {
public:
    bool push(const T& value) noexcept {
        auto w = write.load(std::memory_order_relaxed);
        auto n = (w + 1) % Capacity;
        if (n == read.load(std::memory_order_acquire)) return false;
        data[w] = value; write.store(n, std::memory_order_release); return true;
    }
    bool pop(T& value) noexcept {
        auto r = read.load(std::memory_order_relaxed);
        if (r == write.load(std::memory_order_acquire)) return false;
        value = data[r]; read.store((r + 1) % Capacity, std::memory_order_release); return true;
    }
    bool hasSpace() const noexcept { return (write.load(std::memory_order_relaxed)+1)%Capacity != read.load(std::memory_order_acquire); }
private:
    std::array<T, Capacity> data{};
    std::atomic<std::size_t> read{0}, write{0};
};
class PrismProcessor final : public juce::AudioProcessor, private juce::Timer {
public:
    PrismProcessor();
    ~PrismProcessor() override;
    const juce::String getName() const override {
#if PRISM_MIDI_FX
        return "PrismRoll MIDI FX";
#else
        return "PrismRoll";
#endif
    }
    void prepareToPlay(double, int) override;
    void releaseResources() override;
    bool isBusesLayoutSupported(const BusesLayout&) const override;
    void processBlock(juce::AudioBuffer<float>&, juce::MidiBuffer&) override;
    juce::AudioProcessorEditor* createEditor() override;
    bool hasEditor() const override { return true; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override;
    bool isMidiEffect() const override;
    double getTailLengthSeconds() const override { return 2.0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return "Default"; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock&) override;
    void setStateInformation(const void*, int) override;

    Document getDocument() const;
    void edit(const std::function<void(Document&)>& operation, bool checkpoint = true);
    void beginTransaction();
    void undo();
    void redo();
    void setActiveChannel(int index) noexcept;
    int getActiveChannel() const noexcept { return activeChannel.load(); }
    double getPlayheadBeat() const noexcept { return playheadBeat.load(); }
    bool isPlaying() const noexcept { return actualPlaying.load(); }
    void setLocalPlaying(bool playing) noexcept { localPlaying.store(playing); }
    void setLocalTempo(double bpm) noexcept { localBpm.store(bpm); }
    double getLocalTempo() const noexcept { return localBpm.load(); }
    double getActualTempo() const noexcept { return actualBpm.load(); }
    void setRecording(bool armed) noexcept;
    bool isRecording() const noexcept;
    void setMidiInputChannel(int channel) noexcept { if (midiInputChannel.exchange(std::clamp(channel, 0, 16)) != std::clamp(channel, 0, 16)) panicRequested.store(true); }
    int getMidiInputChannel() const noexcept { return midiInputChannel.load(); }
    void setInputMonitoring(bool enabled) noexcept { if (inputMonitoring.exchange(enabled) != enabled) panicRequested.store(true); }
    bool isInputMonitoring() const noexcept { return inputMonitoring.load(); }
    void setRecordCountInBars(int bars) noexcept { recordCountInBars.store(std::clamp(bars, 0, 4)); }
    int getRecordCountInBars() const noexcept { return recordCountInBars.load(); }
    double getRecordCountInRemainingBeats() const noexcept { return recordCountInRemaining.load(); }
    void setRecordCountInClickEnabled(bool enabled) noexcept { recordCountInClickEnabled.store(enabled); }
    // true (default): with Logic running, the pattern stays on Logic's bars and the count-in only delays capture.
    // false: FL-style - the pattern waits at beat 1 during the count-in (out of step with Logic's playlist).
    void setCountInFollowsHost(bool follow) noexcept { countInFollowsHost.store(follow); }
    bool getCountInFollowsHost() const noexcept { return countInFollowsHost.load(); }
    bool getRecordCountInClickEnabled() const noexcept { return recordCountInClickEnabled.load(); }
    // 0.1.15: PrismRoll starts Logic. With Logic stopped, PLAY/REC click the count-in inside PrismRoll and then send
    // MMC Play to Logic through the virtual MIDI source "PrismRoll Transport" (Logic: File > Project Settings >
    // Synchronization > MIDI > "Listen to MMC Input"). Recording then starts with Logic, without a second count-in.
    void startHostWithCountIn(bool record);
    void stopHost();
    bool isHostPreRollActive() const noexcept { return hostPreRollActiveFlag.load(); }
    double getHostPreRollRemainingBeats() const noexcept { return hostPreRollRemainingOut.load(); }
    bool hasTransportOutput() const noexcept;
    double getBeatsPerBar() const noexcept { return beatsPerBar.load(); }
    void setFollowHost(bool follow) noexcept { followHost.store(follow); }
    bool isFollowingHost() const noexcept { return followHost.load(); }
    enum class LoopMode { followHost = 0, pattern = 1, custom = 2 };
    void setLoopMode(LoopMode mode) noexcept { loopMode.store(static_cast<int>(mode)); }
    LoopMode getLoopMode() const noexcept { return static_cast<LoopMode>(loopMode.load()); }
    void setLoopRange(double startBeat, double endBeat) noexcept;
    double getLoopStart() const noexcept { return loopStart.load(); }
    double getLoopEnd() const noexcept { return loopEnd.load(); }
    double getEffectiveLoopStart() const noexcept { return effectiveLoopStart.load(); }
    double getEffectiveLoopEnd() const noexcept { return effectiveLoopEnd.load(); }
    bool isEffectiveLoopEnabled() const noexcept { return effectiveLoopEnabled.load(); }
    void audition(int pitch, bool on, float velocity = 0.8f, int channel = -1, bool recordable = false);
    void panic();
    bool loadSample(int channel, const juce::File&);
    bool setSampleRoot(int channel, int midiNote);
    bool detectSampleRoot(int channel);
    bool loadPlugin(int channel, const juce::File&);
    std::vector<juce::PluginDescription> getInstalledAUInstruments() const;
    bool loadPluginDescription(int channel, const juce::PluginDescription&);
    void openInstrumentEditor(int channel);
    void closeInstrumentEditors();
    juce::String getStatus() const;
    bool exportMidi(const juce::File&, bool allChannels = true, int channel = -1, int repeats = 1, bool includeTempo = true, const std::vector<int>* selectedRows = nullptr);
    juce::File createMidiDragFile(int channel = -1, bool allChannels = false);
    juce::File createMidiDragFileForChannels(const std::vector<int>& channels);
    juce::File createSampleDragFile(int channel = -1);
    juce::File createChannelTransferBundle(int channel = -1);
    juce::File prepareQuickSamplerTransfer(int channel = -1);
    juce::File prepareQuickSamplerTransferV2(int channel = -1);
    bool sendSampleToLogicHelper(int channel = -1);
    juce::File prepareAUInstrumentTransfer(int channel = -1);
    juce::File createLogicPatchDragFile(int channel = -1);
    juce::File createLogicTrackLoopDragFile(int channel = -1);   // 0.1.15: one drag = new Logic track with AU + MIDI
    juce::File createQuickSamplerTrackLoopDragFile(int channel = -1);   // 0.1.15: one drag = Quick Sampler + sample + MIDI
    bool sendInstrumentToLogicHelper(int channel = -1);
    bool importMidi(const juce::File&, int channel = -1);
    bool saveScore(const juce::File&, int channel = -1);
    bool loadScore(const juce::File&, int channel = -1);
    bool renderStems(const juce::File& directory, int repeats = 1);
    void addChannel();
    bool removeChannel(int channel);
    bool duplicateChannel(int channel);
    void loadDemo();
    juce::ApplicationProperties& preferences() noexcept { return settings; }
private:
    friend struct ProcessorTestAccess;
    struct DelayLine {
        int samples = 0, position = 0;
        std::vector<float> left, right;
        void prepare(int delay);
        void step(float& l, float& r) noexcept;
    };
    struct RenderPlan {
        std::unique_ptr<PlaybackSnapshot> snapshot;
        std::array<std::shared_ptr<juce::AudioPluginInstance>, maxChannels> instruments;
        Id patternId = 0;
        int latency = 0;
        std::array<DelayLine, maxChannels> childDelays;
        std::array<DelayLine, outputPairs> sampleDelays;
    };
    mutable std::mutex documentMutex;
    Document document;
    std::uint64_t publicationRevision = 1;
    struct RuntimeCheckpoint {
        Document document;
        std::array<std::shared_ptr<juce::AudioPluginInstance>, maxChannels> instruments;
        int activeChannel = 0;
    };
    std::vector<RuntimeCheckpoint> undoHistory, redoHistory;
    std::array<std::shared_ptr<juce::AudioPluginInstance>, maxChannels> instruments;
    std::set<Id> stagedRecordingNotes;
    SpscQueue<RenderPlan*, 8> incoming;
    SpscQueue<RenderPlan*, 16> retired;
    std::unique_ptr<RenderPlan> pending;
    RenderPlan* current = nullptr;
    Scheduler scheduler;
    SampleEngine sampler;
    SpscQueue<RenderEvent, 256> preview;
    std::atomic<bool> panicRequested{false}, localPlaying{false}, followHost{true}, actualPlaying{false};
    std::atomic<int> activeChannel{0};
    std::atomic<double> playheadBeat{0.0}, localBpm{120.0}, actualBpm{120.0};
    RecordingEngine recorder;
    std::atomic<int> midiInputChannel{1}, recordCountInBars{0};
    std::atomic<bool> inputMonitoring{true};
    std::atomic<bool> recordCountInClickEnabled{true};
    std::atomic<bool> countInFollowsHost{true};
    struct TransportSender;
    std::unique_ptr<TransportSender> transportSender;   // created in the constructor (macOS), read on the audio thread
    std::atomic<int> hostPreRollRequestBars{-1};
    std::atomic<bool> hostPreRollActiveFlag{false}, hostPreRollCancel{false}, skipNextCountIn{false};
    std::atomic<double> hostPreRollRemainingOut{0.0};
    double hostPreRollRemaining = 0.0, hostPreRollTotal = 0.0; bool hostPreRollActive = false;
    std::atomic<double> beatsPerBar{4.0};
    std::atomic<double> recordCountInRemaining{0.0};
    bool recordingWasArmed = false;
    double recordingElapsedBeats = 0.0;
    double recordingCountInTarget = 0.0;
    bool patternClockOffsetActive = false;
    double patternClockBeat = 0.0;
    std::array<float, 8192> countClickStrong{}, countClickWeak{};
    int countClickLength = 0, countClickPosition = 0;
    bool countClickAccent = false;
    std::array<RecordingMidiEvent, RecordingEngine::maxInputEventsPerBlock> recordingInput{};
    std::atomic<std::uint64_t> recordingInputDrops{0};
    std::uint64_t reportedRecordingDrops = 0;
    double localBeat = 0.0, currentSampleRate = 44100.0;
    bool hostClockPrimed = false, previousHostPlaying = false;
    juce::int64 expectedHostSample = 0;
    double expectedHostBeat = 0.0;
    bool cachedHostLoop = false;
    double cachedHostLoopStart = 0.0, cachedHostLoopEnd = 16.0;
    std::atomic<int> loopMode{0};
    std::atomic<double> loopStart{0.0}, loopEnd{8.0}, effectiveLoopStart{0.0}, effectiveLoopEnd{16.0};
    std::atomic<bool> effectiveLoopEnabled{true};
    struct EarlyRecordKey { bool held = false; float velocity = 0.0f; double beat = 0.0; };
    std::array<EarlyRecordKey, 16 * 128> earlyRecordKeys{};
    struct HeldMidiKey { Id channelId = 0; bool keyDown = false; int outputPitch = -1; };
    std::array<HeldMidiKey, 16 * 128> heldMidiKeys{};
    struct HeldPreview { Id channelId = 0; int outputPitch = -1; };
    std::array<HeldPreview, 2 * maxChannels * 128> heldPreviews{};
    std::array<std::array<std::array<std::uint16_t, 128>, 16>, maxChannels> heldOutputCounts{};
    double recordingFirstHostBeat = 0.0;
    std::array<bool, 16> sustainDown{};
    int preparedFrames = 8192;
    juce::AudioBuffer<float> hostScratch;
    juce::MidiBuffer sourceMidi;
    std::array<juce::MidiBuffer, maxChannels> childMidi;
    std::array<RenderEvent, maxBlockEvents> events{};
    std::array<RenderEvent, maxBlockEvents> editOffEvents{};
    std::array<RenderEvent, 256> previewEvents{};
    juce::AudioPluginFormatManager formatManager;
    juce::AudioFormatManager audioFormats;
    juce::ApplicationProperties settings;
    juce::String status;
    std::vector<std::unique_ptr<juce::DocumentWindow>> instrumentWindows;
    std::shared_ptr<int> lifetime = std::make_shared<int>(0);
    // A slot-local generation invalidates an older async creation when the user
    // chooses another plug-in (or a sample) for that same visible Rack row.
    std::array<std::atomic<std::uint64_t>, maxChannels> pluginLoadGenerations{};
    class ForwardPlayhead final : public juce::AudioPlayHead {
    public:
        juce::Optional<PositionInfo> getPosition() const override { return position; }
        juce::Optional<PositionInfo> position;
    } childPlayhead;
    void timerCallback() override;
    void publishLocked();
    void sendAllNotesOffToChildren() noexcept;
    enum class PluginLoadMode { fresh, projectRestore };
    bool loadPluginFile(int channel, const juce::File&, PluginLoadMode);
    bool loadPluginDescriptionInternal(int channel, const juce::PluginDescription&, PluginLoadMode);
    bool requestPlugin(int channel, const juce::PluginDescription&, PluginLoadMode);
    bool configureHostedInstance(juce::AudioPluginInstance&, const std::vector<std::uint8_t>* restoreState, juce::String& detail);
    bool commitHostedInstance(int channel, Id expectedId, std::uint64_t expectedLoadGeneration,
                              const juce::PluginDescription&, std::shared_ptr<juce::AudioPluginInstance>, PluginLoadMode);
    void clearHeldVoices() noexcept;
    void changeHeldOutputCount(int row, int color, int pitch, bool on) noexcept;
    bool outputPitchIsHeld(int row, int color, int pitch) const noexcept;
    void setStatus(const juce::String&);
    static BusesProperties makeBuses();
    JUCE_DECLARE_NON_COPYABLE_WITH_LEAK_DETECTOR(PrismProcessor)
};
}
