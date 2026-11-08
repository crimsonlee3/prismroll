#include "PluginProcessor.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace prism {
// Matches PrismProcessor's intentionally narrow test-only friend declaration.
struct ProcessorTestAccess {
    static void drain(PrismProcessor& processor) { processor.timerCallback(); }

    static void installLatencyProbe(PrismProcessor& processor,
                                    std::shared_ptr<juce::AudioPluginInstance> child)
    {
        processor.edit([&](Document& document) {
            processor.instruments[0] = std::move(child);
            document.channels[0].destination = Destination::hosted;
        }, false);
    }
};
} // namespace prism

namespace {

constexpr double sampleRate = 48000.0;
constexpr double epsilon = 1.0e-7;

void check(bool condition, const char* message)
{
    if (!condition)
        throw std::runtime_error(message);
}

bool near(double actual, double expected, double tolerance = epsilon)
{
    return std::abs(actual - expected) <= tolerance;
}

int firstAudibleFrame(const juce::AudioBuffer<float>& audio, float threshold = 1.0e-5f)
{
    for (int frame = 0; frame < audio.getNumSamples(); ++frame)
        for (int channel = 0; channel < std::min(2, audio.getNumChannels()); ++channel)
            if (std::abs(audio.getSample(channel, frame)) > threshold)
                return frame;
    return -1;
}

double peakMagnitude(const juce::AudioBuffer<float>& audio)
{
    double result = 0.0;
    for (int channel = 0; channel < std::min(2, audio.getNumChannels()); ++channel)
        for (int frame = 0; frame < audio.getNumSamples(); ++frame)
            result = std::max(result, static_cast<double>(std::abs(audio.getSample(channel, frame))));
    return result;
}

void requireClick(const juce::AudioBuffer<float>& audio, const char* message)
{
    check(firstAudibleFrame(audio) >= 0 && peakMagnitude(audio) > 0.01, message);
}

void requireNoClick(const juce::AudioBuffer<float>& audio, const char* message)
{
    check(firstAudibleFrame(audio) < 0 && peakMagnitude(audio) < 1.0e-5, message);
}

class FakeLogicPlayHead final : public juce::AudioPlayHead {
public:
    double ppq = 0.0;
    double bpm = 120.0;
    juce::int64 sampleTime = 0;
    bool playing = false;
    int numerator = 4;
    int denominator = 4;

    void set(double newPpq, juce::int64 newSampleTime, bool isPlaying,
             double newBpm = 120.0, int newNumerator = 4, int newDenominator = 4)
    {
        ppq = newPpq;
        sampleTime = newSampleTime;
        playing = isPlaying;
        bpm = newBpm;
        numerator = newNumerator;
        denominator = newDenominator;
    }

    juce::Optional<PositionInfo> getPosition() const override
    {
        PositionInfo position;
        position.setPpqPosition(ppq);
        position.setBpm(bpm);
        position.setTimeInSamples(sampleTime);
        position.setIsPlaying(playing);
        position.setTimeSignature(TimeSignature { numerator, denominator });
        const auto quarterBeatsPerBar = static_cast<double>(numerator) * 4.0 / denominator;
        position.setPpqPositionOfLastBarStart(std::floor(ppq / quarterBeatsPerBar) * quarterBeatsPerBar);
        return position;
    }
};

// A silent child with an explicit latency makes an incorrectly post-delay click
// observable: the count click must arrive at the host exactly `latency` samples
// after its PPQ boundary, just like all other Rack output.
class SilentLatencyProbe final : public juce::AudioPluginInstance {
public:
    explicit SilentLatencyProbe(int latency)
        : AudioPluginInstance(BusesProperties().withOutput("Output", juce::AudioChannelSet::stereo(), true))
    {
        setLatencySamples(latency);
    }

    const juce::String getName() const override { return "Count-in latency probe"; }
    void fillInPluginDescription(juce::PluginDescription& description) const override
    {
        description.name = getName();
        description.isInstrument = true;
        description.pluginFormatName = "CountInSync017Test";
    }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& audio, juce::MidiBuffer&) override { audio.clear(); }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    double getTailLengthSeconds() const override { return 0.0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return {}; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock&) override {}
    void setStateInformation(const void*, int) override {}
};

struct RackFixture {
    RackFixture()
    {
        processor.setPlayHead(&host);
        processor.setFollowHost(true);
        processor.setInputMonitoring(false);
        processor.prepareToPlay(sampleRate, 512);
        render(0.0, 0, false, 512); // Publish the blank Rack plan while Logic is stopped.
    }

    ~RackFixture()
    {
        processor.releaseResources();
        processor.setPlayHead(nullptr);
    }

    juce::AudioBuffer<float> render(double ppq, juce::int64 sampleTime, bool playing, int frames,
                                    juce::MidiBuffer midi = {}, double bpm = 120.0,
                                    int numerator = 4, int denominator = 4)
    {
        host.set(ppq, sampleTime, playing, bpm, numerator, denominator);
        juce::AudioBuffer<float> audio(2, frames);
        processor.processBlock(audio, midi);
        check(midi.isEmpty(), "Audio-only count-in leaked a generated MIDI message to Logic");
        return audio;
    }

    prism::PrismProcessor processor;
    FakeLogicPlayHead host;
};

std::vector<prism::Note> capturedNotes(const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* sequence = prism::sequence(document, document.channels.front().id);
    check(sequence != nullptr, "Active rack sequence missing");
    return sequence->notes;
}

void requireOneCapturedNoteAtZero(const prism::PrismProcessor& processor, int pitch,
                                  double expectedLength, const char* message)
{
    const auto notes = capturedNotes(processor);
    check(notes.size() == 1, message);
    check(notes.front().pitch == pitch, "Count-in captured the wrong MIDI note");
    check(near(notes.front().start, 0.0), "Count boundary did not map to pattern beat zero");
    check(near(notes.front().length, expectedLength), "Count-boundary MIDI length is incorrect");
}

void armFourQuarterBeatCount(RackFixture& fixture)
{
    fixture.processor.setRecordCountInBars(1); // This UI choice is four *quarter* beats, even under 4/8.
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(true);
    fixture.processor.setRecording(true);      // Equivalent to pressing REC while Logic is stopped.
}

void testOffsetStartClicksFollowHostPpqAndEarlyKeyCapturesAtPatternZero()
{
    RackFixture fixture;
    armFourQuarterBeatCount(fixture);

    // Press REC, then Logic Play starts in the middle of a host beat. There is
    // no click at .375; the first click must be host PPQ one, not count index zero.
    constexpr juce::int64 t0 = 1000;
    requireNoClick(fixture.render(0.375, t0, false, 512), "Stopped REC emitted a count-in click");
    requireNoClick(fixture.render(0.375, t0 + 512, true, 15000),
                   "Mid-beat Logic Play emitted a click before the next PPQ grid");

    const auto clickOne = fixture.render(1.0, t0 + 15512, true, 24000);
    const auto clickTwo = fixture.render(2.0, t0 + 39512, true, 24000);
    const auto clickThree = fixture.render(3.0, t0 + 63512, true, 24000);
    requireClick(clickOne, "Missing first count click at host PPQ one");
    requireClick(clickTwo, "Missing count click at host PPQ two");
    requireClick(clickThree, "Missing count click at host PPQ three");

    // PPQ four is the 4/4 barline. It must be the strong click even though it
    // is the fourth host click, rather than relying on a relative count index.
    const auto clickFourPrefix = fixture.render(4.0, t0 + 87512, true, 22800);
    requireClick(clickFourPrefix, "Missing count click at the 4/4 host downbeat");
    check(peakMagnitude(clickFourPrefix) > peakMagnitude(clickOne) * 1.08,
          "The 4/4 downbeat click was not accented from host PPQ phase");

    // A real key already held in the last 50 ms of count-in is the explicit
    // EarlyRecord regression: it must be clipped to pattern zero, not dropped.
    juce::MidiBuffer earlyOn;
    earlyOn.addEvent(juce::MidiMessage::noteOn(1, 61, 0.8f), 0);
    requireNoClick(fixture.render(4.95, t0 + 110312, true, 1199, earlyOn),
                   "A fifth click appeared before the PPQ-five capture boundary");
    check(fixture.processor.getRecordCountInRemainingBeats() > 0.0,
          "Count-in ended before its host PPQ-five boundary");
    requireNoClick(fixture.render(5.0 - 1.0 / 24000.0, t0 + 111511, true, 1),
                   "A click appeared in the final pre-downbeat audio frame");
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "Count-in did not finish exactly after the final pre-downbeat frame");

    // A block at PPQ five is recording time, not a delayed extra count beat.
    requireNoClick(fixture.render(5.0, t0 + 111512, true, 12000),
                   "A click remained at the exact capture downbeat");
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "Four count clicks after host PPQ one did not end exactly at PPQ five");
    juce::MidiBuffer release;
    release.addEvent(juce::MidiMessage::noteOff(1, 61), 0);
    fixture.render(5.5, t0 + 123512, true, 512, release);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNoteAtZero(fixture.processor, 61, 0.5,
                                 "EarlyRecord key was not captured at pattern start without an extra beat delay");
}

void testStopRestartChoosesNewHostGridInsteadOfKeepingOldPhase()
{
    RackFixture fixture;
    armFourQuarterBeatCount(fixture);
    constexpr juce::int64 t0 = 70000;
    fixture.render(0.375, t0, false, 512);
    requireNoClick(fixture.render(0.375, t0 + 512, true, 1000),
                   "Initial mid-beat callback emitted a premature click");

    // Stop before the first grid, then restart Logic later in the project. A
    // restarted count has to be based on the new PPQ 9.375 position, so its
    // first click is PPQ ten; it may not retain the abandoned 0.375 lead.
    fixture.render(0.375 + 1000.0 / 24000.0, t0 + 1512, false, 128);
    requireNoClick(fixture.render(9.375, t0 + 1640, true, 15000),
                   "Restarted mid-beat count emitted before its new PPQ grid");
    requireClick(fixture.render(10.0, t0 + 16640, true, 24000),
                 "Restarted count missed its host PPQ-ten click");
    requireClick(fixture.render(11.0, t0 + 40640, true, 24000),
                 "Restarted count missed host PPQ eleven");
}

void testTempoAndBufferChangesStillEndAtFirstHostBeatPlusFour()
{
    RackFixture fixture;
    armFourQuarterBeatCount(fixture);

    // Each callback uses a different exact whole-beat size. PPQ and sample
    // time remain continuous, proving that neither buffer size nor tempo may
    // turn the fractional lead into a callback-relative count.
    constexpr juce::int64 t0 = 300000;
    fixture.render(10.375, t0, false, 512);
    requireNoClick(fixture.render(10.375, t0 + 512, true, 15000, {}, 120.0),
                   "Tempo-change fixture clicked before first host grid");
    requireClick(fixture.render(11.0, t0 + 15512, true, 28800, {}, 100.0),
                 "Missing PPQ-eleven click after tempo change");
    requireClick(fixture.render(12.0, t0 + 44312, true, 36000, {}, 80.0),
                 "Missing PPQ-twelve click after variable buffer/tempo change");
    requireClick(fixture.render(13.0, t0 + 80312, true, 24000, {}, 120.0),
                 "Missing PPQ-thirteen click after second tempo change");
    requireClick(fixture.render(14.0, t0 + 104312, true, 28800, {}, 100.0),
                 "Missing PPQ-fourteen click after third tempo change");

    juce::MidiBuffer atTarget;
    atTarget.addEvent(juce::MidiMessage::noteOn(1, 67, 0.75f), 0);
    requireNoClick(fixture.render(15.0, t0 + 133112, true, 14400, atTarget, 100.0),
                   "A fifth click delayed capture beyond first host beat plus four");
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "Tempo/buffer changes moved the PPQ-fifteen capture boundary");
    juce::MidiBuffer release;
    release.addEvent(juce::MidiMessage::noteOff(1, 67), 0);
    fixture.render(15.5, t0 + 147512, true, 512, release, 100.0);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNoteAtZero(fixture.processor, 67, 0.5,
                                 "Exact PPQ target after tempo changes did not record at pattern zero");
}

void testHostMetreControlsAccentButFourEightKeepsFourQuarterBeatCount()
{
    // In 3/4, PPQs 6 and 9 are barlines. Start at PPQ 5.375 to prove accents
    // follow host bars, not an offset-relative click counter.
    RackFixture threeFour;
    armFourQuarterBeatCount(threeFour);
    constexpr juce::int64 t0 = 500000;
    threeFour.render(5.375, t0, false, 512, {}, 120.0, 3, 4);
    requireNoClick(threeFour.render(5.375, t0 + 512, true, 15000, {}, 120.0, 3, 4),
                   "3/4 start clicked before host PPQ six");
    const auto clickSix = threeFour.render(6.0, t0 + 15512, true, 24000, {}, 120.0, 3, 4);
    const auto clickSeven = threeFour.render(7.0, t0 + 39512, true, 24000, {}, 120.0, 3, 4);
    const auto clickEight = threeFour.render(8.0, t0 + 63512, true, 24000, {}, 120.0, 3, 4);
    const auto clickNine = threeFour.render(9.0, t0 + 87512, true, 24000, {}, 120.0, 3, 4);
    requireClick(clickSix, "Missing 3/4 downbeat click at PPQ six");
    requireClick(clickSeven, "Missing 3/4 weak click at PPQ seven");
    requireClick(clickEight, "Missing 3/4 weak click at PPQ eight");
    requireClick(clickNine, "Missing 3/4 downbeat click at PPQ nine");
    check(peakMagnitude(clickSix) > peakMagnitude(clickSeven) * 1.08,
          "Host 3/4 downbeat was not accented");
    check(peakMagnitude(clickNine) > peakMagnitude(clickEight) * 1.08,
          "Second host 3/4 downbeat was not accented");

    // 4/8 is two host quarter beats per bar, but this count-in UI setting is
    // still four quarter beats: clicks 1, 2, 3, 4 and capture at 5, never an
    // implicit one-bar/two-quarter-beat reinterpretation.
    RackFixture fourEight;
    armFourQuarterBeatCount(fourEight);
    constexpr juce::int64 u0 = 700000;
    fourEight.render(0.0, u0, false, 512, {}, 120.0, 4, 8);
    const auto clickOne = fourEight.render(0.0, u0 + 512, true, 24000, {}, 120.0, 4, 8);
    const auto clickTwo = fourEight.render(1.0, u0 + 24512, true, 24000, {}, 120.0, 4, 8);
    const auto clickThree = fourEight.render(2.0, u0 + 48512, true, 24000, {}, 120.0, 4, 8);
    const auto clickFour = fourEight.render(3.0, u0 + 72512, true, 24000, {}, 120.0, 4, 8);
    requireClick(clickOne, "4/8 missed first quarter-note click");
    requireClick(clickTwo, "4/8 missed second quarter-note click");
    requireClick(clickThree, "4/8 silently shortened the count to one 4/8 bar");
    requireClick(clickFour, "4/8 silently shortened the count to one 4/8 bar");
    check(peakMagnitude(clickOne) > peakMagnitude(clickTwo) * 1.08,
          "4/8 did not accent its host two-quarter-beat barline");
    check(peakMagnitude(clickThree) > peakMagnitude(clickFour) * 1.08,
          "4/8 did not accent its next host barline");
    requireNoClick(fourEight.render(4.0, u0 + 96512, true, 512, {}, 120.0, 4, 8),
                   "4/8 count duration became an extra hidden beat");
    check(near(fourEight.processor.getRecordCountInRemainingBeats(), 0.0),
          "4/8 four-quarter-beat count did not finish at PPQ four");
}

void testAudibleClickSharesReportedRackLatency()
{
    RackFixture fixture;
    constexpr int childLatency = 257;
    prism::ProcessorTestAccess::installLatencyProbe(
        fixture.processor, std::make_shared<SilentLatencyProbe>(childLatency));

    // Promote the new render plan and initialise its delay line before REC.
    fixture.render(0.0, 900000, false, 512);
    check(fixture.processor.getLatencySamples() == childLatency,
          "Latency fixture did not publish the hosted child's reported latency");
    armFourQuarterBeatCount(fixture);
    fixture.render(0.0, 900512, false, 512);

    const auto click = fixture.render(0.0, 901024, true, childLatency + 512);
    const int onset = firstAudibleFrame(click);
    check(onset >= childLatency && onset < childLatency + 64,
          "Count click bypassed the Rack delay although the plug-in reported latency to Logic");
}

} // namespace

int main()
{
    try {
        juce::ScopedJuceInitialiser_GUI initialiseJuce;
        testOffsetStartClicksFollowHostPpqAndEarlyKeyCapturesAtPatternZero();
        testStopRestartChoosesNewHostGridInsteadOfKeepingOldPhase();
        testTempoAndBufferChangesStillEndAtFirstHostBeatPlusFour();
        testHostMetreControlsAccentButFourEightKeepsFourQuarterBeatCount();
        testAudibleClickSharesReportedRackLatency();
        std::cout << "CountInSync017Tests: PPQ phase, restart, tempo/buffer, 3/4+4/8 metre, early capture, and latency-aligned clicks passed\n";
        return EXIT_SUCCESS;
    } catch (const std::exception& error) {
        std::cerr << "CountInSync017Tests FAILED: " << error.what() << '\n';
        return EXIT_FAILURE;
    }
}
