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

} // namespace

int main() {
    testBeatVelocityAndSampleOffsets();
    testChordsKeepNoteOnSelectedRow();
    testDisarmedNeverCaptures();
    testHostLoopSplitsAtPatternBoundary();
    testStopAndDisarmFlushAtLastProcessedBeat();
    testRepeatedPitchAndSustain();
    testBoundedOverflowIsFinite();
    std::cout << "Recording tests passed\n";
}
