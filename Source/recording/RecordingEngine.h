#pragma once

#include "../engine/Engine.h"

#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <span>

namespace prism {

/** A MIDI event already translated by the processor, with its source MIDI
    channel represented by color in the engine's normal 0...15 range. */
enum class RecordingMidiKind : std::uint8_t {
    noteOn,
    noteOff,
    sustainOn,
    sustainOff,
    // Processor translates filtered CC120/CC123 to this color-scoped event.
    allNotesOff
};

struct RecordingMidiEvent {
    RecordingMidiKind kind = RecordingMidiKind::noteOn;
    int pitch = 60;
    float velocity = 0.8f;
    int color = 0;
    int sampleOffset = 0;
};

// Kept as an alias so processor code can use the initially proposed name.
using RecordedMidiEvent = RecordingMidiEvent;

/** A complete note ready for the message thread to add to a Document.  id is
    deliberately zero: the UI/document transaction assigns the stable id. */
struct RecordedNote {
    Id channelId = 0;
    Note note{};
};

/**
    Captures incoming MIDI into completed piano-roll notes without touching a
    Document.  Exactly one real-time producer may call process(), and exactly
    one message-thread consumer may call pop().  No method called from process
    allocates, locks, deletes, or invokes user code.

    setArmed() only changes an atomic control flag.  It deliberately does not
    change host/local transport or any DAW record setting.  The next process()
    call observes disarming and closes held notes at the last processed beat.

    Call process() for every audio callback, including callbacks while stopped,
    so a stop or disarm can flush held notes.  Events must be in nondecreasing
    sampleOffset order (JUCE MidiBuffer iteration already provides this).
*/
class RecordingEngine {
public:
    static constexpr std::size_t completedNoteCapacity = 2048;
    static constexpr std::size_t maxInputEventsPerBlock = 1024;
    static constexpr std::size_t maxSegmentsPerNote = 64;

    void setArmed(bool armed) noexcept;
    [[nodiscard]] bool isArmed() const noexcept;

    // Compatibility names for the processor-facing setRecording/isRecording API.
    void setRecording(bool recording) noexcept { setArmed(recording); }
    [[nodiscard]] bool isRecording() const noexcept { return isArmed(); }

    /**
        Capture a block for the currently selected rack channel.  channelId is
        captured on note-on, rather than note-off, so a later rack selection
        change cannot move a held note to another row.  patternLength is in
        beats and completed notes are split at pattern boundaries. Adjacent,
        otherwise identical note-on or note-off events at the same sample
        offset in this one input span are treated as duplicate delivery; other
        re-attacks are retained exactly as supplied.
    */
    void process(const HostContext& context, Id channelId, double patternLength,
                 std::span<const RecordingMidiEvent> events) noexcept;

    /** Pop one completed note on the message thread. */
    [[nodiscard]] bool pop(RecordedNote& result) noexcept;

    /** Count of completed-note queue losses, capped input events, and notes
        cancelled because a pathological transport jump would require more
        than maxSegmentsPerNote output chunks. */
    [[nodiscard]] std::uint64_t droppedCount() const noexcept;

    /**
        Cancel real-time held state before a stopped, exclusive prepare/reset.
        This intentionally does not rewind or clear the SPSC FIFO: its reader
        may still be draining notes published by a prior callback.
    */
    void reset() noexcept;

private:
    template <class T, std::size_t Capacity>
    class RecordingSpscFifo {
    public:
        [[nodiscard]] bool push(const T& value) noexcept {
            const auto writeIndex = write.load(std::memory_order_relaxed);
            if (writeIndex - read.load(std::memory_order_acquire) >= Capacity) return false;
            data[static_cast<std::size_t>(writeIndex % Capacity)] = value;
            write.store(writeIndex + 1, std::memory_order_release);
            return true;
        }

        [[nodiscard]] bool pop(T& value) noexcept {
            const auto readIndex = read.load(std::memory_order_relaxed);
            if (readIndex == write.load(std::memory_order_acquire)) return false;
            value = data[static_cast<std::size_t>(readIndex % Capacity)];
            read.store(readIndex + 1, std::memory_order_release);
            return true;
        }

    private:
        std::array<T, Capacity> data{};
        std::atomic<std::uint64_t> read{0};
        std::atomic<std::uint64_t> write{0};
    };

    struct HeldNote {
        bool active = false;
        bool releasedUnderSustain = false;
        Id channelId = 0;
        // startBeat is the authored piano-roll coordinate, while
        // startTimeline is monotonic audio-thread time used only to measure
        // duration.  They deliberately diverge when a host cycles a custom
        // sub-range of a longer pattern.
        double startBeat = 0.0;
        double startTimeline = 0.0;
        int pitch = 60;
        int color = 0;
        float velocity = 0.8f;
        float releaseVelocity = 0.0f;
    };

    static constexpr std::size_t heldNoteCount = 16u * 128u;

    [[nodiscard]] static std::size_t heldIndex(int color, int pitch) noexcept;
    [[nodiscard]] static double wrapBeat(double beat, double patternLength) noexcept;
    [[nodiscard]] static bool validPatternLength(double patternLength) noexcept;
    [[nodiscard]] static bool validLoopWindow(const HostContext& context) noexcept;
    [[nodiscard]] static double loopPhase(double beat, double loopStart, double loopEnd,
                                          double tolerance) noexcept;
    [[nodiscard]] static double loopAuthoredBeat(double beat, double loopStart, double loopEnd,
                                                 double patternLength, double tolerance) noexcept;
    [[nodiscard]] static bool looksLikePatternLoop(double previousRawStart,
                                                    double currentRawStart,
                                                    double previousSpan,
                                                    double patternLength) noexcept;
    void finishHeld(HeldNote& held, double endBeat, double patternLength) noexcept;
    void flushHeld(double endBeat, double patternLength) noexcept;
    void clearHeld() noexcept;
    void drop(std::uint64_t amount = 1) noexcept;

    std::atomic<bool> armed{false};
    std::atomic<std::uint64_t> dropped{0};
    RecordingSpscFifo<RecordedNote, completedNoteCapacity> completedNotes;
    std::array<HeldNote, heldNoteCount> heldNotes{};
    std::array<bool, 16> sustainDown{};

    // Audio-thread-only transport state.
    bool transportKnown = false;
    double previousRawStart = 0.0;
    double previousRawEnd = 0.0;
    double previousBlockSpan = 0.0;
    double previousPatternLength = 0.0;
    double lastProcessedBeat = 0.0;
    bool previousLoopEnabled = false;
    double previousLoopStart = 0.0;
    double previousLoopEnd = 0.0;
    double previousLoopPhaseStart = 0.0;
};

} // namespace prism
