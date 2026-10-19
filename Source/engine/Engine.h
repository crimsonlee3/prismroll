#pragma once

#include <array>
#include <cstdint>
#include <memory>
#include <span>
#include <string>
#include <vector>

namespace prism {
using Id = std::uint64_t;
constexpr int maxChannels = 16;
constexpr int maxVoices = 128;
constexpr int maxBlockEvents = 4096;
constexpr int outputPairs = 16;
constexpr double ticksPerQuarter = 9600.0;

enum class Destination { sample, hosted, receiver };
enum class SampleMode { oneShot, gated };
struct SampleData {
    std::vector<float> left, right;
    double sampleRate = 44100.0;
    int rootKey = 60;
    std::string sourcePath;
    bool isPreviewTone = false;
};
struct Note {
    Id id = 0;
    double start = 0.0, length = 1.0;
    int pitch = 60, color = 0;
    float velocity = 0.8f, releaseVelocity = 0.0f, pan = 0.0f;
    float finePitch = 0.0f, modX = 0.5f, modY = 0.0f;
    bool slide = false, portamento = false, muted = false;
};
// The source piano roll remains chromatic. These modes only affect the
// sounding pitch of events emitted for an individual channel.
enum ScaleMapping { off = 0, major = 1, naturalMinor = 2 };
struct Channel {
    Id id = 0;
    std::string name = "Sampler";
    std::uint32_t argb = 0xff8bc887;
    Destination destination = Destination::sample;
    bool muted = false, solo = false;
    float gain = 0.8f, pan = 0.0f;
    int outputPair = 0;
    SampleMode sampleMode = SampleMode::oneShot;
    // FL-style portamento is a new-note pitch transition.  It is independent
    // from a note's timeline length and is deliberately bounded on load.
    double portamentoSeconds = 0.1;
    std::shared_ptr<const SampleData> sample;
    std::string pluginIdentifier;
    std::vector<std::uint8_t> pluginState;
    std::string pluginDescription;
    bool cutItself = false;
    // Kept at the end to preserve legacy aggregate initializers. Values are
    // normalized on document load/compile; the public mapper also defends
    // direct callers against malformed state.
    int transposeSemitones = 0;
    ScaleMapping scaleMapping = off;
    int scaleRoot = 0;
};
// Maps one raw authored/source MIDI pitch to this channel's sounding MIDI
// pitch. A result of -1 means the key is intentionally unplayable (strict
// white-key mapping) or the result would be outside the MIDI range.
int channelPitch(const Channel&, int sourcePitch) noexcept;
struct Sequence { Id channelId = 0; std::vector<Note> notes; };
struct Pattern { Id id = 1; std::string name = "Pattern 1"; double length = 16.0; std::vector<Sequence> sequences; };
struct Document {
    int schemaVersion = 1;
    std::uint64_t revision = 1;
    Id nextId = 100, activePattern = 1;
    std::string sessionId;
    std::vector<Channel> channels;
    std::vector<Pattern> patterns;
};

Pattern* activePattern(Document&) noexcept;
const Pattern* activePattern(const Document&) noexcept;
Sequence* sequence(Document&, Id channelId) noexcept;
const Sequence* sequence(const Document&, Id channelId) noexcept;
// A new project starts blank; loading the supplied musical phrase is explicit.
Document makeInitialDocument();
Document makeDemoDocument();
void normalize(Document&);

enum class EventKind { noteOff, noteOn, slide };
struct RenderEvent {
    EventKind kind = EventKind::noteOn;
    int sampleOffset = 0, channel = 0, pitch = 60, color = 0;
    Id noteId = 0;
    float velocity = 0.8f, pan = 0.0f, finePitch = 0.0f, modX = 0.5f, modY = 0.0f;
    double slideBeats = 0.0;
    std::uint32_t sourceOrder = 0;
    // Kept last so existing aggregate initialization, including sourceOrder,
    // remains source-compatible.
    bool portamento = false;
    // An internal scheduler boundary off may need to stop a sampler one-shot,
    // rather than merely ending its FL-style slide eligibility.  It remains
    // last so legacy aggregate initializers retain their meaning.
    bool forceRelease = false;
    // The processor may already have routed this event to a hosted/receiver
    // MIDI destination while it remains present for the native sampler path.
    // Appended to preserve all existing aggregate initializer ordering.
    bool midiAlreadyRouted = false;
};
struct CompiledEvent { double beat = 0.0; RenderEvent event; };
struct PlaybackSnapshot {
    std::uint64_t revision = 0;
    double patternLength = 16.0;
    std::vector<Channel> channels;
    std::vector<std::vector<Note>> notes;
    std::vector<CompiledEvent> events;
};
std::unique_ptr<PlaybackSnapshot> compile(const Document&);
struct HostContext {
    double beat = 0.0, bpm = 120.0, sampleRate = 44100.0;
    int frames = 0;
    bool playing = false, positionValid = true;
    // When enabled with a finite, non-empty range, beat is a score-coordinate
    // transport position and [loopStart, loopEnd) is the repeating selected
    // score window. A host may report that coordinate wrapping backwards at
    // loopEnd, or may report its equivalent monotonically unwrapped timeline.
    // These fields are appended to preserve existing aggregate initializers.
    bool loopEnabled = false;
    double loopStart = 0.0, loopEnd = 0.0;
};
class Scheduler {
public:
    int process(const PlaybackSnapshot&, const HostContext&, std::span<RenderEvent> output) noexcept;
    // Adopt a semantically continuous snapshot revision without treating it as
    // a transport seek.  The caller must reserve reset() for a real rebuild.
    void acceptRevision(std::uint64_t) noexcept;
    void reset() noexcept;
    bool overflowed() const noexcept { return overflow; }
    // True only for the most recent process() call when the scheduled state was
    // rebuilt (start, unaccepted revision, or genuine transport seek). Consumers
    // should clear physical/sample voices before applying the returned chase-ons.
    // Small host PPQ rounding error deliberately leaves this false.
    bool discontinuityDetected() const noexcept { return discontinuity; }
private:
    double expectedBeat = 0.0;
    double lastRequestedBeat = 0.0;
    double effectiveLoopStart = 0.0, effectiveLoopEnd = 0.0;
    double loopTimelineOffset = 0.0;
    bool wasPlaying = false, overflow = false, discontinuity = false;
    bool effectiveLoopEnabled = false, loopHostWrapped = false, haveRequestedBeat = false;
    std::uint64_t revision = 0;
};
class SampleEngine {
public:
    void render(float* const* outputs, int numOutputChannels, int frames,
                std::span<const RenderEvent>, const PlaybackSnapshot&,
                double sampleRate, double bpm) noexcept;
    // Called on the audio thread while previous is still retained.  It keeps
    // voices whose stable channel/note/sample identities survived a musical
    // snapshot edit and makes raw sample pointers safe before previous retires.
    void reconcile(const PlaybackSnapshot& previous, const PlaybackSnapshot& next,
                   double sampleRate) noexcept;
    // Transport rebuild cleanup: fade only document/sequencer voices through
    // the normal click ramp. Reserved live keyboard/preview voices, and their
    // portamento references, deliberately remain intact. allNotesOff() is the
    // separate hard-panic operation.
    void releasePatternVoices(double sampleRate) noexcept;
    void allNotesOff() noexcept;
    int activeVoiceCount() const noexcept;
private:
    struct LastPitch {
        bool valid = false;
        Id channelId = 0;
        Id noteId = 0;
        const SampleData* sample = nullptr;
        double pitch = 60.0;
    };
    // This remains allocation-free in render/handle.  Portamento uses a rack
    // row and colour group, rather than a global last-note or mono allocator.
    struct AudioThreadState {
        std::array<std::array<LastPitch, maxChannels>, maxChannels> lastPitch {};
    };
    struct Voice {
        bool active = false, releasing = false;
        int channel = 0, color = 0;
        Id noteId = 0, channelId = 0;
        const SampleData* sample = nullptr;
        double position = 0.0, pitch = 60.0, targetPitch = 60.0, pitchDelta = 0.0;
        float velocity = 0.8f, targetVelocity = 0.8f, velocityDelta = 0.0f;
        float pan = 0.0f, targetPan = 0.0f, panDelta = 0.0f;
        // Snapshot-edit offsets deliberately sit outside FL-style slide
        // values, so a live pitch slide is never reset by an edit.
        float sourceVelocity = 0.8f, velocityEdit = 0.0f, targetVelocityEdit = 0.0f, velocityEditDelta = 0.0f;
        float sourcePan = 0.0f, panEdit = 0.0f, targetPanEdit = 0.0f, panEditDelta = 0.0f;
        std::int32_t velocityEditRemaining = 0, panEditRemaining = 0;
        float modX = 0.5f, modY = 0.0f, targetModX = 0.5f, targetModY = 0.0f;
        float modXDelta = 0.0f, modYDelta = 0.0f;
        float filterLeft = 0.0f, filterRight = 0.0f;
        std::int64_t slideRemaining = 0;
        std::int32_t attackRemaining = 0, releaseRemaining = 0;
        float envelope = 1.0f, envelopeDelta = 0.0f;
    };
    std::array<Voice, maxVoices> voices{};
    AudioThreadState audioState {};
    void handle(const RenderEvent&, const PlaybackSnapshot&, double sampleRate, double bpm) noexcept;
    static void startRelease(Voice&, int frames) noexcept;
    friend class TestEngineAccess;
};

void quickChop(std::vector<Note>&, std::span<const Id> selection, double grid, Id& nextId);
void quantize(std::vector<Note>&, std::span<const Id> selection, double grid, float strength = 1.0f);
void strum(std::vector<Note>&, std::span<const Id> selection, double spacing, float velocitySlope = 0.0f);
void arpeggiate(std::vector<Note>&, std::span<const Id> selection, double grid, Id& nextId);
void quickLegato(std::vector<Note>&, std::span<const Id> selection);
}
