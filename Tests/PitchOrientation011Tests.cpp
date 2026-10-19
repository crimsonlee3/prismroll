#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <array>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess
{
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
    static juce::Component* roll (PrismEditor& editor)
    {
        // PianoRoll is intentionally forward-declared in PluginEditor.h, so
        // discover the concrete child without depending on its private type.
        for (int index = 0; index < editor.getNumChildComponents(); ++index)
            if (auto* child = editor.getChildComponent (index); child->getHeight() > 300)
                return child;
        return nullptr;
    }
    static void setViewport (PrismEditor& editor, int topPitch, int rowHeight, double viewBeat, float zoomX)
    {
        editor.topPitch = topPitch;
        editor.rowHeight = rowHeight;
        editor.horizontalZoomIsFit = false;
        editor.viewBeat = viewBeat;
        editor.zoomX = zoomX;
        editor.updateHorizontalScrollBar();
        editor.repaint();
    }
    static juce::Point<float> gridPoint (const PrismEditor& editor, double beat, int pitch, float xInset = 7.0f)
    {
        return { 58.0f + static_cast<float> ((beat - editor.viewBeat) * editor.zoomX) + xInset,
                 22.0f + static_cast<float> (editor.topPitch - pitch) * editor.rowHeight + editor.rowHeight * 0.5f };
    }
    static juce::Point<float> keyboardPoint (const PrismEditor& editor, int pitch)
    {
        return { 18.0f, 22.0f + static_cast<float> (editor.topPitch - pitch) * editor.rowHeight + editor.rowHeight * 0.5f };
    }
    static bool selected (const PrismEditor& editor, Id id) { return editor.selected.contains (id); }
};

struct ProcessorTestAccess
{
    static void install (PrismProcessor& processor, std::shared_ptr<juce::AudioPluginInstance> child)
    {
        processor.edit ([&] (Document& document) {
            processor.instruments[0] = std::move (child);
            document.channels[0].destination = Destination::hosted;
        }, false);
    }
};
} // namespace prism

class FakeAudioPluginInstance final : public juce::AudioPluginInstance
{
public:
    FakeAudioPluginInstance()
        : AudioPluginInstance (BusesProperties().withOutput ("Output", juce::AudioChannelSet::stereo(), true)) {}

    std::array<bool, 128> held {};
    std::vector<int> onsets;

    void clearObservedMidi()
    {
        held.fill (false);
        onsets.clear();
    }

    const juce::String getName() const override { return "Pitch orientation MIDI probe"; }
    void fillInPluginDescription (juce::PluginDescription& description) const override
    {
        description.name = getName();
        description.isInstrument = true;
        description.pluginFormatName = "Test";
    }
    void prepareToPlay (double, int) override {}
    void releaseResources() override {}
    void processBlock (juce::AudioBuffer<float>& audio, juce::MidiBuffer& midi) override
    {
        audio.clear();
        for (const auto item : midi)
        {
            const auto message = item.getMessage();
            if (message.isAllNotesOff() || message.isAllSoundOff()) held.fill (false);
            else if (message.isNoteOn())
            {
                held[static_cast<std::size_t> (message.getNoteNumber())] = true;
                onsets.push_back (message.getNoteNumber());
            }
            else if (message.isNoteOff()) held[static_cast<std::size_t> (message.getNoteNumber())] = false;
        }
    }
    bool hasEditor() const override { return false; }
    juce::AudioProcessorEditor* createEditor() override { return nullptr; }
    bool acceptsMidi() const override { return true; }
    bool producesMidi() const override { return false; }
    double getTailLengthSeconds() const override { return 0.0; }
    int getNumPrograms() override { return 1; }
    int getCurrentProgram() override { return 0; }
    void setCurrentProgram (int) override {}
    const juce::String getProgramName (int) override { return {}; }
    void changeProgramName (int, const juce::String&) override {}
    void getStateInformation (juce::MemoryBlock&) override {}
    void setStateInformation (const void*, int) override {}
};

static juce::MouseEvent mouse (juce::Component& component, juce::Point<float> position,
                               juce::Point<float> down, int modifiers)
{
    const auto now = juce::Time::getCurrentTime();
    return { juce::Desktop::getInstance().getMainMouseSource(), position, juce::ModifierKeys (modifiers),
             1, 0, 0, 0, 0, &component, &component, now, down, now, 1, false };
}

static std::vector<prism::Note> notes (const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    if (const auto* sequence = prism::sequence (document, document.channels[0].id)) return sequence->notes;
    return {};
}

static const prism::Note& noteWithPitch (const std::vector<prism::Note>& value, int pitch)
{
    const auto found = std::find_if (value.begin(), value.end(), [pitch] (const prism::Note& note) { return note.pitch == pitch; });
    check (found != value.end(), "Canvas click did not author the expected MIDI pitch ID");
    return *found;
}

struct Fixture
{
    Fixture()
    {
        probe = std::make_shared<FakeAudioPluginInstance>();
        prism::ProcessorTestAccess::install (processor, probe);
        processor.setFollowHost (false);
        processor.setLocalPlaying (false);
        processor.prepareToPlay (48000.0, 128);
        render(); // Adopt the hosted-instrument graph before issuing native canvas events.
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native PrismEditor was not created");
        prism::EditorTestAccess::refresh (*editor);
        canvas = prism::EditorTestAccess::roll (*editor);
        check (canvas != nullptr, "Piano-roll canvas was not created");
    }

    ~Fixture()
    {
        processor.editorBeingDeleted (owner.get());
        owner.reset();
        processor.releaseResources();
    }

    void render()
    {
        juce::MidiBuffer midi;
        processor.processBlock (audio, midi);
    }

    prism::PrismProcessor processor;
    juce::AudioBuffer<float> audio { 2, 128 };
    std::shared_ptr<FakeAudioPluginInstance> probe;
    std::unique_ptr<juce::AudioProcessorEditor> owner;
    prism::PrismEditor* editor = nullptr;
    juce::Component* canvas = nullptr;
};

static void createNote (Fixture& fixture, juce::Point<float> point)
{
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.canvas->mouseDown (mouse (*fixture.canvas, point, point, left));
    fixture.render();
    fixture.canvas->mouseUp (mouse (*fixture.canvas, point, point, 0));
    fixture.render();
}

static void clickExistingNote (Fixture& fixture, const prism::Note& note)
{
    const auto point = prism::EditorTestAccess::gridPoint (*fixture.editor, note.start, note.pitch);
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.canvas->mouseDown (mouse (*fixture.canvas, point, point, left));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, point, point, 0));
}

static void auditionKeyboardRow (Fixture& fixture, int expectedPitch)
{
    const auto point = prism::EditorTestAccess::keyboardPoint (*fixture.editor, expectedPitch);
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.canvas->mouseDown (mouse (*fixture.canvas, point, point, left));
    fixture.render();
    check (fixture.probe->held[static_cast<std::size_t> (expectedPitch)],
           "Piano-key press did not reach hosted instrument at its displayed MIDI pitch");
    fixture.canvas->mouseUp (mouse (*fixture.canvas, point, point, 0));
    fixture.render();
    check (! fixture.probe->held[static_cast<std::size_t> (expectedPitch)],
           "Piano-key release did not reach hosted instrument at its displayed MIDI pitch");
}

static void testHigherPitchIsHigherOnNativeCanvasAndHostedKeyboard()
{
#if PRISM_MIDI_FX
    // MIDI-FX has no hosted-instrument render path; the target AU instrument uses the ordinary build.
    return;
#else
    Fixture fixture;
    constexpr int highPitch = 92;
    constexpr int lowPitch = 72;

    // The source-derived viewport deliberately leaves both rows in the editable grid,
    // outside the ruler and velocity lane. These are real PianoRoll::mouseDown calls.
    prism::EditorTestAccess::setViewport (*fixture.editor, 100, 17, 0.0, 76.0f);
    const auto upper = prism::EditorTestAccess::gridPoint (*fixture.editor, 0.5, highPitch);
    const auto lower = prism::EditorTestAccess::gridPoint (*fixture.editor, 1.5, lowPitch);
    check (upper.y < lower.y, "Test fixture did not put the higher MIDI row above the lower row");

    createNote (fixture, upper);
    createNote (fixture, lower);
    const auto created = notes (fixture.processor);
    check (created.size() == 2, "Two blank native grid clicks did not create exactly two notes");
    const auto& highNote = noteWithPitch (created, highPitch);
    const auto& lowNote = noteWithPitch (created, lowPitch);
    check (highNote.start < lowNote.start, "Upper and lower native clicks lost their independent grid columns");

    // Re-map the vertical viewport and zoom while retaining both rows. Clicking a
    // visual note must hit its noteRectangle rather than create a third note.
    prism::EditorTestAccess::setViewport (*fixture.editor, 104, 11, 0.25, 105.0f);
    const auto remappedHigh = prism::EditorTestAccess::gridPoint (*fixture.editor, highNote.start, highNote.pitch);
    const auto remappedLow = prism::EditorTestAccess::gridPoint (*fixture.editor, lowNote.start, lowNote.pitch);
    check (remappedHigh.y < remappedLow.y, "Vertical viewport/zoom inverted high and low note rows");
    clickExistingNote (fixture, highNote);
    check (notes (fixture.processor).size() == 2 && prism::EditorTestAccess::selected (*fixture.editor, highNote.id),
           "Higher note's visible rectangle no longer hits the authored note after vertical viewport/zoom");
    clickExistingNote (fixture, lowNote);
    check (notes (fixture.processor).size() == 2 && prism::EditorTestAccess::selected (*fixture.editor, lowNote.id),
           "Lower note's visible rectangle no longer hits the authored note after vertical viewport/zoom");
    fixture.render(); // Drain the rectangle-hit previews before observing keyboard MIDI.

    fixture.probe->clearObservedMidi();
    auditionKeyboardRow (fixture, highPitch);
    auditionKeyboardRow (fixture, lowPitch);
    check (fixture.probe->onsets == std::vector<int> { highPitch, lowPitch },
           "Top and bottom piano-key rows emitted reversed or substituted hosted MIDI pitches");
#endif
}

int main()
{
    try
    {
        juce::ScopedJuceInitialiser_GUI gui;
        testHigherPitchIsHigherOnNativeCanvasAndHostedKeyboard();
        std::cout << "PitchOrientation011Tests: native upper/lower creation, remapped note rectangles, and hosted piano-key MIDI ordering passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "PitchOrientation011Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
