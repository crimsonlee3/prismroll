// Drives the real plugin processor + editor headlessly: launch engine, transcribe a file, preview,
// record a take through processBlock, save/restore state, and render a screenshot of the UI.
#include <JuceHeader.h>
#include "PluginProcessor.h"
#include "PluginEditor.h"

using namespace juce;

static int failures = 0;
static void check (bool ok, const String& what)
{
    std::cout << (ok ? "  PASS  " : "  FAIL  ") << what << std::endl;
    if (! ok) ++failures;
}

static bool pumpUntil (std::function<bool()> done, int timeoutMs)
{
    auto start = Time::getMillisecondCounter();
    while (! done())
    {
        MessageManager::getInstance()->runDispatchLoopUntil (100);
        if ((int) (Time::getMillisecondCounter() - start) > timeoutMs)
            return false;
    }
    return true;
}

static float renderBlocks (TrueMIDIProcessor& p, int blocks, std::function<void (AudioBuffer<float>&, int)> fill = {})
{
    AudioBuffer<float> buf (2, 512);
    MidiBuffer midi;
    double energy = 0;
    for (int b = 0; b < blocks; ++b)
    {
        buf.clear();
        if (fill) fill (buf, b);
        p.processBlock (buf, midi);
        energy += buf.getRMSLevel (0, 0, 512);
    }
    return (float) (energy / blocks);
}

int main (int argc, char** argv)
{
    ScopedJuceInitialiser_GUI gui;
    File input (argc > 1 ? argv[1] : "/home/claude/test/band.wav");
    File screenshot (argc > 2 ? argv[2] : "/home/claude/test/ui.png");

    auto proc = std::make_unique<TrueMIDIProcessor>();
    proc->setPlayConfigDetails (2, 2, 44100.0, 512);
    proc->prepareToPlay (44100.0, 512);
    proc->options.engine = "auto"; // MuScriptor if its weights are available, else classic

    std::cout << "1. Engine auto-start + transcription of " << input.getFileName() << std::endl;
    proc->transcribe (input);
    bool finished = pumpUntil ([&] { auto s = proc->getEngineSnapshot(); return s.resultVersion > 0 && ! s.jobRunning; }, 240000);
    check (finished, "job finished");
    auto& r = proc->getResult();
    check (r.ok, "result ok " + r.error);
    std::cout << "     key=" << r.key << " bpm=" << r.bpm << " engine=" << r.engineUsed << std::endl;
    for (auto& p : r.parts)
        std::cout << "     part: " << p.name << "  notes=" << p.notes << "  " << p.midi.getFileName() << std::endl;
    for (auto& w : r.warnings)
        std::cout << "     warning: " << w.substring (0, 140) << std::endl;
    check (r.parts.size() >= 2, "found several instruments");
    bool filesOk = true;
    for (auto& p : r.parts) filesOk &= p.midi.existsAsFile();
    check (filesOk && r.allParts.existsAsFile(), "per-part MIDI files + All Parts exist");

    std::cout << "2. Preview playback" << std::endl;
    proc->getPreview().setPlaying (true);
    float midiLevel = renderBlocks (*proc, 200);
    check (midiLevel > 0.001f, "MIDI preview makes sound (rms " + String (midiLevel, 4) + ")");
    for (int i = 0; i < r.parts.size(); ++i) proc->getPreview().setMuted (i, true);
    proc->getPreview().setPlaying (true);
    renderBlocks (*proc, 20); // let tails die
    float mutedLevel = renderBlocks (*proc, 100);
    check (mutedLevel < midiLevel * 0.2f, "muting all parts silences preview (rms " + String (mutedLevel, 4) + ")");
    for (int i = 0; i < r.parts.size(); ++i) proc->getPreview().setMuted (i, false);
    proc->getPreview().setSource (PreviewPlayer::Source::original);
    proc->getPreview().setPlaying (true);
    float origLevel = renderBlocks (*proc, 100);
    check (origLevel > 0.001f, "original-audio preview plays (rms " + String (origLevel, 4) + ")");
    proc->getPreview().setPlaying (false);
    proc->getPreview().setSource (PreviewPlayer::Source::midi);

    std::cout << "3. Record a take through the track input (manual record), auto-transcribe" << std::endl;
    int versionBefore = proc->getEngineSnapshot().resultVersion;
    proc->options.engine = "classic";
    proc->startRecording();
    check (proc->isRecording(), "recording started");
    // play an A minor arpeggio into the input, 3 seconds
    renderBlocks (*proc, (int) (3.0 * 44100 / 512), [] (AudioBuffer<float>& b, int block)
    {
        const int notes[] = { 57, 60, 64, 69 };
        for (int i = 0; i < b.getNumSamples(); ++i)
        {
            double t = (block * 512 + i) / 44100.0;
            int n = notes[(int) (t / 0.375) % 4];
            double ph = std::fmod (t, 0.375);
            float s = (float) (0.3 * std::sin (2 * MathConstants<double>::pi * MidiMessage::getMidiNoteInHertz (n) * t) * std::exp (-3 * ph));
            b.setSample (0, i, s);
            b.setSample (1, i, s);
        }
    });
    check (proc->getRecordedSeconds() > 2.5, "recorded " + String (proc->getRecordedSeconds(), 2) + " s");
    proc->stopRecording();
    finished = pumpUntil ([&] { auto s = proc->getEngineSnapshot(); return s.resultVersion > versionBefore && ! s.jobRunning; }, 180000);
    check (finished && proc->getResult().ok, "take saved and transcribed: " + proc->getResult().input.getFileName());
    if (proc->getResult().ok)
    {
        auto& rr = proc->getResult();
        std::cout << "     key=" << rr.key << " parts=" << rr.parts.size() << std::endl;
        for (auto& p : rr.parts) std::cout << "     part: " << p.name << " notes=" << p.notes << std::endl;
    }

    std::cout << "4. Armed recording follows the transport" << std::endl;
    {
        struct FakePlayHead : AudioPlayHead
        {
            bool playing = false;
            Optional<PositionInfo> getPosition() const override
            {
                PositionInfo info;
                info.setBpm (100.0);
                info.setIsPlaying (playing);
                return info;
            }
        } head;
        proc->setPlayHead (&head);
        proc->autoTranscribe = false;
        proc->setArmed (true);
        renderBlocks (*proc, 10);
        check (! proc->isRecording(), "armed but idle while transport stopped");
        head.playing = true;
        renderBlocks (*proc, 100, [] (AudioBuffer<float>& b, int) { for (int i = 0; i < 512; ++i) b.setSample (0, i, 0.2f * std::sin (i * 0.05f)); });
        check (proc->isRecording(), "recording starts with transport");
        check (std::abs (proc->getHostBpm() - 100.0) < 0.01, "reads DAW tempo");
        head.playing = false;
        renderBlocks (*proc, 2);
        pumpUntil ([&] { return proc->getLastInput().getFileName().startsWith ("Take") && ! proc->isRecording(); }, 3000);
        check (! proc->isRecording(), "recording stops with transport");
        proc->setArmed (false);
        proc->setPlayHead (nullptr);
    }

    std::cout << "5. Save / restore plugin state" << std::endl;
    proc->options.quantize = 0.5f;
    proc->options.modelSize = "large";
    MemoryBlock state;
    proc->getStateInformation (state);
    auto proc2 = std::make_unique<TrueMIDIProcessor>();
    proc2->prepareToPlay (44100.0, 512);
    proc2->setStateInformation (state.getData(), (int) state.getSize());
    check (proc2->options.modelSize == "large" && std::abs (proc2->options.quantize - 0.5f) < 1e-4, "options restored");
    check (proc2->getResult().ok && proc2->getResult().parts.size() == proc->getResult().parts.size(), "last result restored");

    std::cout << "6. Editor screenshot" << std::endl;
    {
        // show the multi-instrument result in the screenshot
        proc->options.engine = "auto";
        proc->transcribe (input);
        int v = proc->getEngineSnapshot().resultVersion;
        pumpUntil ([&] { auto s = proc->getEngineSnapshot(); return s.resultVersion > v && ! s.jobRunning; }, 240000);
        std::unique_ptr<AudioProcessorEditor> ed (proc->createEditor());
        ed->setSize (880, 720);
        pumpUntil ([] { return false; }, 1200); // let timers update labels
        auto img = ed->createComponentSnapshot (ed->getLocalBounds(), true, 2.0f);
        screenshot.deleteFile();
        FileOutputStream out (screenshot);
        PNGImageFormat png;
        check (png.writeImageToStream (img, out), "wrote " + screenshot.getFullPathName());
    }

    proc2.reset();
    proc.reset();
    std::cout << (failures == 0 ? "ALL PASSED" : String (failures) + " FAILED") << std::endl;
    return failures == 0 ? 0 : 1;
}
