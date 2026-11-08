#include "PluginProcessor.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace prism {
// This is intentionally a separate test-only access shim from AudioRoutingTests.
// The production class has a narrow friend declaration for this exact type.
struct ProcessorTestAccess {
    static void drain(PrismProcessor& processor) { processor.timerCallback(); }
    static void install(PrismProcessor& processor, int row, std::shared_ptr<juce::AudioPluginInstance> child)
    {
        processor.edit([&](Document& document) {
            processor.instruments[static_cast<std::size_t>(row)] = child;
            document.channels[static_cast<std::size_t>(row)].destination = Destination::hosted;
        }, false);
    }
};
} // namespace prism

namespace {

constexpr double sampleRate = 48000.0;
constexpr double bpm = 120.0;
constexpr double framesPerBeat = sampleRate * 60.0 / bpm; // 24000 at this fixture tempo.
constexpr double epsilon = 1.0e-8;
constexpr int chordPitches[] = { 57, 64, 69 }; // A3-E4-A4

void check(bool condition, const char* message)
{
    if (!condition)
        throw std::runtime_error(message);
}

bool near(double left, double right, double tolerance = epsilon)
{
    return std::abs(left - right) <= tolerance;
}

std::int64_t framesAt(double ppq)
{
    return static_cast<std::int64_t>(std::llround(ppq * framesPerBeat));
}

bool isChordPitch(int pitch)
{
    return std::find(std::begin(chordPitches), std::end(chordPitches), pitch) != std::end(chordPitches);
}

enum class ObservedKind { noteOn, noteOff, allSoundOff };

struct MidiObservation {
    ObservedKind kind = ObservedKind::noteOn;
    int pitch = -1;
    int channel = 0;
    std::int64_t renderFrame = 0; // Monotonic test-render time, never the host's ambiguous sample clock.
    std::size_t ordinal = 0;
};

struct AudioObservation {
    std::int64_t renderFrame = 0;
    int frames = 0;
    double energy = 0.0;
};

// The probe has a deliberately quiet but non-zero held-note waveform. It makes
// a missed onset visible as an actually silent child block, rather than merely
// counting MIDI messages that a real synth might choose to ignore.
class QuietProbeInstrument final : public juce::AudioPluginInstance {
public:
    QuietProbeInstrument()
        : AudioPluginInstance(BusesProperties().withOutput("Output", juce::AudioChannelSet::stereo(), true))
    {
    }

    const juce::String getName() const override { return "Loop timing probe instrument"; }

    void fillInPluginDescription(juce::PluginDescription& description) const override
    {
        description.name = getName();
        description.isInstrument = true;
        description.pluginFormatName = "LoopTimingTest";
    }

    void prepareToPlay(double, int) override {}
    void releaseResources() override {}

    void setRenderFrame(std::int64_t frame) noexcept { renderFrameForNextBlock = frame; }

    void clearObservations()
    {
        midi.clear();
        audio.clear();
        ordinal = 0;
    }

    bool isHeld(int midiChannelZeroBased, int pitch) const
    {
        return held[static_cast<std::size_t>(std::clamp(midiChannelZeroBased, 0, 15))]
                   [static_cast<std::size_t>(std::clamp(pitch, 0, 127))];
    }

    void processBlock(juce::AudioBuffer<float>& buffer, juce::MidiBuffer& input) override
    {
        for (const auto metadata : input) {
            const auto message = metadata.getMessage();
            const int channel = std::clamp(message.getChannel() - 1, 0, 15);
            const std::int64_t eventFrame = renderFrameForNextBlock + metadata.samplePosition;

            if (message.isAllSoundOff()) {
                held[static_cast<std::size_t>(channel)].fill(false);
                midi.push_back({ ObservedKind::allSoundOff, -1, channel, eventFrame, ordinal++ });
            } else if (message.isAllNotesOff()) {
                held[static_cast<std::size_t>(channel)].fill(false);
            } else if (message.isNoteOn()) {
                held[static_cast<std::size_t>(channel)][static_cast<std::size_t>(message.getNoteNumber())] = true;
                midi.push_back({ ObservedKind::noteOn, message.getNoteNumber(), channel, eventFrame, ordinal++ });
            } else if (message.isNoteOff()) {
                held[static_cast<std::size_t>(channel)][static_cast<std::size_t>(message.getNoteNumber())] = false;
                midi.push_back({ ObservedKind::noteOff, message.getNoteNumber(), channel, eventFrame, ordinal++ });
            }
        }

        buffer.clear();
        bool anyHeld = false;
        for (const auto& byChannel : held)
            anyHeld = anyHeld || std::any_of(byChannel.begin(), byChannel.end(), [](bool value) { return value; });

        double blockEnergy = 0.0;
        if (anyHeld) {
            for (int sample = 0; sample < buffer.getNumSamples(); ++sample) {
                // Keep a tiny DC term so the first sample after an onset cannot
                // accidentally look like a zero block at a sine zero-crossing.
                const float wave = 0.0015f + 0.0020f * std::sin(phase);
                phase += 0.017f;
                if (phase > juce::MathConstants<float>::twoPi)
                    phase -= juce::MathConstants<float>::twoPi;
                for (int channel = 0; channel < buffer.getNumChannels(); ++channel)
                    buffer.setSample(channel, sample, wave);
                blockEnergy += std::abs(wave);
            }
        }
        audio.push_back({ renderFrameForNextBlock, buffer.getNumSamples(), blockEnergy });
    }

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

    std::array<std::array<bool, 128>, 16> held {};
    std::vector<MidiObservation> midi;
    std::vector<AudioObservation> audio;

private:
    std::int64_t renderFrameForNextBlock = 0;
    std::size_t ordinal = 0;
    float phase = 0.0f;
};

// Logic configurations seen in the field differ: some retain a monotonic audio
// render sample count while PPQ wraps, and others report the timeline sample
// count again at the loop start. Tests exercise both without conflating either
// with the monotonic frame counter used for their own assertions.
class FakeLogicHost final : public juce::AudioPlayHead {
public:
    enum class SampleClock { monotonicRenderClock, timelineJump };

    double ppq = 0.0;
    double currentBpm = bpm;
    std::int64_t sampleTime = 0;
    bool playing = false;
    bool positionAvailable = true;
    bool looping = false;
    double loopStart = 0.0;
    double loopEnd = 8.0;

    void setBlock(double newPpq, std::int64_t newSampleTime, bool isPlaying)
    {
        ppq = newPpq;
        sampleTime = newSampleTime;
        playing = isPlaying;
    }

    juce::Optional<PositionInfo> getPosition() const override
    {
        if (!positionAvailable)
            return {};
        PositionInfo position;
        position.setPpqPosition(ppq);
        position.setTimeInSamples(sampleTime);
        position.setBpm(currentBpm);
        position.setIsPlaying(playing);
        position.setIsLooping(looping);
        position.setTimeSignature(TimeSignature { 4, 4 });
        position.setPpqPositionOfLastBarStart(std::floor(ppq / 4.0) * 4.0);
        if (looping)
            position.setLoopPoints(LoopPoints { loopStart, loopEnd });
        return position;
    }
};

struct PhraseShape {
    double length = 0.0;
    std::vector<prism::Note> notes;
};

PhraseShape phraseShape(const prism::Document& document)
{
    const auto* pattern = prism::activePattern(document);
    check(pattern != nullptr && !document.channels.empty(), "Loop timing fixture lost the active pattern");
    const auto* sequence = prism::sequence(document, document.channels.front().id);
    check(sequence != nullptr, "Loop timing fixture lost its channel sequence");
    return { pattern->length, sequence->notes };
}

void requirePhraseUnchanged(const PhraseShape& expected, const prism::Document& document, const char* context)
{
    const auto actual = phraseShape(document);
    check(near(actual.length, expected.length), context);
    check(actual.notes.size() == expected.notes.size(), context);
    for (std::size_t index = 0; index < expected.notes.size(); ++index) {
        const auto& left = expected.notes[index];
        const auto& right = actual.notes[index];
        check(left.id == right.id && left.pitch == right.pitch && left.color == right.color
                  && near(left.start, right.start) && near(left.length, right.length)
                  && near(left.velocity, right.velocity),
              context);
    }
}

void installSixteenBeatPhrase(prism::PrismProcessor& processor)
{
    processor.edit([](prism::Document& document) {
        auto* pattern = prism::activePattern(document);
        auto* sequence = prism::sequence(document, document.channels.front().id);
        check(pattern != nullptr && sequence != nullptr, "Cannot author loop timing phrase");
        pattern->length = 16.0;
        sequence->notes.clear();

        // The first A-E-A must be preserved exactly: an 8-beat host cycle is
        // shorter than the document, not permission to truncate its document.
        for (const int pitch : chordPitches) {
            prism::Note note;
            note.id = document.nextId++;
            note.pitch = pitch;
            note.start = 0.0;
            note.length = 3.8;
            note.velocity = 0.62f;
            sequence->notes.push_back(note);
        }

        // A one-note-per-beat melody gives both bars after the opening chord
        // real authored content. In particular, beat 4 begins the second bar.
        constexpr std::array<int, 15> melody { 71, 73, 76, 74, 76, 78, 81, 79,
                                                76, 74, 73, 71, 69, 71, 73 };
        for (int beat = 1; beat < 16; ++beat) {
            prism::Note note;
            note.id = document.nextId++;
            note.pitch = melody[static_cast<std::size_t>(beat - 1)];
            note.start = static_cast<double>(beat);
            note.length = 0.45;
            note.velocity = 0.48f;
            sequence->notes.push_back(note);
        }
    });
}

struct ProcessorFixture {
    ProcessorFixture()
    {
        probe = std::make_shared<QuietProbeInstrument>();
        processor.setPlayHead(&host);
        processor.setFollowHost(true);
        processor.setInputMonitoring(false);
        prism::ProcessorTestAccess::install(processor, 0, probe);
        installSixteenBeatPhrase(processor);
        processor.prepareToPlay(sampleRate, 512);
    }

    ~ProcessorFixture()
    {
        processor.releaseResources();
        processor.setPlayHead(nullptr);
    }

    void render(double ppq, std::int64_t hostSample, bool playing, int frames, std::int64_t renderFrame,
                juce::MidiBuffer midi = {})
    {
        host.setBlock(ppq, hostSample, playing);
        probe->setRenderFrame(renderFrame);
        juce::AudioBuffer<float> audio(2, frames);
        processor.processBlock(audio, midi);
    }

    prism::PrismProcessor processor;
    FakeLogicHost host;
    std::shared_ptr<QuietProbeInstrument> probe;
};

double loopRelativePpq(double absolutePpq, double loopStart, double loopEnd, bool signedNearZero)
{
    const double length = loopEnd - loopStart;
    check(length > 0.0, "Fake Logic loop length must be positive");
    const double relative = absolutePpq - loopStart;
    const double turns = std::floor(relative / length);
    double phase = relative - turns * length;
    if (phase < 0.0)
        phase += length;

    // Logic PPQ arrives rounded either side of the cycle origin. Preserve the
    // exact initial zero so the first onset has an unambiguous baseline; every
    // later loop origin alternates the sign of a sub-sample PPQ error.
    if (signedNearZero && turns > 0 && std::abs(phase) < 1.0e-9)
        return loopStart + ((static_cast<long long>(turns) & 1LL) != 0 ? -3.0e-10 : 3.0e-10);
    return loopStart + phase;
}

std::int64_t hostSampleFor(FakeLogicHost::SampleClock clock, double initialPpq,
                            double visiblePpq, std::int64_t renderFrame)
{
    if (clock == FakeLogicHost::SampleClock::monotonicRenderClock)
        return framesAt(initialPpq) + renderFrame;

    // A timeline-position host restarts this value with PPQ. Negative signed
    // PPQ rounding is still a loop-origin sample position, not a negative
    // audio-render counter.
    return std::max<std::int64_t>(0, framesAt(visiblePpq));
}

void primeStopped(ProcessorFixture& fixture, double ppq, std::int64_t sample)
{
    fixture.render(ppq, sample, false, 256, 0);
    fixture.probe->clearObservations();
}

void renderHostCycle(ProcessorFixture& fixture, FakeLogicHost::SampleClock clock,
                     int blockSize, double initialPpq, std::int64_t totalFrames,
                     bool signedNearZero = false)
{
    std::int64_t renderFrame = 0;
    while (renderFrame < totalFrames) {
        const int frames = static_cast<int>(std::min<std::int64_t>(blockSize, totalFrames - renderFrame));
        const double absolutePpq = initialPpq + static_cast<double>(renderFrame) / framesPerBeat;
        const double visiblePpq = loopRelativePpq(absolutePpq, fixture.host.loopStart,
                                                  fixture.host.loopEnd, signedNearZero);
        fixture.render(visiblePpq, hostSampleFor(clock, initialPpq, visiblePpq, renderFrame),
                       true, frames, renderFrame);
        renderFrame += frames;
    }
}

void renderContinuousHost(ProcessorFixture& fixture, int blockSize, double initialPpq,
                          std::int64_t startRenderFrame, std::int64_t totalFrames)
{
    std::int64_t relativeFrame = 0;
    while (relativeFrame < totalFrames) {
        const int frames = static_cast<int>(std::min<std::int64_t>(blockSize, totalFrames - relativeFrame));
        const std::int64_t renderFrame = startRenderFrame + relativeFrame;
        const double ppq = initialPpq + static_cast<double>(renderFrame) / framesPerBeat;
        fixture.render(ppq, framesAt(ppq), true, frames, renderFrame);
        relativeFrame += frames;
    }
}

std::vector<const MidiObservation*> observationsAt(const QuietProbeInstrument& probe, ObservedKind kind,
                                                    std::int64_t expectedFrame, int toleranceFrames = 1)
{
    std::vector<const MidiObservation*> matches;
    for (const auto& event : probe.midi)
        if (event.kind == kind && std::abs(event.renderFrame - expectedFrame) <= toleranceFrames)
            matches.push_back(&event);
    return matches;
}

std::size_t requireChordTripletAt(const QuietProbeInstrument& probe, ObservedKind kind,
                                  std::int64_t expectedFrame, const char* message)
{
    const auto events = observationsAt(probe, kind, expectedFrame);
    if (events.size() != 3) {
        std::cerr << "Chord boundary expected frame=" << expectedFrame << " kind=" << static_cast<int>(kind) << " got=" << events.size() << "\n";
        for (const auto& event : probe.midi) if (std::abs(event.renderFrame - expectedFrame) < 32)
            std::cerr << "  event frame=" << event.renderFrame << " kind=" << static_cast<int>(event.kind) << " pitch=" << event.pitch << " ordinal=" << event.ordinal << "\n";
    }
    check(events.size() == 3, message);
    for (std::size_t index = 0; index < events.size(); ++index) {
        check(events[index]->pitch == chordPitches[index], message);
        check(index == 0 || events[index]->ordinal == events[index - 1]->ordinal + 1, message);
    }
    return events.back()->ordinal;
}

void requireChordLap(const QuietProbeInstrument& probe, std::int64_t onsetFrame, const char* context)
{
    const auto onOrder = requireChordTripletAt(probe, ObservedKind::noteOn, onsetFrame, context);
    const auto offOrder = requireChordTripletAt(probe, ObservedKind::noteOff,
                                                onsetFrame + framesAt(3.8), context);
    check(offOrder > onOrder, context);
}

void requireNoRepeatPanic(const QuietProbeInstrument& probe, int firstPlayingBlockFrames, const char* context)
{
    // Initial start is the only legal place for the processor's defensive CC120
    // fan-out. Do not require a startup panic (different hosts legitimately
    // start cold); instead make any later CC120 a deterministic failure.
    for (const auto& event : probe.midi)
        if (event.kind == ObservedKind::allSoundOff)
            check(event.renderFrame >= 0 && event.renderFrame < firstPlayingBlockFrames, context);
}

void requireAudibleAt(const QuietProbeInstrument& probe, std::int64_t frame, const char* context)
{
    const auto found = std::find_if(probe.audio.begin(), probe.audio.end(), [frame](const AudioObservation& block) {
        return frame >= block.renderFrame && frame < block.renderFrame + block.frames;
    });
    check(found != probe.audio.end() && found->energy > 1.0e-5, context);
}

void requireChordLaps(const QuietProbeInstrument& probe, std::int64_t firstOnset,
                      std::int64_t cycleFrames, int laps, const char* context, bool allowPreOnsetCleanup = false)
{
    for (int lap = 0; lap < laps; ++lap) {
        const auto onset = firstOnset + static_cast<std::int64_t>(lap) * cycleFrames;
        requireChordLap(probe, onset, context);
        requireAudibleAt(probe, onset, "Loop-boundary chord onset yielded a zero child-audio block");
    }

    for (const auto& event : probe.midi)
        if ((event.kind == ObservedKind::noteOn || event.kind == ObservedKind::noteOff)
            && isChordPitch(event.pitch)) {
            if (allowPreOnsetCleanup && event.kind == ObservedKind::noteOff && event.renderFrame < firstOnset) continue;
            const auto relative = event.renderFrame - firstOnset;
            const auto nearestLap = static_cast<long long>(std::llround(static_cast<double>(relative) / cycleFrames));
            const auto expectedOn = firstOnset + nearestLap * cycleFrames;
            const bool validOn = event.kind == ObservedKind::noteOn
                && std::abs(event.renderFrame - expectedOn) <= 1;
            const auto offLap = static_cast<long long>(std::llround(static_cast<double>(relative - framesAt(3.8)) / cycleFrames));
            const auto expectedOff = firstOnset + offLap * cycleFrames + framesAt(3.8);
            const bool validOff = event.kind == ObservedKind::noteOff
                && std::abs(event.renderFrame - expectedOff) <= 1;
            if (!validOn && !validOff) std::cerr << "Unexpected chord event frame=" << event.renderFrame << " kind=" << static_cast<int>(event.kind) << " pitch=" << event.pitch << " expectedOn=" << expectedOn << "\n";
            check(validOn || validOff, context);
        }
}

void testFollowHostCycleWithInteriorCuts(FakeLogicHost::SampleClock clock, int blockSize)
{
    ProcessorFixture fixture;
    fixture.host.looping = true;
    fixture.host.loopStart = 0.0;
    fixture.host.loopEnd = 8.0;
    constexpr double startPpq = 7.99; // 240 samples before an 8-beat cycle edge.
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    check(near(originalPhrase.length, 16.0) && originalPhrase.notes.size() == 18,
          "Loop timing fixture did not retain the authored 16-beat phrase");

    // Do not set a mode here: this verifies the public default follows the DAW
    // cycle. The first 512/256 callback crosses PPQ 8 in its interior.
    primeStopped(fixture, startPpq, framesAt(startPpq));
    const std::int64_t eightBeatCycle = framesAt(8.0);
    renderHostCycle(fixture, clock, blockSize, startPpq, 4 * eightBeatCycle + blockSize);

    requireChordLaps(*fixture.probe, framesAt(0.01), eightBeatCycle, 4,
                      "Follow-host 8-beat cycle skipped, doubled, or reordered the A-E-A chord");
    requireNoRepeatPanic(*fixture.probe, blockSize,
                         "Follow-host normal repeat sent CC120/all-sound-off after initial start");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Following a host loop modified the original 16-beat document");
}

void testFollowHostSignedNearZero(FakeLogicHost::SampleClock clock, int blockSize)
{
    ProcessorFixture fixture;
    fixture.host.looping = true;
    fixture.host.loopStart = 0.0;
    fixture.host.loopEnd = 8.0;
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    primeStopped(fixture, 0.0, 0);

    // 8 beats is exactly divisible by both tested callback sizes, so each
    // subsequent callback starts at the rounding-sensitive loop origin.
    const std::int64_t eightBeatCycle = framesAt(8.0);
    // Render the fourth lap through its release, not only its onset.
    renderHostCycle(fixture, clock, blockSize, 0.0, 4 * eightBeatCycle + blockSize, true);

    requireChordLaps(*fixture.probe, 0, eightBeatCycle, 4,
                      "Signed near-zero PPQ at a Logic loop origin disturbed the A-E-A chord");
    requireNoRepeatPanic(*fixture.probe, blockSize,
                         "Signed near-zero PPQ was mistaken for a seek and sent a repeat CC120 reset");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Near-zero host loop rounding rewrote the authored phrase");
}

void testPatternModeUsesDocumentLength()
{
    ProcessorFixture fixture;
    fixture.host.looping = false;
    fixture.processor.setLoopMode(prism::PrismProcessor::LoopMode::pattern);
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    primeStopped(fixture, 0.0, 0);

    // Pattern mode owns the 16-beat document period while Logic's project
    // timeline is continuous. It is deliberately distinct from follow-host
    // mode, whose active DAW cycle is tested above.
    renderContinuousHost(fixture, 512, 0.0, 0, framesAt(24.0) + 512);
    requireChordLap(*fixture.probe, 0,
                    "Pattern mode did not begin the A-E-A chord at the document origin");
    requireChordLap(*fixture.probe, framesAt(16.0),
                    "Pattern mode did not repeat the 16-beat document at its own boundary");

    std::vector<std::pair<std::int64_t, int>> actualOnsets, expectedOnsets;
    for (const auto& event : fixture.probe->midi)
        if (event.kind == ObservedKind::noteOn && isChordPitch(event.pitch)) actualOnsets.emplace_back(event.renderFrame, event.pitch);
    const auto renderedFrames = framesAt(24.0) + 512;
    for (int lap = 0; framesAt(lap * originalPhrase.length) < renderedFrames; ++lap)
        for (const auto& note : originalPhrase.notes) if (isChordPitch(note.pitch)) {
            const auto frame = framesAt(lap * originalPhrase.length + note.start);
            if (frame < renderedFrames) expectedOnsets.emplace_back(frame, note.pitch);
        }
    std::sort(actualOnsets.begin(), actualOnsets.end()); std::sort(expectedOnsets.begin(), expectedOnsets.end());
    check(actualOnsets.size() == expectedOnsets.size(), "Pattern mode changed the authored onset count");
    for (std::size_t i = 0; i < actualOnsets.size(); ++i)
        check(actualOnsets[i].second == expectedOnsets[i].second && std::abs(actualOnsets[i].first - expectedOnsets[i].first) <= 1,
              "Pattern mode did not retain the 16-beat document period");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Pattern mode changed the document to implement its render loop");
}

void testCustomRangesDoNotRewritePhrase()
{
    ProcessorFixture fixture;
    fixture.host.looping = false; // Host timeline continues past every custom edge.
    constexpr double startPpq = 7.99;
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    fixture.processor.setLoopMode(prism::PrismProcessor::LoopMode::custom);
    fixture.processor.setLoopRange(0.0, 8.0);
    primeStopped(fixture, startPpq, framesAt(startPpq));

    const std::int64_t eightBeatCycle = framesAt(8.0);
    renderContinuousHost(fixture, 512, startPpq, 0, 3 * eightBeatCycle);
    requireChordLaps(*fixture.probe, framesAt(0.01), eightBeatCycle, 3,
                      "Custom 0..8 loop did not schedule the exact A-E-A phrase on each range boundary");
    requireNoRepeatPanic(*fixture.probe, 512,
                         "Custom 0..8 normal repeat sent CC120/all-sound-off after initial start");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Custom 0..8 loop changed the original 16-beat phrase");

    // At this point the continuous host is at PPQ 31.99. Changing the range
    // live must make the next PPQ 32 edge a 0..4 loop origin, without changing
    // any stored note's start or length.
    const std::int64_t switchFrame = 3 * eightBeatCycle;
    fixture.processor.setLoopRange(0.0, 4.0);
    fixture.probe->clearObservations();
    const std::int64_t fourBeatCycle = framesAt(4.0);
    renderContinuousHost(fixture, 256, startPpq, switchFrame, 4 * fourBeatCycle + 256);
    requireChordLaps(*fixture.probe, switchFrame + framesAt(0.01), fourBeatCycle, 4,
                      "Live custom 0..4 range change skipped or doubled the chord at a new loop boundary", true);
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Changing custom range rewrote notes instead of only changing render timing");
}

void testTransientMissingHostPositionKeepsPhraseRunning()
{
    ProcessorFixture fixture;
    fixture.host.looping = false;
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    primeStopped(fixture, 0.0, 0);

    // This represents Logic briefly returning no PositionInfo while a new
    // track is selected. The last valid clock says playback is inside the
    // 3.8-beat opening chord, and PPQ/sample time are valid and advanced again
    // immediately afterwards. It must not fall through to local/stopped time.
    fixture.render(0.0, 0, true, 512, 0);
    fixture.probe->clearObservations();
    fixture.render(512.0 / framesPerBeat, 512, true, 512, 512);
    fixture.host.positionAvailable = false;
    fixture.render(1024.0 / framesPerBeat, 1024, true, 512, 1024);
    fixture.render(1536.0 / framesPerBeat, 1536, true, 512, 1536);
    fixture.host.positionAvailable = true;
    fixture.render(2048.0 / framesPerBeat, 2048, true, 512, 2048);

    check(fixture.probe->midi.empty(),
          "Transient missing Logic PositionInfo emitted a panic, chord retrigger, or MIDI cleanup");
    check(fixture.probe->audio.size() == 4, "Transient host-position fixture did not render every callback");
    for (const auto& audio : fixture.probe->audio)
        check(audio.energy > 1.0e-5, "Transient missing PositionInfo created a silent block inside the opening chord");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Transient host-position fallback modified the authored phrase");
}

struct CountInFixture {
    CountInFixture()
    {
        probe = std::make_shared<QuietProbeInstrument>();
        processor.setPlayHead(&host);
        processor.setFollowHost(true);
        processor.setInputMonitoring(true);
        prism::ProcessorTestAccess::install(processor, 0, probe);
        processor.prepareToPlay(sampleRate, 512);
        render(256); // Adopt the blank render plan while Logic is stopped.
        // Stopped callbacks do not advance Logic's timeline. The first Play
        // callback below must therefore be PPQ/sample zero, as in the real
        // REC-then-Play workflow rather than 256 samples into its count-in.
        renderFrame = 0;
        probe->clearObservations();
    }

    ~CountInFixture()
    {
        processor.releaseResources();
        processor.setPlayHead(nullptr);
    }

    void render(int frames, juce::MidiBuffer midi = {})
    {
        host.setBlock(static_cast<double>(renderFrame) / framesPerBeat, renderFrame, playing);
        probe->setRenderFrame(renderFrame);
        juce::AudioBuffer<float> audio(2, frames);
        processor.processBlock(audio, midi);
        renderFrame += frames;
    }

    void advancePlayingTo(std::int64_t targetFrame)
    {
        check(playing, "Count-in advance requires Logic to be playing");
        while (renderFrame < targetFrame)
            render(static_cast<int>(std::min<std::int64_t>(512, targetFrame - renderFrame)));
        check(renderFrame == targetFrame, "Count-in advance missed an exact host sample boundary");
    }

    prism::PrismProcessor processor;
    FakeLogicHost host;
    std::shared_ptr<QuietProbeInstrument> probe;
    std::int64_t renderFrame = 0;
    bool playing = false;
};

std::vector<prism::Note> capturedNotes(const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* sequence = prism::sequence(document, document.channels.front().id);
    check(sequence != nullptr, "Count-in fixture has no active sequence");
    return sequence->notes;
}

void requireOneCapturedNote(const prism::PrismProcessor& processor, int pitch, double expectedLength,
                            const char* context)
{
    const auto notes = capturedNotes(processor);
    check(notes.size() == 1, context);
    check(notes.front().pitch == pitch, context);
    // Early pickup is intentionally clipped to the count boundary, never left
    // at its pre-count PPQ or wrapped to the far end of the pattern.
    check(near(notes.front().start, 0.0), context);
    check(std::abs(notes.front().length - expectedLength) < 2.0 / framesPerBeat, context);
}

int countObserved(const QuietProbeInstrument& probe, ObservedKind kind, int pitch)
{
    return static_cast<int>(std::count_if(probe.midi.begin(), probe.midi.end(), [kind, pitch](const auto& event) {
        return event.kind == kind && event.pitch == pitch;
    }));
}

void requireNoSoundOffWhileKeyIsHeld(const QuietProbeInstrument& probe, std::int64_t noteOn,
                                     std::int64_t noteOff, const char* context)
{
    for (const auto& event : probe.midi)
        if (event.kind == ObservedKind::allSoundOff)
            check(event.renderFrame < noteOn || event.renderFrame >= noteOff, context);
}

void armFourBeatCountIn(CountInFixture& fixture)
{
    fixture.processor.setRecordCountInBars(1);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecordCountInClickEnabled(true);
    fixture.processor.setRecording(true); // REC while Logic is still stopped.
    fixture.playing = true;               // Then Logic Play.
}

void testTransientMissingHostPositionDoesNotResetCountIn()
{
    CountInFixture fixture;
    armFourBeatCountIn(fixture);
    fixture.render(512); // Begin the four-beat count from a valid Logic clock.
    fixture.probe->clearObservations();

    fixture.host.positionAvailable = false;
    fixture.render(512);
    fixture.render(512);
    fixture.host.positionAvailable = true;
    fixture.render(512); // Logic resumes with PPQ/sample time advanced by all four callbacks.

    const double expectedRemaining = 4.0 - 4.0 * 512.0 / framesPerBeat;
    check(std::abs(fixture.processor.getRecordCountInRemainingBeats() - expectedRemaining) < 1.0e-6,
          "Transient missing Logic PositionInfo reset or paused the active count-in");
    check(fixture.probe->midi.empty(),
          "Transient missing PositionInfo during count-in emitted CC120 or manufactured MIDI");
}

void testExactCountBoundaryCaptureAndMonitoring()
{
    CountInFixture fixture;
    armFourBeatCountIn(fixture);
    fixture.advancePlayingTo(framesAt(4.0));
    check(near(fixture.processor.getRecordCountInRemainingBeats(), 0.0),
          "Four-beat Logic count-in did not end exactly at PPQ four");
    fixture.probe->clearObservations();

    juce::MidiBuffer on;
    on.addEvent(juce::MidiMessage::noteOn(1, 60, 0.8f), 0);
    const auto onFrame = fixture.renderFrame;
    fixture.render(512, on);
    fixture.advancePlayingTo(framesAt(4.5));

    juce::MidiBuffer off;
    off.addEvent(juce::MidiMessage::noteOff(1, 60), 0);
    const auto offFrame = fixture.renderFrame;
    fixture.render(256, off);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 60, 0.5,
                           "A physical note exactly at the count boundary was not captured once at pattern zero");
    // No click is ever allowed into MIDI ingress or score recording. The only
    // monitored keyboard message pair after the count is the pair above.
    check(countObserved(*fixture.probe, ObservedKind::noteOn, 60) == 1
              && countObserved(*fixture.probe, ObservedKind::noteOff, 60) == 1,
          "Count-in or sequencer cleanup duplicated the exact-boundary monitored keyboard MIDI");
    check(fixture.probe->midi.size() == 2,
          "Audio-only count clicks appeared as extra monitored MIDI events");
    requireNoSoundOffWhileKeyIsHeld(*fixture.probe, onFrame, offFrame,
                                    "Sequencer cleanup killed an exact-boundary physical key before its release");
}

void testEarlyCountPickupIsClippedNotDiscarded()
{
    CountInFixture fixture;
    armFourBeatCountIn(fixture);

    // Start a 512-sample callback 10.666...ms before PPQ four. The note-on at
    // sample 32 is exactly 480 samples / 10ms before the count boundary; its
    // block ends on that boundary. This catches grace windows that are too
    // short, improperly use callback time, or lose the held physical key.
    const std::int64_t preBoundaryBlock = framesAt(4.0) - 512;
    fixture.advancePlayingTo(preBoundaryBlock);
    fixture.probe->clearObservations();
    juce::MidiBuffer earlyOn;
    earlyOn.addEvent(juce::MidiMessage::noteOn(1, 61, 0.75f), 32);
    const auto onFrame = fixture.renderFrame + 32;
    fixture.render(512, earlyOn);
    check(fixture.probe->isHeld(0, 61), "Pre-boundary physical key was not monitored while count-in was active");

    // This is the actual record gate. It must retain the monitored key and
    // promote the 10ms early note to a pattern-relative zero-time capture.
    fixture.render(512);
    check(fixture.probe->isHeld(0, 61), "Count gate or sequencer cleanup killed the physical pickup key");
    fixture.advancePlayingTo(framesAt(4.5));

    juce::MidiBuffer off;
    off.addEvent(juce::MidiMessage::noteOff(1, 61), 0);
    const auto offFrame = fixture.renderFrame;
    fixture.render(256, off);
    prism::ProcessorTestAccess::drain(fixture.processor);

    requireOneCapturedNote(fixture.processor, 61, 0.5,
                           "10ms pre-boundary pickup was discarded or was not clipped to pattern zero");
    check(countObserved(*fixture.probe, ObservedKind::noteOn, 61) == 1
              && countObserved(*fixture.probe, ObservedKind::noteOff, 61) == 1,
          "Early pickup produced duplicate monitored keyboard note messages");
    check(fixture.probe->midi.size() == 2,
          "Audio count click or recording grace path manufactured extra monitored MIDI");
    requireNoSoundOffWhileKeyIsHeld(*fixture.probe, onFrame, offFrame,
                                    "Count-boundary cleanup sent CC120 while the early physical key was held");
}

void testLogicNoteRepeaterCapturesEachPhysicalPair()
{
    CountInFixture fixture;
    fixture.processor.setRecordCountInBars(0);
    fixture.processor.setCountInFollowsHost(false); // legacy FL-style count-in
    fixture.processor.setRecording(true);
    fixture.playing = true;
    fixture.probe->clearObservations();

    struct RepeatedPress { std::int64_t start; std::int64_t length; float velocity; };
    // Physical note repeater output: same pitch every eighth note, deliberately
    // different press lengths and velocities. These are separate gestures, not
    // duplicates for RecordingEngine to coalesce.
    const std::array<RepeatedPress, 5> presses {{
        {    0,  600, 0.25f },
        { 3000,  840, 0.42f },
        { 6000, 1080, 0.57f },
        { 9000, 1320, 0.71f },
        {12000, 1560, 0.88f },
    }};

    const std::int64_t finalFrame = presses.back().start + presses.back().length + 512;
    while (fixture.renderFrame < finalFrame) {
        const auto blockStart = fixture.renderFrame;
        juce::MidiBuffer midi;
        for (const auto& press : presses) {
            if (press.start >= blockStart && press.start < blockStart + 512)
                midi.addEvent(juce::MidiMessage::noteOn(1, 65, press.velocity),
                              static_cast<int>(press.start - blockStart));
            const auto release = press.start + press.length;
            if (release >= blockStart && release < blockStart + 512)
                midi.addEvent(juce::MidiMessage::noteOff(1, 65), static_cast<int>(release - blockStart));
        }
        fixture.render(512, midi);
    }
    prism::ProcessorTestAccess::drain(fixture.processor);

    const auto notes = capturedNotes(fixture.processor);
    check(notes.size() == presses.size(), "Logic Note Repeater produced a phantom or lost queued capture");
    for (std::size_t index = 0; index < presses.size(); ++index) {
        const auto& expected = presses[index];
        const auto& actual = notes[index];
        check(actual.pitch == 65, "Logic Note Repeater captured the wrong pitch");
        check(std::abs(actual.start - static_cast<double>(expected.start) / framesPerBeat) < 1.0 / framesPerBeat,
              "Logic Note Repeater lost a queued note-on sample offset");
        check(std::abs(actual.length - static_cast<double>(expected.length) / framesPerBeat) < 1.0 / framesPerBeat,
              "Logic Note Repeater lost a queued note-off duration");
        check(std::abs(actual.velocity - expected.velocity) < 0.01f,
              "Logic Note Repeater lost an individual physical note velocity");
    }
    check(countObserved(*fixture.probe, ObservedKind::noteOn, 65) == static_cast<int>(presses.size())
              && countObserved(*fixture.probe, ObservedKind::noteOff, 65) == static_cast<int>(presses.size()),
          "Monitoring duplicated or dropped the physical same-pitch Note Repeater MIDI");
}

void testNonzeroHostCycleOriginMapsToPatternZero()
{
    ProcessorFixture fixture;
    fixture.host.looping = true;
    fixture.host.loopStart = 32.0;
    fixture.host.loopEnd = 40.0;
    constexpr double startPpq = 39.99;
    const auto originalPhrase = phraseShape(fixture.processor.getDocument());
    primeStopped(fixture, startPpq, framesAt(startPpq));

    renderHostCycle(fixture, FakeLogicHost::SampleClock::monotonicRenderClock, 512, startPpq,
                    3 * framesAt(8.0) + 512);
    requireChordLaps(*fixture.probe, framesAt(0.01), framesAt(8.0), 3,
                      "Logic loop 32..40 did not map PPQ 32 to relative pattern beat zero");
    requireNoRepeatPanic(*fixture.probe, 512,
                         "Nonzero-origin host cycle sent CC120/all-sound-off on a normal repeat");
    requirePhraseUnchanged(originalPhrase, fixture.processor.getDocument(),
                           "Nonzero host loop origin modified the stored pattern");
}

void writeSummary(const juce::File& directory)
{
    check(directory.createDirectory() || directory.isDirectory(), "Cannot create LoopTiming test output directory");
    const auto report = directory.getChildFile("LoopTiming-summary.txt");
    check(report.replaceWithText(
              "LoopTimingTests passed: follow-host 0..8 loops (monotonic and jumping sample clocks), "
              "signed PPQ-zero rounding, document-pattern and custom ranges, nonzero host origin 32..40, "
              "transient missing host positions, exact/10ms-early four-beat count-in MIDI capture, "
              "and same-pitch Note Repeater recording.\n"),
          "Cannot write LoopTiming test summary");
}

} // namespace

int main(int argc, char** argv)
{
    try {
        juce::ScopedJuceInitialiser_GUI initialiseJuce;
        for (const auto clock : { FakeLogicHost::SampleClock::monotonicRenderClock,
                                  FakeLogicHost::SampleClock::timelineJump }) {
            for (const int blockSize : { 512, 256 }) {
                testFollowHostCycleWithInteriorCuts(clock, blockSize);
                testFollowHostSignedNearZero(clock, blockSize);
            }
        }
        testPatternModeUsesDocumentLength();
        testCustomRangesDoNotRewritePhrase();
        testTransientMissingHostPositionKeepsPhraseRunning();
        testTransientMissingHostPositionDoesNotResetCountIn();
        testNonzeroHostCycleOriginMapsToPatternZero();
        testExactCountBoundaryCaptureAndMonitoring();
        testEarlyCountPickupIsClippedNotDiscarded();
        testLogicNoteRepeaterCapturesEachPhysicalPair();

        writeSummary(juce::File(argc > 1 ? argv[1] : "/tmp/newLoopTiming-output"));
        std::cout << "LoopTimingTests: host/custom/pattern loops, PPQ rounding, nonzero origins, and count-in pickup passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "LoopTimingTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
