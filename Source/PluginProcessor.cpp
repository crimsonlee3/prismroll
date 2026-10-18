#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <algorithm>
#include <cmath>
#include <limits>

namespace prism {
namespace {
constexpr Id liveFlag = Id{1} << 63;
constexpr Id previewFlag = Id{1} << 62;
Id liveId(int channel, int color, int pitch) { return liveFlag | static_cast<Id>((channel + 1) * 16 * 128 + color * 128 + pitch); }
Id previewId(int channel, int pitch) { return previewFlag | static_cast<Id>((channel + 1) * 128 + pitch); }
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
std::shared_ptr<const SampleData> decodeSample(const juce::String& encoded, const juce::String& path) {
    juce::MemoryBlock block; if (!block.fromBase64Encoding(encoded) || block.getSize() < 16) return {};
    juce::MemoryInputStream in(block, false);
    int count = in.readInt(); double rate = in.readDouble(); int root = in.readInt();
    if (count <= 0 || count > 12000000 || rate < 8000 || rate > 384000 || static_cast<std::size_t>(count) * 8 + 16 > block.getSize()) return {};
    auto sample = std::make_shared<SampleData>(); sample->sampleRate = rate; sample->rootKey = std::clamp(root, 0, 127); sample->sourcePath = path.toStdString();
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
        : DocumentWindow(instance->getName(), juce::Colour(0xff303438), allButtons), owner(std::move(instance)) {
        setUsingNativeTitleBar(true);
        juce::AudioProcessorEditor* editor = owner->hasEditor() ? owner->createEditorIfNeeded() : nullptr;
        if (!editor) editor = new juce::GenericAudioProcessorEditor(*owner);
        setContentOwned(editor, true); setResizable(editor->isResizable(), false);
        centreWithSize(getWidth(), getHeight()); setVisible(true);
    }
    ~InstrumentWindow() override { clearContentComponent(); }
    void closeButtonPressed() override { setVisible(false); }
    juce::AudioPluginInstance* hostedInstance() const noexcept { return owner.get(); }
    void reopen() { setMinimised(false); setVisible(true); toFront(true); }
private:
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
PrismProcessor::PrismProcessor() : AudioProcessor(makeBuses()), document(makeInitialDocument()) {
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
    heldMidiKeys.fill({}); sustainDown.fill(false);
    hostScratch.setSize(16, preparedFrames); hostScratch.clear();
    for (auto& midi : childMidi) midi.ensureSize(262144);
    for (auto& child : instruments) if (child) { child->setPlayHead(&childPlayhead); child->setRateAndBufferSizeDetails(sampleRate, expectedFrames); child->prepareToPlay(sampleRate, expectedFrames); }
    sampler.allNotesOff(); scheduler.reset(); recorder.reset(); localBeat = 0.0;
}
void PrismProcessor::releaseResources() {
    sampler.allNotesOff(); scheduler.reset(); recorder.reset();
    hostClockPrimed = false; previousHostPlaying = false;
    heldMidiKeys.fill({}); sustainDown.fill(false);
    for (auto& child : instruments) if (child) child->releaseResources();
}
void PrismProcessor::publishLocked() {
    normalize(document); document.revision = ++publicationRevision;
    auto plan = std::make_unique<RenderPlan>(); plan->snapshot = compile(document); plan->instruments = instruments;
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
        edit([&recorded](Document& d) {
            for (const auto& capture : recorded) if (auto* seq = sequence(d, capture.channelId)) {
                auto note = capture.note;
                note.id = d.nextId++;
                seq->notes.push_back(note);
            }
        }, false);
        setStatus("Recorded " + juce::String(static_cast<int>(recorded.size())) + " note(s) into the selected Rack channel - overdub.");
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
    if (checkpoint) { undoHistory.push_back(document); if (undoHistory.size() > 64) undoHistory.erase(undoHistory.begin()); redoHistory.clear(); }
    operation(document); publishLocked();
}
void PrismProcessor::beginTransaction() { std::lock_guard lock(documentMutex); undoHistory.push_back(document); if (undoHistory.size() > 64) undoHistory.erase(undoHistory.begin()); redoHistory.clear(); }
void PrismProcessor::undo() { std::lock_guard lock(documentMutex); if (undoHistory.empty()) return; redoHistory.push_back(document); document = std::move(undoHistory.back()); undoHistory.pop_back(); publishLocked(); }
void PrismProcessor::redo() { std::lock_guard lock(documentMutex); if (redoHistory.empty()) return; undoHistory.push_back(document); document = std::move(redoHistory.back()); redoHistory.pop_back(); publishLocked(); }
void PrismProcessor::setActiveChannel(int index) noexcept { activeChannel.store(std::clamp(index, 0, maxChannels - 1)); }
void PrismProcessor::setRecording(bool armed) noexcept {
    if (armed && !recorder.isArmed()) beginTransaction();
    recorder.setArmed(armed);
}
bool PrismProcessor::isRecording() const noexcept { return recorder.isArmed(); }
void PrismProcessor::setStatus(const juce::String& text) { std::lock_guard lock(documentMutex); status = text; }
juce::String PrismProcessor::getStatus() const { std::lock_guard lock(documentMutex); return status; }
void PrismProcessor::audition(int pitch, bool on, float velocity, int channel) {
    if (channel < 0) channel = activeChannel.load();
    RenderEvent e; e.channel = channel; e.pitch = std::clamp(pitch, 0, 127); e.kind = on ? EventKind::noteOn : EventKind::noteOff;
    e.noteId = previewId(channel, e.pitch); e.velocity = velocity;
    if (!preview.push(e)) { panicRequested.store(true); setStatus("Audition queue was full; panic requested."); }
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
                if (oldChannel.muted || (oldSolo && !oldChannel.solo)) continue;
#if !PRISM_MIDI_FX
                if (oldChannel.destination != Destination::hosted) continue;
#endif
                const auto& nextNotes = ready->snapshot->notes[row];
                for (const auto& oldNote : current->snapshot->notes[row]) {
                    if (oldNote.slide || oldNote.muted) continue;
                    const auto found = std::lower_bound(nextNotes.begin(), nextNotes.end(), oldNote.id, [](const auto& n, Id id) { return n.id < id; });
                    if (!nextChannel.muted && (!nextSolo || nextChannel.solo)
                        && found != nextNotes.end() && found->id == oldNote.id && !found->muted && !found->slide
                        && found->pitch == oldNote.pitch && found->color == oldNote.color
                        && found->start == oldNote.start && found->length == oldNote.length) continue;
                    if (editOffCount == maxBlockEvents) { editOverflow = true; break; }
                    auto& off = editOffEvents[static_cast<std::size_t>(editOffCount++)];
                    off = {}; off.kind = EventKind::noteOff; off.channel = static_cast<int>(row);
                    off.pitch = oldNote.pitch; off.color = oldNote.color; off.noteId = oldNote.id;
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
    const bool useHost = followHost.load() && validHost;
    double beat = useHost ? *position->getPpqPosition() : localBeat;
    const double bpm = useHost ? position->getBpm().orFallback(120.0) : localBpm.load();
    actualBpm.store(bpm);
    const bool playing = useHost ? position->getIsPlaying() : localPlaying.load();
    const int frames = audio.getNumSamples();
    if (useHost && position->getTimeInSamples().hasValue()) {
        const auto sampleTime = *position->getTimeInSamples();
        const double plausibleDrift = std::max(0.25, static_cast<double>(frames) * bpm / (15.0 * currentSampleRate));
        if (hostClockPrimed && previousHostPlaying && playing && sampleTime == expectedHostSample
            && std::abs(beat - expectedHostBeat) < plausibleDrift) beat = expectedHostBeat;
        expectedHostSample = sampleTime + frames;
        expectedHostBeat = beat + (playing ? static_cast<double>(frames) * bpm / (60.0 * currentSampleRate) : 0.0);
        hostClockPrimed = true;
        previousHostPlaying = playing;
    } else { hostClockPrimed = false; previousHostPlaying = false; }
    const bool stopped = actualPlaying.exchange(playing) && !playing;
    childPlayhead.position = position;
    if (useHost) childPlayhead.position->setPpqPosition(beat);
    if (!useHost) { juce::AudioPlayHead::PositionInfo fallback; fallback.setPpqPosition(beat); fallback.setBpm(bpm); fallback.setIsPlaying(playing); childPlayhead.position = fallback; }
    const bool explicitPanic = panicRequested.exchange(false);
    const bool doPanic = rebuildPlayback || stopped || explicitPanic;
    int previewCount = 0; RenderEvent auditionEvent;
    while (previewCount < static_cast<int>(previewEvents.size()) && preview.pop(auditionEvent)) previewEvents[static_cast<std::size_t>(previewCount++)] = auditionEvent;
    if (doPanic) sampler.allNotesOff();
    if (doPanic) { heldMidiKeys.fill({}); sustainDown.fill(false); }
    for (int base = 0; base < frames; base += preparedFrames) {
        const int count = std::min(preparedFrames, frames - base);
        for (auto& child : childMidi) child.clear();
        if (base == 0 && (doPanic || editOverflow)) sendAllNotesOffToChildren();
        HostContext context{beat + static_cast<double>(base) * bpm / (60.0 * currentSampleRate), bpm, currentSampleRate, count, playing, true};
        std::size_t recordCount = 0;
        if (recorder.isArmed()) for (const auto metadata : midi) {
            if (metadata.samplePosition < base || metadata.samplePosition >= base + count) continue;
            const auto message = metadata.getMessage();
            if (!message.isNoteOnOrOff() && !message.isControllerOfType(64)) continue;
            if (recordCount == recordingInput.size()) { recordingInputDrops.fetch_add(1); continue; }
            auto& capture = recordingInput[recordCount++];
            capture.color = message.getChannel() - 1;
            capture.sampleOffset = metadata.samplePosition - base;
            capture.pitch = message.isNoteOnOrOff() ? message.getNoteNumber() : 0;
            capture.velocity = message.isNoteOnOrOff() ? message.getFloatVelocity() : 0.0f;
            capture.kind = message.isNoteOn() ? RecordingMidiKind::noteOn : message.isNoteOff() ? RecordingMidiKind::noteOff
                : message.getControllerValue() >= 64 ? RecordingMidiKind::sustainOn : RecordingMidiKind::sustainOff;
        }
        recorder.process(context, rowCount > 0 ? snapshot.channels[static_cast<std::size_t>(selected)].id : 0,
            snapshot.patternLength, std::span<const RecordingMidiEvent>(recordingInput.data(), recordCount));
        const int prefix = base == 0 && !editOverflow ? editOffCount : 0;
        for (int i = 0; i < prefix; ++i) events[static_cast<std::size_t>(i)] = editOffEvents[static_cast<std::size_t>(i)];
        int used = prefix + scheduler.process(snapshot, context, std::span<RenderEvent>(events.data() + prefix, events.size() - static_cast<std::size_t>(prefix)));
        const bool schedulingReset = scheduler.discontinuityDetected();
        if (schedulingReset) {
            sampler.allNotesOff();
            sendAllNotesOffToChildren();
            heldMidiKeys.fill({}); sustainDown.fill(false);
        }
        for (int i = 0; i < previewCount && base == 0 && used < maxBlockEvents; ++i) { auto e = previewEvents[static_cast<std::size_t>(i)]; e.sampleOffset = 0; events[static_cast<std::size_t>(used++)] = e; }
        const auto rowForId = [&](Id id) { for (int row = 0; row < rowCount; ++row) if (snapshot.channels[static_cast<std::size_t>(row)].id == id) return row; return -1; };
        const auto releaseKey = [&](HeldMidiKey& held, int color, int pitch, int offset) {
            const int row = rowForId(held.channelId);
            if (row >= 0 && used < maxBlockEvents) {
                RenderEvent off; off.kind = EventKind::noteOff; off.channel = row; off.pitch = pitch; off.color = color;
                off.noteId = liveId(row, color, pitch); off.sampleOffset = offset;
                events[static_cast<std::size_t>(used++)] = off;
            }
            held = {};
        };
        for (const auto metadata : midi) {
            if (metadata.samplePosition < base || metadata.samplePosition >= base + count) continue;
            const auto message = metadata.getMessage();
            const int offset = metadata.samplePosition - base;
            if (message.isNoteOnOrOff()) {
                const int color = std::clamp(message.getChannel() - 1, 0, 15), pitch = message.getNoteNumber();
                auto& held = heldMidiKeys[static_cast<std::size_t>(color * 128 + pitch)];
                int row = message.isNoteOn() ? selected : rowForId(held.channelId);
                if (message.isNoteOn()) {
                    if (held.channelId != 0) {
                        const int oldRow = rowForId(held.channelId);
                        if (oldRow >= 0) childMidi[static_cast<std::size_t>(oldRow)].addEvent(juce::MidiMessage::noteOff(color + 1, pitch), offset);
                        releaseKey(held, color, pitch, offset);
                    }
                    if (row >= 0 && row < rowCount && used < maxBlockEvents) {
                        if (sustainDown[static_cast<std::size_t>(color)]) childMidi[static_cast<std::size_t>(row)].addEvent(juce::MidiMessage::controllerEvent(color + 1, 64, 127), offset);
                        held.channelId = snapshot.channels[static_cast<std::size_t>(row)].id; held.keyDown = true;
                        RenderEvent on; on.kind = EventKind::noteOn; on.channel = row; on.pitch = pitch; on.color = color;
                        on.velocity = message.getFloatVelocity(); on.noteId = liveId(row, color, pitch); on.sampleOffset = offset;
                        events[static_cast<std::size_t>(used++)] = on;
                    }
                } else {
                    held.keyDown = false;
                    if (!sustainDown[static_cast<std::size_t>(color)]) releaseKey(held, color, pitch, offset);
                }
                if (row >= 0 && row < rowCount) childMidi[static_cast<std::size_t>(row)].addEvent(message, offset);
                continue;
            }
            if (message.isControllerOfType(64) || message.isAllNotesOff() || message.isAllSoundOff()) {
                const int color = std::clamp(message.getChannel() - 1, 0, 15);
                std::array<bool, maxChannels> receivers{};
                if (selected < rowCount) receivers[static_cast<std::size_t>(selected)] = true;
                for (int pitch = 0; pitch < 128; ++pitch) {
                    auto& held = heldMidiKeys[static_cast<std::size_t>(color * 128 + pitch)];
                    const int row = rowForId(held.channelId);
                    if (row >= 0) receivers[static_cast<std::size_t>(row)] = true;
                    if (!message.isControllerOfType(64) || (message.getControllerValue() < 64 && !held.keyDown)) releaseKey(held, color, pitch, offset);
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
        if ((base == 0 && (doPanic || editOverflow)) || schedulingReset) for (int ch = 1; ch <= 16; ++ch) {
            midi.addEvent(juce::MidiMessage::controllerEvent(ch, 64, 0), base);
            midi.addEvent(juce::MidiMessage::allNotesOff(ch), base);
        }
        for (int i = 0; i < used; ++i) {
            const auto& e = events[static_cast<std::size_t>(i)];
            if (e.channel != selected || e.kind == EventKind::slide || (e.noteId & liveFlag)) continue;
            midi.addEvent(midiEvent(e), base + e.sampleOffset);
        }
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
        for (int out = 0; out + 1 < outputPairs * 2; out += 2) {
            if (!outputs[static_cast<std::size_t>(out)] || !outputs[static_cast<std::size_t>(out + 1)]) continue;
            auto& delay = current->sampleDelays[static_cast<std::size_t>(out / 2)];
            for (int frame = 0; frame < count; ++frame) delay.step(outputs[static_cast<std::size_t>(out)][frame], outputs[static_cast<std::size_t>(out + 1)][frame]);
        }
        for (int i = 0; i < used; ++i) {
            const auto& e = events[static_cast<std::size_t>(i)];
            if (e.channel >= 0 && e.channel < rowCount && e.kind != EventKind::slide && !(e.noteId & liveFlag)) childMidi[static_cast<std::size_t>(e.channel)].addEvent(midiEvent(e), e.sampleOffset);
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
    }
#if !PRISM_MIDI_FX
    midi.clear();
#endif
    if (!useHost && playing) localBeat += static_cast<double>(frames) * bpm / (60.0 * currentSampleRate);
    playheadBeat.store(snapshot.patternLength > 0 ? std::fmod(beat, snapshot.patternLength) : beat);
}

bool PrismProcessor::loadSample(int channel, const juce::File& file) {
    if (channel < 0 || channel >= maxChannels) return false;
    std::unique_ptr<juce::AudioFormatReader> reader(audioFormats.createReaderFor(file));
    if (!reader || reader->lengthInSamples <= 0 || reader->lengthInSamples > 12000000) { setStatus("Cannot load sample (unsupported file or over 12 million frames)."); return false; }
    const int frames = static_cast<int>(reader->lengthInSamples); juce::AudioBuffer<float> buffer(2, frames);
    if (!reader->read(&buffer, 0, frames, 0, true, true)) { setStatus("Sample read failed."); return false; }
    auto sample = std::make_shared<SampleData>(); sample->sampleRate = reader->sampleRate; sample->rootKey = 60; sample->sourcePath = file.getFullPathName().toStdString();
    sample->left.assign(buffer.getReadPointer(0), buffer.getReadPointer(0) + frames); sample->right.assign(buffer.getReadPointer(1), buffer.getReadPointer(1) + frames);
    edit([&](Document& d) { if (channel < static_cast<int>(d.channels.size())) { auto& c = d.channels[static_cast<std::size_t>(channel)]; c.sample = sample; c.destination = Destination::sample; c.name = file.getFileNameWithoutExtension().toStdString(); instruments[static_cast<std::size_t>(channel)].reset(); } });
    setStatus("Loaded " + file.getFileName() + " - sample root C5 / MIDI 60 (FL labels); native slides enabled."); return true;
}
bool PrismProcessor::loadPlugin(int channel, const juce::File& file) {
    if (channel < 0 || channel >= static_cast<int>(getDocument().channels.size())) return false;
    juce::OwnedArray<juce::PluginDescription> types;
    for (int f = 0; f < formatManager.getNumFormats(); ++f) formatManager.getFormat(f)->findAllTypesForFile(types, file.getFullPathName());
    if (types.isEmpty()) { setStatus("No compatible instrument found in this AU/VST3 bundle."); return false; }
    for (const auto* type : types) if (type->isInstrument) return loadPluginDescription(channel, *type);
    setStatus("This bundle contains an effect, not an instrument.");
    return false;
}
bool PrismProcessor::requestPlugin(int channel, const juce::PluginDescription& desc) {
    const auto initial = getDocument();
    if (channel < 0 || channel >= static_cast<int>(initial.channels.size())) return false;
    const Id expectedId = initial.channels[static_cast<std::size_t>(channel)].id;
    std::weak_ptr<int> alive = lifetime;
    setStatus("Loading " + desc.name + "...");
    formatManager.createPluginInstanceAsync(desc, currentSampleRate, 512, [this, alive, channel, expectedId, desc](std::unique_ptr<juce::AudioPluginInstance> instance, const juce::String& error) {
        if (alive.expired()) return;
        if (!instance) { setStatus("Plugin load failed: " + error); return; }
        instance->disableNonMainBuses();
        if (instance->getTotalNumOutputChannels() > 16 || instance->getTotalNumInputChannels() > 16) { setStatus("Instrument has unsupported bus layout (>16 child channels)."); return; }
        instance->setPlayHead(&childPlayhead); instance->setRateAndBufferSizeDetails(currentSampleRate, 512); instance->prepareToPlay(currentSampleRate, 512);
        std::shared_ptr<juce::AudioPluginInstance> shared(std::move(instance));
        edit([&](Document& d) { if (channel >= static_cast<int>(d.channels.size()) || d.channels[static_cast<std::size_t>(channel)].id != expectedId) return;
            auto& c = d.channels[static_cast<std::size_t>(channel)]; c.name = desc.name.toStdString(); c.destination = Destination::hosted; c.pluginIdentifier = desc.fileOrIdentifier.toStdString();
            if (auto xml = desc.createXml()) c.pluginDescription = xml->toString().toStdString();
            instruments[static_cast<std::size_t>(channel)] = shared;
            if (!c.pluginState.empty()) shared->setStateInformation(c.pluginState.data(), static_cast<int>(c.pluginState.size())); });
        setStatus("Loaded " + desc.name + " - ordinary MIDI; native sampler slide notes are unsupported here.");
        openInstrumentEditor(channel);
    });
    return true;
}
void PrismProcessor::openInstrumentEditor(int channel) {
    std::shared_ptr<juce::AudioPluginInstance> owner;
    { std::lock_guard lock(documentMutex); if (channel >= 0 && channel < maxChannels) owner = instruments[static_cast<std::size_t>(channel)]; }
    if (!owner) { setStatus("No hosted instrument is loaded in this channel."); return; }
    for (const auto& window : instrumentWindows)
        if (auto* hosted = dynamic_cast<InstrumentWindow*>(window.get()); hosted && hosted->hostedInstance() == owner.get()) {
            hosted->reopen();
            setStatus("Opened " + owner->getName());
            return;
        }
    if (auto* active = owner->getActiveEditor()) {
        auto* top = active->getTopLevelComponent();
        top->setVisible(true); top->toFront(true);
        setStatus("Opened existing " + owner->getName() + " editor.");
        return;
    }
    instrumentWindows.push_back(std::make_unique<InstrumentWindow>(owner));
    setStatus("Opened " + owner->getName());
}
bool PrismProcessor::loadPluginDescription(int channel, const juce::PluginDescription& description) {
#if PRISM_MIDI_FX
    juce::ignoreUnused(channel, description);
    setStatus("MIDI FX: load the receiving instrument in Logic's Instrument slot. Use the PrismRoll instrument AU for internal hosting.");
    return false;
#else
    if (!description.isInstrument || description.manufacturerName == "PrismRoll Project"
        || description.fileOrIdentifier.startsWith("AudioUnit:Synths/aumu,Prrl,Prsm")) {
        setStatus("Choose an instrument other than PrismRoll itself.");
        return false;
    }
    return requestPlugin(channel, description);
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
    juce::Array<juce::var> channelArray;
    for (std::size_t index = 0; index < document.channels.size(); ++index) {
        auto& c = document.channels[index]; auto* o = new juce::DynamicObject;
        o->setProperty("id", static_cast<juce::int64>(c.id)); o->setProperty("name", juce::String(c.name)); o->setProperty("argb", static_cast<juce::int64>(c.argb));
        o->setProperty("destination", static_cast<int>(c.destination)); o->setProperty("mute", c.muted); o->setProperty("solo", c.solo); o->setProperty("gain", c.gain); o->setProperty("pan", c.pan); o->setProperty("outputPair", c.outputPair); o->setProperty("sampleMode", static_cast<int>(c.sampleMode));
        if (c.sample) { o->setProperty("samplePath", juce::String(c.sample->sourcePath)); o->setProperty("sample", encodeSample(*c.sample)); }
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
        c.destination = static_cast<Destination>(std::clamp(static_cast<int>(value["destination"]), 0, 2)); c.muted = value["mute"]; c.solo = value["solo"]; c.gain = value["gain"]; c.pan = value["pan"]; c.outputPair = value["outputPair"]; c.sampleMode = static_cast<SampleMode>(std::clamp(static_cast<int>(value["sampleMode"]), 0, 1));
        c.sample = decodeSample(value["sample"].toString(), value["samplePath"].toString()); c.pluginIdentifier = value["plugin"].toString().toStdString();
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
    { std::lock_guard lock(documentMutex); document = std::move(restored); undoHistory.clear(); redoHistory.clear(); instruments.fill({}); publishLocked(); }
    activeChannel.store(std::clamp(static_cast<int>(root["activeChannel"]), 0, std::max(0, static_cast<int>(document.channels.size()) - 1))); localBpm.store(std::clamp(static_cast<double>(root["localBpm"]), 20.0, 400.0)); followHost.store(static_cast<bool>(root["followHost"])); panicRequested.store(true);
    std::weak_ptr<int> alive = lifetime;
    juce::MessageManager::callAsync([this, alive] { if (alive.expired()) return; const auto d = getDocument();
        for (int i = 0; i < static_cast<int>(d.channels.size()); ++i) { const auto& c = d.channels[static_cast<std::size_t>(i)];
            if (c.destination != Destination::hosted || c.pluginIdentifier.empty()) continue;
            juce::PluginDescription desc;
            auto xml = juce::XmlDocument::parse(juce::String(c.pluginDescription));
            if (xml && desc.loadFromXml(*xml)) requestPlugin(i, desc);
            else if (juce::String(c.pluginIdentifier).startsWith("AudioUnit:")) { desc.fileOrIdentifier = c.pluginIdentifier; desc.pluginFormatName = "AudioUnit"; requestPlugin(i, desc); }
            else loadPlugin(i, juce::File(c.pluginIdentifier));
        }
    });
}

bool PrismProcessor::exportMidi(const juce::File& file, bool allChannels, int chosen, int repeats) {
    const auto d = getDocument(); const auto* pattern = activePattern(d); if (!pattern) return false;
    if (chosen < 0) chosen = activeChannel.load(); repeats = std::clamp(repeats, 1, 256);
    juce::MidiFile result; result.setTicksPerQuarterNote(9600); juce::MidiMessageSequence conductor;
    auto tempo = juce::MidiMessage::tempoMetaEvent(static_cast<int>(60000000.0 / localBpm.load())); tempo.setTimeStamp(0); conductor.addEvent(tempo);
    auto meter = juce::MidiMessage::timeSignatureMetaEvent(4, 4); meter.setTimeStamp(0); conductor.addEvent(meter); result.addTrack(conductor);
    bool lossy = false;
    for (int row = 0; row < static_cast<int>(d.channels.size()); ++row) {
        if (!allChannels && row != chosen) continue;
        const auto* seq = sequence(d, d.channels[static_cast<std::size_t>(row)].id); if (!seq) continue;
        juce::MidiMessageSequence track; auto name = juce::MidiMessage::textMetaEvent(3, d.channels[static_cast<std::size_t>(row)].name); track.addEvent(name);
        for (int repeat = 0; repeat < repeats; ++repeat) for (const auto& note : seq->notes) {
            if (note.muted) continue;
            if (note.slide) { lossy = true; continue; }
            if (note.portamento || note.finePitch != 0 || note.pan != 0 || note.modX != 0.5f || note.modY != 0) lossy = true;
            auto on = juce::MidiMessage::noteOn(std::clamp(note.color + 1, 1, 16), note.pitch, note.velocity); on.setTimeStamp((repeat * pattern->length + note.start) * ticksPerQuarter); track.addEvent(on);
            auto off = juce::MidiMessage::noteOff(std::clamp(note.color + 1, 1, 16), note.pitch, note.releaseVelocity); off.setTimeStamp((repeat * pattern->length + note.start + note.length) * ticksPerQuarter); track.addEvent(off);
        }
        track.updateMatchedPairs(); result.addTrack(track);
    }
    juce::TemporaryFile temporary(file);
    std::unique_ptr<juce::FileOutputStream> out(temporary.getFile().createOutputStream());
    if (!out || !result.writeTo(*out, 1)) { setStatus("MIDI export failed."); return false; }
    out->flush();
    out.reset();
    if (!temporary.overwriteTargetFileWithTemporary()) { setStatus("Cannot replace MIDI export file."); return false; }
    setStatus(lossy ? "Exported MIDI: native slides/expression omitted; use audio stems to preserve sampler slides." : "Exported named MIDI tracks; instruments and presets are not included."); return true;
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
