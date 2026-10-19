#include "Engine.h"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>

namespace prism {
namespace {
constexpr double kMinPatternLength = 1.0e-6;
constexpr double kEventEpsilon = 1.0e-10;
constexpr float kPi = 3.14159265358979323846f;
constexpr double kClickRampSeconds = 0.003;
constexpr double kEditRampSeconds = 0.008;
constexpr double kMinPortamentoSeconds = 0.001;
constexpr double kMaxPortamentoSeconds = 2.0;
// The processor reserves either high bit for external MIDI/live audition IDs.
// Pattern-note IDs never use these bits, so they remain reconcile-able by their
// stable document IDs.
constexpr Id kLiveVoiceIdMask = (Id { 1 } << 62) | (Id { 1 } << 63);
// Hosts commonly round PPQ to a handful of decimal places. A few sample
// periods absorbs that rounding while staying far below an audio block, so a
// real seek still rebuilds deterministic state.
constexpr double kTransportJitterSamples = 4.0;

[[nodiscard]] bool finite(double value) noexcept { return std::isfinite(value); }
[[nodiscard]] bool finite(float value) noexcept { return std::isfinite(value); }

[[nodiscard]] float clamp01(float value) noexcept {
    return std::clamp(finite(value) ? value : 0.0f, 0.0f, 1.0f);
}

[[nodiscard]] float clampPan(float value) noexcept {
    return std::clamp(finite(value) ? value : 0.0f, -1.0f, 1.0f);
}

[[nodiscard]] double normalizedPortamentoSeconds(double value) noexcept {
    return std::clamp(finite(value) ? value : 0.1, kMinPortamentoSeconds, kMaxPortamentoSeconds);
}

[[nodiscard]] ScaleMapping normalizedScaleMapping(ScaleMapping mapping) noexcept {
    switch (mapping) {
    case off:
    case major:
    case naturalMinor:
        return mapping;
    }
    return off;
}

[[nodiscard]] int normalizedTransposeSemitones(int value) noexcept {
    return std::clamp(value, -24, 24);
}

[[nodiscard]] int normalizedScaleRoot(int value) noexcept {
    return std::clamp(value, 0, 11);
}

void normalizeChannelPitchTransform(Channel& channel) noexcept {
    channel.transposeSemitones = normalizedTransposeSemitones(channel.transposeSemitones);
    channel.scaleMapping = normalizedScaleMapping(channel.scaleMapping);
    channel.scaleRoot = normalizedScaleRoot(channel.scaleRoot);
}

[[nodiscard]] bool channelPitchTransformChanged(const Channel& left, const Channel& right) noexcept {
    if (normalizedTransposeSemitones(left.transposeSemitones)
            != normalizedTransposeSemitones(right.transposeSemitones))
        return true;
    const ScaleMapping leftMapping = normalizedScaleMapping(left.scaleMapping);
    const ScaleMapping rightMapping = normalizedScaleMapping(right.scaleMapping);
    return leftMapping != rightMapping
        || (leftMapping != off && normalizedScaleRoot(left.scaleRoot) != normalizedScaleRoot(right.scaleRoot));
}

[[nodiscard]] int boundedRampFrames(double sampleRate, double seconds) noexcept {
    const double rate = finite(sampleRate) && sampleRate > 0.0 ? sampleRate : 44100.0;
    const double requested = std::ceil(rate * seconds);
    if (!finite(requested))
        return 256;
    return std::clamp(static_cast<int>(requested), 1, 256);
}

[[nodiscard]] std::int64_t portamentoFrames(double sampleRate, double seconds) noexcept {
    const double rate = finite(sampleRate) && sampleRate > 0.0 ? sampleRate : 44100.0;
    const double requested = std::ceil(rate * normalizedPortamentoSeconds(seconds));
    if (!finite(requested) || requested >= static_cast<double>(std::numeric_limits<std::int64_t>::max()))
        return std::numeric_limits<std::int64_t>::max();
    return std::max<std::int64_t>(1, static_cast<std::int64_t>(requested));
}

[[nodiscard]] bool isLiveVoiceId(Id id) noexcept {
    // Preview and live-audition IDs reserve bits 62/63.  They are not pattern
    // notes, so a purely musical snapshot edit must not cull them.
    return (id & kLiveVoiceIdMask) != 0;
}

[[nodiscard]] double positiveModulo(double value, double modulus) noexcept {
    if (!(modulus > 0.0) || !finite(value))
        return 0.0;
    double result = std::fmod(value, modulus);
    if (result < 0.0)
        result += modulus;
    // Avoid exposing a second representation of the loop boundary.
    return result >= modulus - kEventEpsilon ? 0.0 : result;
}

[[nodiscard]] double circularBeatDistance(double left, double right, double period) noexcept {
    if (!(period > 0.0) || !finite(left) || !finite(right))
        return std::numeric_limits<double>::infinity();
    const double difference = std::abs(positiveModulo(left, period) - positiveModulo(right, period));
    return std::min(difference, std::abs(period - difference));
}

[[nodiscard]] int eventOrder(EventKind kind) noexcept {
    switch (kind) {
    case EventKind::noteOff: return 0;
    case EventKind::noteOn: return 1;
    case EventKind::slide: return 2;
    }
    return 3;
}

[[nodiscard]] std::shared_ptr<SampleData> makeBuiltInPreviewSample(int rootKey, float fundamental) {
    // This is generated synthesis, not a loaded user sample or plugin state.
    // Keep it deliberately plain and quiet so a new project has a safe audition
    // source without implying that external sampler content is present.
    auto sample = std::make_shared<SampleData>();
    sample->isPreviewTone = true;
    sample->sampleRate = 44100.0;
    sample->rootKey = rootKey;
    constexpr int sampleFrames = 44100 * 5 / 2;
    sample->left.resize(sampleFrames);
    sample->right.resize(sampleFrames);
    for (int frame = 0; frame < sampleFrames; ++frame) {
        const float time = static_cast<float>(frame) / 44100.0f;
        const float value = 0.50f * std::sin(2.0f * kPi * fundamental * time) * std::exp(-1.8f * time);
        sample->left[static_cast<std::size_t>(frame)] = value;
        sample->right[static_cast<std::size_t>(frame)] = value;
    }
    return sample;
}

[[nodiscard]] bool contains(std::span<const Id> ids, Id id) noexcept {
    return std::find(ids.begin(), ids.end(), id) != ids.end();
}

[[nodiscard]] Id nextStableId(Id& nextId) noexcept {
    if (nextId == 0)
        nextId = 1;
    const Id result = nextId;
    if (nextId != std::numeric_limits<Id>::max())
        ++nextId;
    return result;
}

[[nodiscard]] RenderEvent eventFor(const Note& note, EventKind kind, int channel, const Channel& channelData) noexcept {
    RenderEvent result;
    result.kind = kind;
    result.channel = channel;
    result.pitch = channelPitch(channelData, note.pitch);
    result.color = note.color;
    result.noteId = note.id;
    result.velocity = note.velocity;
    result.pan = note.pan;
    result.finePitch = note.finePitch;
    result.modX = note.modX;
    result.modY = note.modY;
    result.slideBeats = note.length;
    result.portamento = note.portamento;
    return result;
}

[[nodiscard]] double usablePatternLength(double length) noexcept {
    return finite(length) && length > kMinPatternLength ? length : 16.0;
}

void sortEvents(std::span<RenderEvent> events) noexcept {
    // The maximum is deliberately tiny (4096), and insertion sort needs no
    // scratch allocation in the realtime callback.
    for (std::size_t i = 1; i < events.size(); ++i) {
        const RenderEvent value = events[i];
        std::size_t j = i;
        while (j > 0) {
            const RenderEvent& previous = events[j - 1];
            const bool later = previous.sampleOffset > value.sampleOffset
                || (previous.sampleOffset == value.sampleOffset
                    && (eventOrder(previous.kind) > eventOrder(value.kind)
                        || (eventOrder(previous.kind) == eventOrder(value.kind)
                            && (previous.channel > value.channel
                                || (previous.channel == value.channel
                                    && previous.noteId > value.noteId)))));
            if (!later)
                break;
            events[j] = previous;
            --j;
        }
        events[j] = value;
    }
}
} // namespace

int channelPitch(const Channel& channel, int sourcePitch) noexcept {
    if (sourcePitch < 0 || sourcePitch > 127)
        return -1;

    const int transpose = normalizedTransposeSemitones(channel.transposeSemitones);
    const ScaleMapping mapping = normalizedScaleMapping(channel.scaleMapping);
    int target = sourcePitch;
    if (mapping != off) {
        // Mapping deliberately accepts only C-major white keys. Black keys are
        // ignored rather than quantized, passed through, or collided with a
        // neighbouring scale degree.
        static constexpr std::array<int, 12> whiteDegree {
            0, -1, 1, -1, 2, 3, -1, 4, -1, 5, -1, 6,
        };
        static constexpr std::array<int, 7> majorIntervals { 0, 2, 4, 5, 7, 9, 11 };
        static constexpr std::array<int, 7> naturalMinorIntervals { 0, 2, 3, 5, 7, 8, 10 };
        const int pitchClass = sourcePitch % 12;
        const int degree = whiteDegree[static_cast<std::size_t>(pitchClass)];
        if (degree < 0)
            return -1;

        const int root = normalizedScaleRoot(channel.scaleRoot);
        // Keep the selected root in the nearest register to the C-based source
        // shape: F# and below move upward from C, G through B move downward.
        const int rootRegisterOffset = root <= 6 ? root : root - 12;
        const std::array<int, 7>& intervals = mapping == naturalMinor
            ? naturalMinorIntervals : majorIntervals;
        target = sourcePitch - pitchClass + rootRegisterOffset + intervals[static_cast<std::size_t>(degree)];
    }
    target += transpose;
    return target >= 0 && target <= 127 ? target : -1;
}

Pattern* activePattern(Document& document) noexcept {
    const auto found = std::find_if(document.patterns.begin(), document.patterns.end(),
                                    [&document](const Pattern& pattern) { return pattern.id == document.activePattern; });
    return found == document.patterns.end() ? nullptr : &*found;
}

const Pattern* activePattern(const Document& document) noexcept {
    const auto found = std::find_if(document.patterns.begin(), document.patterns.end(),
                                    [&document](const Pattern& pattern) { return pattern.id == document.activePattern; });
    return found == document.patterns.end() ? nullptr : &*found;
}

Sequence* sequence(Document& document, Id channelId) noexcept {
    Pattern* pattern = activePattern(document);
    if (pattern == nullptr)
        return nullptr;
    const auto found = std::find_if(pattern->sequences.begin(), pattern->sequences.end(),
                                    [channelId](const Sequence& item) { return item.channelId == channelId; });
    return found == pattern->sequences.end() ? nullptr : &*found;
}

const Sequence* sequence(const Document& document, Id channelId) noexcept {
    const Pattern* pattern = activePattern(document);
    if (pattern == nullptr)
        return nullptr;
    const auto found = std::find_if(pattern->sequences.begin(), pattern->sequences.end(),
                                    [channelId](const Sequence& item) { return item.channelId == channelId; });
    return found == pattern->sequences.end() ? nullptr : &*found;
}

Document makeInitialDocument() {
    Document document;
    document.schemaVersion = 1;
    document.revision = 1;
    document.nextId = 100;
    document.activePattern = 1;

    Channel sampler;
    sampler.id = 1;
    sampler.name = "Sampler";
    sampler.argb = 0xff8bc887;
    sampler.gain = 0.35f;
    sampler.sampleMode = SampleMode::oneShot;
    sampler.sample = makeBuiltInPreviewSample(60, 261.625565f);
    document.channels.push_back(std::move(sampler));

    Pattern pattern;
    pattern.id = 1;
    pattern.name = "Pattern 1";
    pattern.length = 16.0;
    pattern.sequences.push_back(Sequence { document.channels.front().id, {} });
    document.patterns.push_back(std::move(pattern));
    return document;
}

Document makeDemoDocument() {
    Document document;
    document.schemaVersion = 1;
    document.revision = 1;
    document.nextId = 100;
    document.activePattern = 1;

    auto sample = makeBuiltInPreviewSample(36, 65.406391f);

    Channel bass;
    bass.id = 1;
    bass.name = "Bass slide";
    bass.argb = 0xff7ba7ff;
    bass.gain = 0.35f;
    bass.sampleMode = SampleMode::oneShot;
    bass.sample = sample;
    Channel chord = bass;
    chord.id = 2;
    chord.name = "Chords";
    chord.argb = 0xff8bc887;
    chord.gain = 0.32f;
    chord.pan = -0.10f;
    Channel accent = bass;
    accent.id = 3;
    accent.name = "Accent";
    accent.argb = 0xffffb66e;
    accent.gain = 0.28f;
    accent.pan = 0.18f;
    document.channels = { bass, chord, accent };

    Pattern pattern;
    pattern.id = 1;
    pattern.name = "Pattern 1";
    pattern.length = 16.0;
    Sequence bassNotes;
    bassNotes.channelId = bass.id;
    bassNotes.notes = {
        Note { 10, 0.0, 3.5, 36, 0, 0.90f, 0.0f, -0.08f, 0.0f, 0.55f, 0.10f },
        // Slide notes are intentionally silent by themselves: this one pulls
        // the held bass up from C2 to G2 over two beats.
        Note { 11, 1.0, 2.0, 43, 0, 0.70f, 0.0f, 0.12f, 0.0f, 0.82f, 0.42f, true },
        Note { 12, 4.0, 1.5, 34, 0, 0.82f, 0.0f, -0.14f, 0.0f, 0.46f, 0.15f },
    };
    Sequence chordNotes;
    chordNotes.channelId = chord.id;
    chordNotes.notes = {
        Note { 20, 0.0, 1.5, 48, 1, 0.52f },
        Note { 21, 0.0, 1.5, 52, 1, 0.48f },
        Note { 22, 0.0, 1.5, 55, 1, 0.46f },
        Note { 23, 4.0, 1.0, 50, 1, 0.50f },
        Note { 24, 4.0, 1.0, 53, 1, 0.45f },
    };
    Sequence accentNotes;
    accentNotes.channelId = accent.id;
    accentNotes.notes = {
        Note { 30, 2.5, 0.5, 60, 2, 0.42f, 0.0f, 0.20f },
        Note { 31, 5.5, 0.5, 62, 2, 0.40f, 0.0f, 0.25f },
    };
    pattern.sequences = { std::move(bassNotes), std::move(chordNotes), std::move(accentNotes) };
    document.patterns.push_back(std::move(pattern));
    return document;
}

void normalize(Document& document) {
    document.schemaVersion = std::max(1, document.schemaVersion);
    if (document.revision == 0)
        document.revision = 1;

    if (document.patterns.empty()) {
        Pattern pattern;
        pattern.id = document.activePattern != 0 ? document.activePattern : 1;
        document.patterns.push_back(std::move(pattern));
    }
    if (activePattern(document) == nullptr)
        document.activePattern = document.patterns.front().id;

    Id largestId = document.nextId > 0 ? document.nextId - 1 : 0;
    for (Channel& channel : document.channels) {
        largestId = std::max(largestId, channel.id);
        channel.gain = clamp01(channel.gain);
        channel.pan = clampPan(channel.pan);
        channel.outputPair = std::clamp(channel.outputPair, 0, outputPairs - 1);
        channel.portamentoSeconds = normalizedPortamentoSeconds(channel.portamentoSeconds);
        normalizeChannelPitchTransform(channel);
    }

    for (Pattern& pattern : document.patterns) {
        largestId = std::max(largestId, pattern.id);
        pattern.length = usablePatternLength(pattern.length);
        for (Sequence& item : pattern.sequences) {
            largestId = std::max(largestId, item.channelId);
            for (Note& note : item.notes) {
                largestId = std::max(largestId, note.id);
                note.start = positiveModulo(note.start, pattern.length);
                const double remaining = std::max(0.0, pattern.length - note.start);
                note.length = finite(note.length) ? std::clamp(note.length, 0.0, remaining) : 0.0;
                note.pitch = std::clamp(note.pitch, 0, 127);
                note.velocity = clamp01(note.velocity);
                note.releaseVelocity = clamp01(note.releaseVelocity);
                note.pan = clampPan(note.pan);
                note.finePitch = finite(note.finePitch) ? std::clamp(note.finePitch, -48.0f, 48.0f) : 0.0f;
                note.modX = clamp01(note.modX);
                note.modY = clamp01(note.modY);
            }
        }
    }
    if (largestId != std::numeric_limits<Id>::max() && document.nextId <= largestId)
        document.nextId = largestId + 1;
}

std::unique_ptr<PlaybackSnapshot> compile(const Document& document) {
    auto snapshot = std::make_unique<PlaybackSnapshot>();
    snapshot->revision = document.revision;
    snapshot->channels = document.channels;

    // compile() is also reached by callers before a document-level normalize.
    // Preserve the authored model, including raw note pitches, but make the
    // realtime channel plan deterministic.
    for (Channel& channel : snapshot->channels) {
        channel.portamentoSeconds = normalizedPortamentoSeconds(channel.portamentoSeconds);
        normalizeChannelPitchTransform(channel);
    }

    const Pattern* pattern = activePattern(document);
    snapshot->patternLength = pattern == nullptr ? 16.0 : usablePatternLength(pattern->length);
    snapshot->notes.resize(snapshot->channels.size());
    if (pattern == nullptr)
        return snapshot;

    const bool hasSolo = std::any_of(snapshot->channels.begin(), snapshot->channels.end(),
                                     [](const Channel& channel) { return channel.solo && !channel.muted; });
    for (std::size_t channelIndex = 0; channelIndex < snapshot->channels.size(); ++channelIndex) {
        const Channel& channel = snapshot->channels[channelIndex];
        const Sequence* source = nullptr;
        const auto found = std::find_if(pattern->sequences.begin(), pattern->sequences.end(),
                                        [&channel](const Sequence& item) { return item.channelId == channel.id; });
        if (found != pattern->sequences.end())
            source = &*found;
        if (source == nullptr)
            continue;

        const bool audible = !channel.muted && (!hasSolo || channel.solo);
        for (const Note& original : source->notes) {
            Note note = original;
            note.start = positiveModulo(note.start, snapshot->patternLength);
            const double remaining = std::max(0.0, snapshot->patternLength - note.start);
            note.length = finite(note.length) ? std::clamp(note.length, 0.0, remaining) : 0.0;
            note.pitch = std::clamp(note.pitch, 0, 127);
            note.velocity = clamp01(note.velocity);
            note.pan = clampPan(note.pan);
            note.finePitch = finite(note.finePitch) ? std::clamp(note.finePitch, -48.0f, 48.0f) : 0.0f;
            note.modX = clamp01(note.modX);
            note.modY = clamp01(note.modY);
            snapshot->notes[channelIndex].push_back(note);
            if (!audible || note.muted)
                continue;

            if (note.slide) {
                CompiledEvent event;
                event.beat = note.start;
                event.event = eventFor(note, EventKind::slide, static_cast<int>(channelIndex), channel);
                if (event.event.pitch >= 0)
                    snapshot->events.push_back(event);
            } else {
                CompiledEvent on;
                on.beat = note.start;
                on.event = eventFor(note, EventKind::noteOn, static_cast<int>(channelIndex), channel);
                if (on.event.pitch >= 0)
                    snapshot->events.push_back(on);

                CompiledEvent off;
                // An exact pattern-end off remains at patternLength.  The
                // scheduler maps it to the next loop boundary, before new ons.
                off.beat = note.start + note.length;
                off.event = eventFor(note, EventKind::noteOff, static_cast<int>(channelIndex), channel);
                if (off.event.pitch >= 0)
                    snapshot->events.push_back(off);
            }
        }
        // Reconciliation runs in the audio callback.  Keep this independently
        // sorted from events so it can locate a stable note ID in O(log n).
        std::sort(snapshot->notes[channelIndex].begin(), snapshot->notes[channelIndex].end(),
                  [](const Note& left, const Note& right) { return left.id < right.id; });
    }

    std::stable_sort(snapshot->events.begin(), snapshot->events.end(), [](const CompiledEvent& left, const CompiledEvent& right) {
        if (left.beat != right.beat)
            return left.beat < right.beat;
        const int leftOrder = eventOrder(left.event.kind);
        const int rightOrder = eventOrder(right.event.kind);
        if (leftOrder != rightOrder)
            return leftOrder < rightOrder;
        if (left.event.channel != right.event.channel)
            return left.event.channel < right.event.channel;
        return left.event.noteId < right.event.noteId;
    });
    return snapshot;
}

int Scheduler::process(const PlaybackSnapshot& snapshot, const HostContext& context,
                       std::span<RenderEvent> output) noexcept {
    overflow = false;
    discontinuity = false;
    const std::size_t capacity = std::min<std::size_t>(output.size(), maxBlockEvents);
    std::size_t count = 0;
    const auto emit = [&](RenderEvent event) -> bool {
        if (count >= capacity) {
            overflow = true;
            return false;
        }
        output[count++] = event;
        return true;
    };
    const auto emitAllOffs = [&]() -> bool {
        for (std::size_t channel = 0; channel < snapshot.notes.size(); ++channel) {
            if (channel >= snapshot.channels.size())
                continue;
            for (const Note& note : snapshot.notes[channel]) {
                if (note.slide || note.muted)
                    continue;
                RenderEvent event = eventFor(note, EventKind::noteOff, static_cast<int>(channel),
                                             snapshot.channels[channel]);
                if (event.pitch < 0)
                    continue;
                event.sampleOffset = 0;
                if (!emit(event))
                    return false;
            }
        }
        return true;
    };

    const double patternLength = usablePatternLength(snapshot.patternLength);
    const double requestedBeat = finite(context.beat) ? context.beat : expectedBeat;
    const bool requestedLoop = context.loopEnabled && finite(context.loopStart) && finite(context.loopEnd)
        && context.loopEnd > context.loopStart + kEventEpsilon;
    const bool loopParametersChanged = requestedLoop != effectiveLoopEnabled
        || (requestedLoop && (context.loopStart != effectiveLoopStart || context.loopEnd != effectiveLoopEnd));

    if (!context.playing) {
        if (wasPlaying)
            (void) emitAllOffs();
        wasPlaying = false;
        expectedBeat = requestedBeat;
        revision = snapshot.revision;
        effectiveLoopEnabled = requestedLoop;
        effectiveLoopStart = requestedLoop ? context.loopStart : 0.0;
        effectiveLoopEnd = requestedLoop ? context.loopEnd : 0.0;
        loopTimelineOffset = 0.0;
        loopHostWrapped = false;
        haveRequestedBeat = false;
        sortEvents(output.first(count));
        return static_cast<int>(count);
    }

    const double safeBpm = finite(context.bpm) && context.bpm > 0.0 ? context.bpm : 120.0;
    const double safeRate = finite(context.sampleRate) && context.sampleRate > 0.0 ? context.sampleRate : 44100.0;
    const int frames = std::max(0, context.frames);
    const double blockBeats = static_cast<double>(frames) * safeBpm / (60.0 * safeRate);
    const double transportTolerance = std::max(1.0e-9,
        kTransportJitterSamples * safeBpm / (60.0 * safeRate));

    // Preserve the v0.1 non-loop transport contract exactly: its timeline is
    // pattern-relative only for the one tolerated host wrap.  The selected
    // loop path below has its own declared period and must never use this
    // pattern-length heuristic for its normal backwards wrap.
    if (!requestedLoop) {
        double startBeat = requestedBeat;
        bool rebuild = !wasPlaying || revision != snapshot.revision || loopParametersChanged;
        if (wasPlaying && context.positionValid && revision == snapshot.revision && !loopParametersChanged) {
            const double directDistance = std::abs(requestedBeat - expectedBeat);
            const double phaseDistance = circularBeatDistance(requestedBeat, expectedBeat, patternLength);
            const bool patternRelativeWrap = requestedBeat < expectedBeat && phaseDistance <= transportTolerance;
            if (directDistance <= transportTolerance || patternRelativeWrap) {
                // Keep a rolling, unwrapped timebase rather than following host
                // PPQ rounding (or a backwards pattern-relative loop value).
                startBeat = expectedBeat;
            } else {
                rebuild = true;
            }
        }
        if (!context.positionValid)
            startBeat = expectedBeat;

        discontinuity = rebuild;
        if (rebuild && wasPlaying)
            (void) emitAllOffs();

        if (rebuild) {
            const double phase = positiveModulo(startBeat, patternLength);
            const bool hasSolo = std::any_of(snapshot.channels.begin(), snapshot.channels.end(),
                                            [](const Channel& c) { return c.solo && !c.muted; });
            for (std::size_t channel = 0; channel < snapshot.notes.size() && !overflow; ++channel) {
                if (channel >= snapshot.channels.size() || snapshot.channels[channel].muted
                    || (hasSolo && !snapshot.channels[channel].solo)) continue;
                for (const Note& note : snapshot.notes[channel]) {
                    if (note.slide || note.muted || note.length <= 0.0)
                        continue;
                    const double end = note.start + note.length;
                    if (phase > note.start + kEventEpsilon && phase < end - kEventEpsilon) {
                        RenderEvent event = eventFor(note, EventKind::noteOn, static_cast<int>(channel),
                                                     snapshot.channels[channel]);
                        if (event.pitch < 0)
                            continue;
                        event.sampleOffset = 0;
                        if (!emit(event))
                            break;
                    }
                }
            }
        }

        if (!overflow && frames > 0 && blockBeats > 0.0) {
            const double endBeat = startBeat + blockBeats;
            const double framesPerBeat = 60.0 * safeRate / safeBpm;
            // Include previous-cycle offs whose beat equals patternLength.
            const auto firstLoop = static_cast<long long>(std::floor(startBeat / patternLength)) - 1;
            const auto lastLoop = static_cast<long long>(std::floor((endBeat - kEventEpsilon) / patternLength));
            if (lastLoop - firstLoop > maxBlockEvents) {
                overflow = true;
            } else {
                for (long long loop = firstLoop; loop <= lastLoop && !overflow; ++loop) {
                    const double loopStart = static_cast<double>(loop) * patternLength;
                    for (const CompiledEvent& compiled : snapshot.events) {
                        const double eventBeat = loopStart + compiled.beat;
                        if (eventBeat < startBeat - kEventEpsilon || eventBeat >= endBeat - kEventEpsilon)
                            continue;
                        RenderEvent event = compiled.event;
                        const double eventFrame = (eventBeat - startBeat) * framesPerBeat;
                        event.sampleOffset = std::clamp(static_cast<int>(std::floor(eventFrame + 1.0e-8)), 0, frames - 1);
                        if (!emit(event))
                            break;
                    }
                }
            }
        }

        wasPlaying = true;
        revision = snapshot.revision;
        expectedBeat = startBeat + blockBeats;
        effectiveLoopEnabled = false;
        effectiveLoopStart = effectiveLoopEnd = 0.0;
        loopTimelineOffset = 0.0;
        loopHostWrapped = false;
        haveRequestedBeat = false;
        sortEvents(output.first(count));
        return static_cast<int>(count);
    }

    // Selected-loop transport is represented by an internal, monotonically
    // advancing timeline.  Wrapped host PPQ is lifted onto that timeline after
    // its first declared backwards wrap; a host that already supplies a virtual
    // count timeline continues to use it unchanged.  If a new loop starts at a
    // value outside its score window, treat that value as a local count whose
    // zero maps to loopStart (useful for hosts exposing cycle-relative PPQ).
    const double windowStart = context.loopStart;
    const double windowEnd = context.loopEnd;
    const double windowLength = windowEnd - windowStart;
    if (!wasPlaying || loopParametersChanged) {
        loopTimelineOffset = (requestedBeat < windowStart - kEventEpsilon
                               || requestedBeat >= windowEnd - kEventEpsilon)
            ? windowStart : 0.0;
        loopHostWrapped = false;
        haveRequestedBeat = false;
    }
    const double timelineRequested = requestedBeat + loopTimelineOffset;
    double startBeat = timelineRequested;
    bool rebuild = !wasPlaying || revision != snapshot.revision || loopParametersChanged;
    if (wasPlaying && context.positionValid && revision == snapshot.revision && !loopParametersChanged) {
        const double directDistance = std::abs(timelineRequested - expectedBeat);
        const double phaseDistance = circularBeatDistance(timelineRequested, expectedBeat, windowLength);
        if (directDistance <= transportTolerance) {
            startBeat = expectedBeat;
        } else if (loopHostWrapped && phaseDistance <= transportTolerance) {
            // Once a host has shown it reports wrapped PPQ, compare only the
            // declared loop phase. This is what makes every ordinary 8-beat
            // cycle distinct from a transport seek on a 16-beat pattern.
            startBeat = expectedBeat;
        } else {
            // A host can return exactly the same reported position after one
            // whole-window callback (rather than a numerically smaller one).
            // With matching declared phase that is still an ordinary cycle,
            // whereas an unchanged zero-frame callback was accepted above by
            // directDistance.
            const bool declaredBackwardsWrap = haveRequestedBeat
                && timelineRequested <= lastRequestedBeat + transportTolerance;
            if (declaredBackwardsWrap && phaseDistance <= transportTolerance) {
                loopHostWrapped = true;
                startBeat = expectedBeat;
            } else {
                rebuild = true;
            }
        }
    }
    if (!context.positionValid)
        startBeat = expectedBeat;

    discontinuity = rebuild;
    if (rebuild && wasPlaying)
        (void) emitAllOffs();

    const bool hasSolo = std::any_of(snapshot.channels.begin(), snapshot.channels.end(),
                                     [](const Channel& channel) { return channel.solo && !channel.muted; });
    const auto channelAudible = [&snapshot, hasSolo](std::size_t channel) noexcept {
        return channel < snapshot.channels.size() && !snapshot.channels[channel].muted
            && (!hasSolo || snapshot.channels[channel].solo);
    };
    const auto sourceAt = [windowStart, windowLength](double timeline) noexcept {
        return windowStart + positiveModulo(timeline - windowStart, windowLength);
    };
    const auto setSampleOffset = [&](RenderEvent& event, double eventBeat) noexcept {
        if (frames <= 0) {
            event.sampleOffset = 0;
            return;
        }
        const double eventFrame = (eventBeat - startBeat) * (60.0 * safeRate / safeBpm);
        event.sampleOffset = std::clamp(static_cast<int>(std::floor(eventFrame + 1.0e-8)), 0, frames - 1);
    };
    const auto emitChase = [&](double sourcePosition, double eventBeat) -> bool {
        for (std::size_t channel = 0; channel < snapshot.notes.size() && !overflow; ++channel) {
            if (!channelAudible(channel))
                continue;
            for (const Note& note : snapshot.notes[channel]) {
                if (note.slide || note.muted || note.length <= 0.0)
                    continue;
                // The note plan is pattern-periodic even if the selected range
                // crosses its end. The preceding onset is the only candidate
                // that can be held at sourcePosition because compiled notes are
                // bounded to one pattern period.
                const double copy = std::floor((sourcePosition - note.start - kEventEpsilon) / patternLength);
                const double noteStart = note.start + copy * patternLength;
                const double noteEnd = noteStart + note.length;
                if (noteStart < sourcePosition - kEventEpsilon && noteEnd > sourcePosition + kEventEpsilon) {
                    RenderEvent event = eventFor(note, EventKind::noteOn, static_cast<int>(channel),
                                                 snapshot.channels[channel]);
                    if (event.pitch < 0)
                        continue;
                    setSampleOffset(event, eventBeat);
                    if (!emit(event))
                        return false;
                }
            }
        }
        return !overflow;
    };
    const auto heldAcrossWindowEnd = [&](const Note& note) noexcept {
        // Only a note still musically held at the exclusive right edge needs a
        // synthetic clipped off. Notes which already emitted their authored
        // note-off must not receive a redundant external MIDI off every lap;
        // a same-ID onset on the next occurrence still retires a sampler tail.
        const double copy = std::floor((windowEnd - note.start - kEventEpsilon) / patternLength);
        const double noteStart = note.start + copy * patternLength;
        return noteStart < windowEnd - kEventEpsilon && noteStart + note.length >= windowEnd - kEventEpsilon;
    };
    const auto emitClippedOffs = [&](double eventBeat) -> bool {
        for (std::size_t channel = 0; channel < snapshot.notes.size() && !overflow; ++channel) {
            if (!channelAudible(channel))
                continue;
            for (const Note& note : snapshot.notes[channel]) {
                if (note.slide || note.muted || note.length <= 0.0 || !heldAcrossWindowEnd(note))
                    continue;
                RenderEvent event = eventFor(note, EventKind::noteOff, static_cast<int>(channel),
                                             snapshot.channels[channel]);
                if (event.pitch < 0)
                    continue;
                event.forceRelease = true;
                setSampleOffset(event, eventBeat);
                if (!emit(event))
                    return false;
            }
        }
        return !overflow;
    };

    if (rebuild)
        (void) emitChase(sourceAt(startBeat), startBeat);

    if (!overflow && frames > 0 && blockBeats > 0.0) {
        const double endBeat = startBeat + blockBeats;
        const double firstLap = std::floor((startBeat - windowStart) / windowLength) - 1.0;
        const double lastLap = std::floor((endBeat - kEventEpsilon - windowStart) / windowLength);
        // The normal callback visits one or two laps. Cap pathological offline
        // blocks as overflow rather than permitting callback work proportional
        // to an unbounded host frame count.
        if (lastLap - firstLap > static_cast<double>(maxBlockEvents)) {
            overflow = true;
        } else {
            for (double lap = firstLap; lap <= lastLap && !overflow; lap += 1.0) {
                const double lapStart = windowStart + lap * windowLength;
                const double lapEnd = lapStart + windowLength;

                // A crossing note starts at every selected-loop left boundary.
                // A rebuild already chased an identical boundary at block zero.
                if (!(rebuild && std::abs(lapStart - startBeat) <= kEventEpsilon)
                    && lapStart >= startBeat - kEventEpsilon && lapStart < endBeat - kEventEpsilon)
                    (void) emitChase(windowStart, lapStart);

                for (const CompiledEvent& compiled : snapshot.events) {
                    const double firstCopy = std::ceil((windowStart - compiled.beat - kEventEpsilon) / patternLength);
                    int copies = 0;
                    for (double copy = firstCopy; !overflow; copy += 1.0) {
                        const double sourceBeat = compiled.beat + copy * patternLength;
                        if (sourceBeat >= windowEnd - kEventEpsilon)
                            break;
                        // A corrupt/non-finite plan must not turn this bounded
                        // loop into a realtime hazard.
                        if (!finite(sourceBeat) || ++copies > maxBlockEvents) {
                            overflow = true;
                            break;
                        }
                        const double eventBeat = lapStart + (sourceBeat - windowStart);
                        if (eventBeat < startBeat - kEventEpsilon || eventBeat >= endBeat - kEventEpsilon)
                            continue;
                        RenderEvent event = compiled.event;
                        setSampleOffset(event, eventBeat);
                        if (!emit(event))
                            break;
                    }
                    if (overflow)
                        break;
                }

                // The right edge is exclusive. Send per-note, bounded release
                // offs there (not a CC panic), then the next lap's ons sort
                // after them at the identical sample offset.
                if (!overflow && !(rebuild && std::abs(lapEnd - startBeat) <= kEventEpsilon)
                    && lapEnd >= startBeat - kEventEpsilon && lapEnd < endBeat - kEventEpsilon)
                    (void) emitClippedOffs(lapEnd);
            }
        }
    }

    wasPlaying = true;
    revision = snapshot.revision;
    expectedBeat = startBeat + blockBeats;
    lastRequestedBeat = timelineRequested;
    haveRequestedBeat = context.positionValid;
    effectiveLoopEnabled = true;
    effectiveLoopStart = windowStart;
    effectiveLoopEnd = windowEnd;
    sortEvents(output.first(count));
    return static_cast<int>(count);
}

void Scheduler::acceptRevision(std::uint64_t acceptedRevision) noexcept {
    // Do not touch expectedBeat or wasPlaying: a compatible plan adoption is a
    // document edit, not a seek.  process() will still rebuild on a genuine
    // transport discontinuity or when this is deliberately not called.
    revision = acceptedRevision;
}

void Scheduler::reset() noexcept {
    expectedBeat = 0.0;
    lastRequestedBeat = 0.0;
    effectiveLoopStart = 0.0;
    effectiveLoopEnd = 0.0;
    loopTimelineOffset = 0.0;
    wasPlaying = false;
    overflow = false;
    discontinuity = false;
    effectiveLoopEnabled = false;
    loopHostWrapped = false;
    haveRequestedBeat = false;
    revision = 0;
}

void SampleEngine::releasePatternVoices(double sampleRate) noexcept {
    const int releaseFrames = boundedRampFrames(sampleRate, kClickRampSeconds);
    for (Voice& voice : voices) {
        if (!voice.active || isLiveVoiceId(voice.noteId))
            continue;

        // A released document note must not become the start pitch for a later
        // portamento onset after a seek/rebuild. Never clear a newer cache entry
        // (including a live voice) that happens to use the same rack group.
        if (voice.channel >= 0 && voice.channel < maxChannels
            && voice.color >= 0 && voice.color < maxChannels) {
            LastPitch& cached = audioState.lastPitch[static_cast<std::size_t>(voice.channel)]
                                                       [static_cast<std::size_t>(voice.color)];
            if (cached.valid && cached.channelId == voice.channelId && cached.sample == voice.sample
                && cached.noteId == voice.noteId)
                cached = {};
        }
        startRelease(voice, releaseFrames);
    }
}

void SampleEngine::allNotesOff() noexcept {
    for (Voice& voice : voices)
        voice = {};
    audioState = {};
}

int SampleEngine::activeVoiceCount() const noexcept {
    return static_cast<int>(std::count_if(voices.begin(), voices.end(),
                                          [](const Voice& voice) { return voice.active; }));
}

void SampleEngine::startRelease(Voice& voice, int frames) noexcept {
    if (!voice.active)
        return;
    voice.releasing = true;
    voice.slideRemaining = 0;
    voice.targetPitch = voice.pitch;
    voice.targetVelocity = voice.velocity;
    voice.targetPan = voice.pan;
    voice.targetModX = voice.modX;
    voice.targetModY = voice.modY;
    voice.pitchDelta = 0.0;
    voice.velocityDelta = voice.panDelta = voice.modXDelta = voice.modYDelta = 0.0f;
    voice.velocityEditRemaining = voice.panEditRemaining = 0;
    voice.velocityEditDelta = voice.panEditDelta = 0.0f;
    voice.envelope = clamp01(voice.envelope);
    voice.attackRemaining = 0;
    voice.releaseRemaining = std::max(1, frames);
    voice.envelopeDelta = -voice.envelope / static_cast<float>(voice.releaseRemaining);
}

void SampleEngine::reconcile(const PlaybackSnapshot& previous, const PlaybackSnapshot& next,
                             double sampleRate) noexcept {
    const bool hasSolo = std::any_of(next.channels.begin(), next.channels.end(),
                                     [](const Channel& channel) { return channel.solo && !channel.muted; });
    const int releaseFrames = boundedRampFrames(sampleRate, kClickRampSeconds);
    const int editFrames = boundedRampFrames(sampleRate, kEditRampSeconds);

    // A cached prior pitch is meaningful only while this physical rack row
    // still identifies the same sample source.  Keep it across a compatible UI
    // edit (including an in-flight glide), but never carry it into a different
    // channel/sample after a row change.
    for (int row = 0; row < maxChannels; ++row) {
        const Channel* oldChannel = static_cast<std::size_t>(row) < previous.channels.size()
            ? &previous.channels[static_cast<std::size_t>(row)] : nullptr;
        const Channel* newChannel = static_cast<std::size_t>(row) < next.channels.size()
            ? &next.channels[static_cast<std::size_t>(row)] : nullptr;
        const bool transformChanged = oldChannel != nullptr && newChannel != nullptr
            && oldChannel->id == newChannel->id && channelPitchTransformChanged(*oldChannel, *newChannel);
        if (oldChannel == nullptr || newChannel == nullptr
            || oldChannel->id != newChannel->id
            || oldChannel->destination != newChannel->destination
            || normalizedPortamentoSeconds(oldChannel->portamentoSeconds)
                != normalizedPortamentoSeconds(newChannel->portamentoSeconds)
            || oldChannel->sample.get() != newChannel->sample.get()
            || (oldChannel->sample && newChannel->sample
                && (oldChannel->sample->sourcePath != newChannel->sample->sourcePath
                    || oldChannel->sample->rootKey != newChannel->sample->rootKey))
            || transformChanged)
            audioState.lastPitch[static_cast<std::size_t>(row)] = {};
    }

    for (Voice& voice : voices) {
        if (!voice.active)
            continue;

        // Deliberately locate both channels by their immutable ID.  Do not
        // dereference voice.sample here: it is an unowned pointer and previous
        // is the last snapshot guaranteed to retain it.
        const Channel* oldChannel = nullptr;
        for (const Channel& channel : previous.channels) {
            if (channel.id == voice.channelId) {
                oldChannel = &channel;
                break;
            }
        }
        const Channel* newChannel = nullptr;
        std::size_t newChannelIndex = 0;
        for (std::size_t index = 0; index < next.channels.size(); ++index) {
            if (next.channels[index].id == voice.channelId) {
                newChannel = &next.channels[index];
                newChannelIndex = index;
                break;
            }
        }

        // A differing SampleData allocation cannot be rendered after the old
        // plan is retired.  The bounded tail is intentionally not attempted:
        // it would require retaining shared ownership in the callback.
        if (oldChannel == nullptr || newChannel == nullptr
            || oldChannel->sample.get() != voice.sample || newChannel->sample.get() != voice.sample
            || newChannel->destination != Destination::sample) {
            voice = {};
            continue;
        }

        voice.channel = static_cast<int>(newChannelIndex); // Channel reorder is continuous.
        if (channelPitchTransformChanged(*oldChannel, *newChannel)) {
            // The row's source notes remain raw in PlaybackSnapshot::notes, so
            // a transform edit cannot retarget an in-flight voice safely. Fade
            // both pattern and live identities on this row; another row stays
            // continuous and the cleared LastPitch cannot seed a new glide.
            startRelease(voice, releaseFrames);
            continue;
        }
        const bool channelAudible = !newChannel->muted && (!hasSolo || newChannel->solo);
        const bool isLiveVoice = isLiveVoiceId(voice.noteId);
        const Note* nextNote = nullptr;
        if (!isLiveVoice && newChannelIndex < next.notes.size()) {
            const std::vector<Note>& channelNotes = next.notes[newChannelIndex];
            const auto found = std::lower_bound(channelNotes.begin(), channelNotes.end(), voice.noteId,
                                                [](const Note& note, Id id) { return note.id < id; });
            if (found != channelNotes.end() && found->id == voice.noteId)
                nextNote = &*found;
        }

        if (!channelAudible || (!isLiveVoice && (nextNote == nullptr || nextNote->slide || nextNote->muted))) {
            // The sample is still retained by newChannel, so a short release is
            // safe for deleted/muted/solo-suppressed pattern voices.
            startRelease(voice, releaseFrames);
            continue;
        }
        if (isLiveVoice)
            continue;

        // Preserve source position and any in-flight FL slide.  These offsets
        // only alter the audible base-note values and are independent from the
        // slide's own velocity/pan ramp.
        const float nextVelocity = clamp01(nextNote->velocity);
        const float nextPan = clampPan(nextNote->pan);
        voice.targetVelocityEdit += nextVelocity - voice.sourceVelocity;
        voice.sourceVelocity = nextVelocity;
        voice.velocityEditDelta = (voice.targetVelocityEdit - voice.velocityEdit) / static_cast<float>(editFrames);
        voice.velocityEditRemaining = editFrames;
        voice.targetPanEdit += nextPan - voice.sourcePan;
        voice.sourcePan = nextPan;
        voice.panEditDelta = (voice.targetPanEdit - voice.panEdit) / static_cast<float>(editFrames);
        voice.panEditRemaining = editFrames;
    }
}

void SampleEngine::handle(const RenderEvent& event, const PlaybackSnapshot& snapshot,
                          double sampleRate, double bpm) noexcept {
    if (event.kind == EventKind::noteOff) {
        const bool gatedOrUnknownChannel = event.channel < 0
            || static_cast<std::size_t>(event.channel) >= snapshot.channels.size()
            || snapshot.channels[static_cast<std::size_t>(event.channel)].sampleMode == SampleMode::gated;
        for (Voice& voice : voices) {
            if (!voice.active || voice.channel != event.channel || voice.noteId != event.noteId)
                continue;
            voice.releasing = true; // One-shots remain audible, but cannot slide.
            voice.slideRemaining = 0;
            voice.targetPitch = voice.pitch;
            voice.targetVelocity = voice.velocity;
            voice.targetPan = voice.pan;
            voice.targetModX = voice.modX;
            voice.targetModY = voice.modY;
            voice.pitchDelta = 0.0;
            voice.velocityDelta = voice.panDelta = voice.modXDelta = voice.modYDelta = 0.0f;
            // A sequenced one-shot's note end deliberately only removes it
            // from slide eligibility, preserving its natural drum tail. Live
            // keyboard/mouse preview is held-note behaviour even on that row,
            // and must therefore receive a bounded release.
            if (event.forceRelease || isLiveVoiceId(event.noteId) || gatedOrUnknownChannel) {
                startRelease(voice, boundedRampFrames(sampleRate, kClickRampSeconds));
            }
            if (voice.channel >= 0 && voice.channel < maxChannels
                && voice.color >= 0 && voice.color < maxChannels && finite(voice.pitch)) {
                LastPitch& cached = audioState.lastPitch[static_cast<std::size_t>(voice.channel)]
                                                           [static_cast<std::size_t>(voice.color)];
                if (cached.valid && cached.channelId == voice.channelId && cached.sample == voice.sample
                    && cached.noteId == voice.noteId)
                    cached.pitch = voice.pitch;
            }
        }
        return;
    }

    if (event.kind == EventKind::noteOn) {
        if (event.channel < 0 || static_cast<std::size_t>(event.channel) >= snapshot.channels.size())
            return;
        const Channel& channel = snapshot.channels[static_cast<std::size_t>(event.channel)];
        if (channel.destination != Destination::sample || channel.muted || !channel.sample)
            return;
        const SampleData* sample = channel.sample.get();
        if (sample->left.empty() && sample->right.empty())
            return;

        // A chase/retrigger must not layer unbounded one-shot copies that share
        // one stable ID. Keep the old instance only as a short click-free tail;
        // the new onset below always owns the active identity going forward.
        const int releaseFrames = boundedRampFrames(sampleRate, kClickRampSeconds);
        for (Voice& voice : voices) {
            // Pattern one-shot offs set releasing only to remove slide
            // eligibility (releaseRemaining remains zero). Fade that natural
            // tail once, but never restart the fade of an older duplicate on
            // every subsequent seek/retrigger.
            if (voice.active && voice.channel == event.channel && (voice.noteId == event.noteId || channel.cutItself)
                && (!voice.releasing || voice.releaseRemaining == 0))
                startRelease(voice, releaseFrames);
        }

        Voice* destination = nullptr;
        for (Voice& voice : voices) {
            if (!voice.active) {
                destination = &voice;
                break;
            }
        }
        // Prefer a released one-shot if all slots are occupied. This is a
        // deterministic, click-free-in-practice voice-steal policy for v0.1.
        if (destination == nullptr) {
            for (Voice& voice : voices) {
                if (voice.releasing) {
                    destination = &voice;
                    break;
                }
            }
        }
        if (destination == nullptr)
            destination = &voices.front();

        // Portamento is not a silent FL slide-controller event.  A flagged
        // note still starts its own sample/envelope voice; only that new
        // voice's resampling pitch moves from the prior row/colour reference.
        const double targetPitch = static_cast<double>(event.pitch) + event.finePitch;
        const bool cacheableGroup = event.channel >= 0 && event.channel < maxChannels
            && event.color >= 0 && event.color < maxChannels;
        LastPitch* previousPitch = nullptr;
        if (cacheableGroup) {
            LastPitch& cached = audioState.lastPitch[static_cast<std::size_t>(event.channel)]
                                                       [static_cast<std::size_t>(event.color)];
            if (cached.valid && cached.channelId == channel.id && cached.sample == sample
                && finite(cached.pitch))
                previousPitch = &cached;
        }
        double startPitch = targetPitch;
        if (previousPitch != nullptr && event.portamento) {
            // A prior FL slide or portamento may still be moving.  Its live
            // voice supplies the actual current reference; cache.pitch is the
            // retained endpoint after that voice has ended.
            startPitch = previousPitch->pitch;
            for (const Voice& candidate : voices) {
                if (candidate.active && candidate.channel == event.channel && candidate.color == event.color
                    && candidate.noteId == previousPitch->noteId && finite(candidate.pitch)) {
                    startPitch = candidate.pitch;
                    break;
                }
            }
        }

        Voice voice;
        voice.active = true;
        voice.channel = event.channel;
        voice.color = event.color;
        voice.noteId = event.noteId;
        voice.channelId = channel.id;
        voice.sample = sample;
        voice.position = 0.0;
        voice.pitch = startPitch;
        voice.targetPitch = targetPitch;
        voice.velocity = clamp01(event.velocity);
        voice.targetVelocity = voice.velocity;
        voice.sourceVelocity = voice.velocity;
        voice.pan = clampPan(event.pan);
        voice.targetPan = voice.pan;
        voice.sourcePan = voice.pan;
        voice.modX = clamp01(event.modX);
        voice.targetModX = voice.modX;
        voice.modY = clamp01(event.modY);
        voice.targetModY = voice.modY;
        voice.attackRemaining = boundedRampFrames(sampleRate, kClickRampSeconds);
        voice.envelope = 0.0f;
        voice.envelopeDelta = 1.0f / static_cast<float>(voice.attackRemaining);
        if (previousPitch != nullptr && event.portamento) {
            voice.slideRemaining = portamentoFrames(sampleRate, channel.portamentoSeconds);
            voice.pitchDelta = (voice.targetPitch - voice.pitch) / static_cast<double>(voice.slideRemaining);
            // The shared ramp metadata intentionally leaves every non-pitch
            // property neutral: portamento does not borrow FL slide controls.
            voice.velocityDelta = voice.panDelta = voice.modXDelta = voice.modYDelta = 0.0f;
        }
        *destination = voice;
        if (cacheableGroup) {
            LastPitch& cached = audioState.lastPitch[static_cast<std::size_t>(event.channel)]
                                                       [static_cast<std::size_t>(event.color)];
            cached.valid = true;
            cached.channelId = channel.id;
            cached.noteId = event.noteId;
            cached.sample = sample;
            // The target is the musical pitch of the most recently played
            // note, even while its individual voice is still gliding there.
            // Same-offset portamento chord events are intentionally processed
            // in event order, so later notes in that group see the prior
            // event's target. This is a bounded FL-like starting point, not a
            // global mono/legato or per-chord voice-matching rule.
            cached.pitch = targetPitch;
        }
        return;
    }

    // FL-style slides do not make a note. They apply only to currently held,
    // non-releasing voices in the same channel and note-color group.
    if (event.channel < 0 || static_cast<std::size_t>(event.channel) >= snapshot.channels.size())
        return;
    double topPitch = -std::numeric_limits<double>::infinity();
    bool found = false;
    for (const Voice& voice : voices) {
        if (voice.active && !voice.releasing && voice.channel == event.channel && voice.color == event.color) {
            topPitch = std::max(topPitch, voice.pitch);
            found = true;
        }
    }
    if (!found)
        return;

    const double safeRate = finite(sampleRate) && sampleRate > 0.0 ? sampleRate : 44100.0;
    const double safeBpm = finite(bpm) && bpm > 0.0 ? bpm : 120.0;
    const double seconds = std::max(0.0, event.slideBeats) * 60.0 / safeBpm;
    const double framesDouble = seconds * safeRate;
    const std::int64_t duration = framesDouble >= static_cast<double>(std::numeric_limits<std::int64_t>::max())
        ? std::numeric_limits<std::int64_t>::max()
        : static_cast<std::int64_t>(std::llround(framesDouble));
    const double interval = static_cast<double>(event.pitch) + event.finePitch - topPitch;

    for (Voice& voice : voices) {
        if (!voice.active || voice.releasing || voice.channel != event.channel || voice.color != event.color)
            continue;
        voice.targetPitch = voice.pitch + interval;
        voice.targetVelocity = clamp01(event.velocity);
        voice.targetPan = clampPan(event.pan);
        voice.targetModX = clamp01(event.modX);
        voice.targetModY = clamp01(event.modY);
        if (duration <= 0) {
            voice.pitch = voice.targetPitch;
            voice.velocity = voice.targetVelocity;
            voice.pan = voice.targetPan;
            voice.modX = voice.targetModX;
            voice.modY = voice.targetModY;
            voice.slideRemaining = 0;
            voice.pitchDelta = 0.0;
            voice.velocityDelta = voice.panDelta = voice.modXDelta = voice.modYDelta = 0.0f;
        } else {
            voice.slideRemaining = duration;
            voice.pitchDelta = (voice.targetPitch - voice.pitch) / static_cast<double>(duration);
            voice.velocityDelta = (voice.targetVelocity - voice.velocity) / static_cast<float>(duration);
            voice.panDelta = (voice.targetPan - voice.pan) / static_cast<float>(duration);
            voice.modXDelta = (voice.targetModX - voice.modX) / static_cast<float>(duration);
            voice.modYDelta = (voice.targetModY - voice.modY) / static_cast<float>(duration);
        }
    }
}

void SampleEngine::render(float* const* outputs, int numOutputChannels, int frames,
                          std::span<const RenderEvent> events, const PlaybackSnapshot& snapshot,
                          double sampleRate, double bpm) noexcept {
    if (frames <= 0)
        return;
    const double safeRate = finite(sampleRate) && sampleRate > 0.0 ? sampleRate : 44100.0;
    const auto retainCompletedPitch = [this](const Voice& voice) noexcept {
        if (voice.channel < 0 || voice.channel >= maxChannels
            || voice.color < 0 || voice.color >= maxChannels || !finite(voice.pitch))
            return;
        LastPitch& cached = audioState.lastPitch[static_cast<std::size_t>(voice.channel)]
                                                   [static_cast<std::size_t>(voice.color)];
        if (cached.valid && cached.channelId == voice.channelId && cached.sample == voice.sample
            && cached.noteId == voice.noteId)
            cached.pitch = voice.pitch;
    };

    const auto renderRange = [&](int begin, int end) {
        for (int frame = begin; frame < end; ++frame) {
            for (Voice& voice : voices) {
                if (!voice.active || voice.sample == nullptr)
                    continue;
                const SampleData& sample = *voice.sample;
                const std::size_t length = std::max(sample.left.size(), sample.right.size());
                if (length == 0 || !finite(voice.position)
                    || voice.position >= static_cast<double>(length) || voice.position < 0.0) {
                    retainCompletedPitch(voice);
                    voice.active = false;
                    continue;
                }
                const std::size_t index = static_cast<std::size_t>(voice.position);
                const std::size_t next = std::min(index + 1, length - 1);
                const float fraction = static_cast<float>(voice.position - static_cast<double>(index));
                const auto at = [&](const std::vector<float>& data, std::size_t element, const std::vector<float>& fallback) noexcept {
                    const float value = !data.empty() ? data[std::min(element, data.size() - 1)]
                        : (fallback.empty() ? 0.0f : fallback[std::min(element, fallback.size() - 1)]);
                    return finite(value) ? value : 0.0f;
                };
                const float left0 = at(sample.left, index, sample.right);
                const float left1 = at(sample.left, next, sample.right);
                const float right0 = at(sample.right, index, sample.left);
                const float right1 = at(sample.right, next, sample.left);
                const float rawLeft = left0 * (1.0f - fraction) + left1 * fraction;
                const float rawRight = right0 * (1.0f - fraction) + right1 * fraction;

                // The document defaults (modX=0.5, modY=0) are transparent:
                // loaded PCM must remain PCM rather than acquiring an implicit
                // one-pole colour or level cut. Lower modX intentionally asks
                // for low-pass modulation; values at/above the neutral midpoint
                // bypass it. modY remains a small upward level modulation.
                const float cutoff = clamp01(2.0f * voice.modX);
                voice.filterLeft += (rawLeft - voice.filterLeft) * cutoff;
                voice.filterRight += (rawRight - voice.filterRight) * cutoff;
                if (!finite(voice.filterLeft)) voice.filterLeft = 0.0f;
                if (!finite(voice.filterRight)) voice.filterRight = 0.0f;
                const float channelGain = (voice.channel >= 0 && static_cast<std::size_t>(voice.channel) < snapshot.channels.size())
                    ? snapshot.channels[static_cast<std::size_t>(voice.channel)].gain : 0.0f;
                const float channelPan = (voice.channel >= 0 && static_cast<std::size_t>(voice.channel) < snapshot.channels.size())
                    ? snapshot.channels[static_cast<std::size_t>(voice.channel)].pan : 0.0f;
                const float gain = clamp01(voice.velocity + voice.velocityEdit) * clamp01(channelGain)
                    * (1.0f + 0.25f * clamp01(voice.modY)) * clamp01(voice.envelope);
                const float pan = clampPan(voice.pan + voice.panEdit + channelPan);
                const float leftGain = std::sqrt(0.5f * (1.0f - pan)) * gain;
                const float rightGain = std::sqrt(0.5f * (1.0f + pan)) * gain;
                int pair = (voice.channel >= 0 && static_cast<std::size_t>(voice.channel) < snapshot.channels.size())
                    ? std::clamp(snapshot.channels[static_cast<std::size_t>(voice.channel)].outputPair, 0, outputPairs - 1) : 0;
                if (outputs != nullptr && (pair * 2 + 1 >= numOutputChannels
                    || outputs[pair * 2] == nullptr || outputs[pair * 2 + 1] == nullptr)) pair = 0;
                const int leftOutput = pair * 2;
                const float leftSample = voice.filterLeft * leftGain;
                const float rightSample = voice.filterRight * rightGain;
                if (outputs != nullptr && leftOutput < numOutputChannels && outputs[leftOutput] != nullptr && finite(leftSample))
                    outputs[leftOutput][frame] += leftSample;
                if (outputs != nullptr && leftOutput + 1 < numOutputChannels && outputs[leftOutput + 1] != nullptr && finite(rightSample))
                    outputs[leftOutput + 1][frame] += rightSample;

                const double sourceRate = finite(sample.sampleRate) && sample.sampleRate > 0.0 ? sample.sampleRate : safeRate;
                const double semitones = finite(voice.pitch) ? voice.pitch - static_cast<double>(sample.rootKey) : 0.0;
                const double ratio = std::exp2(semitones / 12.0) * sourceRate / safeRate;
                voice.position += finite(ratio) ? std::clamp(ratio, 0.00001, 64.0) : 1.0;

                if (voice.releaseRemaining > 0) {
                    voice.envelope = std::max(0.0f, voice.envelope + voice.envelopeDelta);
                    if (--voice.releaseRemaining == 0) {
                        retainCompletedPitch(voice);
                        voice = {};
                        continue;
                    }
                } else if (voice.attackRemaining > 0) {
                    voice.envelope = std::min(1.0f, voice.envelope + voice.envelopeDelta);
                    if (--voice.attackRemaining == 0) {
                        voice.envelope = 1.0f;
                        voice.envelopeDelta = 0.0f;
                    }
                }

                if (voice.slideRemaining > 0) {
                    voice.pitch += voice.pitchDelta;
                    voice.velocity += voice.velocityDelta;
                    voice.pan += voice.panDelta;
                    voice.modX += voice.modXDelta;
                    voice.modY += voice.modYDelta;
                    --voice.slideRemaining;
                    if (voice.slideRemaining == 0) {
                        voice.pitch = voice.targetPitch;
                        voice.velocity = voice.targetVelocity;
                        voice.pan = voice.targetPan;
                        voice.modX = voice.targetModX;
                        voice.modY = voice.targetModY;
                        voice.pitchDelta = 0.0;
                        voice.velocityDelta = voice.panDelta = voice.modXDelta = voice.modYDelta = 0.0f;
                    }
                }
                if (voice.velocityEditRemaining > 0) {
                    voice.velocityEdit += voice.velocityEditDelta;
                    if (--voice.velocityEditRemaining == 0)
                        voice.velocityEdit = voice.targetVelocityEdit;
                }
                if (voice.panEditRemaining > 0) {
                    voice.panEdit += voice.panEditDelta;
                    if (--voice.panEditRemaining == 0)
                        voice.panEdit = voice.targetPanEdit;
                }
            }
        }
    };

    int rendered = 0;
    std::size_t eventIndex = 0;
    while (eventIndex < events.size()) {
        int offset = std::clamp(events[eventIndex].sampleOffset, 0, frames);
        if (offset < rendered)
            offset = rendered;
        renderRange(rendered, offset);
        while (eventIndex < events.size() && std::clamp(events[eventIndex].sampleOffset, 0, frames) <= offset) {
            handle(events[eventIndex], snapshot, safeRate, bpm);
            ++eventIndex;
        }
        rendered = offset;
    }
    renderRange(rendered, frames);
}

void quickChop(std::vector<Note>& notes, std::span<const Id> selection, double grid, Id& nextId) {
    if (!(finite(grid) && grid > 0.0) || selection.empty())
        return;
    std::vector<Note> result;
    result.reserve(notes.size());
    for (const Note& note : notes) {
        if (!contains(selection, note.id) || note.length <= grid || note.slide) {
            result.push_back(note);
            continue;
        }
        double offset = 0.0;
        bool first = true;
        while (offset < note.length - kEventEpsilon) {
            Note piece = note;
            piece.id = first ? note.id : nextStableId(nextId);
            piece.start = note.start + offset;
            piece.length = std::min(grid, note.length - offset);
            result.push_back(piece);
            offset += grid;
            first = false;
        }
    }
    notes = std::move(result);
}

void quantize(std::vector<Note>& notes, std::span<const Id> selection, double grid, float strength) {
    if (!(finite(grid) && grid > 0.0) || selection.empty())
        return;
    const double amount = std::clamp(static_cast<double>(strength), 0.0, 1.0);
    for (Note& note : notes) {
        if (!contains(selection, note.id))
            continue;
        const double targetStart = std::round(note.start / grid) * grid;
        const double targetEnd = std::round((note.start + note.length) / grid) * grid;
        note.start += (targetStart - note.start) * amount;
        const double end = note.start + note.length;
        note.length = std::max(0.0, note.length + (targetEnd - end) * amount);
    }
}

void strum(std::vector<Note>& notes, std::span<const Id> selection, double spacing, float velocitySlope) {
    if (!finite(spacing) || selection.empty())
        return;
    std::vector<std::size_t> indexes;
    indexes.reserve(notes.size());
    for (std::size_t index = 0; index < notes.size(); ++index) {
        if (contains(selection, notes[index].id))
            indexes.push_back(index);
    }
    std::stable_sort(indexes.begin(), indexes.end(), [&notes](std::size_t left, std::size_t right) {
        if (notes[left].pitch != notes[right].pitch)
            return notes[left].pitch < notes[right].pitch;
        if (notes[left].start != notes[right].start)
            return notes[left].start < notes[right].start;
        return notes[left].id < notes[right].id;
    });
    for (std::size_t order = 0; order < indexes.size(); ++order) {
        Note& note = notes[indexes[order]];
        note.start += spacing * static_cast<double>(order);
        note.velocity = clamp01(note.velocity + velocitySlope * static_cast<float>(order));
    }
}

void arpeggiate(std::vector<Note>& notes, std::span<const Id> selection, double grid, Id& nextId) {
    if (!(finite(grid) && grid > 0.0) || selection.empty())
        return;
    std::vector<Note> chosen;
    std::vector<Note> untouched;
    chosen.reserve(notes.size());
    untouched.reserve(notes.size());
    for (const Note& note : notes) {
        (contains(selection, note.id) ? chosen : untouched).push_back(note);
    }
    if (chosen.empty())
        return;
    std::stable_sort(chosen.begin(), chosen.end(), [](const Note& left, const Note& right) {
        if (left.pitch != right.pitch)
            return left.pitch < right.pitch;
        if (left.start != right.start)
            return left.start < right.start;
        return left.id < right.id;
    });
    double first = chosen.front().start;
    double last = first;
    for (const Note& note : chosen) {
        first = std::min(first, note.start);
        last = std::max(last, note.start + std::max(note.length, grid));
    }
    last = std::max(last, first + grid * static_cast<double>(chosen.size()));

    std::vector<bool> used(chosen.size(), false);
    std::vector<Note> generated;
    for (double start = first, step = 0; start < last - kEventEpsilon; start += grid, ++step) {
        const std::size_t sourceIndex = static_cast<std::size_t>(static_cast<long long>(step) % static_cast<long long>(chosen.size()));
        Note note = chosen[sourceIndex];
        note.start = start;
        note.length = std::min(grid, last - start);
        note.id = used[sourceIndex] ? nextStableId(nextId) : note.id;
        used[sourceIndex] = true;
        generated.push_back(note);
    }
    untouched.insert(untouched.end(), generated.begin(), generated.end());
    notes = std::move(untouched);
}

void quickLegato(std::vector<Note>& notes, std::span<const Id> selection) {
    if (selection.empty())
        return;
    std::vector<std::size_t> indexes;
    for (std::size_t index = 0; index < notes.size(); ++index) {
        if (contains(selection, notes[index].id))
            indexes.push_back(index);
    }
    std::stable_sort(indexes.begin(), indexes.end(), [&notes](std::size_t left, std::size_t right) {
        if (notes[left].start != notes[right].start)
            return notes[left].start < notes[right].start;
        return notes[left].id < notes[right].id;
    });
    for (std::size_t index = 0; index + 1 < indexes.size(); ++index) {
        Note& note = notes[indexes[index]];
        const double nextStart = notes[indexes[index + 1]].start;
        if (nextStart > note.start)
            note.length = nextStart - note.start;
    }
}
} // namespace prism
