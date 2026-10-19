#include "../Source/engine/Engine.h"

#include <algorithm>
#include <array>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <memory>
#include <numeric>
#include <vector>

using namespace prism;

namespace prism {
class TestEngineAccess {
public:
    static double pitchFor(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.pitch;
        }
        assert(false && "expected active voice");
        return 0.0;
    }

    static double targetPitchFor(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.targetPitch;
        }
        assert(false && "expected active voice");
        return 0.0;
    }

    static std::int64_t rampFramesFor(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.slideRemaining;
        }
        assert(false && "expected active voice");
        return 0;
    }

    static bool releasingFor(const SampleEngine& engine, Id noteId) {
        for (const auto& voice : engine.voices) {
            if (voice.active && voice.noteId == noteId)
                return voice.releasing;
        }
        return false;
    }
};
} // namespace prism

namespace {
constexpr double eps = 1.0e-5;

std::shared_ptr<SampleData> rampSample(int frames = 4096, double rate = 100.0) {
    auto data = std::make_shared<SampleData>();
    data->sampleRate = rate;
    data->rootKey = 60;
    data->left.resize(static_cast<std::size_t>(frames));
    data->right.resize(static_cast<std::size_t>(frames));
    for (int i = 0; i < frames; ++i) {
        data->left[static_cast<std::size_t>(i)] = static_cast<float>(i);
        data->right[static_cast<std::size_t>(i)] = static_cast<float>(i);
    }
    return data;
}

Document makeDocument(double length = 4.0) {
    Document document;
    document.revision = 7;
    document.nextId = 1000;
    document.activePattern = 1;
    Channel channel;
    channel.id = 10;
    channel.gain = 1.0f;
    channel.pan = 0.0f;
    channel.sampleMode = SampleMode::oneShot;
    channel.sample = rampSample();
    document.channels.push_back(channel);
    Pattern pattern;
    pattern.id = 1;
    pattern.length = length;
    Sequence sequence;
    sequence.channelId = 10;
    pattern.sequences.push_back(sequence);
    document.patterns.push_back(pattern);
    return document;
}

Sequence& notes(Document& document) { return document.patterns.front().sequences.front(); }

RenderEvent noteEvent(EventKind kind, Id id, int pitch = 60, int color = 0) {
    RenderEvent event;
    event.kind = kind;
    event.channel = 0;
    event.noteId = id;
    event.pitch = pitch;
    event.color = color;
    event.velocity = 1.0f;
    event.pan = 0.0f;
    event.modX = 1.0f;
    event.modY = 0.0f;
    return event;
}

void render(SampleEngine& engine, std::vector<float>& left, std::vector<float>& right,
            std::span<const RenderEvent> events, const PlaybackSnapshot& snapshot,
            double rate = 100.0, double bpm = 60.0) {
    std::array<float*, 2> output { left.data(), right.data() };
    engine.render(output.data(), 2, static_cast<int>(left.size()), events, snapshot, rate, bpm);
}

void testInitialDocumentAndExplicitDemo() {
    Document initial = makeInitialDocument();
    assert(initial.channels.size() == 1);
    assert(initial.channels[0].name == "Sampler");
    assert(initial.channels[0].sample && initial.channels[0].sample->rootKey == 60);
    assert(initial.channels[0].gain <= 0.35f);
    assert(initial.channels[0].pluginIdentifier.empty());
    assert(initial.channels[0].pluginDescription.empty());
    const Sequence* blank = sequence(initial, initial.channels[0].id);
    assert(blank != nullptr && blank->notes.empty());

    Document document = makeDemoDocument();
    assert(document.channels.size() == 3);
    assert(document.channels[0].sample && document.channels[0].sample->rootKey == 36);
    assert(document.channels[0].sample->left.size() == 44100U * 5U / 2U);
    // The three demo channels share generated data, rather than embedding an
    // external/copyrighted sample asset three times.
    assert(document.channels[0].sample == document.channels[1].sample);
    assert(document.channels[1].sample == document.channels[2].sample);
    assert(document.channels[0].name == "Bass slide");
    assert(document.channels[1].name == "Chords");
    assert(document.channels[2].name == "Accent");
    assert(std::all_of(document.channels.begin(), document.channels.end(),
                       [](const Channel& channel) { return channel.gain <= 0.35f; }));
    const Sequence* bass = sequence(document, 1);
    assert(bass != nullptr && bass->notes.size() >= 2);
    const auto slide = std::find_if(bass->notes.begin(), bass->notes.end(),
                                    [](const Note& note) { return note.slide; });
    assert(slide != bass->notes.end());
    assert(slide->start == 1.0 && slide->length == 2.0 && slide->pitch == 43 && slide->color == 0);
    assert(std::any_of(bass->notes.begin(), bass->notes.end(), [slide](const Note& note) {
        return !note.slide && note.color == slide->color && note.start < slide->start
            && note.start + note.length > slide->start;
    }));
}

void testCompileAndTiming() {
    Document document = makeDocument();
    notes(document).notes.push_back(Note { 101, 0.5, 0.25, 60, 0, 1.0f });
    auto snapshot = compile(document);
    assert(snapshot->events.size() == 2);
    assert(snapshot->events[0].event.kind == EventKind::noteOn);
    assert(snapshot->events[1].event.kind == EventKind::noteOff);

    Scheduler scheduler;
    std::array<RenderEvent, 16> output {};
    HostContext context { 0.0, 60.0, 100.0, 100, true, true }; // exactly one beat
    const int count = scheduler.process(*snapshot, context, output);
    assert(count == 2);
    assert(output[0].kind == EventKind::noteOn && output[0].sampleOffset == 50);
    assert(output[1].kind == EventKind::noteOff && output[1].sampleOffset == 75);

    // End events are exclusive: across contiguous split blocks the on lands at
    // the start of its block and the off at the following block's zero.
    scheduler.reset();
    context.beat = 0.0;
    context.frames = 50;
    assert(scheduler.process(*snapshot, context, output) == 0);
    context.beat = 0.5;
    context.frames = 25;
    assert(scheduler.process(*snapshot, context, output) == 1);
    assert(output[0].kind == EventKind::noteOn && output[0].sampleOffset == 0);
    context.beat = 0.75;
    assert(scheduler.process(*snapshot, context, output) == 1);
    assert(output[0].kind == EventKind::noteOff && output[0].sampleOffset == 0);
}

void testLoopStopRevisionAndOverflow() {
    Document document = makeDocument(1.0);
    notes(document).notes.push_back(Note { 1, 0.1, 0.2, 60, 0, 1.0f });
    auto snapshot = compile(document);
    Scheduler scheduler;
    std::array<RenderEvent, 32> output {};
    HostContext context { 0.8, 60.0, 100.0, 40, true, true };
    int count = scheduler.process(*snapshot, context, output);
    assert(count == 1 && output[0].kind == EventKind::noteOn && output[0].sampleOffset == 30);

    // Stopping produces explicit cleanup offs, including one-shots.
    context.playing = false;
    context.frames = 0;
    count = scheduler.process(*snapshot, context, output);
    assert(count == 1 && output[0].kind == EventKind::noteOff && output[0].noteId == 1);

    // A snapshot revision change at a sustained position off/chases deterministically.
    context.playing = true;
    context.beat = 0.15;
    context.frames = 1;
    (void) scheduler.process(*snapshot, context, output);
    auto revised = compile(document);
    revised->revision = snapshot->revision + 1;
    context.beat = 0.16;
    count = scheduler.process(*revised, context, output);
    assert(count >= 2);
    assert(output[0].kind == EventKind::noteOff);
    assert(output[1].kind == EventKind::noteOn);

    Document crowded = makeDocument(4.0);
    for (int i = 0; i < 5000; ++i)
        notes(crowded).notes.push_back(Note { static_cast<Id>(i + 1), 0.0, 1.0, 60, 0, 1.0f });
    auto crowdedSnapshot = compile(crowded);
    Scheduler crowdedScheduler;
    std::array<RenderEvent, maxBlockEvents> block {};
    HostContext crowdedContext { 0.0, 60.0, 100.0, 1, true, true };
    count = crowdedScheduler.process(*crowdedSnapshot, crowdedContext, block);
    assert(count == maxBlockEvents);
    assert(crowdedScheduler.overflowed());
}

void testAcceptRevisionDoesNotSeek() {
    Document document = makeDocument(4.0);
    notes(document).notes.push_back(Note { 701, 0.0, 2.0, 60, 0, 1.0f });
    auto snapshot = compile(document);
    Scheduler scheduler;
    std::array<RenderEvent, 16> output {};
    HostContext context { 0.0, 60.0, 100.0, 20, true, true };
    assert(scheduler.process(*snapshot, context, output) == 1);
    assert(output[0].kind == EventKind::noteOn);

    Document edited = document;
    ++edited.revision;
    notes(edited).notes.front().velocity = 0.5f;
    auto next = compile(edited);
    scheduler.acceptRevision(next->revision);
    context.beat = 0.2; // Exactly the scheduler's expected continuous beat.
    assert(scheduler.process(*next, context, output) == 0);
}

void testLiveEditReconciliation() {
    constexpr float sqrtHalf = 0.70710678f;
    Document document = makeDocument(4.0);
    notes(document).notes.push_back(Note { 700, 0.0, 2.0, 60, 0, 1.0f });
    auto before = compile(document);

    // A musical velocity edit keeps the physical voice and its source position.
    SampleEngine engine;
    RenderEvent on = noteEvent(EventKind::noteOn, 700);
    std::array<RenderEvent, 1> onEvents { on };
    std::vector<float> pre(8), preRight(8), continued(4), continuedRight(4);
    render(engine, pre, preRight, onEvents, *before);
    Document edited = document;
    ++edited.revision;
    edited.channels[0].name = "Renamed without a seek";
    notes(edited).notes.front().velocity = 0.5f;
    auto afterVelocity = compile(edited);
    engine.reconcile(*before, *afterVelocity, 100.0);
    render(engine, continued, continuedRight, {}, *afterVelocity);
    assert(engine.activeVoiceCount() == 1);
    // The first new output starts at source frame 8.  The edit's short ramp is
    // advanced after that sample, preserving both continuity and no hard reset.
    assert(std::abs(continued[0] - 8.0f * sqrtHalf) < 0.02f);
    assert(std::abs(continued[1] - 9.0f * sqrtHalf * 0.5f) < 0.02f);

    // A deleted note is gently released rather than left indefinitely active.
    Document removed = edited;
    ++removed.revision;
    notes(removed).notes.clear();
    auto afterRemoval = compile(removed);
    engine.reconcile(*afterVelocity, *afterRemoval, 100.0);
    std::vector<float> removalTail(4), removalTailRight(4);
    render(engine, removalTail, removalTailRight, {}, *afterRemoval);
    assert(engine.activeVoiceCount() == 0);

    // Muting/solo suppression receives the same bounded release behavior.
    SampleEngine mutedEngine;
    std::vector<float> mutedPre(4), mutedPreRight(4), mutedTail(4), mutedTailRight(4);
    render(mutedEngine, mutedPre, mutedPreRight, onEvents, *before);
    Document muted = document;
    ++muted.revision;
    muted.channels[0].muted = true;
    auto mutedSnapshot = compile(muted);
    mutedEngine.reconcile(*before, *mutedSnapshot, 100.0);
    render(mutedEngine, mutedTail, mutedTailRight, {}, *mutedSnapshot);
    assert(mutedEngine.activeVoiceCount() == 0);

    // Channel order is not voice identity: the stable channel ID remaps it.
    SampleEngine reorderedEngine;
    std::vector<float> reorderedPre(4), reorderedPreRight(4), reordered(2), reorderedRight(2);
    render(reorderedEngine, reorderedPre, reorderedPreRight, onEvents, *before);
    Document reorderedDocument = document;
    Channel silent = reorderedDocument.channels.front();
    silent.id = 11;
    silent.gain = 0.0f;
    reorderedDocument.channels.insert(reorderedDocument.channels.begin(), silent);
    ++reorderedDocument.revision;
    auto reorderedSnapshot = compile(reorderedDocument);
    reorderedEngine.reconcile(*before, *reorderedSnapshot, 100.0);
    render(reorderedEngine, reordered, reorderedRight, {}, *reorderedSnapshot);
    assert(reorderedEngine.activeVoiceCount() == 1);
    assert(reordered[0] > 3.5f * sqrtHalf); // Source frame 4 through channel ID 10, not silent ID 11.

    // Preview/live IDs deliberately need not be present in pattern notes.
    SampleEngine liveEngine;
    RenderEvent liveOn = noteEvent(EventKind::noteOn, (Id { 1 } << 62) | 9U);
    std::array<RenderEvent, 1> liveEvents { liveOn };
    std::vector<float> livePre(4), livePreRight(4), livePost(2), livePostRight(2);
    render(liveEngine, livePre, livePreRight, liveEvents, *before);
    liveEngine.reconcile(*before, *afterVelocity, 100.0);
    render(liveEngine, livePost, livePostRight, {}, *afterVelocity);
    assert(liveEngine.activeVoiceCount() == 1);

    // An in-flight native slide is independent from reconciliation's edit
    // offsets: both source position and the rising resampling increment survive.
    Document slidingDocument = document;
    notes(slidingDocument).notes.push_back(Note { 701, 0.0, 1.0, 72, 0, 1.0f,
                                                  0.0f, 0.0f, 0.0f, 1.0f, 1.0f, true });
    auto slidingBefore = compile(slidingDocument);
    Document slidingEdited = slidingDocument;
    ++slidingEdited.revision;
    slidingEdited.channels[0].name = "Still sliding";
    auto slidingAfter = compile(slidingEdited);
    SampleEngine slidingEngine;
    RenderEvent slide = noteEvent(EventKind::slide, 701, 72);
    slide.slideBeats = 1.0;
    std::array<RenderEvent, 2> slideEvents { on, slide };
    std::vector<float> slidePre(10), slidePreRight(10), slidePost(2), slidePostRight(2);
    render(slidingEngine, slidePre, slidePreRight, slideEvents, *slidingBefore);
    slidingEngine.reconcile(*slidingBefore, *slidingAfter, 100.0);
    render(slidingEngine, slidePost, slidePostRight, {}, *slidingAfter);
    assert(slidingEngine.activeVoiceCount() == 1);
    assert(slidePost[0] > 10.0f * sqrtHalf);
    assert(slidePost[1] - slidePost[0] > 0.74f);

    // Replacement data is an ownership boundary: kill its raw-pointer voice
    // before the old plan can retire, then render only the new snapshot.
    SampleEngine replacementEngine;
    std::unique_ptr<PlaybackSnapshot> oldPlan;
    std::unique_ptr<PlaybackSnapshot> replacementPlan;
    {
        Document original = makeDocument(4.0);
        notes(original).notes.push_back(Note { 800, 0.0, 2.0, 60, 0, 1.0f });
        oldPlan = compile(original);
        RenderEvent oldOn = noteEvent(EventKind::noteOn, 800);
        std::array<RenderEvent, 1> oldEvents { oldOn };
        std::vector<float> oldLeft(4), oldRight(4);
        render(replacementEngine, oldLeft, oldRight, oldEvents, *oldPlan);
        Document replacement = original;
        replacement.channels[0].sample = rampSample();
        ++replacement.revision;
        replacementPlan = compile(replacement);
        replacementEngine.reconcile(*oldPlan, *replacementPlan, 100.0);
    }
    oldPlan.reset(); // The old SampleData is now freeable; no voice may read it.
    std::vector<float> replacementLeft(4), replacementRight(4);
    render(replacementEngine, replacementLeft, replacementRight, {}, *replacementPlan);
    assert(replacementEngine.activeVoiceCount() == 0);
    assert(std::all_of(replacementLeft.begin(), replacementLeft.end(), [](float value) { return value == 0.0f; }));

    // Corrupt input samples are silenced at the source, keeping output finite
    // without applying a downstream limiter that could disguise glitches.
    Document corrupt = makeDocument(4.0);
    auto badSample = std::make_shared<SampleData>();
    badSample->sampleRate = 100.0;
    badSample->rootKey = 60;
    badSample->left = { std::numeric_limits<float>::quiet_NaN(), 1.0f,
                        std::numeric_limits<float>::infinity(), 1.0f };
    badSample->right = badSample->left;
    corrupt.channels[0].sample = badSample;
    auto corruptSnapshot = compile(corrupt);
    SampleEngine finiteEngine;
    RenderEvent finiteOn = noteEvent(EventKind::noteOn, 900);
    std::array<RenderEvent, 1> finiteEvents { finiteOn };
    std::vector<float> finiteLeft(4), finiteRight(4);
    render(finiteEngine, finiteLeft, finiteRight, finiteEvents, *corruptSnapshot);
    assert(std::all_of(finiteLeft.begin(), finiteLeft.end(), [](float value) {
        return std::isfinite(value) && std::abs(value) < 2.0f;
    }));
    assert(std::all_of(finiteRight.begin(), finiteRight.end(), [](float value) {
        return std::isfinite(value) && std::abs(value) < 2.0f;
    }));
}

std::shared_ptr<SampleData> knownClapPcm() {
    // Deliberately non-sinusoidal, deterministic source data. This models a
    // decoded clap transient without relying on a copyrighted external asset.
    auto data = std::make_shared<SampleData>();
    data->sampleRate = 100.0;
    data->rootKey = 60; // C5 in the plug-in's piano-roll octave convention.
    data->left = { 0.125f, -0.75f, 0.50f, 0.875f, -0.25f, 0.375f, 0.0625f, -0.125f };
    data->right = data->left;
    return data;
}

void testLoadedPcmSequenceAndIndependentChordVoices() {
    constexpr float sqrtHalf = 0.70710678f;
    Document document = makeDocument(8.0);
    document.channels[0].sample = knownClapPcm();
    notes(document).notes.push_back(Note { 401, 0.0, 1.0, 60, 0, 1.0f });
    auto snapshot = compile(document);

    // A row note and the corresponding hand-held event must feed the same raw
    // loaded PCM path. At root key 60 the first fully attacked samples are the
    // source's consecutive samples, with no default one-pole coloration.
    Scheduler scheduler;
    std::array<RenderEvent, 16> scheduledEvents {};
    const int used = scheduler.process(*snapshot, HostContext { 0.0, 60.0, 100.0, 6, true, true }, scheduledEvents);
    assert(used == 1 && scheduledEvents[0].kind == EventKind::noteOn && scheduledEvents[0].noteId == 401);
    SampleEngine sequenced;
    SampleEngine handheld;
    std::vector<float> sequenceLeft(6), sequenceRight(6), handLeft(6), handRight(6);
    render(sequenced, sequenceLeft, sequenceRight, std::span<const RenderEvent>(scheduledEvents.data(), static_cast<std::size_t>(used)), *snapshot);
    RenderEvent handOn = noteEvent(EventKind::noteOn, 401, 60);
    handOn.modX = 0.5f;
    std::array<RenderEvent, 1> handEvents { handOn };
    render(handheld, handLeft, handRight, handEvents, *snapshot);
    for (std::size_t frame = 0; frame < sequenceLeft.size(); ++frame) {
        assert(std::abs(sequenceLeft[frame] - handLeft[frame]) < 1.0e-6f);
        assert(std::abs(sequenceRight[frame] - handRight[frame]) < 1.0e-6f);
    }
    const auto& pcm = *document.channels[0].sample;
    assert(std::abs(sequenceLeft[1] - pcm.left[1] * sqrtHalf) < 1.0e-6f);
    assert(std::abs(sequenceLeft[2] - pcm.left[2] * sqrtHalf) < 1.0e-6f);

    // An octave at the same root follows the actual sample-rate resampling
    // ratio (two source frames per output frame), rather than a shared voice or
    // an internally generated sine source.
    SampleEngine octave;
    RenderEvent octaveOn = noteEvent(EventKind::noteOn, 402, 72);
    octaveOn.modX = 0.5f;
    std::array<RenderEvent, 1> octaveEvents { octaveOn };
    std::vector<float> octaveLeft(3), octaveRight(3);
    render(octave, octaveLeft, octaveRight, octaveEvents, *snapshot);
    assert(std::abs(octaveLeft[1] - pcm.left[2] * sqrtHalf) < 1.0e-6f);

    // Simultaneous A/E/A events have three physical voices. The two A voices
    // advance at 2^(9/12), independently of the E at 2^(4/12); none shares the
    // other voice's pitch or start state.
    Document chordDocument = makeDocument(8.0);
    chordDocument.channels[0].sample = rampSample();
    notes(chordDocument).notes = {
        Note { 501, 0.0, 1.0, 69, 0, 1.0f }, // A
        Note { 502, 0.0, 1.0, 64, 0, 1.0f }, // E
        Note { 503, 0.0, 1.0, 69, 0, 1.0f }, // A
    };
    auto chordSnapshot = compile(chordDocument);
    Scheduler chordScheduler;
    std::array<RenderEvent, 16> chordEvents {};
    const int chordUsed = chordScheduler.process(*chordSnapshot, HostContext { 0.0, 60.0, 100.0, 4, true, true }, chordEvents);
    assert(chordUsed == 3);
    SampleEngine chord;
    std::vector<float> chordLeft(4), chordRight(4);
    render(chord, chordLeft, chordRight,
           std::span<const RenderEvent>(chordEvents.data(), static_cast<std::size_t>(chordUsed)), *chordSnapshot);
    assert(chord.activeVoiceCount() == 3);
    // By frame two the two A voices have advanced faster than E. The expected
    // PCM sum includes the engine's intentional linear interpolation.
    const float aPosition = 2.0f * static_cast<float>(std::exp2(9.0 / 12.0));
    const float ePosition = 2.0f * static_cast<float>(std::exp2(4.0 / 12.0));
    assert(std::abs(chordLeft[2] - (2.0f * aPosition + ePosition) * sqrtHalf) < 0.02f);
}

void testSchedulerPpqJitterSeekAndRepeatedStableOnsets() {
    Document document = makeDocument(4.0);
    notes(document).notes.push_back(Note { 601, 0.0, 3.0, 60, 0, 1.0f });
    auto snapshot = compile(document);

    // PPQ rounded by less than one sample must not repeatedly emit cleanup
    // offs/chase-ons. Exercise the common 44.1/48 kHz and 64/128/256 setups.
    for (const double rate : std::array<double, 2> { 44100.0, 48000.0 }) {
        for (const int frames : std::array<int, 3> { 64, 128, 256 }) {
            Scheduler scheduler;
            std::array<RenderEvent, 16> output {};
            const double beatsPerSample = 120.0 / (60.0 * rate);
            const double blockBeats = static_cast<double>(frames) * beatsPerSample;
            double expected = 0.0;
            for (int block = 0; block < 32; ++block) {
                const double rounding = block == 0 ? 0.0 : (block & 1 ? 0.49 : -0.49) * beatsPerSample;
                const int count = scheduler.process(*snapshot,
                    HostContext { expected + rounding, 120.0, rate, frames, true, true }, output);
                if (block == 0) {
                    assert(count == 1 && output[0].kind == EventKind::noteOn);
                    assert(scheduler.discontinuityDetected());
                } else {
                    assert(count == 0);
                    assert(!scheduler.discontinuityDetected());
                }
                expected += blockBeats;
            }
        }
    }

    Scheduler seekScheduler;
    std::array<RenderEvent, 16> seekEvents {};
    assert(seekScheduler.process(*snapshot, HostContext { 0.0, 120.0, 48000.0, 128, true, true }, seekEvents) == 1);
    // Two beats is thousands of samples from the predicted PPQ and is a real
    // seek. Its cleanup off and chased onset make the state rebuild explicit.
    const int seekCount = seekScheduler.process(*snapshot, HostContext { 2.0, 120.0, 48000.0, 128, true, true }, seekEvents);
    assert(seekScheduler.discontinuityDetected());
    assert(seekCount >= 2 && seekEvents[0].kind == EventKind::noteOff && seekEvents[1].kind == EventKind::noteOn);

    // A forward jump that happens to land at the same pattern phase is still a
    // seek, not a pattern-relative host wrap or PPQ rounding artifact.
    Scheduler wholePatternSeek;
    (void) wholePatternSeek.process(*snapshot, HostContext { 0.0, 120.0, 48000.0, 128, true, true }, seekEvents);
    const double predicted = 128.0 * 120.0 / (60.0 * 48000.0);
    (void) wholePatternSeek.process(*snapshot,
        HostContext { predicted + snapshot->patternLength, 120.0, 48000.0, 128, true, true }, seekEvents);
    assert(wholePatternSeek.discontinuityDetected());

    // Even if a consumer does not yet use discontinuityDetected() to panic
    // before chase-ons, matching stable-ID retriggers retire their old one-shot
    // instances. Repeated genuine rebuilds therefore cannot fill 128 slots.
    SampleEngine engine;
    Scheduler repeatedScheduler;
    std::array<RenderEvent, 16> repeatedEvents {};
    std::vector<float> left(64), right(64);
    int repeated = repeatedScheduler.process(*snapshot, HostContext { 0.0, 120.0, 44100.0, 64, true, true }, repeatedEvents);
    render(engine, left, right, std::span<const RenderEvent>(repeatedEvents.data(), static_cast<std::size_t>(repeated)), *snapshot, 44100.0, 120.0);
    for (int attempt = 0; attempt < 256; ++attempt) {
        std::fill(left.begin(), left.end(), 0.0f);
        std::fill(right.begin(), right.end(), 0.0f);
        repeated = repeatedScheduler.process(*snapshot, HostContext { 0.5, 120.0, 44100.0, 64, true, true }, repeatedEvents);
        assert(repeatedScheduler.discontinuityDetected());
        render(engine, left, right, std::span<const RenderEvent>(repeatedEvents.data(), static_cast<std::size_t>(repeated)), *snapshot, 44100.0, 120.0);
        assert(engine.activeVoiceCount() < 8);
    }
}

void testLivePreviewOneShotOffReleasesBothReservedIdBits() {
    Document document = makeDocument();
    auto snapshot = compile(document);
    for (const Id liveId : std::array<Id, 2> { (Id { 1 } << 62) | 17U, (Id { 1 } << 63) | 23U }) {
        SampleEngine engine;
        std::vector<float> before(4), beforeRight(4), released(1), releasedRight(1);
        RenderEvent on = noteEvent(EventKind::noteOn, liveId);
        std::array<RenderEvent, 1> onEvents { on };
        render(engine, before, beforeRight, onEvents, *snapshot);
        assert(engine.activeVoiceCount() == 1);
        RenderEvent off = noteEvent(EventKind::noteOff, liveId);
        std::array<RenderEvent, 1> offEvents { off };
        render(engine, released, releasedRight, offEvents, *snapshot);
        // At the test rate, the bounded click ramp is one frame. A normal
        // sequenced one-shot remains covered by testOneShotAudioPanAndOffEligibility.
        assert(engine.activeVoiceCount() == 0);
    }
}

void testOneShotAudioPanAndOffEligibility() {
    Document document = makeDocument();
    auto snapshot = compile(document);
    SampleEngine engine;
    std::vector<float> left(16), right(16);
    RenderEvent on = noteEvent(EventKind::noteOn, 1, 60, 0);
    on.pan = 1.0f;
    std::array<RenderEvent, 1> events { on };
    render(engine, left, right, events, *snapshot);
    const float leftEnergy = std::accumulate(left.begin(), left.end(), 0.0f,
        [](float total, float value) { return total + std::abs(value); });
    const float rightEnergy = std::accumulate(right.begin(), right.end(), 0.0f,
        [](float total, float value) { return total + std::abs(value); });
    assert(rightEnergy > 0.0f);
    assert(rightEnergy > leftEnergy * 100.0f);

    std::fill(left.begin(), left.end(), 0.0f);
    std::fill(right.begin(), right.end(), 0.0f);
    RenderEvent off = noteEvent(EventKind::noteOff, 1);
    std::array<RenderEvent, 1> offEvents { off };
    render(engine, left, right, offEvents, *snapshot);
    // A one-shot keeps sounding after its note end, but slides can no longer
    // target it (checked in the subsequent isolation test).
    assert(engine.activeVoiceCount() == 1);
    assert(std::any_of(right.begin(), right.end(), [](float value) { return std::abs(value) > 0.0f; }));
}

void testSlideRulesAndResampling() {
    Document document = makeDocument();
    auto snapshot = compile(document);

    // A lone slide is silent and never creates a voice.
    SampleEngine lone;
    std::vector<float> left(8), right(8);
    RenderEvent slide = noteEvent(EventKind::slide, 900, 72, 1);
    slide.slideBeats = 1.0;
    std::array<RenderEvent, 1> loneEvents { slide };
    render(lone, left, right, loneEvents, *snapshot);
    assert(lone.activeVoiceCount() == 0);
    assert(std::all_of(left.begin(), left.end(), [](float value) { return value == 0.0f; }));

    // Two held chord voices slide by the interval from the chord top (64) to
    // 72. Their resampling ratios are 2^(8/12) and 2, not two copies of 2.
    SampleEngine chord;
    std::fill(left.begin(), left.end(), 0.0f);
    std::fill(right.begin(), right.end(), 0.0f);
    RenderEvent first = noteEvent(EventKind::noteOn, 1, 60, 1);
    RenderEvent second = noteEvent(EventKind::noteOn, 2, 64, 1);
    RenderEvent instant = noteEvent(EventKind::slide, 3, 72, 1);
    instant.slideBeats = 0.0;
    std::array<RenderEvent, 3> chordEvents { first, second, instant };
    render(chord, left, right, chordEvents, *snapshot);
    const float expected = static_cast<float>((std::exp2(8.0 / 12.0) + 2.0) * std::sqrt(0.5));
    assert(std::abs(left[1] - expected) < 0.02f);
    assert(chord.activeVoiceCount() == 2); // slide did not restart either voice

    // Color isolation: a group-2 held note ignores group-1 slide data.
    SampleEngine isolated;
    std::fill(left.begin(), left.end(), 0.0f);
    std::fill(right.begin(), right.end(), 0.0f);
    RenderEvent groupTwo = noteEvent(EventKind::noteOn, 4, 60, 2);
    RenderEvent wrongGroup = noteEvent(EventKind::slide, 5, 96, 1);
    wrongGroup.slideBeats = 0.0;
    std::array<RenderEvent, 2> isolationEvents { groupTwo, wrongGroup };
    render(isolated, left, right, isolationEvents, *snapshot);
    assert(std::abs(left[1] - std::sqrt(0.5f)) < 0.02f);

    // Channel isolation is independent of color isolation.
    Document dualDocument = makeDocument();
    Channel secondChannel = dualDocument.channels.front();
    secondChannel.id = 11;
    dualDocument.channels.push_back(secondChannel);
    dualDocument.patterns.front().sequences.push_back(Sequence { 11, {} });
    auto dualSnapshot = compile(dualDocument);
    SampleEngine otherChannel;
    std::fill(left.begin(), left.end(), 0.0f);
    std::fill(right.begin(), right.end(), 0.0f);
    RenderEvent channelZero = noteEvent(EventKind::noteOn, 6, 60, 1);
    RenderEvent channelOneSlide = noteEvent(EventKind::slide, 7, 96, 1);
    channelOneSlide.channel = 1;
    channelOneSlide.slideBeats = 0.0;
    std::array<RenderEvent, 2> channelIsolationEvents { channelZero, channelOneSlide };
    render(otherChannel, left, right, channelIsolationEvents, *dualSnapshot);
    assert(std::abs(left[1] - std::sqrt(0.5f)) < 0.02f);

    // Slide property values ramp along with pitch. At the end of a one-beat
    // velocity slide, identical resampling has approximately the target half
    // gain; a pan slide has moved overwhelmingly to the right output.
    SampleEngine velocityRamp;
    SampleEngine velocityControl;
    std::vector<float> targetLeft(100), targetRight(100), controlLeft(100), controlRight(100);
    RenderEvent velocityOn = noteEvent(EventKind::noteOn, 8, 60, 3);
    RenderEvent velocitySlide = noteEvent(EventKind::slide, 9, 60, 3);
    velocitySlide.velocity = 0.5f;
    velocitySlide.slideBeats = 1.0;
    std::array<RenderEvent, 2> velocityEvents { velocityOn, velocitySlide };
    std::array<RenderEvent, 1> controlEvents { velocityOn };
    render(velocityRamp, targetLeft, targetRight, velocityEvents, *snapshot);
    render(velocityControl, controlLeft, controlRight, controlEvents, *snapshot);
    const float velocityRatio = targetLeft.back() / controlLeft.back();
    assert(velocityRatio > 0.48f && velocityRatio < 0.53f);

    SampleEngine panRamp;
    std::vector<float> panLeft(100), panRight(100);
    RenderEvent panOn = noteEvent(EventKind::noteOn, 10, 60, 5);
    panOn.pan = -1.0f;
    RenderEvent panSlide = noteEvent(EventKind::slide, 11, 60, 5);
    panSlide.pan = 1.0f;
    panSlide.slideBeats = 1.0;
    std::array<RenderEvent, 2> panEvents { panOn, panSlide };
    render(panRamp, panLeft, panRight, panEvents, *snapshot);
    assert(panRight.back() > panLeft.back() * 5.0f);

    // A slide processed in a later render block updates the existing voice in
    // place. Its first sample therefore continues at source position 10 rather
    // than restarting at source position zero.
    SampleEngine continuity;
    std::vector<float> before(10), beforeRight(10), continued(2), continuedRight(2);
    RenderEvent continuityOn = noteEvent(EventKind::noteOn, 12, 60, 6);
    std::array<RenderEvent, 1> continuityOnEvents { continuityOn };
    render(continuity, before, beforeRight, continuityOnEvents, *snapshot);
    RenderEvent continuitySlide = noteEvent(EventKind::slide, 13, 60, 6);
    continuitySlide.slideBeats = 1.0;
    std::array<RenderEvent, 1> continuitySlideEvents { continuitySlide };
    render(continuity, continued, continuedRight, continuitySlideEvents, *snapshot);
    assert(continuity.activeVoiceCount() == 1);
    assert(std::abs(continued[0] - 10.0f * std::sqrt(0.5f)) < 0.02f);

    // A positive-duration slide ramps rather than jumping: its later ramp
    // increment is much larger than its earliest increment. An off truncates
    // eligibility while retaining the one-shot voice.
    SampleEngine ramp;
    std::vector<float> pre(20), preRight(20);
    RenderEvent rampOn = noteEvent(EventKind::noteOn, 20, 60, 4);
    RenderEvent rampSlide = noteEvent(EventKind::slide, 21, 72, 4);
    rampSlide.slideBeats = 1.0; // 100 frames at 60 bpm / 100 Hz
    std::array<RenderEvent, 2> rampEvents { rampOn, rampSlide };
    render(ramp, pre, preRight, rampEvents, *snapshot);
    const float early = pre[2] - pre[1];
    const float late = pre[19] - pre[18];
    assert(late > early);
    RenderEvent rampOff = noteEvent(EventKind::noteOff, 20, 60, 4);
    std::vector<float> after(4), afterRight(4);
    std::array<RenderEvent, 1> offEvents { rampOff };
    render(ramp, after, afterRight, offEvents, *snapshot);
    assert(ramp.activeVoiceCount() == 1);
    // A slide after ordinary note end cannot affect the still-audible one-shot.
    RenderEvent ignored = noteEvent(EventKind::slide, 22, 110, 4);
    ignored.slideBeats = 0.0;
    std::fill(after.begin(), after.end(), 0.0f);
    std::fill(afterRight.begin(), afterRight.end(), 0.0f);
    std::array<RenderEvent, 1> ignoredEvents { ignored };
    render(ramp, after, afterRight, ignoredEvents, *snapshot);
    assert(ramp.activeVoiceCount() == 1);
}

void testPortamentoNewVoicePitchRamps() {
    // Adding the flag last preserves old aggregate RenderEvent initialization,
    // including its sourceOrder field.
    const RenderEvent legacy { EventKind::slide, 7, 3, 65, 2, 99, 0.75f, -0.25f,
                               0.1f, 0.6f, 0.2f, 1.5, 42 };
    assert(legacy.sourceOrder == 42 && !legacy.portamento && !legacy.forceRelease);

    Document bounds = makeDocument();
    bounds.channels[0].portamentoSeconds = -4.0;
    normalize(bounds);
    assert(std::abs(bounds.channels[0].portamentoSeconds - 0.001) < eps);
    bounds.channels[0].portamentoSeconds = 8.0;
    normalize(bounds);
    assert(std::abs(bounds.channels[0].portamentoSeconds - 2.0) < eps);
    bounds.channels[0].portamentoSeconds = 8.0; // compile also protects unnormalised callers.
    auto boundedPlan = compile(bounds);
    assert(std::abs(boundedPlan->channels[0].portamentoSeconds - 2.0) < eps);

    Document document = makeDocument();
    document.channels[0].portamentoSeconds = 0.05; // five frames at the test rate.
    Note flagged { 101, 1.0, 1.0, 72, 1, 1.0f };
    flagged.portamento = true;
    notes(document).notes.push_back(flagged);
    auto snapshot = compile(document);
    assert(snapshot->events.size() == 2);
    assert(snapshot->events[0].event.portamento);
    assert(snapshot->events[0].event.sourceOrder == 0);
    assert(snapshot->events[1].event.portamento); // eventFor also serves the matching off/chase path.

    SampleEngine engine;
    std::vector<float> left(1), right(1);
    RenderEvent first = noteEvent(EventKind::noteOn, 100, 60, 1);
    first.finePitch = 0.25f;
    std::array<RenderEvent, 1> firstEvents { first };
    render(engine, left, right, firstEvents, *snapshot);
    assert(std::abs(TestEngineAccess::pitchFor(engine, 100) - 60.25) < eps);

    RenderEvent porta = noteEvent(EventKind::noteOn, 101, 72, 1);
    porta.portamento = true;
    std::array<RenderEvent, 1> portaEvents { porta };
    render(engine, left, right, portaEvents, *snapshot);
    // The original voice remains independently audible; this is intentionally
    // not a global mono/legato allocator.
    assert(engine.activeVoiceCount() == 2);
    assert(std::abs(TestEngineAccess::targetPitchFor(engine, 101) - 72.0) < eps);
    assert(std::abs(TestEngineAccess::pitchFor(engine, 101) - (60.25 + (72.0 - 60.25) / 5.0)) < eps);
    assert(TestEngineAccess::rampFramesFor(engine, 101) == 4);

    // Compatible live edits preserve an in-flight portamento rather than
    // restarting it, just like an existing FL-style slide.
    Document edited = document;
    ++edited.revision;
    edited.channels[0].name = "Compatible glide edit";
    auto revised = compile(edited);
    const double beforeEditPitch = TestEngineAccess::pitchFor(engine, 101);
    const std::int64_t beforeEditFrames = TestEngineAccess::rampFramesFor(engine, 101);
    engine.reconcile(*snapshot, *revised, 100.0);
    assert(std::abs(TestEngineAccess::pitchFor(engine, 101) - beforeEditPitch) < eps);
    assert(TestEngineAccess::rampFramesFor(engine, 101) == beforeEditFrames);

    std::vector<float> tail(4), tailRight(4);
    render(engine, tail, tailRight, {}, *revised);
    assert(std::abs(TestEngineAccess::pitchFor(engine, 101) - 72.0) < eps);
    assert(TestEngineAccess::rampFramesFor(engine, 101) == 0);

    // A live FL slide changes the current source voice pitch. The following
    // portamento uses that actual pitch, not the stale note-on target cache.
    SampleEngine movingReference;
    RenderEvent moving = noteEvent(EventKind::noteOn, 110, 60, 2);
    RenderEvent nativeSlide = noteEvent(EventKind::slide, 111, 72, 2);
    nativeSlide.slideBeats = 1.0; // 100 frames at the test tempo/rate.
    std::array<RenderEvent, 2> movingEvents { moving, nativeSlide };
    std::vector<float> movingOut(10), movingRight(10);
    render(movingReference, movingOut, movingRight, movingEvents, *snapshot);
    const double activeReference = TestEngineAccess::pitchFor(movingReference, 110);
    RenderEvent fromMoving = noteEvent(EventKind::noteOn, 112, 84, 2);
    fromMoving.portamento = true;
    std::array<RenderEvent, 1> fromMovingEvents { fromMoving };
    std::vector<float> oneFrame(1), oneFrameRight(1);
    render(movingReference, oneFrame, oneFrameRight, fromMovingEvents, *snapshot);
    assert(std::abs(TestEngineAccess::pitchFor(movingReference, 112)
                    - (activeReference + (84.0 - activeReference) / 5.0)) < eps);

    // Native FL slides remain the higher-priority controller event when both
    // occur at an onset: it updates the new independent voice and the older
    // matching voice rather than leaving the portamento ramp in place.
    SampleEngine nativeOverrides;
    RenderEvent nativeBase = noteEvent(EventKind::noteOn, 115, 60, 7);
    std::array<RenderEvent, 1> nativeBaseEvents { nativeBase };
    render(nativeOverrides, oneFrame, oneFrameRight, nativeBaseEvents, *snapshot);
    RenderEvent overriddenPorta = noteEvent(EventKind::noteOn, 116, 72, 7);
    overriddenPorta.portamento = true;
    RenderEvent overrideSlide = noteEvent(EventKind::slide, 117, 84, 7);
    overrideSlide.slideBeats = 0.02; // two frames: replaces the five-frame glide.
    std::array<RenderEvent, 2> overrideEvents { overriddenPorta, overrideSlide };
    render(nativeOverrides, oneFrame, oneFrameRight, overrideEvents, *snapshot);
    assert(std::abs(TestEngineAccess::targetPitchFor(nativeOverrides, 116) - 84.0) < eps);
    assert(TestEngineAccess::rampFramesFor(nativeOverrides, 116) == 1);

    // No prior pitch is shared across colour groups, channel rows, or an
    // explicit panic. Those notes start at their own target pitch.
    SampleEngine colorIsolated;
    RenderEvent colorSource = noteEvent(EventKind::noteOn, 120, 60, 3);
    std::array<RenderEvent, 1> colorSourceEvents { colorSource };
    render(colorIsolated, oneFrame, oneFrameRight, colorSourceEvents, *snapshot);
    RenderEvent otherColor = noteEvent(EventKind::noteOn, 121, 72, 4);
    otherColor.portamento = true;
    std::array<RenderEvent, 1> otherColorEvents { otherColor };
    render(colorIsolated, oneFrame, oneFrameRight, otherColorEvents, *snapshot);
    assert(std::abs(TestEngineAccess::pitchFor(colorIsolated, 121) - 72.0) < eps);
    assert(TestEngineAccess::rampFramesFor(colorIsolated, 121) == 0);
    colorIsolated.allNotesOff();
    RenderEvent afterPanic = noteEvent(EventKind::noteOn, 122, 67, 3);
    afterPanic.portamento = true;
    std::array<RenderEvent, 1> afterPanicEvents { afterPanic };
    render(colorIsolated, oneFrame, oneFrameRight, afterPanicEvents, *snapshot);
    assert(std::abs(TestEngineAccess::pitchFor(colorIsolated, 122) - 67.0) < eps);
    assert(TestEngineAccess::rampFramesFor(colorIsolated, 122) == 0);

    Document dual = makeDocument();
    dual.channels[0].portamentoSeconds = 0.05;
    Channel second = dual.channels[0];
    second.id = 11;
    dual.channels.push_back(second);
    dual.patterns.front().sequences.push_back(Sequence { second.id, {} });
    auto dualSnapshot = compile(dual);
    SampleEngine channelIsolated;
    RenderEvent rowZero = noteEvent(EventKind::noteOn, 130, 60, 5);
    std::array<RenderEvent, 1> rowZeroEvents { rowZero };
    render(channelIsolated, oneFrame, oneFrameRight, rowZeroEvents, *dualSnapshot);
    RenderEvent rowOne = noteEvent(EventKind::noteOn, 131, 72, 5);
    rowOne.channel = 1;
    rowOne.portamento = true;
    std::array<RenderEvent, 1> rowOneEvents { rowOne };
    render(channelIsolated, oneFrame, oneFrameRight, rowOneEvents, *dualSnapshot);
    assert(std::abs(TestEngineAccess::pitchFor(channelIsolated, 131) - 72.0) < eps);
    assert(TestEngineAccess::rampFramesFor(channelIsolated, 131) == 0);
}

void testSelectedLoopSchedulerAndPatternVoiceRelease() {
    // A DAW's 8-beat cycle is deliberately shorter than this 16-beat score.
    // The three exact-zero notes model the chord that previously disappeared
    // at a loop point; a note at beat 8 must never be heard in [0, 8).
    Document document = makeDocument(16.0);
    notes(document).notes = {
        Note { 801, 0.0, 8.0, 60, 0, 1.0f },
        Note { 802, 0.0, 8.0, 64, 0, 1.0f },
        Note { 803, 0.0, 8.0, 67, 0, 1.0f },
        Note { 804, 8.0, 1.0, 72, 0, 1.0f },
    };
    auto snapshot = compile(document);
    Scheduler scheduler;
    std::array<RenderEvent, 32> output {};
    HostContext context { 0.0, 60.0, 100.0, 750, true, true, true, 0.0, 8.0 };
    int count = scheduler.process(*snapshot, context, output);
    assert(count == 3 && scheduler.discontinuityDetected());
    for (int index = 0; index < 3; ++index)
        assert(output[static_cast<std::size_t>(index)].kind == EventKind::noteOn
            && output[static_cast<std::size_t>(index)].noteId == static_cast<Id>(801 + index)
            && output[static_cast<std::size_t>(index)].sampleOffset == 0);

    // The selected-loop boundary lands halfway through this callback. Every
    // clipped off is sorted before the new exact-zero chord onset.
    context.beat = 7.5;
    context.frames = 100;
    count = scheduler.process(*snapshot, context, output);
    assert(count == 6 && !scheduler.discontinuityDetected());
    for (int index = 0; index < 3; ++index) {
        assert(output[static_cast<std::size_t>(index)].kind == EventKind::noteOff
            && output[static_cast<std::size_t>(index)].forceRelease
            && output[static_cast<std::size_t>(index)].noteId == static_cast<Id>(801 + index)
            && output[static_cast<std::size_t>(index)].sampleOffset == 50);
        assert(output[static_cast<std::size_t>(index + 3)].kind == EventKind::noteOn
            && output[static_cast<std::size_t>(index + 3)].noteId == static_cast<Id>(801 + index)
            && output[static_cast<std::size_t>(index + 3)].sampleOffset == 50);
    }
    assert(std::none_of(output.begin(), output.begin() + count,
                        [](const RenderEvent& event) { return event.noteId == 804; }));

    // Wrapped PPQ can be rounded by a fraction of a sample. It remains the
    // scheduler's continuous timeline, then the following 8-beat wrap repeats
    // the exact-zero chord without a transport discontinuity.
    context.beat = 0.5 + 0.4 * 0.01;
    context.frames = 750;
    assert(scheduler.process(*snapshot, context, output) == 0);
    assert(!scheduler.discontinuityDetected());
    context.beat = 0.0;
    context.frames = 1;
    count = scheduler.process(*snapshot, context, output);
    assert(count == 6 && !scheduler.discontinuityDetected());
    for (int index = 0; index < 3; ++index) {
        assert(output[static_cast<std::size_t>(index)].kind == EventKind::noteOff);
        assert(output[static_cast<std::size_t>(index + 3)].kind == EventKind::noteOn
            && output[static_cast<std::size_t>(index + 3)].noteId == static_cast<Id>(801 + index));
    }

    // An arbitrary selected score range can cross the pattern's end. Beat 12
    // and the wrapped beat 0 (score coordinate 16) are included; beat 8 is not.
    Document crossing = makeDocument(16.0);
    notes(crossing).notes = {
        Note { 810, 12.0, 4.0, 60, 0, 1.0f },
        Note { 811, 0.0, 4.0, 64, 0, 1.0f },
        Note { 812, 8.0, 1.0, 67, 0, 1.0f },
    };
    auto crossingSnapshot = compile(crossing);
    Scheduler crossingScheduler;
    HostContext crossContext { 12.0, 60.0, 100.0, 401, true, true, true, 12.0, 20.0 };
    count = crossingScheduler.process(*crossingSnapshot, crossContext, output);
    assert(count == 3);
    assert(output[0].kind == EventKind::noteOn && output[0].noteId == 810 && output[0].sampleOffset == 0);
    assert(output[1].kind == EventKind::noteOff && output[1].noteId == 810 && output[1].sampleOffset == 400);
    assert(output[2].kind == EventKind::noteOn && output[2].noteId == 811 && output[2].sampleOffset == 400);
    assert(std::none_of(output.begin(), output.begin() + count,
                        [](const RenderEvent& event) { return event.noteId == 812; }));
    crossContext.beat = 16.01;
    crossContext.frames = 400;
    count = crossingScheduler.process(*crossingSnapshot, crossContext, output);
    assert(count == 2);
    assert(output[0].kind == EventKind::noteOff && output[0].noteId == 811 && output[0].forceRelease
        && output[0].sampleOffset == 399);
    assert(output[1].kind == EventKind::noteOn && output[1].noteId == 810 && output[1].sampleOffset == 399);
    // Editing the effective range creates one controlled rebuild, without
    // rewriting the compiled source notes.
    crossContext.loopEnd = 18.0;
    (void) crossingScheduler.process(*crossingSnapshot, crossContext, output);
    assert(crossingScheduler.discontinuityDetected());
    assert(crossingSnapshot->notes[0][0].start == 12.0 && crossingSnapshot->notes[0][1].start == 0.0);

    // A selected range may span more than one original pattern period.
    Scheduler longWindow;
    HostContext longContext { 0.0, 60.0, 100.0, 2001, true, true, true, 0.0, 20.0 };
    count = longWindow.process(*snapshot, longContext, output);
    const int longOns = static_cast<int>(std::count_if(output.begin(), output.begin() + count,
        [](const RenderEvent& event) { return event.kind == EventKind::noteOn && event.noteId == 801; }));
    assert(longOns == 3); // score 0, score 16, and fresh score 0 at loop end 20.

    // Rebuild cleanup is a short envelope fade for sequencer voices only: it
    // neither hard-panics nor breaks a live keyboard portamento reference.
    SampleEngine engine;
    const Id liveOne = (Id { 1 } << 62) | 801U;
    const Id liveTwo = (Id { 1 } << 62) | 802U;
    RenderEvent patternOn = noteEvent(EventKind::noteOn, 900, 60, 0);
    RenderEvent liveOn = noteEvent(EventKind::noteOn, liveOne, 60, 1);
    std::array<RenderEvent, 2> startEvents { patternOn, liveOn };
    std::vector<float> before(4), beforeRight(4), faded(1), fadedRight(1);
    render(engine, before, beforeRight, startEvents, *snapshot);
    engine.releasePatternVoices(100.0);
    assert(TestEngineAccess::releasingFor(engine, 900));
    assert(!TestEngineAccess::releasingFor(engine, liveOne));
    render(engine, faded, fadedRight, {}, *snapshot);
    assert(faded[0] > before.back()); // tail advances normally; no abrupt zero/pop.
    assert(engine.activeVoiceCount() == 1); // only the live keyboard voice remains.
    RenderEvent livePortamento = noteEvent(EventKind::noteOn, liveTwo, 72, 1);
    livePortamento.portamento = true;
    std::array<RenderEvent, 1> livePortamentoEvents { livePortamento };
    std::vector<float> oneFrame(1), oneFrameRight(1);
    render(engine, oneFrame, oneFrameRight, livePortamentoEvents, *snapshot);
    assert(TestEngineAccess::pitchFor(engine, liveTwo) > 60.0
        && TestEngineAccess::pitchFor(engine, liveTwo) < 72.0);
}

void testSelectedTransforms() {
    std::vector<Note> source {
        Note { 1, 0.13, 1.0, 60, 0, 0.5f },
        Note { 2, 0.25, 0.5, 64, 0, 0.6f },
        Note { 3, 1.0, 0.25, 67, 0, 0.7f },
    };
    const std::array<Id, 1> onlyFirst { 1 };
    Id nextId = 100;
    quickChop(source, onlyFirst, 0.25, nextId);
    assert(source.size() == 6);
    assert(source[0].id == 1 && std::abs(source[0].length - 0.25) < eps);
    assert(source[4].id == 2 && source[4].start == 0.25); // unselected unchanged
    assert(source[1].id == 100 && source[3].id == 102);

    std::vector<Note> quantized {
        Note { 10, 0.13, 0.31, 60, 0, 0.5f },
        Note { 11, 0.17, 0.41, 64, 0, 0.6f },
    };
    const std::array<Id, 1> selection { 10 };
    quantize(quantized, selection, 0.25, 1.0f);
    assert(std::abs(quantized[0].start - 0.25) < eps);
    assert(std::abs(quantized[1].start - 0.17) < eps);

    std::vector<Note> chord {
        Note { 20, 0.0, 1.0, 67, 0, 0.5f },
        Note { 21, 0.0, 1.0, 60, 0, 0.5f },
        Note { 22, 0.0, 1.0, 64, 0, 0.5f },
        Note { 23, 0.0, 1.0, 80, 0, 0.5f },
    };
    const std::array<Id, 3> chordSelection { 20, 21, 22 };
    strum(chord, chordSelection, 0.1, 0.1f);
    assert(std::abs(chord[1].start - 0.0) < eps); // lowest pitch first
    assert(std::abs(chord[2].start - 0.1) < eps);
    assert(std::abs(chord[0].start - 0.2) < eps);
    assert(chord[3].start == 0.0); // unselected untouched

    Id arpId = 200;
    arpeggiate(chord, chordSelection, 0.25, arpId);
    assert(std::any_of(chord.begin(), chord.end(), [](const Note& note) { return note.id == 23; }));
    assert(std::any_of(chord.begin(), chord.end(), [](const Note& note) { return note.id >= 200; }));

    std::vector<Note> melody {
        Note { 30, 0.0, 0.1, 60 }, Note { 31, 0.5, 0.1, 62 }, Note { 32, 1.0, 0.1, 64 },
    };
    const std::array<Id, 2> legatoSelection { 30, 31 };
    quickLegato(melody, legatoSelection);
    assert(std::abs(melody[0].length - 0.5) < eps);
    assert(std::abs(melody[2].length - 0.1) < eps);
}

void testSampleCutItself() {
    auto document = makeDocument();
    document.channels[0].cutItself = true;
    auto snapshot = compile(document);
    SampleEngine mono;
    std::vector<float> left(8), right(8);
    auto first = noteEvent(EventKind::noteOn, 8101, 60, 0);
    render(mono, left, right, std::span<const RenderEvent>(&first, 1), *snapshot);
    assert(mono.activeVoiceCount() == 1);
    auto slide = noteEvent(EventKind::slide, 8102, 64, 0); slide.slideBeats = 1.0;
    render(mono, left, right, std::span<const RenderEvent>(&slide, 1), *snapshot);
    assert(mono.activeVoiceCount() == 1); // A slide is not a trigger/choke.
    auto second = noteEvent(EventKind::noteOn, 8103, 67, 1);
    render(mono, left, right, std::span<const RenderEvent>(&second, 1), *snapshot);
    assert(mono.activeVoiceCount() == 1); // Cut across pitch/color, not just same ID.
    assert(std::abs(TestEngineAccess::pitchFor(mono, 8103) - 67.0) < eps);

    document.channels[0].cutItself = false; snapshot = compile(document);
    SampleEngine poly;
    render(poly, left, right, std::span<const RenderEvent>(&first, 1), *snapshot);
    render(poly, left, right, std::span<const RenderEvent>(&second, 1), *snapshot);
    assert(poly.activeVoiceCount() == 2);

    document.channels[0].cutItself = true;
    Channel other = document.channels[0]; other.id = 11; document.channels.push_back(other);
    document.patterns[0].sequences.push_back(Sequence { 11, {} }); snapshot = compile(document);
    SampleEngine isolated;
    render(isolated, left, right, std::span<const RenderEvent>(&first, 1), *snapshot);
    auto otherOn = second; otherOn.channel = 1;
    render(isolated, left, right, std::span<const RenderEvent>(&otherOn, 1), *snapshot);
    assert(isolated.activeVoiceCount() == 2); // No cross-channel choke.

    SampleEngine porta;
    render(porta, left, right, std::span<const RenderEvent>(&first, 1), *snapshot);
    auto glide = noteEvent(EventKind::noteOn, 8104, 72, 0); glide.portamento = true;
    std::vector<float> shortLeft(2), shortRight(2);
    render(porta, shortLeft, shortRight, std::span<const RenderEvent>(&glide, 1), *snapshot);
    assert(porta.activeVoiceCount() == 1);
    assert(TestEngineAccess::pitchFor(porta, 8104) > 60.0 && TestEngineAccess::pitchFor(porta, 8104) < 72.0);
    assert(std::abs(TestEngineAccess::targetPitchFor(porta, 8104) - 72.0) < eps);
}
void testBoundaryOffAndDisabledOutput() {
    auto document = makeDocument(1.0);
    notes(document).notes.push_back(Note { 501, 0.0, 1.0, 60, 0, 1.0f });
    auto snapshot = compile(document);
    Scheduler scheduler; std::array<RenderEvent, 16> output{};
    scheduler.process(*snapshot, HostContext{0, 60, 100, 100, true, true}, output);
    const int count = scheduler.process(*snapshot, HostContext{1, 60, 100, 20, true, true}, output);
    assert(count >= 2 && output[0].kind == EventKind::noteOff && output[0].sampleOffset == 0);
    assert(output[1].kind == EventKind::noteOn && output[1].sampleOffset == 0);
    document.channels[0].outputPair = 3;
    snapshot = compile(document);
    std::array<float, 8> l{}, r{};
    std::array<float*, outputPairs * 2> pointers{}; pointers[0] = l.data(); pointers[1] = r.data();
    auto event = noteEvent(EventKind::noteOn, 502);
    SampleEngine engine; engine.render(pointers.data(), outputPairs * 2, 8, std::span<const RenderEvent>(&event, 1), *snapshot, 100, 60);
    assert(std::accumulate(l.begin(), l.end(), 0.0f) > 0.0f);
}
} // namespace

int main() {
    testInitialDocumentAndExplicitDemo();
    testCompileAndTiming();
    testLoopStopRevisionAndOverflow();
    testAcceptRevisionDoesNotSeek();
    testLiveEditReconciliation();
    testLoadedPcmSequenceAndIndependentChordVoices();
    testSchedulerPpqJitterSeekAndRepeatedStableOnsets();
    testLivePreviewOneShotOffReleasesBothReservedIdBits();
    testOneShotAudioPanAndOffEligibility();
    testSlideRulesAndResampling();
    testPortamentoNewVoicePitchRamps();
    testSelectedLoopSchedulerAndPatternVoiceRelease();
    testSelectedTransforms();
    testSampleCutItself();
    testBoundaryOffAndDisabledOutput();
    std::cout << "EngineTests: all assertions passed\n";
    return 0;
}
