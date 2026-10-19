#include "../Source/engine/Engine.h"

#include <algorithm>
#include <array>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <memory>
#include <numeric>
#include <vector>

using namespace prism;

namespace prism {
class TestEngineAccess {
public:
    static bool active(const SampleEngine& engine, Id noteId) {
        return std::any_of(engine.voices.begin(), engine.voices.end(), [noteId](const auto& voice) {
            return voice.active && voice.noteId == noteId;
        });
    }

    static bool releasing(const SampleEngine& engine, Id noteId) {
        return std::any_of(engine.voices.begin(), engine.voices.end(), [noteId](const auto& voice) {
            return voice.active && voice.noteId == noteId && voice.releasing;
        });
    }

    static double pitch(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.pitch;
        }
        assert(false && "expected active voice");
        return 0.0;
    }

    static std::int64_t slideFrames(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.slideRemaining;
        }
        assert(false && "expected active voice");
        return 0;
    }
};
} // namespace prism

namespace {
constexpr double epsilon = 1.0e-6;

std::shared_ptr<SampleData> constantSample() {
    auto sample = std::make_shared<SampleData>();
    sample->sampleRate = 100.0;
    sample->rootKey = 60;
    sample->left.assign(4096, 1.0f);
    sample->right = sample->left;
    return sample;
}

Document makeDocument(int rows = 1) {
    Document document;
    document.revision = 1;
    document.nextId = 1000;
    document.activePattern = 1;
    const auto sample = constantSample();
    for (int row = 0; row < rows; ++row) {
        Channel channel;
        channel.id = static_cast<Id>(10 + row);
        channel.gain = 1.0f;
        channel.sample = sample;
        channel.sampleMode = SampleMode::oneShot;
        document.channels.push_back(channel);
    }
    Pattern pattern;
    pattern.id = 1;
    pattern.length = 4.0;
    for (const Channel& channel : document.channels)
        pattern.sequences.push_back(Sequence { channel.id, {} });
    document.patterns.push_back(std::move(pattern));
    return document;
}

RenderEvent event(EventKind kind, int row, Id id, int pitch, int color = 0) {
    RenderEvent result;
    result.kind = kind;
    result.channel = row;
    result.noteId = id;
    result.pitch = pitch;
    result.color = color;
    result.velocity = 1.0f;
    result.modX = 0.5f;
    return result;
}

void render(SampleEngine& engine, std::vector<float>& left, std::vector<float>& right,
            std::span<const RenderEvent> events, const PlaybackSnapshot& snapshot) {
    std::array<float*, 2> outputs { left.data(), right.data() };
    engine.render(outputs.data(), 2, static_cast<int>(left.size()), events, snapshot, 100.0, 60.0);
}

const RenderEvent& findEvent(const std::vector<CompiledEvent>& events, Id id, EventKind kind) {
    const auto found = std::find_if(events.begin(), events.end(), [id, kind](const CompiledEvent& item) {
        return item.event.noteId == id && item.event.kind == kind;
    });
    assert(found != events.end());
    return found->event;
}

void testChannelPitchDefinitionAndNormalization() {
    Channel channel;
    channel.transposeSemitones = -1;
    assert(channelPitch(channel, 60) == 59); // C-E-G transposed to B-D#-F#.
    assert(channelPitch(channel, 64) == 63);
    assert(channelPitch(channel, 67) == 66);

    channel.transposeSemitones = 2;
    assert(channelPitch(channel, 57) == 59); // A-C-E becomes B-D-F#.
    assert(channelPitch(channel, 60) == 62);
    assert(channelPitch(channel, 64) == 66);

    channel.transposeSemitones = 0;
    channel.scaleMapping = naturalMinor;
    channel.scaleRoot = 11;
    assert(channelPitch(channel, 60) == 59); // C-white-key shape -> B natural minor.
    assert(channelPitch(channel, 64) == 62);
    assert(channelPitch(channel, 67) == 66);
    assert(channelPitch(channel, 61) == -1); // Strict black-key behavior.

    channel.scaleMapping = prism::ScaleMapping::major;
    channel.scaleRoot = 7;
    assert(channelPitch(channel, 60) == 55); // G uses the nearest lower register.
    channel.transposeSemitones = 12;
    assert(channelPitch(channel, 60) == 67); // Octave adjustment remains available.

    channel = {};
    channel.transposeSemitones = 99;
    assert(channelPitch(channel, 100) == 124); // Direct callers get bounded settings too.
    assert(channelPitch(channel, 127) == -1);
    assert(channelPitch(channel, -1) == -1);
    assert(channelPitch(channel, 128) == -1);
    channel.transposeSemitones = 0;
    channel.scaleMapping = static_cast<ScaleMapping>(99);
    assert(channelPitch(channel, 61) == 61); // Invalid mode is safely Off.

    Document document = makeDocument();
    document.channels[0].transposeSemitones = -99;
    document.channels[0].scaleMapping = static_cast<ScaleMapping>(44);
    document.channels[0].scaleRoot = 99;
    normalize(document);
    assert(document.channels[0].transposeSemitones == -24);
    assert(document.channels[0].scaleMapping == off);
    assert(document.channels[0].scaleRoot == 11);
}

void testRawNotesAndAllSchedulerPitchPaths() {
    Document document = makeDocument();
    Channel& channel = document.channels[0];
    channel.scaleMapping = naturalMinor;
    channel.scaleRoot = 11;
    Sequence& sequence = document.patterns[0].sequences[0];
    sequence.notes = {
        Note { 101, 0.0, 2.0, 60, 3, 0.8f },
        Note { 102, 0.5, 1.0, 64, 3, 0.8f, 0.0f, 0.0f, 0.0f, 0.5f, 0.0f, true },
        Note { 103, 1.0, 1.0, 61, 3, 0.8f }, // C# is intentionally ignored.
    };
    auto snapshot = compile(document);

    // The snapshot's reconciliation/recording model remains authored source
    // data; only emitted RenderEvents contain the sounding pitch.
    assert(snapshot->notes.size() == 1 && snapshot->notes[0].size() == 3);
    assert(snapshot->notes[0][0].pitch == 60);
    assert(snapshot->notes[0][1].pitch == 64);
    assert(snapshot->notes[0][2].pitch == 61);
    assert(findEvent(snapshot->events, 101, EventKind::noteOn).pitch == 59);
    assert(findEvent(snapshot->events, 101, EventKind::noteOff).pitch == 59);
    assert(findEvent(snapshot->events, 102, EventKind::slide).pitch == 62);
    assert(std::none_of(snapshot->events.begin(), snapshot->events.end(), [](const CompiledEvent& item) {
        return item.event.noteId == 103;
    }));

    Scheduler scheduler;
    std::array<RenderEvent, 16> scheduled {};
    int count = scheduler.process(*snapshot, HostContext { 0.0, 60.0, 100.0, 250, true, true }, scheduled);
    assert(count == 3);
    assert(scheduled[0].kind == EventKind::noteOn && scheduled[0].noteId == 101 && scheduled[0].pitch == 59);
    assert(scheduled[1].kind == EventKind::slide && scheduled[1].noteId == 102 && scheduled[1].pitch == 62);
    assert(scheduled[2].kind == EventKind::noteOff && scheduled[2].noteId == 101 && scheduled[2].pitch == 59);

    // A discontinuity chase recreates the same transformed C source pitch.
    Scheduler chase;
    count = chase.process(*snapshot, HostContext { 0.75, 60.0, 100.0, 1, true, true }, scheduled);
    assert(count == 1 && scheduled[0].kind == EventKind::noteOn
        && scheduled[0].noteId == 101 && scheduled[0].pitch == 59);

    // Stop cleanup goes through eventFor too; no synthetic event appears for
    // the black source key because it never had an onset.
    HostContext stopped { 0.75, 60.0, 100.0, 0, false, true };
    count = scheduler.process(*snapshot, stopped, scheduled);
    assert(count == 1 && scheduled[0].kind == EventKind::noteOff
        && scheduled[0].noteId == 101 && scheduled[0].pitch == 59);

    // Selected-loop clipping and its next-boundary chase also reconstruct raw
    // source notes through eventFor, rather than reusing or double-mapping an
    // already-rendered target pitch.
    Scheduler selectedLoop;
    const HostContext firstLoopBlock { 0.0, 60.0, 100.0, 50, true, true, true, 0.0, 1.0 };
    assert(selectedLoop.process(*snapshot, firstLoopBlock, scheduled) == 1);
    const HostContext crossingLoopBlock { 0.5, 60.0, 100.0, 100, true, true, true, 0.0, 1.0 };
    count = selectedLoop.process(*snapshot, crossingLoopBlock, scheduled);
    const auto clipped = std::find_if(scheduled.begin(), scheduled.begin() + count, [](const RenderEvent& item) {
        return item.kind == EventKind::noteOff && item.noteId == 101 && item.forceRelease;
    });
    const auto boundaryChase = std::find_if(scheduled.begin(), scheduled.begin() + count, [](const RenderEvent& item) {
        return item.kind == EventKind::noteOn && item.noteId == 101 && item.sampleOffset == 50;
    });
    assert(clipped != scheduled.begin() + count && clipped->pitch == 59 && clipped->sampleOffset == 50);
    assert(boundaryChase != scheduled.begin() + count && boundaryChase->pitch == 59);
}

void testReconcileTransformChangesArePerRowAndResetPortamento() {
    Document document = makeDocument(2);
    document.channels[0].portamentoSeconds = 0.05;
    document.patterns[0].sequences[0].notes.push_back(Note { 201, 0.0, 2.0, 60, 0, 1.0f });
    document.patterns[0].sequences[1].notes.push_back(Note { 202, 0.0, 2.0, 64, 0, 1.0f });
    auto before = compile(document);

    SampleEngine engine;
    const Id liveId = (Id { 1 } << 62) | 203U;
    std::array<RenderEvent, 3> starts {
        event(EventKind::noteOn, 0, 201, 60),
        event(EventKind::noteOn, 0, liveId, 67),
        event(EventKind::noteOn, 1, 202, 64),
    };
    std::vector<float> left(1), right(1);
    render(engine, left, right, starts, *before);
    assert(engine.activeVoiceCount() == 3);

    Document edited = document;
    ++edited.revision;
    edited.channels[0].transposeSemitones = 2;
    auto after = compile(edited);
    assert(after->notes[0][0].pitch == 60); // Still raw during reconciliation.
    engine.reconcile(*before, *after, 100.0);
    assert(TestEngineAccess::releasing(engine, 201));
    assert(TestEngineAccess::releasing(engine, liveId));
    assert(TestEngineAccess::active(engine, 202));
    assert(!TestEngineAccess::releasing(engine, 202));

    // The row cache was reset. A new portamento onset cannot borrow the old
    // pre-transform pitch, even while the bounded fades are still present.
    RenderEvent fresh = event(EventKind::noteOn, 0, 204, channelPitch(after->channels[0], 72));
    fresh.portamento = true;
    std::array<RenderEvent, 1> freshEvents { fresh };
    std::fill(left.begin(), left.end(), 0.0f);
    std::fill(right.begin(), right.end(), 0.0f);
    render(engine, left, right, freshEvents, *after);
    assert(std::abs(TestEngineAccess::pitch(engine, 204) - 74.0) < epsilon);
    assert(TestEngineAccess::active(engine, 202));

    // A non-transform edit preserves a live native slide and its current pitch.
    SampleEngine continuous;
    const Id liveSlideId = (Id { 1 } << 62) | 300U;
    RenderEvent liveOn = event(EventKind::noteOn, 1, liveSlideId, 60, 2);
    RenderEvent slide = event(EventKind::slide, 1, 301, 72, 2);
    slide.slideBeats = 1.0;
    std::array<RenderEvent, 2> sliding { liveOn, slide };
    std::vector<float> rampLeft(10), rampRight(10);
    render(continuous, rampLeft, rampRight, sliding, *before);
    const double pitchBefore = TestEngineAccess::pitch(continuous, liveSlideId);
    const std::int64_t framesBefore = TestEngineAccess::slideFrames(continuous, liveSlideId);
    Document renamed = document;
    ++renamed.revision;
    renamed.channels[1].name = "No transform change";
    auto sameTransform = compile(renamed);
    continuous.reconcile(*before, *sameTransform, 100.0);
    assert(std::abs(TestEngineAccess::pitch(continuous, liveSlideId) - pitchBefore) < epsilon);
    assert(TestEngineAccess::slideFrames(continuous, liveSlideId) == framesBefore);
}

void testPolyphonyAndLoudnessRemainUnchangedForPlayableTransforms() {
    Document raw = makeDocument();
    raw.patterns[0].sequences[0].notes = {
        Note { 401, 0.0, 1.0, 60, 0, 0.75f },
        Note { 402, 0.0, 1.0, 64, 0, 0.75f },
        Note { 403, 0.0, 1.0, 67, 0, 0.75f },
    };
    Document transformed = raw;
    ++transformed.revision;
    transformed.channels[0].transposeSemitones = 2;
    auto rawSnapshot = compile(raw);
    auto transformedSnapshot = compile(transformed);

    Scheduler rawScheduler;
    Scheduler transformedScheduler;
    std::array<RenderEvent, 8> rawEvents {}, transformedEvents {};
    const HostContext context { 0.0, 60.0, 100.0, 4, true, true };
    const int rawCount = rawScheduler.process(*rawSnapshot, context, rawEvents);
    const int transformedCount = transformedScheduler.process(*transformedSnapshot, context, transformedEvents);
    assert(rawCount == 3 && transformedCount == 3);
    for (int index = 0; index < 3; ++index) {
        assert(rawEvents[static_cast<std::size_t>(index)].velocity == transformedEvents[static_cast<std::size_t>(index)].velocity);
        assert(rawEvents[static_cast<std::size_t>(index)].pan == transformedEvents[static_cast<std::size_t>(index)].pan);
        assert(transformedEvents[static_cast<std::size_t>(index)].pitch == rawEvents[static_cast<std::size_t>(index)].pitch + 2);
    }

    SampleEngine rawEngine;
    SampleEngine transformedEngine;
    std::vector<float> rawLeft(4), rawRight(4), transformedLeft(4), transformedRight(4);
    render(rawEngine, rawLeft, rawRight, std::span<const RenderEvent>(rawEvents.data(), static_cast<std::size_t>(rawCount)), *rawSnapshot);
    render(transformedEngine, transformedLeft, transformedRight,
           std::span<const RenderEvent>(transformedEvents.data(), static_cast<std::size_t>(transformedCount)), *transformedSnapshot);
    assert(rawEngine.activeVoiceCount() == 3 && transformedEngine.activeVoiceCount() == 3);
    const float rawEnergy = std::accumulate(rawLeft.begin(), rawLeft.end(), 0.0f,
        [](float sum, float sample) { return sum + std::abs(sample); });
    const float transformedEnergy = std::accumulate(transformedLeft.begin(), transformedLeft.end(), 0.0f,
        [](float sum, float sample) { return sum + std::abs(sample); });
    assert(std::abs(rawEnergy - transformedEnergy) < epsilon);
}
} // namespace

int main() {
    testChannelPitchDefinitionAndNormalization();
    testRawNotesAndAllSchedulerPitchPaths();
    testReconcileTransformChangesArePerRowAndResetPortamento();
    testPolyphonyAndLoudnessRemainUnchangedForPlayableTransforms();
    return 0;
}
