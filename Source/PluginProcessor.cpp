#include "PluginProcessor.h"
#include "sample/SampleRootDetector.h"
#include "PluginEditor.h"
#include "transfer/ChannelTransfer.h"
#include <juce_cryptography/juce_cryptography.h>
#if JUCE_MAC
#include "transfer/NativeAUPreset.h"
#endif
#include "timing/CountInPhase.h"
#include <algorithm>
#include <cmath>
#include <limits>

namespace prism {
namespace {
constexpr Id liveFlag = Id{1} << 63;
constexpr Id previewFlag = Id{1} << 62;
constexpr Id typingFlag = Id{1} << 61;
Id liveId(int channel, int color, int pitch) { return liveFlag | static_cast<Id>((channel + 1) * 16 * 128 + color * 128 + pitch); }
Id previewId(int channel, int pitch) { return previewFlag | static_cast<Id>((channel + 1) * 128 + pitch); }
bool samePitchSettings(const Channel& a, const Channel& b) noexcept {
    return a.transposeSemitones == b.transposeSemitones && a.scaleMapping == b.scaleMapping && a.scaleRoot == b.scaleRoot;
}
juce::var noteToVar(const Note& n) {
    auto* o = new juce::DynamicObject;
    o->setProperty("id", static_cast<juce::int64>(n.id)); o->setProperty("start", n.start); o->setProperty("length", n.length);
    o->setProperty("pitch", n.pitch); o->setProperty("color", n.color); o->setProperty("velocity", n.velocity);
    o->setProperty("releaseVelocity", n.releaseVelocity); o->setProperty("pan", n.pan); o->setProperty("finePitch", n.finePitch);
    o->setProperty("modX", n.modX); o->setProperty("modY", n.modY); o->setProperty("slide", n.slide);
    o->setProperty("portamento", n.portamento); o->setProperty("muted", n.muted); return juce::var(o);
}
Note varToNote(const juce::var& v) {
    Note n; n.id = static_cast<Id>(static_cast<juce::int64>(v["id"])); n.start = v["start"]; n.length = v["length"];
    n.pitch = v["pitch"]; n.color = v["color"]; n.velocity = v["velocity"]; n.releaseVelocity = v["releaseVelocity"];
    n.pan = v["pan"]; n.finePitch = v["finePitch"]; n.modX = v["modX"]; n.modY = v["modY"];
    n.slide = v["slide"]; n.portamento = v["portamento"]; n.muted = v["muted"]; return n;
}
juce::String encodeSample(const SampleData& s) {
    juce::MemoryOutputStream out;
    const int count = static_cast<int>(s.left.size());
    out.writeInt(count); out.writeDouble(s.sampleRate); out.writeInt(s.rootKey);
    for (int i = 0; i < count; ++i) { out.writeFloat(s.left[static_cast<std::size_t>(i)]); out.writeFloat(s.right.empty() ? s.left[static_cast<std::size_t>(i)] : s.right[static_cast<std::size_t>(i)]); }
    return out.getMemoryBlock().toBase64Encoding();
}
std::shared_ptr<const SampleData> decodeSample(const juce::String& encoded, const juce::String& path, bool isPreviewTone = false) {
    juce::MemoryBlock block; if (!block.fromBase64Encoding(encoded) || block.getSize() < 16) return {};
    juce::MemoryInputStream in(block, false);
    int count = in.readInt(); double rate = in.readDouble(); int root = in.readInt();
    if (count <= 0 || count > 12000000 || rate < 8000 || rate > 384000 || static_cast<std::size_t>(count) * 8 + 16 > block.getSize()) return {};
    auto sample = std::make_shared<SampleData>(); sample->sampleRate = rate; sample->rootKey = std::clamp(root, 0, 127); sample->sourcePath = path.toStdString(); sample->isPreviewTone = isPreviewTone;
    sample->left.resize(static_cast<std::size_t>(count)); sample->right.resize(static_cast<std::size_t>(count));
    for (int i = 0; i < count; ++i) { sample->left[static_cast<std::size_t>(i)] = in.readFloat(); sample->right[static_cast<std::size_t>(i)] = in.readFloat(); }
    return sample;
}
juce::MidiMessage midiEvent(const RenderEvent& event) {
    const int channel = std::clamp(event.color + 1, 1, 16);
    if (event.kind == EventKind::noteOff) return juce::MidiMessage::noteOff(channel, std::clamp(event.pitch, 0, 127));
    return juce::MidiMessage::noteOn(channel, std::clamp(event.pitch, 0, 127), std::clamp(event.velocity, 0.0f, 1.0f));
}
class InstrumentWindow final : public juce::DocumentWindow {
public:
    explicit InstrumentWindow(std::shared_ptr<juce::AudioPluginInstance> instance)
        : DocumentWindow(instance->getName(), juce::Colour(0xff303438), closeButton, false), owner(std::move(instance)) {
        setUsingNativeTitleBar(false);
    }
    ~InstrumentWindow() override { destroyEditor(); }
    void closeButtonPressed() override {
        setVisible(false);
        destroyEditor();
    }
    juce::AudioPluginInstance* hostedInstance() const noexcept { return owner.get(); }
    bool reopen(juce::Component& parent) {
        if (getParentComponent() != &parent) { destroyEditor(); parent.addChildComponent(this); }
        if (!getContentComponent() && !recreateEditor()) return false;
        auto available = parent.getLocalBounds().reduced(12).withTrimmedTop(28);
        setBounds(available.withSizeKeepingCentre(std::min(available.getWidth(), preferredWidth), std::min(available.getHeight(), preferredHeight)));
        setVisible(true); toFront(true); grabKeyboardFocus(); return true;
    }
private:
    void destroyEditor() {
        if (auto* viewport = dynamic_cast<juce::Viewport*>(getContentComponent()))
            if (auto* editor = dynamic_cast<juce::AudioProcessorEditor*>(viewport->getViewedComponent())) owner->editorBeingDeleted(editor);
        clearContentComponent();
    }
    bool recreateEditor() {
        if (!owner->hasEditor() || owner->getActiveEditor()) return false;
        auto* editor = owner->createEditorIfNeeded();
        if (!editor) return false;
        preferredWidth = editor->getWidth() + 10; preferredHeight = editor->getHeight() + 35;
        auto* viewport = new juce::Viewport();
        viewport->setViewedComponent(editor, true); viewport->setScrollBarsShown(true, true);
        setContentOwned(viewport, false); setResizable(true, true);
        return true;
    }
    int preferredWidth = 430, preferredHeight = 340;
    std::shared_ptr<juce::AudioPluginInstance> owner;
};
}

juce::AudioProcessor::BusesProperties PrismProcessor::makeBuses() {
    BusesProperties buses;
#if !PRISM_MIDI_FX
    buses = buses.withOutput("Main", juce::AudioChannelSet::stereo(), true);
    for (int i = 1; i < outputPairs; ++i) buses = buses.withOutput("Rack " + juce::String(i + 1), juce::AudioChannelSet::stereo(), false);
#endif
    return buses;
}
// MMC sender on its own thread: the audio thread only flags a command, this thread sends it right away.
struct PrismProcessor::TransportSender final : juce::Thread {
    TransportSender() : juce::Thread("PrismRoll Transport") {
#if JUCE_MAC
        output = juce::MidiOutput::createNewDevice("PrismRoll Transport");
#endif
        startThread(juce::Thread::Priority::highest);
    }
    ~TransportSender() override { signalThreadShouldExit(); wake.signal(); stopThread(2000); }
    void send(int mmcCommand) noexcept { pending.store(mmcCommand); wake.signal(); }   // 0x01 stop, 0x02 play
    void run() override {
        while (!threadShouldExit()) {
            wake.wait(-1);
            const int command = pending.exchange(0);
            if (command != 0 && output) {
                const juce::uint8 body[] = { 0x7F, 0x7F, 0x06, static_cast<juce::uint8>(command) };  // F0 7F 7F 06 cc F7
                output->sendMessageNow(juce::MidiMessage::createSysExMessage(body, static_cast<int>(sizeof(body))));
            }
        }
    }
    std::unique_ptr<juce::MidiOutput> output;
    juce::WaitableEvent wake;
    std::atomic<int> pending{0};
};

bool PrismProcessor::hasTransportOutput() const noexcept { return transportSender && transportSender->output != nullptr; }

void PrismProcessor::startHostWithCountIn(bool record) {
    if (record) setRecording(true);
    const int bars = recordCountInBars.load();
    hostPreRollCancel.store(false);
    skipNextCountIn.store(record && bars > 0);   // PrismRoll already counted in: capture starts with Logic
    if (bars <= 0) { if (transportSender) transportSender->send(0x02); return; }
    hostPreRollRequestBars.store(bars);
}

void PrismProcessor::stopHost() {
    hostPreRollCancel.store(true); skipNextCountIn.store(false);
    if (transportSender) transportSender->send(0x01);
}

PrismProcessor::PrismProcessor() : AudioProcessor(makeBuses()), document(makeInitialDocument()) {
#if JUCE_MAC && ! PRISM_MIDI_FX
    transportSender = std::make_unique<TransportSender>();
#endif
    document.sessionId = juce::Uuid().toString().toStdString();
    juce::addDefaultFormatsToManager(formatManager); audioFormats.registerBasicFormats();
    juce::PropertiesFile::Options options; options.applicationName = "PrismRoll"; options.filenameSuffix = ".settings";
    options.osxLibrarySubFolder = "Application Support"; options.folderName = "PrismRoll";
    settings.setStorageParameters(options);
#if PRISM_MIDI_FX
    status = "MIDI FX editor: standard notes only; native sampler slides are not transmitted as MIDI.";
#else
    status = "Blank pattern - Sampler has a quiet built-in preview tone. Load a sample or choose Load slide demo.";
#endif
    publishLocked(); startTimerHz(20);
}
PrismProcessor::~PrismProcessor() {
    transportSender.reset();
    stopTimer(); lifetime.reset(); instrumentWindows.clear();
    RenderPlan* plan = nullptr;
    while (incoming.pop(plan)) delete plan;
    while (retired.pop(plan)) delete plan;
    delete current; current = nullptr; pending.reset();
    settings.saveIfNeeded();
}
void PrismProcessor::DelayLine::prepare(int delay) {
    samples = std::clamp(delay, 0, 65536); position = 0;
    left.assign(static_cast<std::size_t>(samples), 0.0f); right.assign(static_cast<std::size_t>(samples), 0.0f);
}
void PrismProcessor::DelayLine::step(float& l, float& r) noexcept {
    if (samples <= 0) return;
    const auto index = static_cast<std::size_t>(position);
    const auto oldL = left[index], oldR = right[index]; left[index] = l; right[index] = r; l = oldL; r = oldR;
    if (++position >= samples) position = 0;
}
bool PrismProcessor::isBusesLayoutSupported(const BusesLayout& layout) const {
#if PRISM_MIDI_FX
    return layout.inputBuses.isEmpty() && layout.outputBuses.isEmpty();
#else
    if (!layout.inputBuses.isEmpty() || layout.outputBuses.isEmpty()) return false;
    if (layout.outputBuses[0] != juce::AudioChannelSet::stereo()) return false;
    for (const auto& bus : layout.outputBuses) if (!bus.isDisabled() && bus != juce::AudioChannelSet::stereo()) return false;
    return true;
#endif
}
bool PrismProcessor::producesMidi() const {
#if PRISM_MIDI_FX
    return true;
#else
    return false;
#endif
}
bool PrismProcessor::isMidiEffect() const {
#if PRISM_MIDI_FX
    return true;
#else
    return false;
#endif
}
void PrismProcessor::prepareToPlay(double sampleRate, int expectedFrames) {
    currentSampleRate = sampleRate; preparedFrames = std::max(8192, expectedFrames);
    hostClockPrimed = false; previousHostPlaying = false;
    clearHeldVoices(); sustainDown.fill(false);
    hostScratch.setSize(16, preparedFrames); hostScratch.clear();
    sourceMidi.ensureSize(262144);
    recordingWasArmed = false; recordingElapsedBeats = 0.0; recordCountInRemaining.store(0.0);
    patternClockOffsetActive = false; patternClockBeat = 0.0;
    countClickLength = std::clamp(static_cast<int>(std::ceil(sampleRate * 0.018)), 1, static_cast<int>(countClickStrong.size()));
    countClickPosition = countClickLength;
    for (int i = 0; i < countClickLength; ++i) {
        const double t = static_cast<double>(i) / sampleRate;
        const double envelope = std::exp(-t / 0.004) * std::min(1.0, t / 0.0005) * (1.0 - static_cast<double>(i) / countClickLength);
        countClickStrong[static_cast<std::size_t>(i)] = static_cast<float>(0.18 * envelope * std::sin(2.0 * juce::MathConstants<double>::pi * 1320.0 * t));
        countClickWeak[static_cast<std::size_t>(i)] = static_cast<float>(0.15 * envelope * std::sin(2.0 * juce::MathConstants<double>::pi * 880.0 * t));
    }
    for (auto& midi : childMidi) midi.ensureSize(262144);
    for (auto& child : instruments) if (child) { child->setPlayHead(&childPlayhead); child->setRateAndBufferSizeDetails(sampleRate, expectedFrames); child->prepareToPlay(sampleRate, expectedFrames); }
    sampler.allNotesOff(); scheduler.reset(); recorder.reset(); localBeat = 0.0;
}
void PrismProcessor::releaseResources() {
    sampler.allNotesOff(); scheduler.reset(); recorder.reset();
    hostClockPrimed = false; previousHostPlaying = false;
    patternClockOffsetActive = false; recordingWasArmed = false; countClickPosition = countClickLength;
    clearHeldVoices(); sustainDown.fill(false);
    for (auto& child : instruments) if (child) child->releaseResources();
}
void PrismProcessor::publishLocked() {
    normalize(document); document.revision = ++publicationRevision;
    auto plan = std::make_unique<RenderPlan>();
    if (recorder.isArmed() && !stagedRecordingNotes.empty()) {
        auto playback = document;
        for (auto& pattern : playback.patterns) for (auto& seq : pattern.sequences)
            std::erase_if(seq.notes, [this](const auto& note) { return stagedRecordingNotes.contains(note.id); });
        plan->snapshot = compile(playback);
    } else plan->snapshot = compile(document);
    plan->instruments = instruments;
    plan->patternId = document.activePattern;
    for (const auto& child : plan->instruments) if (child) plan->latency = std::max(plan->latency, std::clamp(child->getLatencySamples(), 0, 65536));
    for (int i = 0; i < maxChannels; ++i) plan->childDelays[static_cast<std::size_t>(i)].prepare(plan->latency - (plan->instruments[static_cast<std::size_t>(i)] ? std::clamp(plan->instruments[static_cast<std::size_t>(i)]->getLatencySamples(), 0, 65536) : 0));
    for (auto& delay : plan->sampleDelays) delay.prepare(plan->latency);
    setLatencySamples(plan->latency);
    // A newer publication supersedes any overflow plan waiting on the UI
    // thread. Otherwise the timer can later re-publish an older sample graph.
    pending.reset();
    if (incoming.push(plan.get())) plan.release(); else pending = std::move(plan);
}
void PrismProcessor::timerCallback() {
    RenderPlan* plan = nullptr; while (retired.pop(plan)) delete plan;
    std::array<std::shared_ptr<juce::AudioPluginInstance>, maxChannels> activeInstruments;
    { std::lock_guard lock(documentMutex); activeInstruments = instruments; }
    std::erase_if(instrumentWindows, [&activeInstruments](const auto& window) {
        auto* hosted = dynamic_cast<InstrumentWindow*>(window.get());
        return hosted && std::none_of(activeInstruments.begin(), activeInstruments.end(),
            [hosted](const auto& instrument) { return instrument.get() == hosted->hostedInstance(); });
    });
    std::vector<RecordedNote> recorded;
    RecordedNote completed;
    for (std::size_t i = 0; i < RecordingEngine::completedNoteCapacity && recorder.pop(completed); ++i) recorded.push_back(completed);
    if (!recorded.empty()) {
        edit([this, &recorded](Document& d) {
            for (const auto& capture : recorded) if (auto* seq = sequence(d, capture.channelId)) {
                auto note = capture.note;
                note.id = d.nextId++;
                if (recorder.isArmed()) stagedRecordingNotes.insert(note.id);
                seq->notes.push_back(note);
            }
        }, false);
        setStatus("Captured " + juce::String(static_cast<int>(recorded.size())) + " note(s). MIDI input: "
            + (getMidiInputChannel() == 0 ? juce::String("All channels") : "channel " + juce::String(getMidiInputChannel()))
            + (recorder.isArmed() ? ". New take notes replay after REC is turned off." : ". Take complete."));
    }
    const auto drops = recorder.droppedCount() + recordingInputDrops.load();
    if (drops != reportedRecordingDrops) {
        reportedRecordingDrops = drops;
        setStatus("Recording input overload: " + juce::String(static_cast<juce::int64>(drops)) + " events or notes dropped.");
    }
    std::lock_guard lock(documentMutex);
    if (pending && incoming.push(pending.get())) pending.release();
    int latency = 0; for (const auto& child : instruments) if (child) latency = std::max(latency, std::clamp(child->getLatencySamples(), 0, 65536));
    if (latency != getLatencySamples()) publishLocked();
}
Document PrismProcessor::getDocument() const { std::lock_guard lock(documentMutex); return document; }
void PrismProcessor::edit(const std::function<void(Document&)>& operation, bool checkpoint) {
    std::lock_guard lock(documentMutex);
    if (checkpoint) { undoHistory.push_back(RuntimeCheckpoint{document, instruments, activeChannel.load()}); if (undoHistory.size() > 64) undoHistory.erase(undoHistory.begin()); redoHistory.clear(); }
    operation(document); publishLocked();
}
void PrismProcessor::beginTransaction() { std::lock_guard lock(documentMutex); undoHistory.push_back(RuntimeCheckpoint{document, instruments, activeChannel.load()}); if (undoHistory.size() > 64) undoHistory.erase(undoHistory.begin()); redoHistory.clear(); }
void PrismProcessor::undo() { std::lock_guard lock(documentMutex); if (undoHistory.empty()) return; for (auto& generation : pluginLoadGenerations) generation.fetch_add(1, std::memory_order_relaxed); redoHistory.push_back(RuntimeCheckpoint{document, instruments, activeChannel.load()}); document = std::move(undoHistory.back().document); instruments = std::move(undoHistory.back().instruments); activeChannel.store(undoHistory.back().activeChannel); undoHistory.pop_back(); publishLocked(); }
void PrismProcessor::redo() { std::lock_guard lock(documentMutex); if (redoHistory.empty()) return; for (auto& generation : pluginLoadGenerations) generation.fetch_add(1, std::memory_order_relaxed); undoHistory.push_back(RuntimeCheckpoint{document, instruments, activeChannel.load()}); document = std::move(redoHistory.back().document); instruments = std::move(redoHistory.back().instruments); activeChannel.store(redoHistory.back().activeChannel); redoHistory.pop_back(); publishLocked(); }
void PrismProcessor::setLoopRange(double startBeat, double endBeat) noexcept {
    if (!std::isfinite(startBeat) || !std::isfinite(endBeat)) return;
    const double start = std::clamp(startBeat, 0.0, 4095.0);
    loopStart.store(start);
    loopEnd.store(std::clamp(endBeat, start + 0.0625, 4096.0));
}
void PrismProcessor::setActiveChannel(int index) noexcept { activeChannel.store(std::clamp(index, 0, maxChannels - 1)); }
void PrismProcessor::setRecording(bool armed) noexcept {
    if (armed == recorder.isArmed()) return;
    if (armed) {
        timerCallback(); // Drain the preceding take before its undo checkpoint.
        beginTransaction();
        std::lock_guard lock(documentMutex); stagedRecordingNotes.clear();
        recordCountInRemaining.store(recordCountInBars.load() * 4.0);
    }
    recorder.setArmed(armed);
    if (!armed) {
        std::lock_guard lock(documentMutex); stagedRecordingNotes.clear(); publishLocked();
        recordCountInRemaining.store(0.0);
    }
}
bool PrismProcessor::isRecording() const noexcept { return recorder.isArmed(); }
void PrismProcessor::setStatus(const juce::String& text) { std::lock_guard lock(documentMutex); status = text; }
juce::String PrismProcessor::getStatus() const { std::lock_guard lock(documentMutex); return status; }
void PrismProcessor::audition(int pitch, bool on, float velocity, int channel, bool recordable) {
    if (channel < 0) channel = activeChannel.load();
    RenderEvent e; e.channel = channel; e.pitch = std::clamp(pitch, 0, 127); e.kind = on ? EventKind::noteOn : EventKind::noteOff;
    e.noteId = previewId(channel, e.pitch) | (recordable ? typingFlag : Id{0}); e.velocity = velocity;
    if (!preview.push(e)) { panicRequested.store(true); setStatus("Audition queue was full; panic requested."); }
}
void PrismProcessor::clearHeldVoices() noexcept {
    heldMidiKeys.fill({}); heldPreviews.fill({}); heldOutputCounts = {};
}
void PrismProcessor::changeHeldOutputCount(int row, int color, int pitch, bool on) noexcept {
    if (row < 0 || row >= maxChannels || color < 0 || color >= 16 || pitch < 0 || pitch >= 128) return;
    auto& value = heldOutputCounts[static_cast<std::size_t>(row)][static_cast<std::size_t>(color)][static_cast<std::size_t>(pitch)];
    if (on) { if (value != std::numeric_limits<std::uint16_t>::max()) ++value; }
    else if (value > 0) --value;
}
bool PrismProcessor::outputPitchIsHeld(int row, int color, int pitch) const noexcept {
    if (row < 0 || row >= maxChannels || color < 0 || color >= 16 || pitch < 0 || pitch >= 128) return false;
#if PRISM_MIDI_FX
    // All rack rows of one MIDI FX feed the same downstream Logic instrument.
    for (const auto& counts : heldOutputCounts) if (counts[static_cast<std::size_t>(color)][static_cast<std::size_t>(pitch)] > 0) return true;
    return false;
#else
    return heldOutputCounts[static_cast<std::size_t>(row)][static_cast<std::size_t>(color)][static_cast<std::size_t>(pitch)] > 0;
#endif
}
void PrismProcessor::panic() { panicRequested.store(true); }
void PrismProcessor::sendAllNotesOffToChildren() noexcept {
    for (auto& midi : childMidi) for (int ch = 1; ch <= 16; ++ch) {
        midi.addEvent(juce::MidiMessage::controllerEvent(ch, 64, 0), 0);
        midi.addEvent(juce::MidiMessage::controllerEvent(ch, 66, 0), 0);
        midi.addEvent(juce::MidiMessage::allNotesOff(ch), 0);
        midi.addEvent(juce::MidiMessage::allSoundOff(ch), 0);
    }
}

void PrismProcessor::processBlock(juce::AudioBuffer<float>& audio, juce::MidiBuffer& midi) {
    juce::ScopedNoDenormals noDenormals;
    audio.clear();
    bool rebuildPlayback = false;
    bool editOverflow = false;
    int editOffCount = 0;
    std::array<bool, maxChannels> changedPitchRows{};
    RenderPlan* ready = nullptr;
    // The publication queue is bounded. Adopt all available plans before any
    // audio is rendered instead of playing stale gesture revisions per block.
    for (int adoption = 0; adoption < 8 && retired.hasSpace() && incoming.pop(ready); ++adoption) {
        if (current && current->snapshot && ready->snapshot
            && ready->snapshot->revision <= current->snapshot->revision) {
            retired.push(ready);
            continue;
        }
        bool compatible = current && current->snapshot && ready->snapshot
            && current->patternId == ready->patternId
            && current->snapshot->patternLength == ready->snapshot->patternLength
            && current->latency == ready->latency
            && current->snapshot->channels.size() == ready->snapshot->channels.size();
        if (compatible) for (std::size_t row = 0; row < current->snapshot->channels.size(); ++row) {
            if (current->snapshot->channels[row].id != ready->snapshot->channels[row].id
                || current->instruments[row].get() != ready->instruments[row].get()) { compatible = false; break; }
        }
        if (compatible) {
            const bool oldSolo = std::any_of(current->snapshot->channels.begin(), current->snapshot->channels.end(), [](const auto& c) { return c.solo && !c.muted; });
            const bool nextSolo = std::any_of(ready->snapshot->channels.begin(), ready->snapshot->channels.end(), [](const auto& c) { return c.solo && !c.muted; });
            for (std::size_t row = 0; row < current->snapshot->channels.size(); ++row) {
                const auto& oldChannel = current->snapshot->channels[row];
                const auto& nextChannel = ready->snapshot->channels[row];
                const bool pitchChanged = !samePitchSettings(oldChannel, nextChannel);
                if (pitchChanged) {
                    changedPitchRows[row] = true;
                    for (std::size_t keyIndex = 0; keyIndex < heldMidiKeys.size(); ++keyIndex) {
                        auto& held = heldMidiKeys[keyIndex];
                        if (held.channelId != oldChannel.id) continue;
                        const int color = static_cast<int>(keyIndex / 128), sourcePitch = static_cast<int>(keyIndex % 128);
                        if (held.outputPitch >= 0 && editOffCount < maxBlockEvents) {
                            RenderEvent off; off.kind = EventKind::noteOff; off.channel = static_cast<int>(row); off.color = color;
                            off.pitch = held.outputPitch; off.noteId = liveId(static_cast<int>(row), color, sourcePitch); off.forceRelease = true;
                            editOffEvents[static_cast<std::size_t>(editOffCount++)] = off;
                        } else if (held.outputPitch >= 0) editOverflow = true;
                        changeHeldOutputCount(static_cast<int>(row), color, held.outputPitch, false); held = {};
                    }
                    for (int type = 0; type < 2; ++type) for (int pitch = 0; pitch < 128; ++pitch) {
                        auto& held = heldPreviews[static_cast<std::size_t>(type * maxChannels * 128 + static_cast<int>(row) * 128 + pitch)];
                        if (held.channelId != oldChannel.id) continue;
                        if (held.outputPitch >= 0 && editOffCount < maxBlockEvents) {
                            RenderEvent off; off.kind = EventKind::noteOff; off.channel = static_cast<int>(row); off.pitch = held.outputPitch;
                            off.noteId = previewId(static_cast<int>(row), pitch) | (type == 1 ? typingFlag : Id{0}); off.forceRelease = true;
                            editOffEvents[static_cast<std::size_t>(editOffCount++)] = off;
                        } else if (held.outputPitch >= 0) editOverflow = true;
                        changeHeldOutputCount(static_cast<int>(row), 0, held.outputPitch, false); held = {};
                    }
                }
                if (oldChannel.muted || (oldSolo && !oldChannel.solo)) continue;
#if !PRISM_MIDI_FX
                if (oldChannel.destination != Destination::hosted) continue;
#endif
                const auto& nextNotes = ready->snapshot->notes[row];
                for (const auto& oldNote : current->snapshot->notes[row]) {
                    if (oldNote.slide || oldNote.muted) continue;
                    const auto found = std::lower_bound(nextNotes.begin(), nextNotes.end(), oldNote.id, [](const auto& n, Id id) { return n.id < id; });
                    if (!pitchChanged && !nextChannel.muted && (!nextSolo || nextChannel.solo)
                        && found != nextNotes.end() && found->id == oldNote.id && !found->muted && !found->slide
                        && found->pitch == oldNote.pitch && found->color == oldNote.color
                        && found->start == oldNote.start && found->length == oldNote.length) continue;
                    if (editOffCount == maxBlockEvents) { editOverflow = true; break; }
                    auto& off = editOffEvents[static_cast<std::size_t>(editOffCount++)];
                    off = {}; off.kind = EventKind::noteOff; off.channel = static_cast<int>(row);
                    off.pitch = channelPitch(oldChannel, oldNote.pitch); off.color = oldNote.color; off.noteId = oldNote.id;
                    if (off.pitch < 0) --editOffCount;
                }
                if (editOverflow) break;
            }
            // Reconcile voices while the old sample owners are still alive. The
            // engine preserves source position for unchanged samples and notes.
            sampler.reconcile(*current->snapshot, *ready->snapshot, currentSampleRate);
            scheduler.acceptRevision(ready->snapshot->revision);
            // Preserve latency history; swapping preallocated vectors neither
            // allocates nor destroys storage on the audio callback.
            for (std::size_t row = 0; row < ready->childDelays.size(); ++row)
                std::swap(ready->childDelays[row], current->childDelays[row]);
            for (std::size_t pair = 0; pair < ready->sampleDelays.size(); ++pair)
                std::swap(ready->sampleDelays[pair], current->sampleDelays[pair]);
        } else {
            rebuildPlayback = true;
            sampler.allNotesOff();
            scheduler.reset();
        }
        if (current) retired.push(current);
        current = ready;
    }
    if (!current || !current->snapshot) return;
    const auto& snapshot = *current->snapshot;
    const int rowCount = std::min(maxChannels, static_cast<int>(snapshot.channels.size()));
    const int selected = std::clamp(activeChannel.load(), 0, std::max(0, rowCount - 1));
    auto position = getPlayHead() ? getPlayHead()->getPosition() : juce::Optional<juce::AudioPlayHead::PositionInfo>{};
    const bool validHost = position && position->getPpqPosition().hasValue();
    const bool useHost = followHost.load() && (validHost || hostClockPrimed);
    double beat = useHost ? (validHost ? *position->getPpqPosition() : expectedHostBeat) : localBeat;
    const double bpm = useHost ? (position ? position->getBpm().orFallback(actualBpm.load()) : actualBpm.load()) : localBpm.load();
    actualBpm.store(bpm);
    double meter = useHost ? beatsPerBar.load() : 4.0;
    if (useHost && position && position->getTimeSignature().hasValue()) {
        const auto signature = *position->getTimeSignature();
        if (signature.numerator > 0 && signature.denominator > 0) meter = signature.numerator * 4.0 / signature.denominator;
    }
    beatsPerBar.store(meter);
    const bool playing = useHost ? (validHost ? position->getIsPlaying() : previousHostPlaying) : localPlaying.load();
    const int frames = audio.getNumSamples();
    // 0.1.15 pre-roll: Logic is stopped, PrismRoll clicks the count-in, then tells Logic to play (MMC).
    if (const int request = hostPreRollRequestBars.exchange(-1); request >= 0) {
        hostPreRollTotal = request * meter; hostPreRollRemaining = hostPreRollTotal; hostPreRollActive = hostPreRollTotal > 0.0;
    }
    if (hostPreRollCancel.exchange(false)) hostPreRollActive = false;
    if (hostPreRollActive && playing) hostPreRollActive = false;   // Logic was started another way
    std::array<int, 16> preClickOffsets{}; std::array<bool, 16> preClickAccents{}; int preClickCount = 0;
    if (hostPreRollActive) {
        const double framesPerBeat = 60.0 * currentSampleRate / std::max(1.0, bpm);
        const double elapsed = hostPreRollTotal - hostPreRollRemaining;
        for (double mark = std::max(0.0, std::ceil(elapsed - 1.0e-8)); mark < hostPreRollTotal - 1.0e-8 && preClickCount < 16; mark += 1.0) {
            const auto offset = static_cast<int>(std::llround((mark - elapsed) * framesPerBeat));
            if (offset >= frames) break;
            if (offset < 0) continue;
            preClickOffsets[static_cast<std::size_t>(preClickCount)] = offset;
            preClickAccents[static_cast<std::size_t>(preClickCount++)] = std::fmod(mark, std::max(1.0, meter)) < 1.0e-6;
        }
        hostPreRollRemaining -= static_cast<double>(frames) / framesPerBeat;
        if (hostPreRollRemaining <= 1.0e-9) {
            hostPreRollActive = false;
            if (transportSender) transportSender->send(0x02);   // MMC Play on the downbeat after the count
        }
    }
    hostPreRollActiveFlag.store(hostPreRollActive);
    hostPreRollRemainingOut.store(hostPreRollActive ? std::max(0.0, hostPreRollRemaining) : 0.0);
    bool countTimelineSeek = false;
    if (patternClockOffsetActive && validHost && useHost && playing && hostClockPrimed && previousHostPlaying) {
        const double gap = beat - expectedHostBeat;
        const double tolerance = std::max(0.01, static_cast<double>(frames) * bpm / (1200.0 * currentSampleRate));
        bool cycleWrap = false;
        if (position->getIsLooping() && position->getLoopPoints().hasValue()) {
            const auto loop = *position->getLoopPoints();
            const double length = loop.ppqEnd - loop.ppqStart;
            cycleWrap = length > 0.0 && std::abs(gap + length) <= tolerance;
        }
        countTimelineSeek = !cycleWrap && std::abs(gap) > tolerance;
    }
    if (useHost && position && position->getTimeInSamples().hasValue()) {
        const auto sampleTime = *position->getTimeInSamples();
        const double plausibleDrift = std::max(0.25, static_cast<double>(frames) * bpm / (15.0 * currentSampleRate));
        if (!countTimelineSeek && hostClockPrimed && previousHostPlaying && playing && sampleTime == expectedHostSample
            && std::abs(beat - expectedHostBeat) < plausibleDrift) beat = expectedHostBeat;
        expectedHostSample = sampleTime + frames;
        expectedHostBeat = beat + (playing ? static_cast<double>(frames) * bpm / (60.0 * currentSampleRate) : 0.0);
        hostClockPrimed = true;
        previousHostPlaying = playing;
    } else if (useHost) {
        expectedHostSample += frames;
        expectedHostBeat = beat + (playing ? static_cast<double>(frames) * bpm / (60.0 * currentSampleRate) : 0.0);
        hostClockPrimed = true; previousHostPlaying = playing;
    } else { hostClockPrimed = false; previousHostPlaying = false; }
    if (validHost && useHost) {
        cachedHostLoop = position->getIsLooping() && position->getLoopPoints().hasValue();
        if (cachedHostLoop) {
            const auto points = *position->getLoopPoints();
            cachedHostLoopStart = points.ppqStart; cachedHostLoopEnd = points.ppqEnd;
            cachedHostLoop = std::isfinite(cachedHostLoopStart) && std::isfinite(cachedHostLoopEnd) && cachedHostLoopEnd > cachedHostLoopStart;
        }
    }
    const double patternLength = std::max(0.0625, snapshot.patternLength);
    const auto wrap = [](double value, double length) { auto result = std::fmod(value, length); return result < 0.0 ? result + length : result; };
    double scoreLoopStart = 0.0, scoreLoopEnd = patternLength, scoreBeat = beat;
    const auto mode = getLoopMode();
    if (mode == LoopMode::custom) {
        scoreLoopStart = loopStart.load(); scoreLoopEnd = std::max(scoreLoopStart + 0.0625, loopEnd.load());
    } else if (mode == LoopMode::followHost && useHost && cachedHostLoop) {
        scoreLoopStart = wrap(cachedHostLoopStart, patternLength);
        scoreLoopEnd = scoreLoopStart + cachedHostLoopEnd - cachedHostLoopStart;
        scoreBeat = scoreLoopStart + beat - cachedHostLoopStart;
    }
    effectiveLoopStart.store(scoreLoopStart); effectiveLoopEnd.store(scoreLoopEnd); effectiveLoopEnabled.store(true);
    const bool stopped = actualPlaying.exchange(playing) && !playing;
    childPlayhead.position = position;
    if (useHost && position) childPlayhead.position->setPpqPosition(beat);
    if (!useHost || !position) {
        juce::AudioPlayHead::PositionInfo fallback; fallback.setPpqPosition(beat); fallback.setBpm(bpm); fallback.setIsPlaying(playing);
        if (useHost) {
            fallback.setIsLooping(cachedHostLoop);
            if (cachedHostLoop) fallback.setLoopPoints(juce::AudioPlayHead::LoopPoints {cachedHostLoopStart, cachedHostLoopEnd});
            fallback.setTimeInSamples(expectedHostSample - frames);
        }
        childPlayhead.position = fallback;
    }
    // Immutable ingress: MIDI FX output appended below must never become input
    // to a later chunk or to the recorder in this callback.
    sourceMidi.clear();
    int sourceBytes = 0;
    const int inputChannel = midiInputChannel.load();
    for (const auto metadata : midi) {
        const auto message = metadata.getMessage();
        if (inputChannel != 0 && message.getChannel() != 0 && message.getChannel() != inputChannel) continue;
        if (metadata.samplePosition < 0 || metadata.samplePosition >= frames) continue;
        sourceBytes += message.getRawDataSize() + 8;
        if (sourceBytes > 262000) { recordingInputDrops.fetch_add(1); continue; }
        sourceMidi.addEvent(message, metadata.samplePosition);
    }
#if PRISM_MIDI_FX
    midi.clear();
    // Forward immutable ingress after panic events, not before them.
#endif
    const bool armed = recorder.isArmed();
    bool countStarted = false;
    if (countTimelineSeek) {
        if (patternClockBeat < 0.0) recordingWasArmed = false;
        patternClockOffsetActive = false; countClickPosition = countClickLength;
        scheduler.reset(); countStarted = true;
    }
    if (!playing) {
        earlyRecordKeys.fill({});
        patternClockOffsetActive = false; patternClockBeat = 0.0;
        if (!hostPreRollActive && preClickCount == 0) countClickPosition = countClickLength;   // keep pre-roll click tails
        recordingWasArmed = false; recordingElapsedBeats = 0.0;
    }
    if (!armed) {
        earlyRecordKeys.fill({});
        if (patternClockOffsetActive && patternClockBeat < 0.0) { patternClockOffsetActive = false; countClickPosition = countClickLength; }
        recordingWasArmed = false; recordingElapsedBeats = 0.0; recordCountInRemaining.store(0.0);
    }
    else if (playing && !recordingWasArmed) {
        recordingWasArmed = true;
        recordingCountInTarget = skipNextCountIn.exchange(false) ? 0.0 : recordCountInBars.load() * 4.0;
        const auto phaseStart = timing::alignCountInStart(beat, useHost && validHost, 60.0 * currentSampleRate / bpm);
        recordingElapsedBeats = recordingCountInTarget > 0.0 ? phaseStart.elapsedBeats : 0.0;
        recordingFirstHostBeat = phaseStart.firstHostBeat;
        if (recordingCountInTarget > 0.0) {
            // 0.1.14: with Logic running, the pattern stays locked to Logic's bars and the count-in only delays when
            // capture starts. Offsetting the pattern clock made PrismRoll run 1-2 bars behind Logic's playlist (a plugin
            // cannot pause Logic), which threw recordings off. Without a host clock the old offset count-in is kept.
            const bool hostLocked = useHost && validHost && countInFollowsHost.load();
            if (!hostLocked) {
                patternClockOffsetActive = true; patternClockBeat = recordingElapsedBeats - recordingCountInTarget;
                scheduler.reset(); countStarted = true;
            }
            countClickPosition = countClickLength; earlyRecordKeys.fill({});
        }
    }
    const bool explicitPanic = panicRequested.exchange(false);
    const bool doPanic = rebuildPlayback || stopped || explicitPanic || countStarted;
    int previewCount = 0; RenderEvent auditionEvent;
    while (previewCount < static_cast<int>(previewEvents.size()) && preview.pop(auditionEvent)) previewEvents[static_cast<std::size_t>(previewCount++)] = auditionEvent;
    if (doPanic) sampler.allNotesOff();
    if (doPanic) { clearHeldVoices(); sustainDown.fill(false); }
    for (int base = 0; base < frames; base += preparedFrames) {
        const int count = std::min(preparedFrames, frames - base);
        for (auto& child : childMidi) child.clear();
        if (base == 0 && (doPanic || editOverflow)) sendAllNotesOffToChildren();
        if (base == 0) for (int row = 0; row < rowCount; ++row) if (changedPitchRows[static_cast<std::size_t>(row)])
            for (int color = 0; color < 16; ++color) {
                childMidi[static_cast<std::size_t>(row)].addEvent(juce::MidiMessage::controllerEvent(color + 1, 64, 0), 0);
                childMidi[static_cast<std::size_t>(row)].addEvent(juce::MidiMessage::controllerEvent(color + 1, 66, 0), 0);
            }
        HostContext context{patternClockOffsetActive ? scoreLoopStart + patternClockBeat : scoreBeat + static_cast<double>(base) * bpm / (60.0 * currentSampleRate), bpm, currentSampleRate, count, playing, true};
        context.loopEnabled = mode != LoopMode::pattern; context.loopStart = scoreLoopStart; context.loopEnd = scoreLoopEnd;
        const double framesPerBeat = 60.0 * currentSampleRate / bpm;
        const double remaining = armed && recordingWasArmed ? std::max(0.0, recordingCountInTarget - recordingElapsedBeats) : recordCountInBars.load() * 4.0;
        const int captureGate = armed && remaining > 0.0 ? static_cast<int>(std::min(static_cast<double>(count), std::ceil(remaining * framesPerBeat - 1.0e-7))) : 0;
        std::array<int, 8> clickOffsets{}; std::array<bool, 8> clickAccents{}; int clickCount = 0;
        if (armed && playing && recordCountInClickEnabled.load() && recordingElapsedBeats < recordingCountInTarget - 1.0e-8) {
            for (double mark = std::max(0.0, std::ceil(recordingElapsedBeats - 1.0e-8)); mark < recordingCountInTarget && clickCount < 8; mark += 1.0) {
                const auto offset = static_cast<int>(std::llround((mark - recordingElapsedBeats) * framesPerBeat));
                if (offset >= count) break;
                if (offset < 0) continue;
                clickOffsets[static_cast<std::size_t>(clickCount)] = offset;
                clickAccents[static_cast<std::size_t>(clickCount++)] = timing::countInAccent(recordingFirstHostBeat + mark, meter);
            }
        }
        // Keep only keys held within 60 ms of the capture boundary. Earlier
        // warm-up notes and notes released before the boundary are not recorded.
        if (armed && playing && captureGate > 0) for (const auto metadata : sourceMidi) {
            const int offset = metadata.samplePosition - base;
            if (offset < 0 || offset >= captureGate) continue;
            const auto message = metadata.getMessage();
            if (message.isAllNotesOff() || message.isAllSoundOff() || message.isControllerOfType(121)) {
                const int color = std::clamp(message.getChannel() - 1, 0, 15);
                for (int pitch = 0; pitch < 128; ++pitch) earlyRecordKeys[static_cast<std::size_t>(color * 128 + pitch)] = {};
                continue;
            }
            if (!message.isNoteOnOrOff()) continue;
            const int index = std::clamp(message.getChannel() - 1, 0, 15) * 128 + message.getNoteNumber();
            auto& early = earlyRecordKeys[static_cast<std::size_t>(index)];
            if (message.isNoteOff()) { early = {}; continue; }
            const double at = recordingElapsedBeats + static_cast<double>(offset) / framesPerBeat;
            const double lead = recordingCountInTarget - at;
            if (lead >= -1.0e-8 && lead <= 0.060 * bpm / 60.0) early = {true, message.getFloatVelocity(), at};
        }
        std::size_t recordCount = 0;
        if (armed && playing && captureGate < count) for (int index = 0; index < static_cast<int>(earlyRecordKeys.size()); ++index) {
            auto& early = earlyRecordKeys[static_cast<std::size_t>(index)];
            if (!early.held) continue;
            if (recordCount < recordingInput.size()) recordingInput[recordCount++] = {RecordingMidiKind::noteOn, index % 128, early.velocity, index / 128, captureGate};
            early = {};
        }
        if (armed) for (const auto metadata : sourceMidi) {
            if (metadata.samplePosition < base || metadata.samplePosition >= base + count) continue;
            if (metadata.samplePosition - base < captureGate) continue;
            const auto message = metadata.getMessage();
            if (!message.isNoteOnOrOff() && !message.isControllerOfType(64) && !message.isAllNotesOff() && !message.isAllSoundOff() && !message.isControllerOfType(121)) continue;
            if (recordCount == recordingInput.size()) { recordingInputDrops.fetch_add(1); continue; }
            auto& capture = recordingInput[recordCount++];
            capture.color = message.getChannel() - 1;
            capture.sampleOffset = metadata.samplePosition - base;
            capture.pitch = message.isNoteOnOrOff() ? message.getNoteNumber() : 0;
            capture.velocity = message.isNoteOnOrOff() ? message.getFloatVelocity() : 0.0f;
            capture.kind = message.isNoteOn() ? RecordingMidiKind::noteOn : message.isNoteOff() ? RecordingMidiKind::noteOff
                : message.isAllNotesOff() || message.isAllSoundOff() ? RecordingMidiKind::allNotesOff
                : message.isControllerOfType(121) ? RecordingMidiKind::sustainOff
                : message.getControllerValue() >= 64 ? RecordingMidiKind::sustainOn : RecordingMidiKind::sustainOff;
        }
        if (armed && base == 0 && captureGate == 0) for (int i = 0; i < previewCount && recordCount < recordingInput.size(); ++i) {
            const auto& event = previewEvents[static_cast<std::size_t>(i)];
            if ((event.noteId & typingFlag) == 0 || (event.channel != selected && event.kind == EventKind::noteOn)) continue;
            auto& capture = recordingInput[recordCount++];
            capture = {event.kind == EventKind::noteOn ? RecordingMidiKind::noteOn : RecordingMidiKind::noteOff, event.pitch, event.velocity, 0, 0};
        }
        // Stable insertion into a fixed array: incoming MIDI is already sorted;
        // only a few optional typing events can need moving to sample zero.
        for (std::size_t i = 1; i < recordCount; ++i) {
            const auto value = recordingInput[i]; auto j = i;
            while (j > 0 && recordingInput[j - 1].sampleOffset > value.sampleOffset) { recordingInput[j] = recordingInput[j - 1]; --j; }
            recordingInput[j] = value;
        }
        auto recordingContext = context;
        if (captureGate > 0) {
            recordingContext.beat += static_cast<double>(captureGate) / framesPerBeat;
            recordingContext.frames -= captureGate;
            for (std::size_t i = 0; i < recordCount; ++i) recordingInput[i].sampleOffset -= captureGate;
        }
        if (captureGate == count) recordingContext.playing = false;
        recorder.process(recordingContext, rowCount > 0 ? snapshot.channels[static_cast<std::size_t>(selected)].id : 0,
            snapshot.patternLength, std::span<const RecordingMidiEvent>(recordingInput.data(), recordCount));
        if (armed && playing) recordingElapsedBeats += static_cast<double>(count) / framesPerBeat;
        recordCountInRemaining.store(armed ? std::min(recordingCountInTarget, std::max(0.0, remaining - (playing ? static_cast<double>(count) / framesPerBeat : 0.0))) : 0.0);
        const int prefix = base == 0 && !editOverflow ? editOffCount : 0;
        for (int i = 0; i < prefix; ++i) {
            auto off = editOffEvents[static_cast<std::size_t>(i)];
            if (off.channel >= 0 && off.channel < rowCount && off.pitch >= 0
                && (off.forceRelease || !outputPitchIsHeld(off.channel, off.color, off.pitch)))
                childMidi[static_cast<std::size_t>(off.channel)].addEvent(midiEvent(off), 0);
            off.midiAlreadyRouted = true;
            events[static_cast<std::size_t>(i)] = off;
        }
        auto schedulingContext = context;
        schedulingContext.beat += static_cast<double>(captureGate) / framesPerBeat;
        schedulingContext.frames -= captureGate;
        if (captureGate == count) schedulingContext.playing = false;
        int used = prefix + scheduler.process(snapshot, schedulingContext, std::span<RenderEvent>(events.data() + prefix, events.size() - static_cast<std::size_t>(prefix)));
        for (int i = prefix; i < used; ++i) events[static_cast<std::size_t>(i)].sampleOffset += captureGate;
        const bool schedulingReset = scheduler.discontinuityDetected();
        if (schedulingReset) sampler.releasePatternVoices(currentSampleRate);
        for (int i = 0; i < previewCount && base == 0 && used < maxBlockEvents; ++i) {
            auto e = previewEvents[static_cast<std::size_t>(i)];
            if (e.channel < 0 || e.channel >= rowCount) continue;
            const int sourcePitch = std::clamp(e.pitch, 0, 127), type = (e.noteId & typingFlag) != 0 ? 1 : 0;
            auto& held = heldPreviews[static_cast<std::size_t>(type * maxChannels * 128 + e.channel * 128 + sourcePitch)];
            if (e.kind == EventKind::noteOn) {
                if (held.outputPitch >= 0 && used + 1 < maxBlockEvents) {
                    auto off = e; off.kind = EventKind::noteOff; off.pitch = held.outputPitch; off.sampleOffset = 0;
                    changeHeldOutputCount(e.channel, 0, held.outputPitch, false); events[static_cast<std::size_t>(used++)] = off;
                }
                const int target = channelPitch(snapshot.channels[static_cast<std::size_t>(e.channel)], sourcePitch);
                held = {}; if (target < 0) continue;
                held = {snapshot.channels[static_cast<std::size_t>(e.channel)].id, target}; e.pitch = target;
                changeHeldOutputCount(e.channel, 0, target, true);
            } else {
                if (held.outputPitch < 0) continue;
                e.pitch = held.outputPitch; changeHeldOutputCount(e.channel, 0, held.outputPitch, false); held = {};
            }
            e.sampleOffset = 0; events[static_cast<std::size_t>(used++)] = e;
        }
        const auto rowForId = [&](Id id) { for (int row = 0; row < rowCount; ++row) if (snapshot.channels[static_cast<std::size_t>(row)].id == id) return row; return -1; };
        const auto releaseKey = [&](HeldMidiKey& held, int color, int pitch, int offset) {
            const int row = rowForId(held.channelId);
            if (row >= 0 && used < maxBlockEvents) {
                RenderEvent off; off.kind = EventKind::noteOff; off.channel = row; off.pitch = held.outputPitch; off.color = color;
                off.noteId = liveId(row, color, pitch); off.sampleOffset = offset;
                if (off.pitch >= 0) events[static_cast<std::size_t>(used++)] = off;
                changeHeldOutputCount(row, color, held.outputPitch, false);
            }
            held = {};
        };
        if (inputMonitoring.load()) for (const auto metadata : sourceMidi) {
            if (metadata.samplePosition < base || metadata.samplePosition >= base + count) continue;
            const auto message = metadata.getMessage();
            const int offset = metadata.samplePosition - base;
            if (message.isNoteOnOrOff()) {
                const int color = std::clamp(message.getChannel() - 1, 0, 15), pitch = message.getNoteNumber();
                auto& held = heldMidiKeys[static_cast<std::size_t>(color * 128 + pitch)];
                int row = message.isNoteOn() ? selected : rowForId(held.channelId);
                if (message.isNoteOn()) {
                    if (held.channelId != 0) {
                        const int oldRow = rowForId(held.channelId), oldPitch = held.outputPitch;
                        releaseKey(held, color, pitch, offset);
                        if (oldRow >= 0 && oldPitch >= 0 && !outputPitchIsHeld(oldRow, color, oldPitch))
                            childMidi[static_cast<std::size_t>(oldRow)].addEvent(juce::MidiMessage::noteOff(color + 1, oldPitch), offset);
                    }
                    const int target = row >= 0 && row < rowCount ? channelPitch(snapshot.channels[static_cast<std::size_t>(row)], pitch) : -1;
                    if (target >= 0 && used < maxBlockEvents) {
                        if (sustainDown[static_cast<std::size_t>(color)]) childMidi[static_cast<std::size_t>(row)].addEvent(juce::MidiMessage::controllerEvent(color + 1, 64, 127), offset);
                        held = {snapshot.channels[static_cast<std::size_t>(row)].id, true, target};
                        changeHeldOutputCount(row, color, target, true);
                        RenderEvent on; on.kind = EventKind::noteOn; on.channel = row; on.pitch = target; on.color = color;
                        on.velocity = message.getFloatVelocity(); on.noteId = liveId(row, color, pitch); on.sampleOffset = offset;
                        events[static_cast<std::size_t>(used++)] = on;
                        auto mapped = message; mapped.setNoteNumber(target); childMidi[static_cast<std::size_t>(row)].addEvent(mapped, offset);
                    }
                } else {
                    const int target = held.outputPitch;
                    held.keyDown = false;
                    if (!sustainDown[static_cast<std::size_t>(color)]) releaseKey(held, color, pitch, offset);
                    // Under sustain, MIDI receives the physical release now and
                    // the native sampler keeps its voice until pedal-up.
                    if (row >= 0 && target >= 0 && (sustainDown[static_cast<std::size_t>(color)] || !outputPitchIsHeld(row, color, target))) {
                        auto mapped = message; mapped.setNoteNumber(target); childMidi[static_cast<std::size_t>(row)].addEvent(mapped, offset);
                    }
                }
                continue;
            }
            if (message.isControllerOfType(64) || message.isControllerOfType(121) || message.isAllNotesOff() || message.isAllSoundOff()) {
                const int color = std::clamp(message.getChannel() - 1, 0, 15);
                std::array<bool, maxChannels> receivers{};
                if (selected < rowCount) receivers[static_cast<std::size_t>(selected)] = true;
                for (int pitch = 0; pitch < 128; ++pitch) {
                    auto& held = heldMidiKeys[static_cast<std::size_t>(color * 128 + pitch)];
                    const int row = rowForId(held.channelId);
                    if (row >= 0) receivers[static_cast<std::size_t>(row)] = true;
                    if (message.isAllNotesOff() || message.isAllSoundOff()
                        || ((!message.isControllerOfType(64) || message.getControllerValue() < 64) && !held.keyDown)) releaseKey(held, color, pitch, offset);
                }
                sustainDown[static_cast<std::size_t>(color)] = message.isControllerOfType(64) && message.getControllerValue() >= 64;
                for (int row = 0; row < rowCount; ++row) if (receivers[static_cast<std::size_t>(row)]) childMidi[static_cast<std::size_t>(row)].addEvent(message, offset);
                continue;
            }
            if (selected < rowCount) childMidi[static_cast<std::size_t>(selected)].addEvent(message, offset);
        }
        for (int i = 0; i < used; ++i) events[static_cast<std::size_t>(i)].sourceOrder = static_cast<std::uint32_t>(i);
        std::sort(events.begin(), events.begin() + used, [](const auto& a, const auto& b) {
            if (a.sampleOffset != b.sampleOffset) return a.sampleOffset < b.sampleOffset;
            const bool liveA = (a.noteId & (liveFlag | previewFlag)) != 0;
            const bool liveB = (b.noteId & (liveFlag | previewFlag)) != 0;
            if (liveA != liveB) return !liveA;
            if (liveA) return a.sourceOrder < b.sourceOrder;
            return static_cast<int>(a.kind) < static_cast<int>(b.kind);
        });
#if PRISM_MIDI_FX
        if (base == 0 && (doPanic || editOverflow)) for (int ch = 1; ch <= 16; ++ch) {
            midi.addEvent(juce::MidiMessage::controllerEvent(ch, 64, 0), base);
            midi.addEvent(juce::MidiMessage::allNotesOff(ch), base);
        }
        for (int i = 0; i < used; ++i) {
            const auto& e = events[static_cast<std::size_t>(i)];
            if (e.midiAlreadyRouted || (e.channel != selected && !e.forceRelease) || e.kind == EventKind::slide || ((e.noteId & liveFlag) && !e.forceRelease)) continue;
            if (e.kind == EventKind::noteOff && !e.forceRelease && outputPitchIsHeld(e.channel, e.color, e.pitch)) continue;
            midi.addEvent(midiEvent(e), base + e.sampleOffset);
        }
        // Only mapped immutable ingress reaches Logic, exactly once. It must
        // never be appended raw after the mapped events or re-recorded.
        for (int row = 0; row < rowCount; ++row) midi.addEvents(childMidi[static_cast<std::size_t>(row)], 0, count, base);
#else
        std::array<float*, outputPairs * 2> outputs{};
        const int actualOutputs = std::min(outputPairs * 2, audio.getNumChannels());
        for (int pair = 0; pair < std::min(outputPairs, getBusCount(false)); ++pair) {
            auto* bus = getBus(false, pair);
            if (!bus || !bus->isEnabled() || bus->getNumberOfChannels() != 2) continue;
            const int packedIndex = getChannelIndexInProcessBlockBuffer(false, pair, 0);
            if (packedIndex < 0 || packedIndex + 1 >= actualOutputs) continue;
            outputs[static_cast<std::size_t>(pair * 2)] = audio.getWritePointer(packedIndex, base);
            outputs[static_cast<std::size_t>(pair * 2 + 1)] = audio.getWritePointer(packedIndex + 1, base);
        }
        sampler.render(outputs.data(), outputPairs * 2, count, std::span<const RenderEvent>(events.data(), static_cast<std::size_t>(used)), snapshot, currentSampleRate, bpm);
        // Audio-only count click shares the sampler's latency alignment. Logic
        // can therefore compensate the reported Rack latency consistently.
        if (playing && armed && recordCountInClickEnabled.load() && outputs[0] && outputs[1]) {
            int nextClick = 0;
            for (int frame = 0; frame < count; ++frame) {
                if (nextClick < clickCount && frame == clickOffsets[static_cast<std::size_t>(nextClick)]) {
                    countClickPosition = 0; countClickAccent = clickAccents[static_cast<std::size_t>(nextClick++)];
                }
                if (countClickPosition < countClickLength) {
                    const auto value = (countClickAccent ? countClickStrong : countClickWeak)[static_cast<std::size_t>(countClickPosition++)];
                    outputs[0][frame] += value; outputs[1][frame] += value;
                }
            }
        } else if (!playing && (preClickCount > 0 || countClickPosition < countClickLength) && recordCountInClickEnabled.load() && outputs[0] && outputs[1]) {
            int nextClick = 0;
            while (nextClick < preClickCount && preClickOffsets[static_cast<std::size_t>(nextClick)] < base) ++nextClick;
            for (int frame = 0; frame < count; ++frame) {
                if (nextClick < preClickCount && base + frame == preClickOffsets[static_cast<std::size_t>(nextClick)]) {
                    countClickPosition = 0; countClickAccent = preClickAccents[static_cast<std::size_t>(nextClick++)];
                }
                if (countClickPosition < countClickLength) {
                    const auto value = (countClickAccent ? countClickStrong : countClickWeak)[static_cast<std::size_t>(countClickPosition++)];
                    outputs[0][frame] += value; outputs[1][frame] += value;
                }
            }
        } else if (!hostPreRollActive) countClickPosition = countClickLength;
        for (int out = 0; out + 1 < outputPairs * 2; out += 2) {
            if (!outputs[static_cast<std::size_t>(out)] || !outputs[static_cast<std::size_t>(out + 1)]) continue;
            auto& delay = current->sampleDelays[static_cast<std::size_t>(out / 2)];
            for (int frame = 0; frame < count; ++frame) delay.step(outputs[static_cast<std::size_t>(out)][frame], outputs[static_cast<std::size_t>(out + 1)][frame]);
        }
        for (int i = 0; i < used; ++i) {
            const auto& e = events[static_cast<std::size_t>(i)];
            if (!e.midiAlreadyRouted && e.channel >= 0 && e.channel < rowCount && e.kind != EventKind::slide && (!(e.noteId & liveFlag) || e.forceRelease)) {
                if (e.kind == EventKind::noteOff && !e.forceRelease && outputPitchIsHeld(e.channel, e.color, e.pitch)) continue;
                childMidi[static_cast<std::size_t>(e.channel)].addEvent(midiEvent(e), e.sampleOffset);
            }
        }
        const bool anySolo = std::any_of(snapshot.channels.begin(), snapshot.channels.end(), [](const auto& c) { return c.solo; });
        for (int row = 0; row < rowCount; ++row) {
            auto& instance = current->instruments[static_cast<std::size_t>(row)]; if (!instance) continue;
            const auto& channel = snapshot.channels[static_cast<std::size_t>(row)];
            hostScratch.clear();
            std::array<float*, 16> childPointers{};
            const int childChannels = std::clamp(std::max(instance->getTotalNumInputChannels(), instance->getTotalNumOutputChannels()), 1, 16);
            for (int c = 0; c < childChannels; ++c) childPointers[static_cast<std::size_t>(c)] = hostScratch.getWritePointer(c);
            juce::AudioBuffer<float> view(childPointers.data(), childChannels, count);
            instance->setNonRealtime(isNonRealtime());
            instance->processBlock(view, childMidi[static_cast<std::size_t>(row)]);
            if (channel.destination != Destination::hosted || channel.muted || (anySolo && !channel.solo) || actualOutputs < 2) continue;
            int pair = std::clamp(channel.outputPair, 0, outputPairs - 1);
            if (!outputs[static_cast<std::size_t>(pair * 2)] || !outputs[static_cast<std::size_t>(pair * 2 + 1)]) pair = 0;
            auto* l = outputs[static_cast<std::size_t>(pair * 2)]; auto* r = outputs[static_cast<std::size_t>(pair * 2 + 1)];
            auto& delay = current->childDelays[static_cast<std::size_t>(row)];
            const float gainL = channel.gain * (channel.pan > 0 ? 1.0f - channel.pan : 1.0f);
            const float gainR = channel.gain * (channel.pan < 0 ? 1.0f + channel.pan : 1.0f);
            for (int frame = 0; frame < count; ++frame) {
                float sl = view.getSample(0, frame), sr = view.getSample(std::min(1, childChannels - 1), frame); delay.step(sl, sr);
                l[frame] += sl * gainL; r[frame] += sr * gainR;
            }
        }
#endif
        if (playing && patternClockOffsetActive) patternClockBeat += static_cast<double>(count) / framesPerBeat;
    }
#if !PRISM_MIDI_FX
    midi.clear();
#endif
    if (!useHost && playing) localBeat += static_cast<double>(frames) * bpm / (60.0 * currentSampleRate);
    const double displayBeat = patternClockOffsetActive ? scoreLoopStart + std::max(0.0, patternClockBeat) : scoreBeat;
    const double loopPhase = scoreLoopStart + wrap(displayBeat - scoreLoopStart, scoreLoopEnd - scoreLoopStart);
    const double phase = wrap(loopPhase, patternLength);
    playheadBeat.store(phase < 0.0 ? phase + snapshot.patternLength : phase);
}

bool PrismProcessor::loadSample(int channel, const juce::File& file) {
    if (channel < 0 || channel >= maxChannels) return false;
    std::unique_ptr<juce::AudioFormatReader> reader(audioFormats.createReaderFor(file));
    if (!reader || reader->lengthInSamples <= 0 || reader->lengthInSamples > 12000000) { setStatus("Cannot load sample (unsupported file or over 12 million frames)."); return false; }
    const int frames = static_cast<int>(reader->lengthInSamples); juce::AudioBuffer<float> buffer(2, frames);
    if (!reader->read(&buffer, 0, frames, 0, true, true)) { setStatus("Sample read failed."); return false; }
    auto sample = std::make_shared<SampleData>(); sample->sampleRate = reader->sampleRate; sample->rootKey = 60; sample->sourcePath = file.getFullPathName().toStdString();
    sample->left.assign(buffer.getReadPointer(0), buffer.getReadPointer(0) + frames); sample->right.assign(buffer.getReadPointer(1), buffer.getReadPointer(1) + frames);
    juce::String rootDetail = "No reliable tonal root detected; conventional MIDI 60 mapping retained.";
    const auto embeddedRoot = reader->metadataValues.getValue("MidiUnityNote", {}).trim();
    const bool hasEmbeddedRoot = embeddedRoot.isNotEmpty() && embeddedRoot.containsOnly("0123456789")
        && embeddedRoot.length() <= 3 && embeddedRoot.getIntValue() <= 127;
    if (hasEmbeddedRoot) {
        sample->rootKey = embeddedRoot.getIntValue();
        rootDetail = "Embedded sample root preserved.";
    } else {
        // This runs during file loading on the message thread, never in render.
        // Analysis is bounded and uses a private copy; source PCM stays unchanged.
        const auto detected = prism::sample::analyzeRoot(sample->left, sample->right, sample->sampleRate);
        if (detected.hasSuggestedRoot()) {
            sample->rootKey = detected.midiNote;
            rootDetail = "Detected stable-body root (" + juce::String(detected.frequencyHz, 1) + " Hz).";
        }
    }

    pluginLoadGenerations[static_cast<std::size_t>(channel)].fetch_add(1, std::memory_order_relaxed);
    edit([&](Document& d) { if (channel < static_cast<int>(d.channels.size())) { auto& c = d.channels[static_cast<std::size_t>(channel)]; c.sample = sample; c.destination = Destination::sample; c.cutItself = file.getFileNameWithoutExtension().containsIgnoreCase("808"); c.name = file.getFileNameWithoutExtension().toStdString(); c.pluginState.clear(); instruments[static_cast<std::size_t>(channel)].reset(); } });
    setStatus("Loaded " + file.getFileName() + " - root "
        + juce::MidiMessage::getMidiNoteName(sample->rootKey, true, true, 5) + " (FL) / "
        + juce::MidiMessage::getMidiNoteName(sample->rootKey, true, true, 3) + " (Logic), MIDI "
        + juce::String(sample->rootKey) + ". " + rootDetail + " Use Sample root... to override."); return true;
}
bool PrismProcessor::loadPlugin(int channel, const juce::File& file) {
    return loadPluginFile(channel, file, PluginLoadMode::fresh);
}
bool PrismProcessor::loadPluginFile(int channel, const juce::File& file, PluginLoadMode mode) {
    if (channel < 0 || channel >= static_cast<int>(getDocument().channels.size())) return false;
    juce::OwnedArray<juce::PluginDescription> types;
    for (int f = 0; f < formatManager.getNumFormats(); ++f) formatManager.getFormat(f)->findAllTypesForFile(types, file.getFullPathName());
    if (types.isEmpty()) { setStatus("No compatible instrument found in this AU/VST3 bundle."); return false; }
    for (const auto* type : types) if (type->isInstrument) return loadPluginDescriptionInternal(channel, *type, mode);
    setStatus("This bundle contains an effect, not an instrument.");
    return false;
}
bool PrismProcessor::configureHostedInstance(juce::AudioPluginInstance& instance, const std::vector<std::uint8_t>* restoreState, juce::String& detail) {
    detail.clear();
    // Saved state can alter a child's buses. Apply it before the final bus
    // decision, then explicitly select an enabled mono/stereo main output.
    instance.disableNonMainBuses();
    if (restoreState && !restoreState->empty())
        instance.setStateInformation(restoreState->data(), static_cast<int>(restoreState->size()));
    instance.disableNonMainBuses();
    auto* mainOutput = instance.getBus(false, 0);
    if (!mainOutput) { detail = "Instrument has no main output bus. Choose an instrument with an audio output."; return false; }
    bool negotiated = instance.setChannelLayoutOfBus(false, 0, juce::AudioChannelSet::stereo());
    if (!negotiated) negotiated = instance.setChannelLayoutOfBus(false, 0, juce::AudioChannelSet::mono());
    mainOutput = instance.getBus(false, 0);
    if (!negotiated || !mainOutput || !mainOutput->isEnabled() || mainOutput->getNumberOfChannels() == 0) {
        detail = "Instrument has no enabled mono or stereo main output. Choose an instrument with an audio output.";
        return false;
    }
    if (instance.getTotalNumOutputChannels() == 0) {
        detail = "Instrument has zero audio outputs after bus negotiation. Choose an instrument with an audio output.";
        return false;
    }
    if (instance.getTotalNumOutputChannels() > 16 || instance.getTotalNumInputChannels() > 16) {
        detail = "Instrument has unsupported bus layout (>16 child channels).";
        return false;
    }
    const double sampleRate = std::max(1.0, currentSampleRate);
    const int blockSize = std::max(1, preparedFrames);
    instance.setPlayHead(&childPlayhead);
    instance.setRateAndBufferSizeDetails(sampleRate, blockSize);
    instance.prepareToPlay(sampleRate, blockSize);
    if (instance.isSuspended()) detail = " The instrument reports that it is suspended; it was not resumed automatically.";
    return true;
}
bool PrismProcessor::commitHostedInstance(int channel, Id expectedId, std::uint64_t expectedLoadGeneration,
                                          const juce::PluginDescription& desc, std::shared_ptr<juce::AudioPluginInstance> instance,
                                          PluginLoadMode mode) {
    bool committed = false;
    edit([&](Document& d) {
        if (channel < 0 || channel >= static_cast<int>(d.channels.size())
            || d.channels[static_cast<std::size_t>(channel)].id != expectedId
            || pluginLoadGenerations[static_cast<std::size_t>(channel)].load(std::memory_order_relaxed) != expectedLoadGeneration) return;
        auto& c = d.channels[static_cast<std::size_t>(channel)];
        c.name = desc.name.toStdString(); c.destination = Destination::hosted; c.pluginIdentifier = desc.fileOrIdentifier.toStdString();
        if (auto xml = desc.createXml()) c.pluginDescription = xml->toString().toStdString();
        if (mode == PluginLoadMode::fresh) c.pluginState.clear();
        instruments[static_cast<std::size_t>(channel)] = std::move(instance);
        committed = true;
    });
    return committed;
}
bool PrismProcessor::requestPlugin(int channel, const juce::PluginDescription& desc, PluginLoadMode mode) {
    const auto initial = getDocument();
    if (channel < 0 || channel >= static_cast<int>(initial.channels.size())) return false;
    const auto& requestedChannel = initial.channels[static_cast<std::size_t>(channel)];
    const Id expectedId = requestedChannel.id;
    const std::uint64_t expectedLoadGeneration = pluginLoadGenerations[static_cast<std::size_t>(channel)].fetch_add(1, std::memory_order_relaxed) + 1;
    const bool restoreSamePlugin = mode == PluginLoadMode::projectRestore
        && requestedChannel.pluginIdentifier == desc.fileOrIdentifier.toStdString();
    const bool skippedMismatchedState = mode == PluginLoadMode::projectRestore && !requestedChannel.pluginState.empty() && !restoreSamePlugin;
    std::vector<std::uint8_t> restoreState = restoreSamePlugin ? requestedChannel.pluginState : std::vector<std::uint8_t>{};
    std::weak_ptr<int> alive = lifetime;
    setStatus("Loading " + desc.name + "...");
    formatManager.createPluginInstanceAsync(desc, currentSampleRate, std::max(1, preparedFrames), [this, alive, channel, expectedId, expectedLoadGeneration, desc, mode, skippedMismatchedState, restoreState = std::move(restoreState)](std::unique_ptr<juce::AudioPluginInstance> instance, const juce::String& error) {
        if (alive.expired()) return;
        const auto stillRequested = [this, channel, expectedId, expectedLoadGeneration] {
            if (channel < 0 || channel >= maxChannels
                || pluginLoadGenerations[static_cast<std::size_t>(channel)].load(std::memory_order_relaxed) != expectedLoadGeneration) return false;
            const auto current = getDocument();
            return channel < static_cast<int>(current.channels.size()) && current.channels[static_cast<std::size_t>(channel)].id == expectedId;
        };
        if (!stillRequested()) return;
        if (!instance) { setStatus("Plugin load failed: " + error); return; }
        juce::String detail;
        const auto* state = mode == PluginLoadMode::projectRestore && !restoreState.empty() ? &restoreState : nullptr;
        if (!configureHostedInstance(*instance, state, detail)) { if (stillRequested()) setStatus(detail); return; }
        std::shared_ptr<juce::AudioPluginInstance> shared(std::move(instance));
        if (!commitHostedInstance(channel, expectedId, expectedLoadGeneration, desc, std::move(shared), mode)) return;
        juce::String loaded = "Loaded " + desc.name + " - ordinary MIDI; native sampler slide notes are unsupported here.";
        if (skippedMismatchedState) loaded += " Saved state was skipped because it belongs to a different plug-in.";
        loaded += detail;
        if (getActiveEditor()) openInstrumentEditor(channel);
        // Keep a state-restore/suspension warning observable rather than letting
        // the optional editor-open status overwrite it.
        setStatus(loaded);
    });
    return true;
}
void PrismProcessor::openInstrumentEditor(int channel) {
    std::shared_ptr<juce::AudioPluginInstance> owner;
    { std::lock_guard lock(documentMutex); if (channel >= 0 && channel < maxChannels) owner = instruments[static_cast<std::size_t>(channel)]; }
    if (!owner) { setStatus("No hosted instrument is loaded in this channel."); return; }
    auto* parent = getActiveEditor();
    if (!parent) { setStatus("Instrument is loaded. Open PrismRoll, then choose Show plugin window."); return; }
    for (const auto& window : instrumentWindows)
        if (auto* hosted = dynamic_cast<InstrumentWindow*>(window.get()); hosted && hosted->hostedInstance() == owner.get()) {
            setStatus(hosted->reopen(*parent) ? "Opened plugin window inside PrismRoll: " + owner->getName()
                : owner->getName() + " could not create its native editor. No generic editor was substituted.");
            return;
        }
    if (auto* active = owner->getActiveEditor()) {
        auto* top = active->getTopLevelComponent();
        top->setVisible(true); top->toFront(true);
        setStatus("Opened existing " + owner->getName() + " editor.");
        return;
    }
    auto window = std::make_unique<InstrumentWindow>(owner);
    if (!window->reopen(*parent)) { setStatus(owner->getName() + " has no available native plugin editor."); return; }
    instrumentWindows.push_back(std::move(window));
    setStatus("Opened plugin window inside PrismRoll: " + owner->getName());
}
void PrismProcessor::closeInstrumentEditors() { instrumentWindows.clear(); }
bool PrismProcessor::loadPluginDescription(int channel, const juce::PluginDescription& description) {
    return loadPluginDescriptionInternal(channel, description, PluginLoadMode::fresh);
}
bool PrismProcessor::loadPluginDescriptionInternal(int channel, const juce::PluginDescription& description, PluginLoadMode mode) {
#if PRISM_MIDI_FX
    juce::ignoreUnused(channel, description, mode);
    setStatus("MIDI FX: load the receiving instrument in Logic's Instrument slot. Use the PrismRoll instrument AU for internal hosting.");
    return false;
#else
    if (!description.isInstrument || description.manufacturerName == "PrismRoll Project"
        || description.fileOrIdentifier.startsWith("AudioUnit:Synths/aumu,Prrl,Prsm")) {
        setStatus("Choose an instrument other than PrismRoll itself.");
        return false;
    }
    return requestPlugin(channel, description, mode);
#endif
}
#if !JUCE_MAC
std::vector<juce::PluginDescription> PrismProcessor::getInstalledAUInstruments() const { return {}; }
#endif
void PrismProcessor::addChannel() {
    edit([](Document& d) {
        if (d.channels.size() >= static_cast<std::size_t>(maxChannels)) return;
        Channel c; c.id = d.nextId++; c.name = "Sampler " + std::to_string(d.channels.size() + 1);
        if (!d.channels.empty()) c.sample = d.channels[0].sample;
        d.channels.push_back(c); for (auto& pattern : d.patterns) pattern.sequences.push_back(Sequence{c.id, {}});
    });
}
bool PrismProcessor::removeChannel(int channel) {
    const auto before = getDocument();
    if (channel < 0 || channel >= static_cast<int>(before.channels.size())) return false;
    const Id removedId = before.channels[static_cast<std::size_t>(channel)].id;
    for (auto& generation : pluginLoadGenerations) generation.fetch_add(1, std::memory_order_relaxed);
    edit([&](Document& d) {
        std::erase_if(d.channels, [removedId](const auto& c) { return c.id == removedId; });
        for (auto& pattern : d.patterns) std::erase_if(pattern.sequences, [removedId](const auto& seq) { return seq.channelId == removedId; });
        for (int row = channel; row + 1 < maxChannels; ++row) instruments[static_cast<std::size_t>(row)] = instruments[static_cast<std::size_t>(row + 1)];
        instruments.back().reset();
        const int active = activeChannel.load();
        activeChannel.store(std::clamp(active > channel ? active - 1 : active, 0, std::max(0, static_cast<int>(d.channels.size()) - 1)));
    });
    // UI-thread pruning detaches only removed/replaced editors; undo retains
    // the child's runtime owner so restoring a row preserves its actual sound.
    timerCallback();
    setStatus("Deleted channel and its notes. Undo restores the channel and instrument.");
    return true;
}
void PrismProcessor::loadDemo() {
    edit([](Document& d) {
        const auto session = d.sessionId;
        d = makeDemoDocument();
        d.sessionId = session;
    });
    activeChannel.store(0);
    setStatus("Loaded optional slide demo - Bass slide, Chords and Accent are sample channels. Undo restores your pattern.");
}

void PrismProcessor::getStateInformation(juce::MemoryBlock& destination) {
    std::lock_guard lock(documentMutex);
    auto* root = new juce::DynamicObject;
    root->setProperty("schema", 1); root->setProperty("session", juce::String(document.sessionId)); root->setProperty("nextId", static_cast<juce::int64>(document.nextId));
    root->setProperty("activePattern", static_cast<juce::int64>(document.activePattern)); root->setProperty("activeChannel", activeChannel.load()); root->setProperty("localBpm", localBpm.load()); root->setProperty("followHost", followHost.load());
    root->setProperty("midiInputChannel", midiInputChannel.load()); root->setProperty("inputMonitoring", inputMonitoring.load()); root->setProperty("recordCountInBars", recordCountInBars.load());
    root->setProperty("recordCountInClickEnabled", recordCountInClickEnabled.load());
    root->setProperty("countInFollowsHost", countInFollowsHost.load());
    juce::Array<juce::var> channelArray;
    for (std::size_t index = 0; index < document.channels.size(); ++index) {
        auto& c = document.channels[index]; auto* o = new juce::DynamicObject;
        o->setProperty("id", static_cast<juce::int64>(c.id)); o->setProperty("name", juce::String(c.name)); o->setProperty("argb", static_cast<juce::int64>(c.argb));
        o->setProperty("destination", static_cast<int>(c.destination)); o->setProperty("mute", c.muted); o->setProperty("solo", c.solo); o->setProperty("gain", c.gain); o->setProperty("pan", c.pan); o->setProperty("outputPair", c.outputPair); o->setProperty("sampleMode", static_cast<int>(c.sampleMode)); o->setProperty("portamentoSeconds", c.portamentoSeconds); o->setProperty("cutItself", c.cutItself);
        o->setProperty("transposeSemitones", c.transposeSemitones); o->setProperty("scaleMapping", static_cast<int>(c.scaleMapping)); o->setProperty("scaleRoot", c.scaleRoot);
        if (c.sample) { o->setProperty("samplePath", juce::String(c.sample->sourcePath)); o->setProperty("sample", encodeSample(*c.sample)); o->setProperty("sampleIsPreviewTone", c.sample->isPreviewTone); }
        o->setProperty("plugin", juce::String(c.pluginIdentifier));
        o->setProperty("pluginDescription", juce::String(c.pluginDescription));
        if (instruments[index]) { juce::MemoryBlock state; instruments[index]->getStateInformation(state); o->setProperty("pluginState", state.toBase64Encoding()); }
        else if (!c.pluginState.empty()) o->setProperty("pluginState", juce::MemoryBlock(c.pluginState.data(), c.pluginState.size()).toBase64Encoding());
        channelArray.add(juce::var(o));
    }
    root->setProperty("channels", channelArray);
    juce::Array<juce::var> patterns;
    for (const auto& p : document.patterns) {
        auto* o = new juce::DynamicObject; o->setProperty("id", static_cast<juce::int64>(p.id)); o->setProperty("name", juce::String(p.name)); o->setProperty("length", p.length);
        juce::Array<juce::var> sequences;
        for (const auto& seq : p.sequences) { auto* q = new juce::DynamicObject; q->setProperty("channelId", static_cast<juce::int64>(seq.channelId)); juce::Array<juce::var> notes; for (const auto& n : seq.notes) notes.add(noteToVar(n)); q->setProperty("notes", notes); sequences.add(juce::var(q)); }
        o->setProperty("sequences", sequences); patterns.add(juce::var(o));
    }
    root->setProperty("loopMode", loopMode.load()); root->setProperty("loopStart", loopStart.load()); root->setProperty("loopEnd", loopEnd.load());
    root->setProperty("patterns", patterns); auto text = juce::JSON::toString(juce::var(root), true); destination.replaceAll(text.toRawUTF8(), static_cast<std::size_t>(text.getNumBytesAsUTF8()));
}
void PrismProcessor::setStateInformation(const void* data, int size) {
    if (!data || size <= 0 || size > 256 * 1024 * 1024) return;
    auto root = juce::JSON::parse(juce::String::fromUTF8(static_cast<const char*>(data), size));
    if (!root.isObject() || static_cast<int>(root["schema"]) != 1) { setStatus("Unsupported or damaged project state."); return; }
    Document restored; restored.sessionId = root["session"].toString().toStdString(); restored.nextId = static_cast<Id>(static_cast<juce::int64>(root["nextId"])); restored.activePattern = static_cast<Id>(static_cast<juce::int64>(root["activePattern"]));
    if (auto* channels = root["channels"].getArray()) for (const auto& value : *channels) {
        if (restored.channels.size() >= static_cast<std::size_t>(maxChannels)) break;
        Channel c; c.id = static_cast<Id>(static_cast<juce::int64>(value["id"])); c.name = value["name"].toString().toStdString(); c.argb = static_cast<std::uint32_t>(static_cast<juce::int64>(value["argb"]));
        c.destination = static_cast<Destination>(std::clamp(static_cast<int>(value["destination"]), 0, 2)); c.muted = value["mute"]; c.solo = value["solo"]; c.gain = value["gain"]; c.pan = value["pan"]; c.outputPair = value["outputPair"]; c.sampleMode = static_cast<SampleMode>(std::clamp(static_cast<int>(value["sampleMode"]), 0, 1)); c.portamentoSeconds = value.hasProperty("portamentoSeconds") ? std::clamp(static_cast<double>(value["portamentoSeconds"]), 0.001, 2.0) : 0.1;
        c.cutItself = value.hasProperty("cutItself") ? static_cast<bool>(value["cutItself"]) : false;
        c.transposeSemitones = value.hasProperty("transposeSemitones") ? std::clamp(static_cast<int>(value["transposeSemitones"]), -24, 24) : 0;
        c.scaleMapping = static_cast<ScaleMapping>(value.hasProperty("scaleMapping") ? std::clamp(static_cast<int>(value["scaleMapping"]), 0, 2) : 0);
        c.scaleRoot = value.hasProperty("scaleRoot") ? std::clamp(static_cast<int>(value["scaleRoot"]), 0, 11) : 0;
        c.sample = decodeSample(value["sample"].toString(), value["samplePath"].toString(), static_cast<bool>(value["sampleIsPreviewTone"])); c.pluginIdentifier = value["plugin"].toString().toStdString();
        c.pluginDescription = value["pluginDescription"].toString().toStdString();
        juce::MemoryBlock state; state.fromBase64Encoding(value["pluginState"].toString()); const auto* begin = static_cast<const std::uint8_t*>(state.getData()); if (state.getSize()) c.pluginState.assign(begin, begin + state.getSize());
        restored.channels.push_back(std::move(c));
    }
    if (auto* patterns = root["patterns"].getArray()) for (const auto& value : *patterns) {
        Pattern p; p.id = static_cast<Id>(static_cast<juce::int64>(value["id"])); p.name = value["name"].toString().toStdString(); p.length = value["length"];
        if (auto* sequences = value["sequences"].getArray()) for (const auto& entry : *sequences) { Sequence seq; seq.channelId = static_cast<Id>(static_cast<juce::int64>(entry["channelId"])); if (auto* notes = entry["notes"].getArray()) for (const auto& note : *notes) { if (seq.notes.size() >= 32768) break; seq.notes.push_back(varToNote(note)); } p.sequences.push_back(std::move(seq)); }
        restored.patterns.push_back(std::move(p)); if (restored.patterns.size() >= 128) break;
    }
    normalize(restored);
    recorder.setArmed(false);
    for (auto& generation : pluginLoadGenerations) generation.fetch_add(1, std::memory_order_relaxed);
    { std::lock_guard lock(documentMutex); document = std::move(restored); stagedRecordingNotes.clear(); undoHistory.clear(); redoHistory.clear(); instruments.fill({}); publishLocked(); }
    activeChannel.store(std::clamp(static_cast<int>(root["activeChannel"]), 0, std::max(0, static_cast<int>(document.channels.size()) - 1))); localBpm.store(std::clamp(static_cast<double>(root["localBpm"]), 20.0, 400.0)); followHost.store(static_cast<bool>(root["followHost"])); panicRequested.store(true);
    midiInputChannel.store(root.hasProperty("midiInputChannel") ? std::clamp(static_cast<int>(root["midiInputChannel"]), 0, 16) : 1);
    inputMonitoring.store(root.hasProperty("inputMonitoring") ? static_cast<bool>(root["inputMonitoring"]) : true);
    recordCountInBars.store(root.hasProperty("recordCountInBars") ? std::clamp(static_cast<int>(root["recordCountInBars"]), 0, 4) : 0);
    recordCountInClickEnabled.store(root.hasProperty("recordCountInClickEnabled") ? static_cast<bool>(root["recordCountInClickEnabled"]) : true);
    countInFollowsHost.store(root.hasProperty("countInFollowsHost") ? static_cast<bool>(root["countInFollowsHost"]) : true);
    loopMode.store(root.hasProperty("loopMode") ? std::clamp(static_cast<int>(root["loopMode"]), 0, 2) : 0);
    setLoopRange(root.hasProperty("loopStart") ? static_cast<double>(root["loopStart"]) : 0.0, root.hasProperty("loopEnd") ? static_cast<double>(root["loopEnd"]) : 8.0);
    std::weak_ptr<int> alive = lifetime;
    juce::MessageManager::callAsync([this, alive] { if (alive.expired()) return; const auto d = getDocument();
        for (int i = 0; i < static_cast<int>(d.channels.size()); ++i) { const auto& c = d.channels[static_cast<std::size_t>(i)];
            if (c.destination != Destination::hosted || c.pluginIdentifier.empty()) continue;
            juce::PluginDescription desc;
            auto xml = juce::XmlDocument::parse(juce::String(c.pluginDescription));
            if (xml && desc.loadFromXml(*xml)) loadPluginDescriptionInternal(i, desc, PluginLoadMode::projectRestore);
            else if (juce::String(c.pluginIdentifier).startsWith("AudioUnit:")) { desc.fileOrIdentifier = c.pluginIdentifier; desc.pluginFormatName = "AudioUnit"; requestPlugin(i, desc, PluginLoadMode::projectRestore); }
            else loadPluginFile(i, juce::File(c.pluginIdentifier), PluginLoadMode::projectRestore);
        }
    });
}

bool PrismProcessor::exportMidi(const juce::File& file, bool allChannels, int chosen, int repeats, bool includeTempo, const std::vector<int>* selectedRows) {
    const auto d = getDocument(); const auto* pattern = activePattern(d); if (!pattern) return false;
    if (chosen < 0) chosen = activeChannel.load(); repeats = std::clamp(repeats, 1, 256);
    juce::MidiFile result; result.setTicksPerQuarterNote(9600); juce::MidiMessageSequence conductor;
    if (includeTempo) {
        auto tempo = juce::MidiMessage::tempoMetaEvent(static_cast<int>(60000000.0 / actualBpm.load())); tempo.setTimeStamp(0); conductor.addEvent(tempo);
        auto meter = juce::MidiMessage::timeSignatureMetaEvent(4, 4); meter.setTimeStamp(0); conductor.addEvent(meter); result.addTrack(conductor);
    }
    bool lossy = false;
    for (int row = 0; row < static_cast<int>(d.channels.size()); ++row) {
        if (selectedRows && std::find(selectedRows->begin(), selectedRows->end(), row) == selectedRows->end()) continue;
        if (!allChannels && row != chosen) continue;
        const auto* seq = sequence(d, d.channels[static_cast<std::size_t>(row)].id); if (!seq) continue;
        juce::MidiMessageSequence track; auto name = juce::MidiMessage::textMetaEvent(3, d.channels[static_cast<std::size_t>(row)].name); track.addEvent(name);
        for (int repeat = 0; repeat < repeats; ++repeat) for (const auto& note : seq->notes) {
            if (note.muted) continue;
            const int pitch = channelPitch(d.channels[static_cast<std::size_t>(row)], note.pitch);
            if (pitch < 0) continue;
            if (note.slide) { lossy = true; continue; }
            if (note.portamento || note.finePitch != 0 || note.pan != 0 || note.modX != 0.5f || note.modY != 0) lossy = true;
            auto on = juce::MidiMessage::noteOn(std::clamp(note.color + 1, 1, 16), pitch, note.velocity); on.setTimeStamp((repeat * pattern->length + note.start) * ticksPerQuarter); track.addEvent(on);
            auto off = juce::MidiMessage::noteOff(std::clamp(note.color + 1, 1, 16), pitch, note.releaseVelocity); off.setTimeStamp((repeat * pattern->length + note.start + note.length) * ticksPerQuarter); track.addEvent(off);
        }
        track.updateMatchedPairs(); result.addTrack(track);
    }
    juce::TemporaryFile temporary(file);
    std::unique_ptr<juce::FileOutputStream> out(temporary.getFile().createOutputStream());
    if (!out || !result.writeTo(*out, result.getNumTracks() == 1 ? 0 : 1)) { setStatus("MIDI export failed."); return false; }
    out->flush();
    out.reset();
    if (!temporary.overwriteTargetFileWithTemporary()) { setStatus("Cannot replace MIDI export file."); return false; }
    setStatus(lossy ? "Exported MIDI: native slides/expression omitted; use audio stems to preserve sampler slides." : "Exported sounding-pitch MIDI (channel transpose/mapping baked once); instruments and presets are not included. Destination pitch settings should be zero/off."); return true;
}
juce::File PrismProcessor::createMidiDragFile(int channel, bool allChannels) {
    if (channel < 0) channel = activeChannel.load();
    const auto d = getDocument(); const auto* pattern = activePattern(d);
    if (!pattern || channel < 0 || channel >= static_cast<int>(d.channels.size())) return {};
    bool hasNotes = false;
    for (std::size_t row = 0; row < d.channels.size(); ++row) if (allChannels || static_cast<int>(row) == channel)
        if (const auto* seq = sequence(d, d.channels[row].id)) for (const auto& note : seq->notes) if (!note.slide && !note.muted && channelPitch(d.channels[row], note.pitch) >= 0) hasNotes = true;
    if (!hasNotes) { setStatus("No ordinary notes to drag. Native sampler slides require audio export."); return {}; }
    const auto directory = juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("PrismRoll-MIDI-Drag");
    if (!directory.createDirectory()) { setStatus("Cannot prepare MIDI drag cache."); return {}; }
    for (const auto& old : directory.findChildFiles(juce::File::findFiles, false, "prismroll-*.mid"))
        if (old.getLastModificationTime() < juce::Time::getCurrentTime() - juce::RelativeTime::days(1)) old.deleteFile();
    const auto file = directory.getChildFile("prismroll-" + juce::Uuid().toString() + ".mid");
    if (!exportMidi(file, allChannels, channel, 1, false)) return {};
    // Retain through asynchronous host imports; old cache files expire on a
    // later drag, not immediately when the OS drag completion callback fires.
    return file;
}
juce::File PrismProcessor::createMidiDragFileForChannels(const std::vector<int>& channels) {
    const auto d = getDocument();
    std::vector<int> chosen;
    for (int row : channels) if (row >= 0 && row < static_cast<int>(d.channels.size())
        && std::find(chosen.begin(), chosen.end(), row) == chosen.end()) {
        if (const auto* seq = sequence(d, d.channels[static_cast<std::size_t>(row)].id))
            if (std::any_of(seq->notes.begin(), seq->notes.end(), [&d, row](const auto& n) { return !n.slide && !n.muted && channelPitch(d.channels[static_cast<std::size_t>(row)], n.pitch) >= 0; })) chosen.push_back(row);
    }
    if (chosen.empty()) { setStatus("No ordinary notes in the selected Rack channels."); return {}; }
    const auto directory = juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("PrismRoll-MIDI-Drag");
    if (!directory.createDirectory()) return {};
    const auto file = directory.getChildFile("prismroll-" + juce::Uuid().toString() + ".mid");
    return exportMidi(file, true, 0, 1, false, &chosen) ? file : juce::File{};
}
juce::File PrismProcessor::createSampleDragFile(int channel) {
    if (channel < 0) channel = activeChannel.load();
    const auto d = getDocument();
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return {};
    const auto& c = d.channels[static_cast<std::size_t>(channel)];
    if (c.destination != Destination::sample || !c.sample) { setStatus("Select an internal sample channel to drag its audio file."); return {}; }
    const juce::File source(juce::String::fromUTF8(c.sample->sourcePath.c_str()));
    if (source.existsAsFile()) { setStatus("Drag this sample into Logic Quick Sampler: Original preserves source settings; Optimized analyzes it."); return source; }
    const auto frames = std::max(c.sample->left.size(), c.sample->right.size());
    if (!frames) return {};
    // Logic may retain the sample URL rather than copy it until project save.
    const auto directory = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory).getChildFile("PrismRoll/Sample Transfers");
    if (!directory.createDirectory()) return {};
    const auto file = directory.getChildFile(juce::File::createLegalFileName(juce::String::fromUTF8(c.name.c_str())) + "-" + juce::Uuid().toString() + ".wav");
    std::unique_ptr<juce::FileOutputStream> stream(file.createOutputStream());
    if (!stream) return {};
    juce::WavAudioFormat wav;
    std::unique_ptr<juce::AudioFormatWriter> writer(wav.createWriterFor(stream.release(), c.sample->sampleRate, 2, 24, {}, 0));
    if (!writer) return {};
    juce::AudioBuffer<float> buffer(2, 4096);
    for (std::size_t base = 0; base < frames; base += 4096) {
        const int count = static_cast<int>(std::min<std::size_t>(4096, frames - base));
        for (int ch = 0; ch < 2; ++ch) {
            const auto& samples = ch == 0 || c.sample->right.empty() ? c.sample->left : c.sample->right;
            const auto& data = samples.empty() ? c.sample->right : samples;
            for (int i = 0; i < count; ++i) buffer.setSample(ch, i, base + static_cast<std::size_t>(i) < data.size() ? data[base + static_cast<std::size_t>(i)] : 0.0f);
        }
        if (!writer->writeFromAudioSampleBuffer(buffer, 0, count)) { writer.reset(); file.deleteFile(); return {}; }
    }
    writer.reset(); setStatus("Prepared source sample WAV for Quick Sampler. MIDI is a separate drag onto that track."); return file;
}
juce::File PrismProcessor::createChannelTransferBundle(int channel) {
    if (channel < 0) channel = activeChannel.load();
    Document d; std::shared_ptr<juce::AudioPluginInstance> child;
    { std::lock_guard lock(documentMutex); d = document; if (channel >= 0 && channel < maxChannels) child = instruments[static_cast<std::size_t>(channel)]; }
    if (channel < 0 || channel >= static_cast<int>(d.channels.size())) return {};
    juce::MemoryBlock state;
    juce::PluginDescription description;
#if JUCE_MAC
    transfer::NativeAUPresetResult nativeCapture;
#endif
    if (isRecording()) { setStatus("Stop recording before capturing a complete instrument transfer."); return {}; }
    if (child) {
        child->fillInPluginDescription(description);
#if JUCE_MAC
        if (description.pluginFormatName == "AudioUnit") {
            transfer::NativeAUPresetCaptureOptions options;
            options.userInitiated = true;
            options.userPresetName = juce::String::fromUTF8(d.channels[static_cast<std::size_t>(channel)].name.c_str()) + " - PrismRoll transfer";
            nativeCapture = transfer::captureNativeAUPreset(*child, description, options);
            if (!nativeCapture.succeeded() || !nativeCapture.canBeSavedAsStandaloneCustomPreset) {
                setStatus("Cannot capture this AU's matching native preset: " + nativeCapture.message); return {};
            }
            state = nativeCapture.nativePlistBytes;
        } else
#endif
        child->getStateInformation(state);
    }
    const auto audio = d.channels[static_cast<std::size_t>(channel)].destination == Destination::sample ? createSampleDragFile(channel) : juce::File{};
    const auto directory = juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory).getChildFile("PrismRoll/Channel Transfers");
    const auto result = transfer::writeChannelTransferBundle(d, channel, state, directory, child ? &description : nullptr, {}, audio);
    if (!result.ok) { setStatus("Channel transfer preparation failed: " + result.error); return {}; }
#if JUCE_MAC
    if (child && description.pluginFormatName == "AudioUnit") {
        if (!result.auPresetFile.existsAsFile()) { setStatus("Native AU capture succeeded but preset validation failed; no receiver transfer is ready."); return {}; }
        auto* evidence = new juce::DynamicObject();
        juce::var root(evidence);
        evidence->setProperty("format", "prismroll-live-native-au-capture");
        evidence->setProperty("schemaVersion", 1);
        evidence->setProperty("typeUInt32", static_cast<juce::int64>(nativeCapture.identity.type));
        evidence->setProperty("subtypeUInt32", static_cast<juce::int64>(nativeCapture.identity.subtype));
        evidence->setProperty("manufacturerUInt32", static_cast<juce::int64>(nativeCapture.identity.manufacturer));
        evidence->setProperty("nativeClassInfoAsset", "childState.bin");
        evidence->setProperty("nativeClassInfoSHA256", nativeCapture.nativePlistSHA256);
        evidence->setProperty("aupresetAsset", "child-au.aupreset");
        evidence->setProperty("aupresetSHA256", juce::SHA256(result.auPresetFile).toHexString());
        evidence->setProperty("standaloneCustomPreset", nativeCapture.canBeSavedAsStandaloneCustomPreset);
        evidence->setProperty("sourcePresetRetagged", nativeCapture.presentPresetWasRetagged);
        evidence->setProperty("logicTrackCreated", false);
        if (!result.directory.getChildFile("native-au-capture.json").replaceWithText(juce::JSON::toString(root, true))) {
            setStatus("Native AU was captured but evidence write failed; this transfer is not ready."); return {};
        }
    }
#endif
    setStatus("Prepared exact same-AU state or same-format sample/VST3 + notes payload. A verified Logic receiver profile is still required to create matching tracks.");
    return result.directory;
}
bool PrismProcessor::renderStems(const juce::File& directory, int repeats) {
    const auto original = getDocument(); const auto* p = activePattern(original); if (!p) return false;
    for (const auto& c : original.channels) if (c.destination != Destination::sample) { setStatus("This build renders internal-sampler stems only; use Logic bounce for hosted/native instruments."); return false; }
    if (!directory.createDirectory()) { setStatus("Cannot create stem folder."); return false; }
    constexpr double rate = 44100.0; constexpr int block = 512;
    const double bpm = localBpm.load(); const int frames = static_cast<int>(std::ceil((p->length * std::clamp(repeats, 1, 64) * 60.0 / bpm + 2.0) * rate));
    juce::WavAudioFormat wav;
    for (int row = 0; row < static_cast<int>(original.channels.size()); ++row) {
        auto doc = original;
        for (int i = 0; i < static_cast<int>(doc.channels.size()); ++i) { doc.channels[static_cast<std::size_t>(i)].muted = i != row; doc.channels[static_cast<std::size_t>(i)].solo = false; doc.channels[static_cast<std::size_t>(i)].outputPair = 0; }
        auto snap = compile(doc); Scheduler exportScheduler; SampleEngine exportSampler; juce::AudioBuffer<float> buffer(2, block); std::array<RenderEvent, maxBlockEvents> blockEvents{};
        auto file = directory.getChildFile(juce::String(row + 1).paddedLeft('0', 2) + "_" + juce::File::createLegalFileName(doc.channels[static_cast<std::size_t>(row)].name) + ".wav");
        juce::TemporaryFile temporary(file);
        std::unique_ptr<juce::FileOutputStream> stream(temporary.getFile().createOutputStream()); if (!stream) return false;
        std::unique_ptr<juce::AudioFormatWriter> writer(wav.createWriterFor(stream.release(), rate, 2, 24, {}, 0)); if (!writer) return false;
        for (int base = 0; base < frames; base += block) {
            const int count = std::min(block, frames - base); buffer.clear(); const double beat = base * bpm / (60.0 * rate);
            HostContext context{beat, bpm, rate, count, beat < p->length * std::clamp(repeats, 1, 64), true};
            const int used = exportScheduler.process(*snap, context, blockEvents); float* pointers[]{buffer.getWritePointer(0), buffer.getWritePointer(1)};
            exportSampler.render(pointers, 2, count, std::span<const RenderEvent>(blockEvents.data(), static_cast<std::size_t>(used)), *snap, rate, bpm);
            if (!writer->writeFromAudioSampleBuffer(buffer, 0, count)) return false;
        }
        writer.reset();
        if (!temporary.overwriteTargetFileWithTemporary()) { setStatus("Cannot replace stem file."); return false; }
    }
    auto manifest = directory.getChildFile("PrismRoll-stems.txt"); manifest.replaceWithText("PrismRoll 0.1 internal-sampler stems\nAll files start at the same pattern origin.\nSample rate: 44100 Hz, 24 bit; two-second tail.\nTempo: " + juce::String(bpm) + " BPM (local tempo; not the complete host tempo map).\n");
    setStatus("Rendered aligned internal-sampler stems with native slide audio."); return true;
}
juce::AudioProcessorEditor* PrismProcessor::createEditor() { return new PrismEditor(*this); }
}
juce::AudioProcessor* JUCE_CALLTYPE createPluginFilter() { return new prism::PrismProcessor(); }
