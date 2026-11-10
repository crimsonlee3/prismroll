#include "PluginProcessor.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace prism {
// Matches PrismProcessor's narrow friend declaration. Draining here is deliberate:
// the audio callback only queues captured notes and must not mutate the document.
struct ProcessorTestAccess {
    static void drain(PrismProcessor& processor) { processor.timerCallback(); }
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

std::int64_t samplesAt(double ppq, double bpm)
{
    return static_cast<std::int64_t>(std::llround(ppq * 60.0 * sampleRate / bpm));
}

double bufferEnergy(const juce::AudioBuffer<float>& audio)
{
    double result = 0.0;

    for (int channel = 0; channel < std::min(2, audio.getNumChannels()); ++channel)
        for (int frame = 0; frame < audio.getNumSamples(); ++frame)
            result += std::abs(audio.getSample(channel, frame));

    return result;
}

int firstAudibleFrame(const juce::AudioBuffer<float>& audio, float threshold = 1.0e-5f)
{
    for (int frame = 0; frame < audio.getNumSamples(); ++frame)
        for (int channel = 0; channel < std::min(2, audio.getNumChannels()); ++channel)
            if (std::abs(audio.getSample(channel, frame)) > threshold)
                return frame;

    return -1;
}

bool hasClickAmplitudeInBand(const juce::AudioBuffer<float>& audio, int channel)
{
    for (int frame = 0; frame < audio.getNumSamples(); ++frame) {
        const auto magnitude = std::abs(audio.getSample(channel, frame));
        if (magnitude >= 0.01f && magnitude <= 0.1f)
            return true;
    }

    return false;
}

void requireAudiblePulseAtBlockStart(const juce::AudioBuffer<float>& audio, const char* message)
{
    check(audio.getNumChannels() >= 2, "Pre-count fixture requires the main stereo output");
    // Presence is intentionally broad: a Rack click must put a non-zero stereo
    // signal in the practical 0.01--0.1 range, but this test never couples to
    // its oscillator frequency, envelope shape, or exact peak sample.
    check(hasClickAmplitudeInBand(audio, 0) && hasClickAmplitudeInBand(audio, 1), message);
    const auto onset = firstAudibleFrame(audio);
    check(onset >= 0 && onset < 64, "Pre-count click was not emitted at the host beat boundary");
}

void requireSilent(const juce::AudioBuffer<float>& audio, const char* message)
{
    check(firstAudibleFrame(audio) < 0 && bufferEnergy(audio) < 1.0e-5, message);
}

class FakeLogicPlayHead final : public juce::AudioPlayHead {
public:
    double ppq = 0.0;
    double bpm = 120.0;
    juce::int64 sampleTime = 0;
    bool playing = false;
    bool looping = false;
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
        position.setIsLooping(looping);
        if (looping) position.setLoopPoints(LoopPoints { 0.0, 16.0 });
        position.setTimeSignature(TimeSignature { numerator, denominator });

        const auto quarterBeatsPerBar = static_cast<double>(numerator) * 4.0 / static_cast<double>(denominator);
        position.setPpqPositionOfLastBarStart(std::floor(ppq / quarterBeatsPerBar) * quarterBeatsPerBar);
        return position;
    }
};

struct RackFixture {
    RackFixture()
    {
        processor.setPlayHead(&host);
        processor.setFollowHost(true);
        processor.setInputMonitoring(false); // Recording must not depend on monitoring or live audio.
        processor.prepareToPlay(sampleRate, 512);

        // Adopt the initial render plan while Logic is stopped. This is intentionally
        // before REC is armed, just like inserting the Rack on a stopped track.
        render(0.0, 0, false, 512);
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

        // Rack format must never manufacture MIDI for a click. The host callback
        // clears ordinary input MIDI too, so all click-only calls arrive and leave empty.
        if (midi.isEmpty())
            return audio;
        throw std::runtime_error("Rack processBlock unexpectedly returned MIDI");
    }

    prism::PrismProcessor processor;
    FakeLogicPlayHead host;
};

std::vector<prism::Note> capturedNotes(const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* result = prism::sequence(document, document.channels.front().id);
    check(result != nullptr, "Sampler sequence missing");
    return result->notes;
}

void requireOneCapturedNote(const prism::PrismProcessor& processor, int pitch,
                            double start, double length, const char* context)
{
    const auto notes = capturedNotes(processor);
    check(notes.size() == 1, context);
    check(notes.front().pitch == pitch, "Recorded note has the wrong pitch");
    check(near(notes.front().start, start), "Recorded note has the wrong pattern-relative start");
    check(near(notes.front().length, length), "Recorded note has the wrong duration");
}

void assertSixteenBeatPattern(const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* pattern = prism::activePattern(document);
    check(pattern != nullptr && near(pattern->length, 16.0),
          "Pre-count regression tests must use a four-bar, 16-quarter-beat pattern");
}

void testStoppedThenLogicPlayClicksAndRecords()
{
    RackFixture fixture;
    assertSixteenBeatPattern(fixture.processor);
    check(capturedNotes(fixture.processor).empty(), "Click test must begin with the original blank pattern");

    fixture.processor.setRecordCountInBars(1); // Four quarter beats in 4/4.

    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(true);
    fixture.processor.setRecording(true);      // User presses REC while Logic is stopped.

    // A whole host-beat-sized stopped callback must not consume any of the four
    // count-in beats. Logic can call the plug-in while stopped before Play.
    const auto stopped = fixture.render(0.0, 0, false, 24000);
    requireSilent(stopped, "REC while Logic is stopped emitted a click or started playback");
    check(capturedNotes(fixture.processor).empty(), "REC while stopped captured a note");

    // Logic starts at PPQ zero. One whole beat per callback makes every click and
    // the exposed playhead observable without any 4-beat pattern modulo aliasing.
    for (int beat = 0; beat < 4; ++beat) {
        const auto audio = fixture.render(static_cast<double>(beat), samplesAt(beat, 120.0), true, 24000);
        requireAudiblePulseAtBlockStart(audio, "Missing audible stereo count-in click");
        check(near(fixture.processor.getPlayheadBeat(), 0.0),
              "Pattern playhead advanced during count-in instead of remaining at pattern beat zero");
        const auto expectedRemaining = static_cast<double>(3 - beat);
        check(near(fixture.processor.getRecordCountInRemainingBeats(), expectedRemaining),
              "Count-in remaining-beat reporting is not one quarter beat per click");
        prism::ProcessorTestAccess::drain(fixture.processor);
        check(capturedNotes(fixture.processor).empty(), "An internally-generated click was recorded as MIDI");
    }

    juce::MidiBuffer noteOn;
    noteOn.addEvent(juce::MidiMessage::noteOn(1, 64, 0.8f), 0);
    const auto atRecordStart = fixture.render(4.0, samplesAt(4.0, 120.0), true, 12000, noteOn);
    requireSilent(atRecordStart, "A fifth click or blank-pattern sound appeared at the record boundary");
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0), "Count-in did not finish at PPQ four");

    juce::MidiBuffer noteOff;
    noteOff.addEvent(juce::MidiMessage::noteOff(1, 64), 0);
    fixture.render(4.5, samplesAt(4.5, 120.0), true, 512, noteOff);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNote(fixture.processor, 64, 0.0, 0.5,
                           "Physical MIDI with monitoring off was not captured exactly once after count-in");

    // End the take, stop Logic, and play the pattern from PPQ zero. A count-in
    // origin must never leak into normal scheduling as a later-bar silent gap.
    fixture.processor.setRecording(false);
    const auto seekPlayback = fixture.render(0.0, 0, true, 512);
    check(bufferEnergy(seekPlayback) > 1.0e-4,
          "Seeking Logic to bar one without stopping retained the count-in offset");
    fixture.render(4.5, samplesAt(4.5, 120.0), false, 512);
    const auto playback = fixture.render(0.0, 0, true, 512);
    check(bufferEnergy(playback) > 1.0e-4,
          "Recorded note did not play at pattern beat zero after Logic stopped and restarted");
}

void testExistingPatternIsGatedWithoutClick()
{
    RackFixture fixture;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.edit([](prism::Document& document) {
        auto* sequence = prism::sequence(document, document.channels.front().id);
        prism::Note note;
        note.id = document.nextId++;
        note.pitch = 60;
        note.start = 0.0;
        note.length = 0.5;
        sequence->notes.push_back(note);
    });
    assertSixteenBeatPattern(fixture.processor);

    // First stopped callback also adopts the edited snapshot before REC is armed.
    fixture.render(0.0, 0, false, 512);
    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 512);

    for (int beat = 0; beat < 4; ++beat) {
        const auto audio = fixture.render(static_cast<double>(beat), samplesAt(beat, 120.0), true, 24000);
        requireSilent(audio, "Existing pattern note played during a click-disabled count-in");
        check(near(fixture.processor.getPlayheadBeat(), 0.0),
              "Click-disabled count-in advanced the musical playhead");
    }

    const auto atRecordStart = fixture.render(4.0, samplesAt(4.0, 120.0), true, 512);
    check(bufferEnergy(atRecordStart) > 1.0e-4,
          "Pre-existing pattern note did not schedule at pattern beat zero after count-in");
}

void testNonzeroHostStartAndPrecountHeldKey()
{
    RackFixture fixture;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.setRecording(true);
    fixture.render(32.0, samplesAt(32.0, 120.0), false, 512);

    for (int offset = 0; offset < 3; ++offset)
        requireSilent(fixture.render(32.0 + offset, samplesAt(32.0 + offset, 120.0), true, 24000),
                      "Unexpected sound before nonzero-host count-in finished");

    // This physical key is held from pre-count into recording. It was never a
    // captured note-on and must not become a phantom capture when released later.
    juce::MidiBuffer heldBeforeBoundary;
    heldBeforeBoundary.addEvent(juce::MidiMessage::noteOn(1, 71, 0.7f), 0);
    requireSilent(fixture.render(35.0, samplesAt(35.0, 120.0), true, 24000, heldBeforeBoundary),
                  "Pre-count key unexpectedly sounded with monitoring disabled");

    juce::MidiBuffer wantedOn;
    wantedOn.addEvent(juce::MidiMessage::noteOn(1, 64, 0.8f), 0);
    fixture.render(36.0, samplesAt(36.0, 120.0), true, 12000, wantedOn);

    juce::MidiBuffer releases;
    releases.addEvent(juce::MidiMessage::noteOff(1, 64), 0);
    releases.addEvent(juce::MidiMessage::noteOff(1, 71), 0);
    fixture.render(36.5, samplesAt(36.5, 120.0), true, 512, releases);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 64, 0.0, 0.5,
                           "PPQ 32 count-in did not map PPQ 36 MIDI to pattern beat zero, or captured a held phantom");
}

void testVariableBlockExactGateAt120Bpm()
{
    RackFixture fixture;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 512);

    // Consume three beats, then make a deliberately irregular block end exactly
    // 100 samples before the fourth count-in beat at 48 kHz / 120 BPM.
    for (int beat = 0; beat < 3; ++beat)
        fixture.render(static_cast<double>(beat), samplesAt(beat, 120.0), true, 24000);

    fixture.render(3.0, samplesAt(3.0, 120.0), true, 23900);
    constexpr int framesToDeadline = 100;
    const double blockPpq = 4.0 - static_cast<double>(framesToDeadline) / 24000.0;

    juce::MidiBuffer crossing;
    crossing.addEvent(juce::MidiMessage::noteOn(1, 55, 0.4f), framesToDeadline - 1);
    crossing.addEvent(juce::MidiMessage::noteOff(1, 55), framesToDeadline - 1);
    crossing.addEvent(juce::MidiMessage::noteOn(1, 64, 0.8f), framesToDeadline);
    fixture.render(blockPpq, samplesAt(blockPpq, 120.0), true, 300, crossing);
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "Variable buffer did not finish count-in exactly at its final-sample gate");

    // Keep sample time continuous before sending the release exactly half a beat later.
    fixture.render(4.0 + 200.0 / 24000.0, 96200, true, 11800);
    juce::MidiBuffer release;
    release.addEvent(juce::MidiMessage::noteOff(1, 64), 0);
    fixture.render(4.5, samplesAt(4.5, 120.0), true, 512, release);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 64, 0.0, 0.5,
                           "Variable-buffer final gate captured pre-boundary MIDI or offset the boundary note");
}

void testBpm100CeilGate()
{
    constexpr double bpm = 100.0;
    constexpr int framesPerBeat = 28800;
    constexpr int framesToDeadline = 17;

    RackFixture fixture;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 512, {}, bpm);

    for (int beat = 0; beat < 3; ++beat)
        fixture.render(static_cast<double>(beat), samplesAt(beat, bpm), true, framesPerBeat, {}, bpm);

    fixture.render(3.0, samplesAt(3.0, bpm), true, framesPerBeat - framesToDeadline, {}, bpm);
    const double blockPpq = 4.0 - static_cast<double>(framesToDeadline) / framesPerBeat;

    juce::MidiBuffer crossing;
    crossing.addEvent(juce::MidiMessage::noteOn(1, 54, 0.4f), framesToDeadline - 1);
    crossing.addEvent(juce::MidiMessage::noteOff(1, 54), framesToDeadline - 1);
    crossing.addEvent(juce::MidiMessage::noteOn(1, 65, 0.8f), framesToDeadline);
    fixture.render(blockPpq, samplesAt(blockPpq, bpm), true, 31, crossing, bpm);
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "BPM 100 count-in did not use ceil-to-sample gating at its deadline");

    const auto afterCrossingPpq = blockPpq + 31.0 / framesPerBeat;
    fixture.render(afterCrossingPpq, samplesAt(afterCrossingPpq, bpm), true,
                   samplesAt(4.5, bpm) - samplesAt(afterCrossingPpq, bpm), {}, bpm);
    juce::MidiBuffer release;
    release.addEvent(juce::MidiMessage::noteOff(1, 65), 0);
    fixture.render(4.5, samplesAt(4.5, bpm), true, 512, release, bpm);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 65, 0.0, 0.5,
                           "BPM 100 ceil gate captured pre-boundary MIDI or lost the boundary note");
}

void testCancelAndRearmDoNotCreatePhantom()
{
    RackFixture fixture;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 512);

    juce::MidiBuffer held;
    held.addEvent(juce::MidiMessage::noteOn(1, 73, 0.8f), 0);
    fixture.render(0.0, 0, true, 24000, held);

    // User cancels REC during the count, stops Logic, then arms again for a new
    // take. The old held key has no valid note-on in the new take.
    fixture.processor.setRecording(false);
    fixture.render(1.0, samplesAt(1.0, 120.0), false, 512);
    prism::ProcessorTestAccess::drain(fixture.processor);
    check(capturedNotes(fixture.processor).empty(), "Cancelling count-in recorded a pre-count note");

    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 512);
    for (int beat = 0; beat < 4; ++beat)
        fixture.render(static_cast<double>(beat), samplesAt(beat, 120.0), true, 24000);

    juce::MidiBuffer wantedOn;
    wantedOn.addEvent(juce::MidiMessage::noteOn(1, 67, 0.8f), 0);
    fixture.render(4.0, samplesAt(4.0, 120.0), true, 12000, wantedOn);
    juce::MidiBuffer releases;
    releases.addEvent(juce::MidiMessage::noteOff(1, 67), 0);
    releases.addEvent(juce::MidiMessage::noteOff(1, 73), 0);
    fixture.render(4.5, samplesAt(4.5, 120.0), true, 512, releases);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 67, 0.0, 0.5,
                           "Cancel/rearm carried a pre-count held key into the next take");
}

void testHostThreeFourMetadata()
{
    RackFixture fixture;
    fixture.render(9.0, samplesAt(9.0, 120.0), false, 512, {}, 120.0, 3, 4);
    check(fixture.processor.getBeatsPerBar() == 3,
          "Processor did not expose the host 3/4 time-signature metadata as three quarter beats per bar");
}

void testDeclaredCycleKeepsRelativeClock()
{
    RackFixture fixture;
    fixture.host.looping = true;
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(false);
    fixture.processor.setRecording(true);
    for (int beat = 0; beat < 16; ++beat)
        fixture.render(beat, samplesAt(beat, 120.0), true, 24000);
    juce::MidiBuffer on;
    on.addEvent(juce::MidiMessage::noteOn(1, 67, 0.8f), 0);
    fixture.render(0.0, 0, true, 24000, on);
    juce::MidiBuffer off;
    off.addEvent(juce::MidiMessage::noteOff(1, 67), 0);
    fixture.render(1.0, samplesAt(1.0, 120.0), true, 512, off);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNote(fixture.processor, 67, 12.0, 1.0,
                          "Declared Logic cycle wrap restarted the count-in clock or offset the captured note");
}

} // namespace

// 0.1.14 default: with Logic running, the count-in only delays capture; PrismRoll stays on Logic's bars, so a
// note played on Logic's bar 2 downbeat after a one-bar count-in is stored at pattern beat 4 (bar 2), where
// Logic's playlist actually is. (The legacy FL-style count-in stored it at beat 0, one bar early in Logic.)
void testCountInFollowsLogicBars()
{
    RackFixture fixture;
    assertSixteenBeatPattern(fixture.processor);
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(true);
    fixture.processor.setRecordCountInClickEnabled(true);
    fixture.processor.setRecording(true);
    fixture.render(0.0, 0, false, 24000);

    for (int beat = 0; beat < 4; ++beat) {
        const auto audio = fixture.render(static_cast<double>(beat), samplesAt(beat, 120.0), true, 24000);
        requireAudiblePulseAtBlockStart(audio, "Missing count-in click in Logic-locked mode");
        check(near(fixture.processor.getRecordCountInRemainingBeats(), static_cast<double>(3 - beat)),
              "Logic-locked count-in remaining beats are wrong");
        prism::ProcessorTestAccess::drain(fixture.processor);
        check(capturedNotes(fixture.processor).empty(), "Logic-locked count-in captured a note too early");
    }

    juce::MidiBuffer noteOn;
    noteOn.addEvent(juce::MidiMessage::noteOn(1, 64, 0.8f), 0);
    fixture.render(4.0, samplesAt(4.0, 120.0), true, 12000, noteOn);
    juce::MidiBuffer noteOff;
    noteOff.addEvent(juce::MidiMessage::noteOff(1, 64), 0);
    fixture.render(4.5, samplesAt(4.5, 120.0), true, 512, noteOff);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNote(fixture.processor, 64, 4.0, 0.5,
                           "Logic-locked count-in did not store the note at Logic's bar 2 (pattern beat 4)");
}

// 0.1.15: Logic stopped -> PrismRoll clicks the count-in itself, then starts Logic (MMC Play). Recording begins
// the moment Logic plays, on Logic's bar 1, with no second count-in.
void testPrismRollCountsInThenStartsLogic()
{
    RackFixture fixture;
    assertSixteenBeatPattern(fixture.processor);
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(true);
    fixture.processor.setRecordCountInClickEnabled(true);
    fixture.processor.startHostWithCountIn(true);
    check(fixture.processor.isRecording(), "REC with Logic stopped did not arm recording");

    for (int beat = 0; beat < 4; ++beat) {
        const auto audio = fixture.render(0.0, 0, false, 24000);   // Logic still stopped: one beat at 120 BPM
        requireAudiblePulseAtBlockStart(audio, "Missing PrismRoll pre-roll click while Logic is stopped");
        check(fixture.processor.isHostPreRollActive() == (beat < 3), "Pre-roll did not end after exactly one bar");
    }

    juce::MidiBuffer noteOn;
    noteOn.addEvent(juce::MidiMessage::noteOn(1, 60, 0.8f), 0);
    fixture.render(0.0, 0, true, 12000, noteOn);                     // Logic starts (MMC) on its bar 1
    juce::MidiBuffer noteOff;
    noteOff.addEvent(juce::MidiMessage::noteOff(1, 60), 0);
    fixture.render(0.5, samplesAt(0.5, 120.0), true, 512, noteOff);
    prism::ProcessorTestAccess::drain(fixture.processor);
    requireOneCapturedNote(fixture.processor, 60, 0.0, 0.5,
                           "After PrismRoll's own count-in, recording must start with Logic at bar 1");
}

int main()
{
    try {
        juce::ScopedJuceInitialiser_GUI initialiseJuce;
        testStoppedThenLogicPlayClicksAndRecords();
        testCountInFollowsLogicBars();
        testPrismRollCountsInThenStartsLogic();
        testExistingPatternIsGatedWithoutClick();
        testNonzeroHostStartAndPrecountHeldKey();
        testVariableBlockExactGateAt120Bpm();
        testBpm100CeilGate();
        testCancelAndRearmDoNotCreatePhantom();
        testHostThreeFourMetadata();
        testDeclaredCycleKeepsRelativeClock();
        std::cout << "PreCountTests: stopped REC, 16-beat count-in clicks/gating, nonzero PPQ, exact sample gates, BPM 100, rearm, and 3/4 metadata passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "PreCountTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
