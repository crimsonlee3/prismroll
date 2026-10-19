#include "PluginProcessor.h"

#include <algorithm>
#include <limits>
#include <utility>

namespace prism {
namespace {

struct PatternNotesSnapshot {
    Id patternId = 0;
    std::vector<Note> notes;
};

std::vector<PatternNotesSnapshot> snapshotNotes(const Document& document, Id channelId) {
    std::vector<PatternNotesSnapshot> result;
    result.reserve(document.patterns.size());

    for (const auto& pattern : document.patterns) {
        PatternNotesSnapshot copy;
        copy.patternId = pattern.id;
        if (const auto source = std::find_if(pattern.sequences.begin(), pattern.sequences.end(),
                                             [channelId](const Sequence& sequence) {
                                                 return sequence.channelId == channelId;
                                             }); source != pattern.sequences.end())
            copy.notes = source->notes;
        result.push_back(std::move(copy));
    }

    return result;
}

bool matchesSnapshotTopology(const Document& document,
                             const std::vector<PatternNotesSnapshot>& notes) noexcept {
    if (document.patterns.size() != notes.size())
        return false;

    for (std::size_t index = 0; index < notes.size(); ++index)
        if (document.patterns[index].id != notes[index].patternId)
            return false;

    return true;
}

bool canAllocateIds(const Document& document, const std::vector<PatternNotesSnapshot>& notes) noexcept {
    std::size_t count = 1; // The duplicate channel itself.
    for (const auto& pattern : notes) {
        if (pattern.notes.size() > std::numeric_limits<std::size_t>::max() - count)
            return false;
        count += pattern.notes.size();
    }

    // `nextId` is normalized to be above all existing model IDs. Reserving the
    // upper endpoint avoids wrapping a new musical ID to zero.
    const auto maxId = std::numeric_limits<Id>::max();
    return document.nextId != 0 && document.nextId <= maxId
        && count <= static_cast<std::size_t>(maxId - document.nextId);
}

/**
    Appends a complete duplicate to an otherwise unchanged document. This is
    intentionally append-only: the Rack row number identifies a runtime owner,
    so inserting in the middle would invalidate owners in neighbouring rows.
*/
bool appendDuplicate(Document& document, const Channel& source,
                     const std::vector<PatternNotesSnapshot>& notes) {
    if (document.channels.size() >= static_cast<std::size_t>(maxChannels)
        || !matchesSnapshotTopology(document, notes)
        || !canAllocateIds(document, notes))
        return false;

    Channel copy = source;
    copy.id = document.nextId++;
    const Id copyId = copy.id;
    document.channels.push_back(std::move(copy));

    for (std::size_t patternIndex = 0; patternIndex < document.patterns.size(); ++patternIndex) {
        Sequence sequence;
        sequence.channelId = copyId;
        sequence.notes = notes[patternIndex].notes;
        for (auto& note : sequence.notes)
            note.id = document.nextId++;
        document.patterns[patternIndex].sequences.push_back(std::move(sequence));
    }

    return true;
}

bool descriptionFromChannel(const Channel& channel, juce::PluginDescription& description) {
    if (channel.pluginDescription.empty())
        return false;

    const auto xml = juce::XmlDocument::parse(juce::String::fromUTF8(channel.pluginDescription.c_str()));
    return xml != nullptr && description.loadFromXml(*xml);
}

} // namespace

bool PrismProcessor::duplicateChannel(int channel) {
    if (recorder.isArmed()) {
        setStatus("Stop recording before duplicating a Rack channel.");
        return false;
    }

    Channel source;
    std::vector<PatternNotesSnapshot> notes;
    std::shared_ptr<juce::AudioPluginInstance> sourceInstance;
    Id sourceId = 0;
    std::uint64_t sourceGeneration = 0;
    std::uint64_t targetGeneration = 0;
    int targetRow = -1;
    bool hosted = false;
    juce::String rejected;

    {
        std::lock_guard lock(documentMutex);
        if (recorder.isArmed()) {
            // Do not create a concurrent undo/checkpoint during an armed take;
            // the recording transaction owns stagedRecordingNotes until disarm.
            rejected = "Stop recording before duplicating a Rack channel.";
        } else if (channel < 0 || channel >= static_cast<int>(document.channels.size())) {
            rejected = "Choose a valid Rack channel to duplicate.";
        } else if (document.channels.size() >= static_cast<std::size_t>(maxChannels)) {
            rejected = "The Rack is full (maximum 16 channels).";
        } else {
            targetRow = static_cast<int>(document.channels.size());
            source = document.channels[static_cast<std::size_t>(channel)];
            sourceId = source.id;
            notes = snapshotNotes(document, sourceId);
            hosted = source.destination == Destination::hosted;

            if (hosted) {
                sourceInstance = instruments[static_cast<std::size_t>(channel)];
                sourceGeneration = pluginLoadGenerations[static_cast<std::size_t>(channel)].load(std::memory_order_relaxed);
                // A not-yet-visible append row has no model entry to reserve. Its
                // generation nevertheless makes concurrent duplicate requests for
                // this same append slot mutually exclusive.
                targetGeneration = pluginLoadGenerations[static_cast<std::size_t>(targetRow)].fetch_add(1, std::memory_order_relaxed) + 1;
            }
        }
    }

    if (rejected.isNotEmpty()) {
        setStatus(rejected);
        return false;
    }

    const auto commitSample = [&]() {
        bool committed = false;
        {
            std::lock_guard lock(documentMutex);
            if (recorder.isArmed()
                || channel < 0 || channel >= static_cast<int>(document.channels.size())
                || document.channels[static_cast<std::size_t>(channel)].id != sourceId
                || static_cast<int>(document.channels.size()) != targetRow)
                return false;

            // Build all model data before publishing it. The sample data member
            // is shared_ptr<const>, so immutable PCM is deliberately shared,
            // while channel and note identities are new.
            if (!matchesSnapshotTopology(document, notes) || !canAllocateIds(document, notes))
                return false;
            undoHistory.push_back(RuntimeCheckpoint { document, instruments, activeChannel.load() });
            if (undoHistory.size() > 64)
                undoHistory.erase(undoHistory.begin());
            redoHistory.clear();
            if (!appendDuplicate(document, source, notes))
                return false;
            instruments[static_cast<std::size_t>(targetRow)].reset();
            publishLocked();
            committed = true;
        }
        return committed;
    };

    if (!hosted) {
        if (!commitSample()) {
            setStatus("Channel duplication was cancelled because the Rack changed.");
            return false;
        }
        setStatus("Duplicated sample channel at the end of the Rack. Undo restores the prior Rack.");
        return true;
    }

#if PRISM_MIDI_FX
    juce::ignoreUnused(sourceInstance);
    setStatus("MIDI FX does not host Rack instruments to duplicate.");
    return false;
#else
    if (!sourceInstance) {
        setStatus("The hosted source has no live instrument state to duplicate.");
        return false;
    }

    // Capture the *current* live child state, rather than a possibly stale
    // document cache. The new child below receives this value before bus setup.
    juce::MemoryBlock childState;
    sourceInstance->getStateInformation(childState);
    std::vector<std::uint8_t> restoreState;
    if (childState.getSize() != 0) {
        const auto* first = static_cast<const std::uint8_t*>(childState.getData());
        restoreState.assign(first, first + childState.getSize());
    }

    juce::PluginDescription description;
    if (!descriptionFromChannel(source, description))
        sourceInstance->fillInPluginDescription(description);
    if (!description.isInstrument || description.pluginFormatName.isEmpty() || description.fileOrIdentifier.isEmpty()) {
        setStatus("The hosted source has no valid plug-in description to duplicate.");
        return false;
    }

    std::weak_ptr<int> alive = lifetime;
    const auto stillRequested = [this, alive, channel, targetRow, sourceId, sourceGeneration, targetGeneration] {
        if (alive.expired() || recorder.isArmed()
            || channel < 0 || channel >= maxChannels || targetRow < 0 || targetRow >= maxChannels)
            return false;
        std::lock_guard lock(documentMutex);
        return static_cast<int>(document.channels.size()) == targetRow
            && channel < static_cast<int>(document.channels.size())
            && document.channels[static_cast<std::size_t>(channel)].id == sourceId
            && pluginLoadGenerations[static_cast<std::size_t>(channel)].load(std::memory_order_relaxed) == sourceGeneration
            && pluginLoadGenerations[static_cast<std::size_t>(targetRow)].load(std::memory_order_relaxed) == targetGeneration;
    };

    setStatus("Duplicating " + description.name + "...");
    formatManager.createPluginInstanceAsync(description, currentSampleRate, std::max(1, preparedFrames),
        [this, alive, stillRequested, channel, targetRow, source, notes = std::move(notes), sourceId,
         sourceGeneration, targetGeneration, description, restoreState = std::move(restoreState)]
        (std::unique_ptr<juce::AudioPluginInstance> instance, const juce::String& error) mutable {
            if (alive.expired() || !stillRequested())
                return;
            if (!instance) {
                setStatus("Channel duplication failed: " + error);
                return;
            }

            juce::String detail;
            if (!configureHostedInstance(*instance, &restoreState, detail)) {
                if (stillRequested())
                    setStatus("Channel duplication failed: " + detail);
                return;
            }
            if (!stillRequested())
                return;

            std::shared_ptr<juce::AudioPluginInstance> duplicate(std::move(instance));
            bool committed = false;
            bool rejectedForRecording = false;
            {
                std::lock_guard lock(documentMutex);
                rejectedForRecording = recorder.isArmed();
                const bool requestIsCurrent = !rejectedForRecording
                    && static_cast<int>(document.channels.size()) == targetRow
                    && channel >= 0 && channel < static_cast<int>(document.channels.size())
                    && document.channels[static_cast<std::size_t>(channel)].id == sourceId
                    && pluginLoadGenerations[static_cast<std::size_t>(channel)].load(std::memory_order_relaxed) == sourceGeneration
                    && pluginLoadGenerations[static_cast<std::size_t>(targetRow)].load(std::memory_order_relaxed) == targetGeneration;
                if (requestIsCurrent && matchesSnapshotTopology(document, notes) && canAllocateIds(document, notes)) {
                    // The hidden candidate has configured successfully. Commit
                    // its document row, note copies, and distinct runtime owner
                    // in one publication/undo transaction only now.
                    Channel copy = source;
                    copy.pluginState = restoreState;
                    if (auto xml = description.createXml())
                        copy.pluginDescription = xml->toString().toStdString();
                    copy.pluginIdentifier = description.fileOrIdentifier.toStdString();

                    undoHistory.push_back(RuntimeCheckpoint { document, instruments, activeChannel.load() });
                    if (undoHistory.size() > 64)
                        undoHistory.erase(undoHistory.begin());
                    redoHistory.clear();
                    if (appendDuplicate(document, copy, notes)) {
                        instruments[static_cast<std::size_t>(targetRow)] = std::move(duplicate);
                        publishLocked();
                        committed = true;
                    }
                }
            }

            if (committed)
                setStatus("Duplicated hosted channel with an independent " + description.name + " runtime. Undo/Redo retains both runtimes." + detail);
            else if (rejectedForRecording)
                setStatus("Stop recording before duplicating a Rack channel.");
        });

    return true;
#endif
}

} // namespace prism
