#include "../Source/recording/RecordingEngine.h"

#include <array>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <vector>

using namespace prism;

namespace {
constexpr double eps = 1.0e-8;

bool same(double left, double right) {
    return std::abs(left - right) < eps;
}

RecordingMidiEvent midi(RecordingMidiKind kind, int pitch = 60, float velocity = 0.8f,
                        int color = 0, int offset = 0) {
    RecordingMidiEvent event;
    event.kind = kind;
    event.pitch = pitch;
    event.velocity = velocity;
    event.color = color;
    event.sampleOffset = offset;
    return event;
}

void process(RecordingEngine& recorder, double beat, int frames, bool playing, Id selectedChannel,
             std::span<const RecordingMidiEvent> events = {}, double patternLength = 4.0) {
    const HostContext context{beat, 60.0, 100.0, frames, playing, true}; // 100 samples = one beat
    recorder.process(context, selectedChannel, patternLength, events);
}

void processLoop(RecordingEngine& recorder, double beat, int frames, Id selectedChannel,
                 double loopStart, double loopEnd,
                 std::span<const RecordingMidiEvent> events = {}, double patternLength = 16.0) {
    HostContext context{beat, 60.0, 100.0, frames, true, true}; // 100 samples = one beat
    context.loopEnabled = true;
    context.loopStart = loopStart;
    context.loopEnd = loopEnd;
    recorder.process(context, selectedChannel, patternLength, events);
}

std::vector<RecordedNote> drain(RecordingEngine& recorder) {
    std::vector<RecordedNote> completed;
    RecordedNote note;
    while (recorder.pop(note)) completed.push_back(note);
    return completed;
}

void testBeatVelocityAndSampleOffsets() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 67, 0.63f, 3, 25)};
    process(recorder, 1.0, 100, true, 101, on);
    const std::array off{midi(RecordingMidiKind::noteOff, 67, 0.27f, 3, 25)};
    process(recorder, 2.0, 100, true, 101, off);

    const auto notes = drain(recorder);
    assert(notes.size() == 1);
    assert(notes[0].channelId == 101);
    assert(notes[0].note.id == 0);
    assert(notes[0].note.pitch == 67 && notes[0].note.color == 3);
    assert(same(notes[0].note.start, 1.25));
    assert(same(notes[0].note.length, 1.0));
    assert(std::abs(notes[0].note.velocity - 0.63f) < 1.0e-6f);
    assert(std::abs(notes[0].note.releaseVelocity - 0.27f) < 1.0e-6f);
}

void testChordsKeepNoteOnSelectedRow() {
    RecordingEngine recorder;
    recorder.setRecording(true);
    const std::array chord{midi(RecordingMidiKind::noteOn, 60, 0.3f, 0, 10),
                           midi(RecordingMidiKind::noteOn, 64, 0.7f, 4, 10)};
    process(recorder, 0.0, 100, true, 111, chord);
    const std::array release{midi(RecordingMidiKind::noteOff, 60, 0.0f, 0, 20),
                             midi(RecordingMidiKind::noteOff, 64, 0.0f, 4, 20)};
    // The rack selection changed while keys were held.  Both notes stay on 111.
    process(recorder, 1.0, 100, true, 222, release);

    const auto notes = drain(recorder);
    assert(notes.size() == 2);
    assert(notes[0].channelId == 111 && notes[1].channelId == 111);
    assert(notes[0].note.pitch == 60 && notes[1].note.pitch == 64);
    assert(same(notes[0].note.start, 0.1) && same(notes[1].note.start, 0.1));
    assert(same(notes[0].note.length, 1.1) && same(notes[1].note.length, 1.1));
}

void testDisarmedNeverCaptures() {
    RecordingEngine recorder;
    assert(!recorder.isArmed() && !recorder.isRecording());
    const std::array on{midi(RecordingMidiKind::noteOn, 60)};
    const std::array off{midi(RecordingMidiKind::noteOff, 60)};
    process(recorder, 0.0, 100, true, 9, on);
    process(recorder, 1.0, 100, true, 9, off);
    assert(drain(recorder).empty());
}

void testHostLoopSplitsAtPatternBoundary() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 72, 0.9f, 1, 0)};
    // This callback ends exactly at beat 4.  The next host callback reports
    // loop-relative PPQ zero rather than absolute PPQ four.
    process(recorder, 3.5, 50, true, 31, on, 4.0);
    const std::array off{midi(RecordingMidiKind::noteOff, 72, 0.1f, 1, 50)};
    process(recorder, 0.0, 100, true, 31, off, 4.0);

    const auto notes = drain(recorder);
    assert(notes.size() == 2);
    assert(same(notes[0].note.start, 3.5));
    assert(same(notes[0].note.length, 0.5));
    assert(same(notes[1].note.start, 0.0));
    assert(same(notes[1].note.length, 0.5));
}

void testHeldNoteSurvivesMultipleLoopRelativeWraps() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 103, 0.9f, 6, 0)};
    process(recorder, 3.5, 50, true, 31, on, 4.0); // Ends at the loop edge.

    // The host reports PPQ relative to the pattern on every iteration. The
    // physical key remains down for one and a half further pattern lengths.
    process(recorder, 0.0, 100, true, 31, {}, 4.0);
    process(recorder, 1.0, 100, true, 31, {}, 4.0);
    process(recorder, 2.0, 100, true, 31, {}, 4.0);
    process(recorder, 3.0, 100, true, 31, {}, 4.0);
    process(recorder, 0.0, 100, true, 31, {}, 4.0);
    const std::array off{midi(RecordingMidiKind::noteOff, 103, 0.2f, 6, 50)};
    process(recorder, 1.0, 100, true, 31, off, 4.0);

    const auto notes = drain(recorder);
    assert(notes.size() == 3);
    assert(same(notes[0].note.start, 3.5) && same(notes[0].note.length, 0.5));
    assert(same(notes[1].note.start, 0.0) && same(notes[1].note.length, 4.0));
    assert(same(notes[2].note.start, 0.0) && same(notes[2].note.length, 1.5));
    for (const auto& captured : notes) {
        assert(captured.note.pitch == 103 && captured.note.color == 6);
        assert(captured.channelId == 31);
    }
}

void testDenseCallbacksTolerateSmallPpqJitter() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 88, 0.6f, 2)};
    process(recorder, 0.0, 1, true, 44, on);

    // One sample is 0.01 beat in this fixture. The host's reported PPQ moves
    // by tiny rounding noise while callback density is high.
    for (int block = 1; block < 100; ++block) {
        const double jitter = (block & 1) == 0 ? 2.0e-7 : -2.0e-7;
        process(recorder, static_cast<double>(block) * 0.01 + jitter, 1, true, 44);
    }
    const std::array off{midi(RecordingMidiKind::noteOff, 88, 0.4f, 2)};
    process(recorder, 1.0, 1, true, 44, off);

    const auto notes = drain(recorder);
    assert(notes.size() == 1);
    assert(notes[0].note.pitch == 88 && notes[0].note.color == 2);
    assert(std::abs(notes[0].note.start) < 1.0e-8);
    assert(std::abs(notes[0].note.length - 1.0) < 1.0e-6);
}

void testStopAndDisarmFlushAtLastProcessedBeat() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 50, 0.5f)};
    process(recorder, 1.0, 100, true, 7, on);
    // No event is needed: stopped callback flushes exactly at the previous end.
    process(recorder, 99.0, 100, false, 7);
    auto notes = drain(recorder);
    assert(notes.size() == 1 && same(notes[0].note.start, 1.0) && same(notes[0].note.length, 1.0));

    recorder.setArmed(true);
    process(recorder, 3.0, 100, true, 8, on);
    recorder.setArmed(false);
    process(recorder, 4.0, 100, true, 999);
    notes = drain(recorder);
    assert(notes.size() == 1 && notes[0].channelId == 8);
    assert(same(notes[0].note.start, 3.0) && same(notes[0].note.length, 1.0));
}

void testRepeatedPitchAndSustain() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array first{midi(RecordingMidiKind::noteOn, 61, 0.2f, 2)};
    const std::array repeated{midi(RecordingMidiKind::noteOn, 61, 0.8f, 2)};
    const std::array release{midi(RecordingMidiKind::noteOff, 61, 0.0f, 2)};
    process(recorder, 0.0, 100, true, 50, first);
    process(recorder, 1.0, 100, true, 50, repeated);
    process(recorder, 2.0, 100, true, 50, release);
    auto notes = drain(recorder);
    assert(notes.size() == 2);
    assert(same(notes[0].note.start, 0.0) && same(notes[0].note.length, 1.0));
    assert(same(notes[1].note.start, 1.0) && same(notes[1].note.length, 1.0));
    assert(std::abs(notes[1].note.velocity - 0.8f) < 1.0e-6f);

    const std::array pedalDown{midi(RecordingMidiKind::sustainOn, 0, 0.0f, 5)};
    const std::array sustainedOn{midi(RecordingMidiKind::noteOn, 62, 0.75f, 5)};
    const std::array sustainedOff{midi(RecordingMidiKind::noteOff, 62, 0.25f, 5)};
    const std::array pedalUp{midi(RecordingMidiKind::sustainOff, 0, 0.0f, 5)};
    process(recorder, 3.0, 100, true, 50, pedalDown);
    process(recorder, 4.0, 100, true, 50, sustainedOn);
    process(recorder, 5.0, 100, true, 50, sustainedOff);
    process(recorder, 6.0, 100, true, 50, pedalUp);
    notes = drain(recorder);
    assert(notes.size() == 1);
    assert(notes[0].note.pitch == 62 && notes[0].note.color == 5);
    assert(same(notes[0].note.start, 0.0) && same(notes[0].note.length, 2.0));
    assert(std::abs(notes[0].note.releaseVelocity - 0.25f) < 1.0e-6f);
}

void testDuplicateInputIsNarrowlyIdempotentButFingerRollsRemain() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array first{midi(RecordingMidiKind::noteOn, 69, 0.25f, 7)};
    process(recorder, 0.0, 100, true, 50, first, 16.0);

    // The two exact adjacent note-ons describe one duplicated input event,
    // not two physical attacks. A distinct-color event must never merge.
    const std::array duplicated{midi(RecordingMidiKind::noteOn, 69, 0.7f, 7, 25),
                                midi(RecordingMidiKind::noteOn, 69, 0.7f, 7, 25),
                                midi(RecordingMidiKind::noteOn, 69, 0.7f, 8, 25)};
    process(recorder, 1.0, 100, true, 50, duplicated, 16.0);
    const std::array release{midi(RecordingMidiKind::noteOff, 69, 0.1f, 7, 25),
                             midi(RecordingMidiKind::noteOff, 69, 0.1f, 7, 25),
                             midi(RecordingMidiKind::noteOff, 69, 0.1f, 8, 25)};
    process(recorder, 2.0, 100, true, 50, release, 16.0);
    auto notes = drain(recorder);
    assert(notes.size() == 3);
    assert(notes[0].note.color == 7 && same(notes[0].note.start, 0.0)
           && same(notes[0].note.length, 1.25));
    assert(notes[1].note.color == 7 && same(notes[1].note.start, 1.25)
           && same(notes[1].note.length, 1.0));
    assert(notes[2].note.color == 8 && same(notes[2].note.start, 1.25)
           && same(notes[2].note.length, 1.0));

    // A one-sample-separated re-attack is intentional and must remain two
    // recorded notes; no tolerance-based timing de-duplication is allowed.
    const std::array roll{midi(RecordingMidiKind::noteOn, 69, 0.4f, 7, 10),
                          midi(RecordingMidiKind::noteOn, 69, 0.8f, 7, 11)};
    process(recorder, 3.0, 100, true, 50, roll, 16.0);
    const std::array rollOff{midi(RecordingMidiKind::noteOff, 69, 0.0f, 7, 30)};
    process(recorder, 4.0, 100, true, 50, rollOff, 16.0);
    notes = drain(recorder);
    assert(notes.size() == 2);
    assert(same(notes[0].note.start, 3.1) && same(notes[0].note.length, 0.01));
    assert(same(notes[1].note.start, 3.11) && same(notes[1].note.length, 1.19));
    assert(std::abs(notes[0].note.velocity - 0.4f) < 1.0e-6f);
    assert(std::abs(notes[1].note.velocity - 0.8f) < 1.0e-6f);
}

void testAllNotesOffIsColorScopedAndClosesSustainedNotes() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::sustainOn, 0, 0.0f, 5, 0),
                        midi(RecordingMidiKind::noteOn, 74, 0.6f, 5, 10),
                        midi(RecordingMidiKind::noteOn, 74, 0.6f, 6, 10)};
    process(recorder, 0.0, 100, true, 77, on, 16.0);

    // The processor translates filtered CC120/CC123 to allNotesOff. The
    // matching color has no normal note-off and is still terminated despite
    // its sustain pedal being down; the same pitch on another color survives.
    const std::array allOff{midi(RecordingMidiKind::allNotesOff, 0, 0.0f, 5, 25)};
    process(recorder, 1.0, 100, true, 77, allOff, 16.0);
    const std::array otherColorOff{midi(RecordingMidiKind::noteOff, 74, 0.2f, 6, 25)};
    process(recorder, 2.0, 100, true, 77, otherColorOff, 16.0);

    const auto notes = drain(recorder);
    assert(notes.size() == 2);
    assert(notes[0].note.pitch == 74 && notes[0].note.color == 5);
    assert(same(notes[0].note.start, 0.1) && same(notes[0].note.length, 1.15));
    assert(std::abs(notes[0].note.releaseVelocity) < 1.0e-6f);
    assert(notes[1].note.pitch == 74 && notes[1].note.color == 6);
    assert(same(notes[1].note.start, 0.1) && same(notes[1].note.length, 2.15));
    assert(std::abs(notes[1].note.releaseVelocity - 0.2f) < 1.0e-6f);
}

void testBoundedOverflowIsFinite() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 65)};
    const std::array off{midi(RecordingMidiKind::noteOff, 65)};
    for (std::size_t index = 0; index < RecordingEngine::completedNoteCapacity + 12; ++index) {
        const double beat = static_cast<double>(index * 2);
        process(recorder, beat, 100, true, 123, on, 16.0);
        process(recorder, beat + 1.0, 100, true, 123, off, 16.0);
    }
    const auto notes = drain(recorder);
    assert(notes.size() == RecordingEngine::completedNoteCapacity);
    assert(recorder.droppedCount() >= 12);
}

void testExplicitLoopZeroToEightMapsManyUnwrappedLapsToAuthoredScore() {
    RecordingEngine recorder;
    recorder.setArmed(true);

    // This deliberately uses an unwrapped host PPQ. A host that reports 8,
    // 16, ... after each cycle must still write into the authored 0...8 score
    // window, not progressively into 8...16 or a new implicit take.
    for (int beat = 0; beat < 32; ++beat) {
        const int phase = beat % 8;
        if (phase == 0) {
            const std::array on{midi(RecordingMidiKind::noteOn, 73, 0.7f, 4)};
            processLoop(recorder, static_cast<double>(beat), 100, 91, 0.0, 8.0, on);
        } else if (phase == 1) {
            const std::array off{midi(RecordingMidiKind::noteOff, 73, 0.3f, 4)};
            processLoop(recorder, static_cast<double>(beat), 100, 91, 0.0, 8.0, off);
        } else {
            processLoop(recorder, static_cast<double>(beat), 100, 91, 0.0, 8.0);
        }
    }

    const auto notes = drain(recorder);
    assert(notes.size() == 4);
    for (const auto& captured : notes) {
        assert(captured.channelId == 91 && captured.note.pitch == 73 && captured.note.color == 4);
        assert(same(captured.note.start, 0.0) && same(captured.note.length, 1.0));
        assert(std::abs(captured.note.releaseVelocity - 0.3f) < 1.0e-6f);
    }
}

void testExplicitCustomLoopMapsPostWrapEventsToFourToEight() {
    RecordingEngine recorder;
    recorder.setArmed(true);

    // The second onset occurs after an unwrapped host PPQ has crossed eight.
    // Both physical takes belong at authored beat four, never beat eight.
    const std::array firstOn{midi(RecordingMidiKind::noteOn, 74, 0.5f, 2)};
    const std::array firstOff{midi(RecordingMidiKind::noteOff, 74, 0.1f, 2)};
    processLoop(recorder, 4.0, 100, 92, 4.0, 8.0, firstOn);
    processLoop(recorder, 5.0, 100, 92, 4.0, 8.0, firstOff);
    processLoop(recorder, 6.0, 100, 92, 4.0, 8.0);
    processLoop(recorder, 7.0, 100, 92, 4.0, 8.0);

    const std::array wrappedOn{midi(RecordingMidiKind::noteOn, 75, 0.8f, 2)};
    const std::array wrappedOff{midi(RecordingMidiKind::noteOff, 75, 0.2f, 2)};
    processLoop(recorder, 8.0, 100, 92, 4.0, 8.0, wrappedOn);
    processLoop(recorder, 9.0, 100, 92, 4.0, 8.0, wrappedOff);

    const auto notes = drain(recorder);
    assert(notes.size() == 2);
    assert(notes[0].note.pitch == 74 && notes[1].note.pitch == 75);
    assert(same(notes[0].note.start, 4.0) && same(notes[1].note.start, 4.0));
    assert(same(notes[0].note.length, 1.0) && same(notes[1].note.length, 1.0));
}

void testExplicitLoopCrossingPatternBoundaryWrapsAuthoredCoordinates() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    // This selected cycle is [12, 20), so its latter half is authored as
    // [0, 4) in a 16-beat pattern. The recorder must apply both moduli.
    processLoop(recorder, 14.0, 100, 95, 12.0, 20.0);
    processLoop(recorder, 15.0, 100, 95, 12.0, 20.0);
    const std::array on{midi(RecordingMidiKind::noteOn, 78, 0.7f, 1)};
    processLoop(recorder, 16.0, 100, 95, 12.0, 20.0, on);
    const std::array off{midi(RecordingMidiKind::noteOff, 78, 0.2f, 1)};
    processLoop(recorder, 17.0, 100, 95, 12.0, 20.0, off);

    const auto notes = drain(recorder);
    assert(notes.size() == 1);
    assert(notes[0].channelId == 95 && notes[0].note.pitch == 78);
    assert(same(notes[0].note.start, 0.0) && same(notes[0].note.length, 1.0));
}

void testExplicitLoopClampsEarlyCountInNoteToZero() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array on{midi(RecordingMidiKind::noteOn, 76, 0.6f, 3)};
    // Parent count-in capture can inject a just-early press at the first
    // capture callback. It must be score zero, not pattern-end 16-epsilon.
    processLoop(recorder, -1.0e-10, 100, 93, 0.0, 8.0, on);
    const std::array off{midi(RecordingMidiKind::noteOff, 76, 0.4f, 3)};
    processLoop(recorder, 1.0, 100, 93, 0.0, 8.0, off);

    const auto notes = drain(recorder);
    assert(notes.size() == 1);
    assert(same(notes[0].note.start, 0.0));
    assert(std::abs(notes[0].note.length - 1.0) < 1.0e-6);
}

void testExplicitLoopClipsOneSustainedHoldOnceAtCycleEdge() {
    RecordingEngine recorder;
    recorder.setArmed(true);
    const std::array downAndOn{midi(RecordingMidiKind::sustainOn, 0, 0.0f, 6),
                               midi(RecordingMidiKind::noteOn, 77, 0.9f, 6)};
    processLoop(recorder, 6.0, 100, 94, 4.0, 8.0, downAndOn);
    const std::array released{midi(RecordingMidiKind::noteOff, 77, 0.25f, 6)};
    processLoop(recorder, 7.0, 100, 94, 4.0, 8.0, released); // Ends at the cycle edge.

    // A later pedal release in the next cycle must not duplicate the note
    // already clipped at eight. It still clears the persistent sustain state.
    const std::array pedalUp{midi(RecordingMidiKind::sustainOff, 0, 0.0f, 6)};
    processLoop(recorder, 8.0, 100, 94, 4.0, 8.0, pedalUp);

    const auto notes = drain(recorder);
    assert(notes.size() == 1);
    assert(notes[0].channelId == 94 && notes[0].note.pitch == 77);
    assert(same(notes[0].note.start, 6.0) && same(notes[0].note.length, 2.0));
    assert(std::abs(notes[0].note.releaseVelocity - 0.25f) < 1.0e-6f);
}

} // namespace

int main() {
    testBeatVelocityAndSampleOffsets();
    testChordsKeepNoteOnSelectedRow();
    testDisarmedNeverCaptures();
    testHostLoopSplitsAtPatternBoundary();
    testHeldNoteSurvivesMultipleLoopRelativeWraps();
    testDenseCallbacksTolerateSmallPpqJitter();
    testStopAndDisarmFlushAtLastProcessedBeat();
    testRepeatedPitchAndSustain();
    testDuplicateInputIsNarrowlyIdempotentButFingerRollsRemain();
    testAllNotesOffIsColorScopedAndClosesSustainedNotes();
    testBoundedOverflowIsFinite();
    testExplicitLoopZeroToEightMapsManyUnwrappedLapsToAuthoredScore();
    testExplicitCustomLoopMapsPostWrapEventsToFourToEight();
    testExplicitLoopCrossingPatternBoundaryWrapsAuthoredCoordinates();
    testExplicitLoopClampsEarlyCountInNoteToZero();
    testExplicitLoopClipsOneSustainedHoldOnceAtCycleEdge();
    std::cout << "Recording tests passed\n";
}
