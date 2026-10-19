#include "PluginProcessor.h"

#include <algorithm>
#include <bit>
#include <cstdint>
#include <cstring>
#include <iostream>
#include <memory>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#if JUCE_MAC
 #include <CoreFoundation/CoreFoundation.h>
#endif

static void check(bool value, const std::string& message) {
    if (!value)
        throw std::runtime_error(message);
}

struct FakeFactoryState;
class FakeDuplicationFormat;

namespace prism {
struct ProcessorTestAccess {
    static void installHosted(PrismProcessor&, const std::shared_ptr<juce::AudioPluginInstance>&);
    static void addFakeFormat(PrismProcessor&, const std::shared_ptr<FakeFactoryState>&);
    static juce::AudioPluginInstance* child(const PrismProcessor&, int row);
};
} // namespace prism

class FakeInstrument final : public juce::AudioPluginInstance {
public:
    using juce::AudioPluginInstance::processBlock;

    explicit FakeInstrument(int newSerial)
        : AudioPluginInstance(BusesProperties().withOutput("Output", juce::AudioChannelSet::stereo(), true)),
          serial(newSerial) {}

    int serial = 0;
    int restores = 0;
    std::vector<std::uint8_t> state;

    bool isBusesLayoutSupported(const BusesLayout& layout) const override {
        return layout.inputBuses.isEmpty() && layout.outputBuses.size() == 1
            && layout.outputBuses[0] == juce::AudioChannelSet::stereo();
    }
    const juce::String getName() const override { return "Duplication fake"; }
    void fillInPluginDescription(juce::PluginDescription& description) const override {
        description.name = getName();
        description.fileOrIdentifier = "test://channel-duplication-fake";
        description.pluginFormatName = "ChannelDuplicationFake";
        description.manufacturerName = "PrismRoll tests";
        description.uniqueId = 0x44555031;
        description.isInstrument = true;
    }
    void prepareToPlay(double, int) override {}
    void releaseResources() override {}
    void processBlock(juce::AudioBuffer<float>& audio, juce::MidiBuffer&) override { audio.clear(); }
    double getTailLengthSeconds() const override { return 0.0; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    bool isMidiEffect() const override { return false; }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram(int) override {}
    const juce::String getProgramName(int) override { return {}; }
    void changeProgramName(int, const juce::String&) override {}
    void getStateInformation(juce::MemoryBlock& destination) override {
        destination.replaceAll(state.data(), state.size());
    }
    void setStateInformation(const void* data, int size) override {
        ++restores;
        const auto* first = static_cast<const std::uint8_t*>(data);
        state.assign(first, first + std::max(0, size));
    }
};

struct FakeFactoryState {
    bool failCreation = false;
    int nextSerial = 2;
};

class FakeDuplicationFormat final : public juce::AudioPluginFormat {
public:
    explicit FakeDuplicationFormat(std::shared_ptr<FakeFactoryState> source) : state(std::move(source)) {}

    juce::String getName() const override { return "ChannelDuplicationFake"; }
    void findAllTypesForFile(juce::OwnedArray<juce::PluginDescription>&, const juce::String&) override {}
    bool fileMightContainThisPluginType(const juce::String&) override { return true; }
    juce::String getNameOfPluginFromIdentifier(const juce::String& identifier) override { return identifier; }
    bool pluginNeedsRescanning(const juce::PluginDescription&) override { return false; }
    bool doesPluginStillExist(const juce::PluginDescription&) override { return true; }
    bool canScanForPlugins() const override { return false; }
    bool isTrivialToScan() const override { return true; }
    juce::StringArray searchPathsForPlugins(const juce::FileSearchPath&, bool, bool) override { return {}; }
    juce::FileSearchPath getDefaultLocationsToSearch() override { return {}; }
    bool requiresUnblockedMessageThreadDuringCreation(const juce::PluginDescription&) const override { return false; }

protected:
    void createPluginInstance(const juce::PluginDescription&, double, int,
                              PluginCreationCallback callback) override {
        if (state->failCreation) {
            callback({}, "Fake hosted-instantiation failure");
            return;
        }
        callback(std::make_unique<FakeInstrument>(state->nextSerial++), {});
    }

private:
    std::shared_ptr<FakeFactoryState> state;
};

namespace prism {
void ProcessorTestAccess::installHosted(PrismProcessor& processor,
                                       const std::shared_ptr<juce::AudioPluginInstance>& instance) {
    processor.edit([&](Document& document) {
        auto& channel = document.channels.front();
        juce::PluginDescription description;
        instance->fillInPluginDescription(description);
        channel.destination = Destination::hosted;
        channel.pluginIdentifier = description.fileOrIdentifier.toStdString();
        channel.pluginDescription = description.createXml()->toString().toStdString();
        processor.instruments.front() = instance;
    }, false);
}

void ProcessorTestAccess::addFakeFormat(PrismProcessor& processor,
                                        const std::shared_ptr<FakeFactoryState>& state) {
    processor.formatManager.addFormat(std::make_unique<FakeDuplicationFormat>(state));
}

juce::AudioPluginInstance* ProcessorTestAccess::child(const PrismProcessor& processor, int row) {
    return row >= 0 && row < maxChannels ? processor.instruments[static_cast<std::size_t>(row)].get() : nullptr;
}
} // namespace prism

static const prism::Sequence* sequenceInPattern(const prism::Pattern& pattern, prism::Id channelId) {
    const auto found = std::find_if(pattern.sequences.begin(), pattern.sequences.end(), [channelId](const auto& sequence) {
        return sequence.channelId == channelId;
    });
    return found == pattern.sequences.end() ? nullptr : &*found;
}

static bool sameDouble(double left, double right) {
    return std::bit_cast<std::uint64_t>(left) == std::bit_cast<std::uint64_t>(right);
}

static bool sameFloat(float left, float right) {
    return std::bit_cast<std::uint32_t>(left) == std::bit_cast<std::uint32_t>(right);
}

static bool samePayload(const prism::Note& left, const prism::Note& right) {
    return sameDouble(left.start, right.start) && sameDouble(left.length, right.length)
        && left.pitch == right.pitch && left.color == right.color && sameFloat(left.velocity, right.velocity)
        && sameFloat(left.releaseVelocity, right.releaseVelocity) && sameFloat(left.pan, right.pan)
        && sameFloat(left.finePitch, right.finePitch) && sameFloat(left.modX, right.modX)
        && sameFloat(left.modY, right.modY)
        && left.slide == right.slide && left.portamento == right.portamento && left.muted == right.muted;
}

enum class AsyncPumpResult { completed, timedOut, dispatchStopped };

static const char* asyncPumpResultText(AsyncPumpResult result) {
    switch (result) {
        case AsyncPumpResult::completed:       return "completed";
        case AsyncPumpResult::timedOut:        return "timed out";
        case AsyncPumpResult::dispatchStopped: return "dispatch loop was stopped";
    }
    return "unknown";
}

template <typename Predicate>
static AsyncPumpResult pumpMessagesUntil(Predicate&& complete, int timeoutMilliseconds) {
#if JUCE_MAC
    auto* messages = juce::MessageManager::getInstance();
    const auto deadline = juce::Time::currentTimeMillis() + timeoutMilliseconds;
    while (!complete()) {
        if (messages->hasStopMessageBeenSent())
            return AsyncPumpResult::dispatchStopped;

        const auto millisecondsRemaining = deadline - juce::Time::currentTimeMillis();
        if (millisecondsRemaining <= 0)
            return AsyncPumpResult::timedOut;

        // Keep this local, bounded native pump independent of JUCE's optional
        // modal-loop API. In particular, do not start or stop NSApp: stopping
        // its dispatch loop leaves JUCE's quit flag set for a later request.
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, true);
    }
    return AsyncPumpResult::completed;
#else
    juce::ignoreUnused(timeoutMilliseconds);
    return complete() ? AsyncPumpResult::completed : AsyncPumpResult::timedOut;
#endif
}

static std::string hostedDuplicateDiagnostic(const char* phase,
                                             const prism::PrismProcessor& processor,
                                             AsyncPumpResult pumpResult) {
    const auto document = processor.getDocument();
    const auto* messages = juce::MessageManager::getInstance();
    return std::string(phase) + " [pump=" + asyncPumpResultText(pumpResult)
        + ", stop-message=" + (messages->hasStopMessageBeenSent() ? "true" : "false")
        + ", rows=" + std::to_string(document.channels.size())
        + ", actual getStatus=\"" + processor.getStatus().toStdString() + "\"]";
}

#if !JUCE_MAC
class HostedDuplicateDriver final : private juce::Timer {
public:
    HostedDuplicateDriver(prism::PrismProcessor& target, const std::shared_ptr<FakeFactoryState>& factoryState)
        : processor(target), factory(factoryState), messages(juce::MessageManager::getInstance()) {}

    void run() {
        factory->failCreation = true;
        check(processor.duplicateChannel(0), "Hosted failure request should queue asynchronously");
        phaseStarted = juce::Time::currentTimeMillis();
        startTimer(1);
        messages->runDispatchLoop();
        stopTimer();

        if (!finished)
            failure = hostedDuplicateDiagnostic("Hosted dispatch loop returned before completing both requests",
                                                processor, AsyncPumpResult::dispatchStopped);
        check(failure.empty(), failure);
    }

private:
    enum class Phase { waitingForFailure, waitingForRetry };

    void fail(const std::string& message) {
        if (finished)
            return;
        failure = message;
        finish();
    }

    void finish() {
        if (finished)
            return;
        finished = true;
        stopTimer();
        // This is the only full dispatch loop used on non-macOS. Stop it only
        // after the failed creation and its retry have both been observed.
        messages->stopDispatchLoop();
    }

    void timerCallback() override {
        try {
            const auto elapsed = juce::Time::currentTimeMillis() - phaseStarted;
            if (elapsed >= 2000) {
                const auto phaseName = phase == Phase::waitingForFailure
                    ? "Hosted failure callback timed out in Timer dispatch loop"
                    : "Hosted retry callback timed out in Timer dispatch loop";
                fail(hostedDuplicateDiagnostic(phaseName, processor, AsyncPumpResult::timedOut));
                return;
            }

            if (phase == Phase::waitingForFailure) {
                const auto status = processor.getStatus();
                if (!status.contains("Channel duplication failed"))
                    return;

                check(status.contains("Channel duplication failed: Fake hosted-instantiation failure"),
                      "Hosted failure lost its factory diagnostic [actual getStatus=\"" + status.toStdString() + "\"]");
                const auto afterFailure = processor.getDocument();
                check(afterFailure.channels.size() == 1 && prism::ProcessorTestAccess::child(processor, 1) == nullptr,
                      hostedDuplicateDiagnostic("Hosted failure was not atomic", processor, AsyncPumpResult::completed));

                factory->failCreation = false;
                check(processor.duplicateChannel(0), "Hosted retry should queue asynchronously");
                phase = Phase::waitingForRetry;
                phaseStarted = juce::Time::currentTimeMillis();
                return;
            }

            if (processor.getDocument().channels.size() == 2)
                finish();
        } catch (const std::exception& error) {
            fail(std::string("Hosted Timer dispatch assertion failed: ") + error.what());
        }
    }

    prism::PrismProcessor& processor;
    std::shared_ptr<FakeFactoryState> factory;
    juce::MessageManager* messages;
    Phase phase = Phase::waitingForFailure;
    juce::int64 phaseStarted = 0;
    bool finished = false;
    std::string failure;
};
#endif

static void testSampleDuplicateCopiesAllPatternsAndPreservesUndo() {
    prism::PrismProcessor processor;
    processor.edit([](prism::Document& document) {
        auto& source = document.channels.front();
        source.name = "Rooted source";
        source.cutItself = true;
        source.sampleMode = prism::SampleMode::gated;
        source.transposeSemitones = -7;
        source.scaleMapping = prism::naturalMinor;
        source.scaleRoot = 9;
        source.portamentoSeconds = 0.42;
        auto pcm = std::make_shared<prism::SampleData>();
        pcm->rootKey = 47;
        pcm->sampleRate = 48000.0;
        pcm->left = { 0.1f, 0.2f, 0.3f };
        pcm->right = { 0.1f, 0.2f, 0.3f };
        source.sample = pcm;

        prism::Note first;
        first.id = document.nextId++;
        first.start = 1.5;
        first.length = 0.75;
        first.pitch = 64;
        first.color = 2;
        first.velocity = 0.63f;
        first.releaseVelocity = 0.17f;
        first.pan = -0.31f;
        first.finePitch = 0.22f;
        first.modX = 0.71f;
        first.modY = -0.16f;
        first.slide = true;
        first.portamento = true;
        prism::sequence(document, source.id)->notes.push_back(first);

        prism::Pattern alternate;
        alternate.id = document.nextId++;
        alternate.name = "Alternate";
        alternate.length = 12.0;
        prism::Sequence alternateSequence;
        alternateSequence.channelId = source.id;
        auto second = first;
        second.id = document.nextId++;
        second.start = 7.0;
        second.pitch = 55;
        alternateSequence.notes.push_back(second);
        alternate.sequences.push_back(std::move(alternateSequence));
        document.patterns.push_back(std::move(alternate));
    });

    const auto before = processor.getDocument();
    const auto sourceId = before.channels.front().id;
    const auto sourceSample = before.channels.front().sample;
    check(processor.duplicateChannel(0), "Sample duplication should commit synchronously");

    const auto duplicated = processor.getDocument();
    check(duplicated.channels.size() == before.channels.size() + 1, "Sample duplicate did not append a Rack row");
    check(duplicated.channels.front().id == sourceId, "Sample duplicate shifted the source Rack row");
    const auto& copy = duplicated.channels.back();
    check(copy.id != sourceId, "Duplicate channel reused the source identity");
    check(copy.sample == sourceSample && copy.sample->rootKey == 47, "Immutable sample PCM/root was not retained");
    check(copy.cutItself && copy.sampleMode == prism::SampleMode::gated && copy.transposeSemitones == -7
          && copy.scaleMapping == prism::naturalMinor && copy.scaleRoot == 9
          && sameDouble(copy.portamentoSeconds, before.channels.front().portamentoSeconds),
          "Channel settings were not retained in the sample duplicate");

    std::set<prism::Id> allNoteIds;
    for (const auto& pattern : duplicated.patterns) {
        const auto* original = sequenceInPattern(pattern, sourceId);
        const auto* copied = sequenceInPattern(pattern, copy.id);
        check(original != nullptr && copied != nullptr, "A pattern lost its source or duplicate sequence");
        check(original->notes.size() == copied->notes.size(), "A pattern did not copy all notes");
        for (std::size_t index = 0; index < original->notes.size(); ++index) {
            check(samePayload(original->notes[index], copied->notes[index]), "Duplicate note payload changed");
            check(original->notes[index].id != copied->notes[index].id, "Duplicate note reused source ID");
        }
        for (const auto& sequence : pattern.sequences)
            for (const auto& note : sequence.notes)
                check(allNoteIds.insert(note.id).second, "A note ID is not unique across patterns");
    }

    processor.undo();
    check(processor.getDocument().channels.size() == before.channels.size(), "Undo left the appended sample row behind");
    processor.redo();
    const auto redone = processor.getDocument();
    check(redone.channels.size() == duplicated.channels.size() && redone.channels.back().sample == sourceSample,
          "Redo did not restore the appended sample channel");

    processor.setRecording(true);
    check(!processor.duplicateChannel(0), "An armed recording take accepted channel duplication");
    check(processor.getDocument().channels.size() == duplicated.channels.size(), "Recording rejection changed the Rack");
    processor.setRecording(false);
}

static void testHostedDuplicateOwnsAnIndependentRuntimeAndFailsAtomically() {
    prism::PrismProcessor processor;
    processor.prepareToPlay(48000.0, 128);

    auto factory = std::make_shared<FakeFactoryState>();
    prism::ProcessorTestAccess::addFakeFormat(processor, factory);
    auto source = std::make_shared<FakeInstrument>(1);
    source->state = { 'l', 'i', 'v', 'e', '-', 's', 't', 'a', 't', 'e' };
    prism::ProcessorTestAccess::installHosted(processor, source);

    // First make the format fail and observe that callback before queueing the
    // retry. The Linux/Windows driver uses one full dispatch loop for both
    // phases; macOS instead uses a bounded CFRunLoop pump and never stops NSApp.
#if JUCE_MAC
    factory->failCreation = true;
    check(processor.duplicateChannel(0), "Hosted failure request should queue asynchronously");
    const auto failedRequest = pumpMessagesUntil([&processor] {
        return processor.getStatus().contains("Channel duplication failed");
    }, 2000);
    check(failedRequest == AsyncPumpResult::completed,
          hostedDuplicateDiagnostic("Hosted failure callback did not arrive", processor, failedRequest));

    const auto failedStatus = processor.getStatus();
    check(failedStatus.contains("Channel duplication failed: Fake hosted-instantiation failure"),
          "Hosted failure lost its factory diagnostic [actual getStatus=\"" + failedStatus.toStdString() + "\"]");
    const auto afterFailure = processor.getDocument();
    check(afterFailure.channels.size() == 1 && prism::ProcessorTestAccess::child(processor, 1) == nullptr,
          hostedDuplicateDiagnostic("Hosted failure was not atomic", processor, failedRequest));

    factory->failCreation = false;
    check(processor.duplicateChannel(0), "Hosted retry should queue asynchronously");
    const auto successfulRequest = pumpMessagesUntil([&processor] {
        return processor.getDocument().channels.size() == 2;
    }, 2000);
    check(successfulRequest == AsyncPumpResult::completed,
          hostedDuplicateDiagnostic("Hosted retry did not commit", processor, successfulRequest));
#else
    HostedDuplicateDriver(processor, factory).run();
#endif

    const auto duplicated = processor.getDocument();
    auto* copy = dynamic_cast<FakeInstrument*>(prism::ProcessorTestAccess::child(processor, 1));
    check(duplicated.channels.size() == 2 && copy != nullptr && copy != source.get() && copy->serial != source->serial,
          "Hosted duplicate shared the source plug-in runtime");
    check(copy->restores == 1 && copy->state == source->state, "Hosted duplicate did not restore current source state");
    check(duplicated.channels[1].pluginState == source->state, "Duplicated document did not retain the captured plug-in state");

    const auto capturedState = copy->state;
    check(copy->state.data() != source->state.data(), "Hosted duplicate shared mutable plug-in state storage with its source");
    source->state = { 'm', 'u', 't', 'a', 't', 'e', 'd' };
    check(copy->state == capturedState && copy->state != source->state,
          "Hosted duplicate retained mutable state ownership with its source");

    processor.undo();
    check(processor.getDocument().channels.size() == 1 && prism::ProcessorTestAccess::child(processor, 1) == nullptr,
          "Undo did not remove the independent hosted owner");
    processor.redo();
    const auto redone = processor.getDocument();
    check(redone.channels.size() == 2 && redone.channels[1].id == duplicated.channels[1].id
              && redone.channels[1].pluginState == capturedState
              && prism::ProcessorTestAccess::child(processor, 1) == copy,
          "Redo did not retain the independent hosted runtime owner");
    processor.releaseResources();
}

int main() {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        testSampleDuplicateCopiesAllPatternsAndPreservesUndo();
        testHostedDuplicateOwnsAnIndependentRuntimeAndFailsAtomically();
        std::cout << "ChannelDuplicationTests: append-only sample copies, all-pattern unique notes, recording guard, independent hosted state/runtime, undo/redo, and atomic failures passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "ChannelDuplicationTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
