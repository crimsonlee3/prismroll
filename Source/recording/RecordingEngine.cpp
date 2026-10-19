#include "RecordingEngine.h"

#include <algorithm>
#include <cmath>
#include <limits>

namespace prism {
namespace {
constexpr double minimumNoteLength = 1.0e-9;
constexpr double minimumTransportTolerance = 1.0e-7;

[[nodiscard]] bool finite(double value) noexcept {
    return std::isfinite(value);
}

[[nodiscard]] float midiVelocity(float value) noexcept {
    return std::clamp(std::isfinite(value) ? value : 0.0f, 0.0f, 1.0f);
}

[[nodiscard]] double positiveModulo(double value, double period) noexcept {
    double result = std::fmod(value, period);
    if (result < 0.0) result += period;
    return result >= period ? 0.0 : result;
}

// This intentionally has no timing tolerance. It protects against a source
// accidentally placing the same note-on/off into one MidiBuffer twice, without
// turning a legitimate finger roll (including one only a sample later) into a
// single onset. Callers retain channel identity in color, so channels cannot
// be coalesced here either.
[[nodiscard]] bool sameNoteEvent(const RecordingMidiEvent& left,
                                 const RecordingMidiEvent& right) noexcept {
    return (left.kind == RecordingMidiKind::noteOn || left.kind == RecordingMidiKind::noteOff)
        && left.kind == right.kind
        && left.pitch == right.pitch
        && left.velocity == right.velocity
        && left.color == right.color
        && left.sampleOffset == right.sampleOffset;
}
} // namespace

void RecordingEngine::setArmed(bool shouldArm) noexcept {
    armed.store(shouldArm, std::memory_order_release);
}

bool RecordingEngine::isArmed() const noexcept {
    return armed.load(std::memory_order_acquire);
}

bool RecordingEngine::pop(RecordedNote& result) noexcept {
    return completedNotes.pop(result);
}

std::uint64_t RecordingEngine::droppedCount() const noexcept {
    return dropped.load(std::memory_order_relaxed);
}

void RecordingEngine::reset() noexcept {
    // This is deliberately not a FIFO reset.  Rewinding either SPSC cursor
    // could race a message-thread pop and make already-published notes appear
    // twice.  prepare/release callers use this only while the audio callback is
    // stopped and the queued completed notes may still be drained afterwards.
    clearHeld();
    sustainDown.fill(false);
    transportKnown = false;
    previousRawStart = 0.0;
    previousRawEnd = 0.0;
    previousBlockSpan = 0.0;
    previousPatternLength = 0.0;
    lastProcessedBeat = 0.0;
    previousLoopEnabled = false;
    previousLoopStart = 0.0;
    previousLoopEnd = 0.0;
    previousLoopPhaseStart = 0.0;
}

std::size_t RecordingEngine::heldIndex(int color, int pitch) noexcept {
    return static_cast<std::size_t>(color * 128 + pitch);
}

double RecordingEngine::wrapBeat(double beat, double patternLength) noexcept {
    double result = positiveModulo(beat, patternLength);
    // A count-in gate can inject a key that arrived just before PPQ zero.  Do
    // not turn -epsilon into a late note at the final pattern sample.
    if (result <= minimumTransportTolerance
        || patternLength - result <= minimumTransportTolerance) {
        return 0.0;
    }
    return result;
}

bool RecordingEngine::validPatternLength(double patternLength) noexcept {
    return finite(patternLength) && patternLength > minimumNoteLength;
}

bool RecordingEngine::validLoopWindow(const HostContext& context) noexcept {
    return context.loopEnabled && finite(context.loopStart) && finite(context.loopEnd)
        && context.loopEnd > context.loopStart + minimumNoteLength;
}

double RecordingEngine::loopPhase(double beat, double loopStart, double loopEnd,
                                  double tolerance) noexcept {
    const double length = loopEnd - loopStart;
    double offset = positiveModulo(beat - loopStart, length);
    // PPQ often reports an infinitesimal negative value at a cycle boundary.
    // Treat a sub-sample remainder on either side as the start, never loopEnd.
    if (offset <= tolerance || length - offset <= tolerance) offset = 0.0;
    return loopStart + offset;
}

double RecordingEngine::loopAuthoredBeat(double beat, double loopStart, double loopEnd,
                                         double patternLength, double tolerance) noexcept {
    return wrapBeat(loopPhase(beat, loopStart, loopEnd, tolerance), patternLength);
}

bool RecordingEngine::looksLikePatternLoop(double previousRawStart,
                                            double currentRawStart,
                                            double previousSpan,
                                            double patternLength) noexcept {
    if (!validPatternLength(patternLength)) return false;
    const double tolerance = std::max(minimumTransportTolerance,
                                      std::abs(previousSpan) * 2.0 + 1.0e-5);
    const double previousStartPhase = wrapBeat(previousRawStart, patternLength);
    const double currentStartPhase = wrapBeat(currentRawStart, patternLength);

    // A host which reports loop-relative PPQ normally transitions from a block
    // ending at the pattern edge to one starting near zero.  A backwards seek
    // in the middle of the pattern does not meet both conditions and is flushed
    // instead of creating a negative or enormous duration.
    const bool previousReachedEdge = previousStartPhase + previousSpan >= patternLength - tolerance;
    const bool currentStartsAtEdge = currentStartPhase <= tolerance;
    return previousReachedEdge && currentStartsAtEdge;
}

void RecordingEngine::drop(std::uint64_t amount) noexcept {
    dropped.fetch_add(amount, std::memory_order_relaxed);
}

void RecordingEngine::clearHeld() noexcept {
    for (auto& held : heldNotes) held = {};
}

void RecordingEngine::finishHeld(HeldNote& held, double endBeat, double patternLength) noexcept {
    if (!held.active) return;
    held.active = false;
    held.releasedUnderSustain = false;

    if (!validPatternLength(patternLength) || !finite(held.startBeat)
        || !finite(held.startTimeline) || !finite(endBeat)
        || endBeat <= held.startTimeline + minimumNoteLength) {
        return;
    }

    const double totalLength = endBeat - held.startTimeline;
    // A seek or invalid host jump should not make the audio callback emit an
    // unbounded number of wrapped notes.  Drop this one deterministically.
    if (totalLength > patternLength * static_cast<double>(maxSegmentsPerNote) + minimumNoteLength) {
        drop();
        return;
    }

    // The physical timeline can grow without bound through custom host loops,
    // but the recorded start remains in the authored score coordinate.  Step
    // that coordinate by the measured duration so ordinary pattern-boundary
    // splitting remains unchanged without producing 8...16 for a 4...8 loop.
    double cursor = wrapBeat(held.startBeat, patternLength);
    double remaining = totalLength;
    std::size_t segments = 0;
    while (remaining > minimumNoteLength && segments < maxSegmentsPerNote) {
        const double start = wrapBeat(cursor, patternLength);
        double untilBoundary = patternLength - start;
        if (untilBoundary <= minimumNoteLength) untilBoundary = patternLength;
        const double length = std::min(remaining, untilBoundary);
        if (length <= minimumNoteLength || !finite(length)) {
            drop();
            return;
        }

        RecordedNote completed;
        completed.channelId = held.channelId;
        completed.note.id = 0;
        completed.note.start = start;
        completed.note.length = length;
        completed.note.pitch = held.pitch;
        completed.note.color = held.color;
        completed.note.velocity = held.velocity;
        completed.note.releaseVelocity = held.releaseVelocity;
        if (!completedNotes.push(completed)) {
            drop();
            return;
        }

        cursor = wrapBeat(start + length, patternLength);
        remaining -= length;
        ++segments;
    }

    if (remaining > minimumNoteLength) drop();
}

void RecordingEngine::flushHeld(double endBeat, double patternLength) noexcept {
    for (auto& held : heldNotes) finishHeld(held, endBeat, patternLength);
}

void RecordingEngine::process(const HostContext& context, Id channelId, double patternLength,
                              std::span<const RecordingMidiEvent> events) noexcept {
    const bool validContext = context.positionValid && context.playing
        && validPatternLength(patternLength) && finite(context.beat)
        && finite(context.bpm) && context.bpm >= 0.0
        && finite(context.sampleRate) && context.sampleRate > 0.0;
    const bool shouldCapture = isArmed() && validContext;

    // Stopping or disarming must finish notes at the end of the last audio
    // block actually processed, rather than at an arbitrary stopped playhead.
    if (!shouldCapture) {
        if (transportKnown) flushHeld(lastProcessedBeat, previousPatternLength);
        else clearHeld();
        sustainDown.fill(false);
        transportKnown = false;
        return;
    }

    const int frames = std::max(0, context.frames);
    const double blockSpan = static_cast<double>(frames) * context.bpm
        / (60.0 * context.sampleRate);
    if (!finite(blockSpan) || blockSpan < 0.0) {
        if (transportKnown) flushHeld(lastProcessedBeat, previousPatternLength);
        else clearHeld();
        sustainDown.fill(false);
        transportKnown = false;
        return;
    }

    const bool looping = validLoopWindow(context);
    const double beatsPerSample = context.bpm / (60.0 * context.sampleRate);
    // This is deliberately below one sample. It canonicalizes a host's
    // rounded loop endpoint without swallowing a real MIDI event on a later
    // sample (the parent records MIDI at integral sample offsets).
    const double phaseTolerance = std::max(minimumTransportTolerance,
                                           std::abs(beatsPerSample) * 0.49);
    double blockStart = context.beat;
    double loopPhaseStart = context.beat;
    if (looping) {
        const double loopLength = context.loopEnd - context.loopStart;
        loopPhaseStart = loopPhase(context.beat, context.loopStart, context.loopEnd, phaseTolerance);
        blockStart = loopPhaseStart;

        if (transportKnown) {
            const bool patternChanged = std::abs(patternLength - previousPatternLength)
                > minimumTransportTolerance;
            const bool loopChanged = !previousLoopEnabled
                || std::abs(context.loopStart - previousLoopStart) > minimumTransportTolerance
                || std::abs(context.loopEnd - previousLoopEnd) > minimumTransportTolerance;
            if (patternChanged || loopChanged) {
                // A loop-range edit is a real transport discontinuity. Retain
                // only material already seen; do not infer a duration across
                // two unrelated score windows.
                flushHeld(lastProcessedBeat, previousPatternLength);
                sustainDown.fill(false);
            } else {
                const double expectedAdvance = positiveModulo(previousBlockSpan, loopLength);
                const double actualAdvance = positiveModulo(loopPhaseStart - previousLoopPhaseStart,
                                                            loopLength);
                double advanceError = std::abs(actualAdvance - expectedAdvance);
                advanceError = std::min(advanceError, loopLength - advanceError);
                const double gapTolerance = std::max(phaseTolerance,
                    std::max(blockSpan, previousBlockSpan) * 0.05 + 1.0e-5);
                if (advanceError <= gapTolerance) {
                    // Whether the host PPQ wrapped backwards or continued
                    // unwrapped, this is the next callback of the same take.
                    blockStart = lastProcessedBeat;
                } else {
                    // A seek inside a loop must not create a note whose
                    // duration spans unperformed score time.
                    flushHeld(lastProcessedBeat, previousPatternLength);
                    sustainDown.fill(false);
                }
            }
        }
    } else if (transportKnown) {
        const bool patternChanged = std::abs(patternLength - previousPatternLength)
            > minimumTransportTolerance;
        if (previousLoopEnabled || patternChanged) {
            flushHeld(lastProcessedBeat, previousPatternLength);
            sustainDown.fill(false);
            blockStart = context.beat;
        } else {
            const double rawGap = context.beat - previousRawEnd;
            const double gapTolerance = std::max(minimumTransportTolerance,
                                                 std::max(blockSpan, previousBlockSpan) * 0.05 + 1.0e-5);
            if (std::abs(rawGap) > gapTolerance) {
                if (rawGap < 0.0 && looksLikePatternLoop(previousRawStart, context.beat,
                                                          previousBlockSpan, patternLength)) {
                    // Legacy hosts can expose only pattern-relative PPQ. Keep
                    // the historical behavior when no explicit loop window is
                    // supplied in HostContext.
                    blockStart = lastProcessedBeat + positiveModulo(rawGap, patternLength);
                } else {
                    flushHeld(lastProcessedBeat, previousPatternLength);
                    sustainDown.fill(false);
                    blockStart = context.beat;
                }
            } else {
                // Keep a continuous internal timeline while avoiding
                // cumulative drift from hosts with tiny PPQ rounding noise.
                blockStart = lastProcessedBeat + rawGap;
            }
        }
    }

    // A physical hold never straddles a repeated custom loop window. Close it
    // at the edge so its completed score note is clipped in the authored
    // window instead of being re-emitted at a later 8...16-style coordinate.
    const double loopLength = looping ? context.loopEnd - context.loopStart : 0.0;
    double nextLoopBoundary = std::numeric_limits<double>::infinity();
    if (looping) {
        nextLoopBoundary = blockStart + (context.loopEnd - loopPhaseStart);
        if (nextLoopBoundary <= blockStart + minimumNoteLength) nextLoopBoundary += loopLength;
    }

    const std::size_t eventCount = std::min(events.size(), maxInputEventsPerBlock);
    if (events.size() > eventCount) drop(static_cast<std::uint64_t>(events.size() - eventCount));

    for (std::size_t eventIndex = 0; eventIndex < eventCount; ++eventIndex) {
        const auto& event = events[eventIndex];
        if (event.sampleOffset < 0 || event.sampleOffset > frames
            || event.color < 0 || event.color >= 16) {
            drop();
            continue;
        }
        const double eventTimeline = blockStart + static_cast<double>(event.sampleOffset) * context.bpm
            / (60.0 * context.sampleRate);
        if (!finite(eventTimeline)) {
            drop();
            continue;
        }

        while (looping && nextLoopBoundary <= eventTimeline + phaseTolerance) {
            flushHeld(nextLoopBoundary, patternLength);
            nextLoopBoundary += loopLength;
        }

        const double rawEventBeat = context.beat + static_cast<double>(event.sampleOffset)
            * context.bpm / (60.0 * context.sampleRate);
        const double eventBeat = looping
            ? loopAuthoredBeat(rawEventBeat, context.loopStart, context.loopEnd,
                               patternLength, phaseTolerance)
            : wrapBeat(eventTimeline, patternLength);
        if (!finite(eventBeat)) {
            drop();
            continue;
        }

        if (event.kind == RecordingMidiKind::sustainOn) {
            sustainDown[static_cast<std::size_t>(event.color)] = true;
            continue;
        }
        if (event.kind == RecordingMidiKind::sustainOff) {
            sustainDown[static_cast<std::size_t>(event.color)] = false;
            const int color = event.color;
            for (int pitch = 0; pitch < 128; ++pitch) {
                auto& held = heldNotes[heldIndex(color, pitch)];
                if (held.active && held.releasedUnderSustain) finishHeld(held, eventTimeline, patternLength);
            }
            continue;
        }
        if (event.kind == RecordingMidiKind::allNotesOff) {
            // CC120/CC123 are terminal for this input MIDI channel even when
            // sustain was down. Release velocity is unavailable for a CC, so
            // preserve the held note's existing zero/default value.
            sustainDown[static_cast<std::size_t>(event.color)] = false;
            const int color = event.color;
            for (int pitch = 0; pitch < 128; ++pitch) {
                finishHeld(heldNotes[heldIndex(color, pitch)], eventTimeline, patternLength);
            }
            continue;
        }

        if (event.pitch < 0 || event.pitch >= 128) {
            drop();
            continue;
        }
        auto& held = heldNotes[heldIndex(event.color, event.pitch)];
        if (eventIndex != 0 && sameNoteEvent(events[eventIndex - 1], event)) continue;
        if (event.kind == RecordingMidiKind::noteOn) {
            // Limit idempotence to two adjacent, exactly equal note-on events
            // in this block. Do not search the whole block: a note-off or any
            // other intervening MIDI message can make an equal later note-on a
            // deliberate re-articulation at the same sample.
            // Repeated note-ons for the same MIDI channel/pitch close the old
            // voice first, even if CC64 was down, then begin a new stable row.
            finishHeld(held, eventTimeline, patternLength);
            held.active = true;
            held.releasedUnderSustain = false;
            held.channelId = channelId;
            held.startBeat = eventBeat;
            held.startTimeline = eventTimeline;
            held.pitch = event.pitch;
            held.color = event.color;
            held.velocity = midiVelocity(event.velocity);
            held.releaseVelocity = 0.0f;
        } else { // noteOff
            if (!held.active) continue;
            held.releaseVelocity = midiVelocity(event.velocity);
            if (sustainDown[static_cast<std::size_t>(event.color)]) {
                held.releasedUnderSustain = true;
            } else {
                finishHeld(held, eventTimeline, patternLength);
            }
        }
    }

    const double blockEnd = blockStart + blockSpan;
    while (looping && nextLoopBoundary <= blockEnd + phaseTolerance) {
        flushHeld(nextLoopBoundary, patternLength);
        nextLoopBoundary += loopLength;
    }

    transportKnown = true;
    previousRawStart = context.beat;
    previousRawEnd = context.beat + blockSpan;
    previousBlockSpan = blockSpan;
    previousPatternLength = patternLength;
    lastProcessedBeat = blockEnd;
    previousLoopEnabled = looping;
    previousLoopStart = looping ? context.loopStart : 0.0;
    previousLoopEnd = looping ? context.loopEnd : 0.0;
    previousLoopPhaseStart = looping ? loopPhaseStart : 0.0;
}

} // namespace prism
