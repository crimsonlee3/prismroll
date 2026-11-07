#include "PluginProcessor.h"
#include "PluginEditor.h"

using namespace juce;

TrueMIDIProcessor::TrueMIDIProcessor()
    : AudioProcessor (BusesProperties()
                          .withInput ("Input", AudioChannelSet::stereo(), true)
                          .withOutput ("Output", AudioChannelSet::stereo(), true))
{
    writerThread.startThread();
    startTimerHz (15);
}

TrueMIDIProcessor::~TrueMIDIProcessor()
{
    stopTimer();
    closeWriter();
    writerThread.stopThread (2000);
}

File TrueMIDIProcessor::outputRoot()
{
    return File::getSpecialLocation (File::userMusicDirectory).getChildFile ("TrueMIDI");
}

//==============================================================================
void TrueMIDIProcessor::prepareToPlay (double sampleRate, int samplesPerBlock)
{
    currentSampleRate = sampleRate;
    preview.prepare (sampleRate, samplesPerBlock);
}

void TrueMIDIProcessor::releaseResources() {}

bool TrueMIDIProcessor::isBusesLayoutSupported (const BusesLayout& layouts) const
{
    auto out = layouts.getMainOutputChannelSet();
    if (out != AudioChannelSet::mono() && out != AudioChannelSet::stereo())
        return false;
    return layouts.getMainInputChannelSet() == out;
}

void TrueMIDIProcessor::processBlock (AudioBuffer<float>& buffer, MidiBuffer&)
{
    ScopedNoDenormals noDenormals;
    const int numSamples = buffer.getNumSamples();

    bool playingNow = false;
    if (auto* ph = getPlayHead())
        if (auto pos = ph->getPosition())
        {
            if (auto bpm = pos->getBpm())
                hostBpm = *bpm;
            playingNow = pos->getIsPlaying();
        }
    hostPlaying = playingNow;

    // transport-following record
    if (armed && ! manualRecording)
    {
        if (playingNow && ! recording && activeWriter.load() != nullptr)
            recording = true;
        else if (! playingNow && recording)
        {
            recording = false;
            stopRequested = true;
        }
    }

    if (recording)
    {
        const ScopedTryLock sl (writerLock);
        if (sl.isLocked())
            if (auto* w = activeWriter.load())
            {
                // write the input as heard (before the preview is mixed in)
                if (w->write (buffer.getArrayOfReadPointers(), numSamples))
                    recordedSamples += numSamples;
            }
    }

    preview.render (buffer, numSamples);
}

//==============================================================================
bool TrueMIDIProcessor::openWriter()
{
    closeWriter();
    auto dir = outputRoot().getChildFile ("Recordings");
    dir.createDirectory();
    currentTake = dir.getNonexistentChildFile ("Take " + Time::getCurrentTime().formatted ("%Y-%m-%d %H.%M.%S"), ".wav");

    if (auto stream = std::unique_ptr<FileOutputStream> (currentTake.createOutputStream()))
    {
        WavAudioFormat wav;
        auto numCh = (unsigned int) jmax (1, getTotalNumInputChannels());
        // on success the writer takes ownership of the stream
        if (auto* writer = wav.createWriterFor (stream.get(), currentSampleRate, numCh, 24, {}, 0))
        {
            stream.release();
            recordedSamples = 0;
            threadedWriter = std::make_unique<AudioFormatWriter::ThreadedWriter> (writer, writerThread, 32768);
            const ScopedLock sl (writerLock);
            activeWriter = threadedWriter.get();
            return true;
        }
    }
    return false;
}

void TrueMIDIProcessor::closeWriter()
{
    {
        const ScopedLock sl (writerLock);
        activeWriter = nullptr;
    }
    threadedWriter.reset(); // flushes and closes the file
}

void TrueMIDIProcessor::startRecording()
{
    if (recording)
        return;
    preview.setPlaying (false);
    if (openWriter())
    {
        manualRecording = true;
        recording = true;
    }
}

void TrueMIDIProcessor::stopRecording()
{
    if (! recording && ! manualRecording)
        return;
    recording = false;
    manualRecording = false;
    stopRequested = true;
}

void TrueMIDIProcessor::setArmed (bool shouldArm)
{
    armed = shouldArm;
    if (shouldArm && ! recording)
        openWriter(); // ready for the moment the transport starts
    else if (! shouldArm && ! recording)
        closeWriter();
}

double TrueMIDIProcessor::getRecordedSeconds() const noexcept
{
    return recordedSamples.load() / jmax (1.0, currentSampleRate);
}

//==============================================================================
void TrueMIDIProcessor::transcribe (const File& file)
{
    if (! file.existsAsFile())
        return;
    lastInput = file;
    auto o = options;
    o.bpmHint = hostBpm.load();
    preview.setPlaying (false);
    engine.submit (file, o);
    sendChangeMessage();
}

void TrueMIDIProcessor::timerCallback()
{
    if (stopRequested.exchange (false))
    {
        auto take = currentTake;
        auto samples = recordedSamples.load();
        closeWriter();
        if (samples > currentSampleRate * 0.5) // ignore accidental sub-0.5 s takes
        {
            if (autoTranscribe)
                transcribe (take);
            else
                lastInput = take;
        }
        else
            take.deleteFile();

        if (armed)
            openWriter();
        sendChangeMessage();
    }

    auto snap = engine.getSnapshot();
    if (snap.resultVersion != seenResultVersion)
    {
        seenResultVersion = snap.resultVersion;
        result = snap.result;
        if (result.ok)
            loadPreview();
        sendChangeMessage();
    }
}

void TrueMIDIProcessor::loadPreview()
{
    Array<File> files;
    Array<bool> drums;
    for (auto& p : result.parts)
    {
        files.add (p.midi);
        drums.add (p.isDrum);
    }
    auto audio = result.input;
    if (audio.hasFileExtension ("mid;midi"))
        audio = File();
    preview.load (files, drums, audio);
}

//==============================================================================
void TrueMIDIProcessor::getStateInformation (MemoryBlock& dest)
{
    XmlElement xml ("TrueMIDI");
    xml.setAttribute ("engine", options.engine);
    xml.setAttribute ("model", options.modelSize);
    xml.setAttribute ("alignToDaw", options.alignToDaw);
    xml.setAttribute ("quantize", options.quantize);
    xml.setAttribute ("velocity", options.estimateVelocity);
    xml.setAttribute ("instruments", options.instruments.joinIntoString (","));
    xml.setAttribute ("autoTranscribe", autoTranscribe);
    xml.setAttribute ("lastInput", lastInput.getFullPathName());
    xml.setAttribute ("lastResult", result.ok ? result.outputDir.getChildFile ("analysis.json").getFullPathName() : String());
    copyXmlToBinary (xml, dest);
}

void TrueMIDIProcessor::setStateInformation (const void* data, int size)
{
    if (auto xml = getXmlFromBinary (data, size))
    {
        options.engine = xml->getStringAttribute ("engine", "auto");
        options.modelSize = xml->getStringAttribute ("model", "medium");
        options.alignToDaw = xml->getBoolAttribute ("alignToDaw", true);
        options.quantize = (float) xml->getDoubleAttribute ("quantize", 0.0);
        options.estimateVelocity = xml->getBoolAttribute ("velocity", true);
        options.instruments = StringArray::fromTokens (xml->getStringAttribute ("instruments"), ",", "");
        options.instruments.removeEmptyStrings();
        autoTranscribe = xml->getBoolAttribute ("autoTranscribe", true);
        lastInput = File (xml->getStringAttribute ("lastInput"));

        // restore the last result so the parts are still there when the project reopens
        File analysis (xml->getStringAttribute ("lastResult"));
        if (analysis.existsAsFile())
        {
            result = JobResult::fromJson (JSON::parse (analysis));
            if (result.ok)
                loadPreview();
        }
        sendChangeMessage();
    }
}

//==============================================================================
AudioProcessorEditor* TrueMIDIProcessor::createEditor() { return new TrueMIDIEditor (*this); }

AudioProcessor* JUCE_CALLTYPE createPluginFilter() { return new TrueMIDIProcessor(); }
