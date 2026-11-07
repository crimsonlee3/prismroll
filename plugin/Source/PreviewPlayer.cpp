#include "PreviewPlayer.h"

using namespace juce;

namespace
{
constexpr int kDrumChannel = 10;

struct ToneSound : SynthesiserSound
{
    bool appliesToNote (int) override { return true; }
    bool appliesToChannel (int ch) override { return ch != kDrumChannel; }
};

struct DrumSound : SynthesiserSound
{
    bool appliesToNote (int) override { return true; }
    bool appliesToChannel (int ch) override { return ch == kDrumChannel; }
};

/** Soft saw-ish tone (few harmonics) with an ADSR. */
struct ToneVoice : SynthesiserVoice
{
    ToneVoice() { adsr.setParameters ({ 0.005f, 0.25f, 0.6f, 0.15f }); }

    bool canPlaySound (SynthesiserSound* s) override { return dynamic_cast<ToneSound*> (s) != nullptr; }

    void startNote (int note, float velocity, SynthesiserSound*, int) override
    {
        phase = 0;
        delta = MathConstants<double>::twoPi * MidiMessage::getMidiNoteInHertz (note) / getSampleRate();
        level = 0.12f * velocity;
        adsr.setSampleRate (getSampleRate());
        adsr.noteOn();
    }

    void stopNote (float, bool allowTailOff) override
    {
        if (allowTailOff)
            adsr.noteOff();
        else
        {
            adsr.reset();
            clearCurrentNote();
        }
    }

    void pitchWheelMoved (int) override {}
    void controllerMoved (int, int) override {}

    void renderNextBlock (AudioBuffer<float>& out, int start, int num) override
    {
        if (! isVoiceActive())
            return;
        for (int i = 0; i < num; ++i)
        {
            auto s = (float) (std::sin (phase) + 0.4 * std::sin (2 * phase) + 0.2 * std::sin (3 * phase));
            s *= level * adsr.getNextSample();
            for (int ch = 0; ch < out.getNumChannels(); ++ch)
                out.addSample (ch, start + i, s);
            phase += delta;
            if (! adsr.isActive())
            {
                clearCurrentNote();
                break;
            }
        }
    }

    ADSR adsr;
    double phase = 0, delta = 0;
    float level = 0;
};

/** Very small drum kit: kick = pitch-swept sine, snare = tone + noise, hats/cymbals = bright noise. */
struct DrumVoice : SynthesiserVoice
{
    bool canPlaySound (SynthesiserSound* s) override { return dynamic_cast<DrumSound*> (s) != nullptr; }

    void startNote (int note, float velocity, SynthesiserSound*, int) override
    {
        t = 0;
        amp = velocity * 0.5f;
        if (note <= 36)                          kind = 0; // kick
        else if (note <= 40)                     kind = 1; // snare / clap
        else if (note == 42 || note == 44)       kind = 2; // closed hat
        else if (note == 46)                     kind = 3; // open hat
        else if (note == 49 || note == 57 || note == 51 || note == 59) kind = 4; // cymbals
        else                                     kind = 5; // toms & others
        hp = 0;
        prevNoise = 0;
        phase = 0;
    }

    void stopNote (float, bool) override {} // drums ring out on their own
    void pitchWheelMoved (int) override {}
    void controllerMoved (int, int) override {}

    void renderNextBlock (AudioBuffer<float>& out, int start, int num) override
    {
        if (! isVoiceActive())
            return;
        const double sr = getSampleRate();
        const double lengths[] = { 0.35, 0.22, 0.06, 0.35, 1.0, 0.3 };
        for (int i = 0; i < num; ++i)
        {
            double env = std::exp (-t * 5.0 / lengths[kind]);
            float noise = rng.nextFloat() * 2.0f - 1.0f;
            float bright = noise - prevNoise; // crude high-pass
            prevNoise = noise;
            float s = 0;
            switch (kind)
            {
                case 0: { double f = 50 + 120 * std::exp (-t * 30); phase += MathConstants<double>::twoPi * f / sr; s = (float) std::sin (phase); break; }
                case 1: { phase += MathConstants<double>::twoPi * 190 / sr; s = 0.4f * (float) std::sin (phase) + 0.7f * noise; break; }
                case 5: { double f = 90 + 60 * std::exp (-t * 20); phase += MathConstants<double>::twoPi * f / sr; s = (float) std::sin (phase); break; }
                default: s = 0.6f * bright; break;
            }
            s *= (float) env * amp;
            for (int ch = 0; ch < out.getNumChannels(); ++ch)
                out.addSample (ch, start + i, s);
            t += 1.0 / sr;
            if (t > lengths[kind] * 1.5)
            {
                clearCurrentNote();
                break;
            }
        }
    }

    Random rng;
    double t = 0, phase = 0;
    float amp = 0, hp = 0, prevNoise = 0;
    int kind = 0;
};
} // namespace

//==============================================================================
PreviewPlayer::PreviewPlayer()
{
    for (int i = 0; i < 24; ++i)
        synth.addVoice (new ToneVoice());
    for (int i = 0; i < 12; ++i)
        synth.addVoice (new DrumVoice());
    synth.addSound (new ToneSound());
    synth.addSound (new DrumSound());
    for (auto& m : muted)
        m.store (false);
}

void PreviewPlayer::prepare (double sr, int maxBlockSize)
{
    sampleRate = sr;
    synth.setCurrentPlaybackSampleRate (sr);
    scratch.setSize (2, maxBlockSize);
    midiScratch.ensureSize (4096);
}

void PreviewPlayer::clear()
{
    setPlaying (false);
    const SpinLock::ScopedLockType sl (dataLock);
    parts.clear();
    original.setSize (0, 0);
    length = 0;
}

void PreviewPlayer::load (const Array<File>& midiFiles, const Array<bool>& isDrum, const File& originalAudio)
{
    std::vector<Part> newParts;
    double maxEnd = 0;
    int nextChannel = 1;

    for (int i = 0; i < midiFiles.size(); ++i)
    {
        Part part;
        if (isDrum[i])
            part.channel = kDrumChannel;
        else
        {
            part.channel = nextChannel++;
            if (nextChannel == kDrumChannel)
                ++nextChannel;
            if (nextChannel > 16)
                nextChannel = 1;
        }

        FileInputStream in (midiFiles[i]);
        MidiFile mf;
        if (in.openedOk() && mf.readFrom (in))
        {
            mf.convertTimestampTicksToSeconds();
            for (int t = 0; t < mf.getNumTracks(); ++t)
                for (auto* e : *mf.getTrack (t))
                    if (e->message.isNoteOnOrOff())
                    {
                        auto m = e->message;
                        m.setChannel (part.channel);
                        part.events.addEvent (m);
                    }
            part.events.sort();
            part.events.updateMatchedPairs();
            if (part.events.getNumEvents() > 0)
                maxEnd = jmax (maxEnd, part.events.getEndTime());
        }
        newParts.push_back (std::move (part));
    }

    AudioBuffer<float> audio;
    if (originalAudio.existsAsFile())
    {
        AudioFormatManager fm;
        fm.registerBasicFormats();
        if (std::unique_ptr<AudioFormatReader> reader { fm.createReaderFor (originalAudio) })
        {
            auto n = (int) jmin<int64> (reader->lengthInSamples, (int64) (reader->sampleRate * 60 * 15));
            AudioBuffer<float> raw (2, n);
            reader->read (&raw, 0, n, 0, true, true);
            if (reader->numChannels == 1)
                raw.copyFrom (1, 0, raw, 0, 0, n);

            const double ratio = reader->sampleRate / sampleRate;
            const int outLen = (int) (n / ratio);
            audio.setSize (2, outLen);
            for (int ch = 0; ch < 2; ++ch)
            {
                LagrangeInterpolator interp;
                interp.process (ratio, raw.getReadPointer (ch), audio.getWritePointer (ch), outLen);
            }
            maxEnd = jmax (maxEnd, outLen / sampleRate);
        }
    }

    const SpinLock::ScopedLockType sl (dataLock);
    parts = std::move (newParts);
    original = std::move (audio);
    length = maxEnd;
    for (auto& m : muted)
        m.store (false);
    restartRequested = true;
}

void PreviewPlayer::setPlaying (bool shouldPlay)
{
    if (shouldPlay)
        restartRequested = true;
    playing = shouldPlay;
}

void PreviewPlayer::setMuted (int part, bool m)
{
    if (isPositiveAndBelow (part, (int) muted.size()))
        muted[(size_t) part] = m;
}

bool PreviewPlayer::isMuted (int part) const
{
    return isPositiveAndBelow (part, (int) muted.size()) && muted[(size_t) part].load();
}

void PreviewPlayer::render (AudioBuffer<float>& buffer, int numSamples)
{
    const SpinLock::ScopedTryLockType sl (dataLock);
    if (! sl.isLocked())
        return;

    if (restartRequested.exchange (false))
    {
        position = 0;
        originalPos = 0;
        for (auto& p : parts)
            p.next = 0;
        synth.allNotesOff (0, false);
    }

    if (! playing)
        return;

    const double t0 = position.load();
    const double t1 = t0 + numSamples / sampleRate;
    const auto src = (Source) source.load();

    midiScratch.clear();
    for (size_t i = 0; i < parts.size(); ++i)
    {
        auto& p = parts[i];
        const bool isMutedPart = (src == Source::original) || (i < muted.size() && muted[i].load());
        while (p.next < p.events.getNumEvents())
        {
            auto* e = p.events.getEventPointer (p.next);
            if (e->message.getTimeStamp() >= t1)
                break;
            if (! isMutedPart || e->message.isNoteOff())
            {
                auto offset = jlimit (0, numSamples - 1, (int) ((e->message.getTimeStamp() - t0) * sampleRate));
                midiScratch.addEvent (e->message, offset);
            }
            ++p.next;
        }
    }

    scratch.setSize (2, numSamples, false, false, true);
    scratch.clear();
    synth.renderNextBlock (scratch, midiScratch, 0, numSamples);

    if (src != Source::midi && original.getNumSamples() > 0)
    {
        auto n = (int) jmin<int64> (numSamples, original.getNumSamples() - originalPos);
        if (n > 0)
            for (int ch = 0; ch < 2; ++ch)
                scratch.addFrom (ch, 0, original, ch, (int) originalPos, n, src == Source::both ? 0.6f : 1.0f);
    }
    originalPos += numSamples;

    for (int ch = 0; ch < buffer.getNumChannels(); ++ch)
        buffer.addFrom (ch, 0, scratch, jmin (ch, 1), 0, numSamples);

    position = t1;
    if (t1 > length.load() + 1.0)
        playing = false;
}
