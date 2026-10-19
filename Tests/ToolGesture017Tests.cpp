#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <iostream>
#include <memory>
#include <set>
#include <stdexcept>
#include <vector>

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess {
    static void setTool (PrismEditor& editor, int tool) { editor.tool = static_cast<PrismEditor::Tool> (tool); }
    static void setLastEditedLength (PrismEditor& editor, double length) { editor.lastEditedLength = length; }
    static double lastEditedLength (const PrismEditor& editor) { return editor.lastEditedLength; }
    static juce::Component* roll (PrismEditor& editor)
    {
        // PianoRoll is intentionally only forward-declared in the public header.
        for (int i = 0; i < editor.getNumChildComponents(); ++i)
            if (auto* child = editor.getChildComponent (i); child->getHeight() > 300)
                return child;
        return nullptr;
    }
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
    static juce::Point<float> notePoint (const PrismEditor& editor, const Note& note, float xInset = 4.0f)
    {
        return { 58.0f + static_cast<float> ((note.start - editor.viewBeat) * editor.zoomX) + xInset,
                 22.0f + static_cast<float> (editor.topPitch - note.pitch) * editor.rowHeight + editor.rowHeight * 0.5f };
    }
    static juce::Point<float> beatPoint (const PrismEditor& editor, double beat, int pitch)
    {
        return { 58.0f + static_cast<float> ((beat - editor.viewBeat) * editor.zoomX),
                 22.0f + static_cast<float> (editor.topPitch - pitch) * editor.rowHeight + editor.rowHeight * 0.5f };
    }
};
struct ProcessorTestAccess {
    static void install (PrismProcessor& processor, std::shared_ptr<juce::AudioPluginInstance> child)
    {
        processor.edit ([&] (Document& document) {
            processor.instruments[0] = child;
            document.channels[0].destination = Destination::hosted;
        }, false);
    }
};
}

static std::vector<prism::Note> notes (prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* sequence = prism::sequence (document, document.channels[0].id);
    return sequence != nullptr ? sequence->notes : std::vector<prism::Note> {};
}

static void replaceNotes (prism::PrismProcessor& processor, std::vector<prism::Note> value)
{
    processor.edit ([value = std::move (value)] (prism::Document& document) mutable {
        auto* sequence = prism::sequence (document, document.channels[0].id);
        sequence->notes.clear();
        for (auto& note : value) {
            note.id = document.nextId++;
            sequence->notes.push_back (note);
        }
    });
}

static juce::MouseEvent mouse (juce::Component& component, juce::Point<float> position,
                               juce::Point<float> down, int modifiers, bool dragged = false)
{
    const auto now = juce::Time::getCurrentTime();
    return { juce::Desktop::getInstance().getMainMouseSource(), position, juce::ModifierKeys (modifiers),
             1, 0, 0, 0, 0, &component, &component, now, down, now, 1, dragged };
}

static void writeSnapshot (juce::Component& component, const juce::File& destination)
{
    destination.deleteFile();
    const auto image = component.createComponentSnapshot (component.getLocalBounds(), true);
    juce::PNGImageFormat png;
    auto stream = destination.createOutputStream();
    check (stream != nullptr && png.writeImageToStream (image, *stream), "Could not write native gesture snapshot");
}

static int changedPixels (const juce::Image& left, const juce::Image& right)
{
    if (! left.isValid() || ! right.isValid() || left.getBounds() != right.getBounds()) return 0;
    int changed = 0;
    for (int y = 0; y < left.getHeight(); ++y)
        for (int x = 0; x < left.getWidth(); ++x)
            if (left.getPixelAt (x, y) != right.getPixelAt (x, y)) ++changed;
    return changed;
}

struct Fixture {
    Fixture()
    {
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native editor was not created");
        canvas = prism::EditorTestAccess::roll (*editor);
        check (canvas != nullptr, "Piano-roll component was not created");
    }
    ~Fixture()
    {
        processor.editorBeingDeleted (owner.get());
        owner.reset();
        processor.releaseResources();
    }
    prism::PrismProcessor processor;
    std::unique_ptr<juce::AudioProcessorEditor> owner;
    prism::PrismEditor* editor = nullptr;
    juce::Component* canvas = nullptr;
};

static void testPaintBrushAndTemplateLength()
{
    Fixture fixture;
    prism::EditorTestAccess::setLastEditedLength (*fixture.editor, 0.125);
    prism::EditorTestAccess::setTool (*fixture.editor, 1); // paint
    const auto from = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.0, 60);
    const auto to = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.75, 60);
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.canvas->mouseDown (mouse (*fixture.canvas, from, from, left));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, to, from, left, true));
    // A noisy repeated callback across the same path must not author duplicate cells.
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, from, from, left, true));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, to, from, left, true));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, to, from, 0, true));

    const auto painted = notes (fixture.processor);
    check (painted.size() == 4, "Paint sweep did not create one note at every snapped brush position");
    std::set<double> starts;
    for (const auto& note : painted) {
        starts.insert (note.start);
        check (std::abs (note.length - 0.125) < 1.0e-9, "Painted brush note ignored last edited sub-snap length");
    }
    check (starts.size() == painted.size(), "Paint sweep duplicated a snapped grid cell");
    fixture.processor.undo();
    check (notes (fixture.processor).empty(), "A complete paint sweep was not one undo transaction");

    replaceNotes (fixture.processor, { { 0, 0.0, 0.125, 64 } });
    prism::EditorTestAccess::refresh (*fixture.editor);
    prism::EditorTestAccess::setTool (*fixture.editor, 0); // pencil
    const auto source = notes (fixture.processor).front();
    const auto hit = prism::EditorTestAccess::notePoint (*fixture.editor, source);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, hit, hit, left));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, hit, hit, 0));
    check (std::abs (prism::EditorTestAccess::lastEditedLength (*fixture.editor) - 0.125) < 1.0e-9,
           "Clicking a 1/8-beat note lost its template duration under 1/4 snap");
    const auto blank = prism::EditorTestAccess::beatPoint (*fixture.editor, 1.0, 66);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, blank, blank, left));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, blank, blank, 0));
    const auto afterTemplate = notes (fixture.processor);
    const auto created = std::find_if (afterTemplate.begin(), afterTemplate.end(), [] (const auto& n) { return n.pitch == 66; });
    check (created != afterTemplate.end() && std::abs (created->length - 0.125) < 1.0e-9,
           "Pencil note after short template click did not retain 0.125-beat duration");
}

static void testSlicePreviewCommitAndBlankCancel (const juce::File& output)
{
    Fixture fixture;
    prism::Note upper; upper.start = 0.0; upper.length = 2.0; upper.pitch = 70; upper.velocity = 0.37f; upper.color = 5; upper.slide = true; upper.portamento = true; upper.muted = true; upper.pan = -0.4f;
    prism::Note lower; lower.start = 0.0; lower.length = 2.0; lower.pitch = 66; lower.velocity = 0.83f; lower.color = 2; lower.slide = false; lower.portamento = true; lower.muted = false; lower.pan = 0.2f;
    replaceNotes (fixture.processor, { upper, lower });
    prism::EditorTestAccess::refresh (*fixture.editor);
    prism::EditorTestAccess::setTool (*fixture.editor, 2); // slice
    const int left = juce::ModifierKeys::leftButtonModifier;
    const auto start = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.75, 73); // deliberately blank
    const auto end = prism::EditorTestAccess::beatPoint (*fixture.editor, 1.25, 63);
    const auto beforeImage = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, start, start, left));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, end, start, left, true));
    const auto previewImage = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    check (changedPixels (beforeImage, previewImage) > 20, "Slice drag did not paint a visible cut-line preview");
    writeSnapshot (*fixture.canvas, output.getChildFile ("CutLine-017.png"));
    check (notes (fixture.processor).size() == 2, "Slice preview authored a note before mouse-up");
    fixture.canvas->mouseUp (mouse (*fixture.canvas, end, start, 0, true));
    const auto sliced = notes (fixture.processor);
    check (sliced.size() == 4, "A blank-origin slice crossing two notes did not split both notes");
    for (const auto& original : std::vector<prism::Note> { upper, lower }) {
        int pieces = 0;
        for (const auto& candidate : sliced)
            if (candidate.pitch == original.pitch) {
                ++pieces;
                check (std::abs (candidate.velocity - original.velocity) < 1.0e-6f && candidate.color == original.color
                       && candidate.slide == original.slide && candidate.portamento == original.portamento
                       && candidate.muted == original.muted && std::abs (candidate.pan - original.pan) < 1.0e-6f,
                       "Slice failed to preserve a source note's native attributes");
            }
        check (pieces == 2, "Slice did not create exactly a head and tail for each crossed note");
    }
    fixture.processor.undo();
    check (notes (fixture.processor).size() == 2, "Multi-note slice was not one undo transaction");

    // A release after an empty, cancelled-looking line must never draw a note.
    const auto missA = prism::EditorTestAccess::beatPoint (*fixture.editor, 3.0, 80);
    const auto missB = prism::EditorTestAccess::beatPoint (*fixture.editor, 3.5, 79);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, missA, missA, left));
    fixture.canvas->mouseExit (mouse (*fixture.canvas, missB, missA, left, true));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, missB, missA, 0, true));
    check (notes (fixture.processor).size() == 2, "Blank slice/cancel mouse-leave path created or altered a note");
}

static void testMuteSweepAndToolCursor()
{
    Fixture fixture;
    prism::Note first; first.start = 0.0; first.length = 0.35; first.pitch = 60;
    prism::Note second; second.start = 0.5; second.length = 0.35; second.pitch = 60;
    replaceNotes (fixture.processor, { first, second });
    prism::EditorTestAccess::refresh (*fixture.editor);
    prism::EditorTestAccess::setTool (*fixture.editor, 5); // mute
    const auto a = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.05, 60);
    const auto b = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.75, 60);
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.canvas->mouseDown (mouse (*fixture.canvas, a, a, left));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, b, a, left, true));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, a, a, left, true));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, b, a, left, true));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, b, a, 0, true));
    const auto muted = notes (fixture.processor);
    check (muted.size() == 2 && std::all_of (muted.begin(), muted.end(), [] (const auto& n) { return n.muted; }),
           "Mute sweep did not toggle each crossed note exactly once");
    fixture.processor.undo();
    const auto unmuted = notes (fixture.processor);
    check (std::none_of (unmuted.begin(), unmuted.end(), [] (const auto& n) { return n.muted; }),
           "Mute sweep did not undo in one transaction");
    const auto count = notes (fixture.processor).size();
    const auto blank = prism::EditorTestAccess::beatPoint (*fixture.editor, 2.5, 60);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, blank, blank, left));
    fixture.canvas->mouseUp (mouse (*fixture.canvas, blank, blank, 0));
    check (notes (fixture.processor).size() == count, "Mute click in empty grid authored a note");

    fixture.canvas->mouseExit (mouse (*fixture.canvas, blank, blank, 0));
    fixture.canvas->mouseEnter (mouse (*fixture.canvas, blank, blank, 0));
    check (fixture.canvas->getMouseCursor() != juce::MouseCursor::NormalCursor,
           "Mouse leave/re-enter restored the normal cursor instead of the active custom tool cursor");
}

class AuditionProbe final : public juce::AudioPluginInstance {
public:
    AuditionProbe() : AudioPluginInstance (BusesProperties().withOutput ("Output", juce::AudioChannelSet::stereo(), true)) {}
    std::array<bool, 128> held {};
    std::vector<std::pair<int, float>> onsets;
    const juce::String getName() const override { return "Audition gesture probe"; }
    void fillInPluginDescription (juce::PluginDescription& description) const override { description.name = getName(); description.isInstrument = true; description.pluginFormatName = "Test"; }
    void prepareToPlay (double, int) override {}
    void releaseResources() override {}
    void processBlock (juce::AudioBuffer<float>& audio, juce::MidiBuffer& midi) override
    {
        audio.clear();
        for (const auto item : midi) {
            const auto message = item.getMessage();
            if (message.isNoteOn()) { held[(size_t) message.getNoteNumber()] = true; onsets.emplace_back (message.getNoteNumber(), message.getFloatVelocity()); }
            if (message.isNoteOff()) held[(size_t) message.getNoteNumber()] = false;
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

static void render (prism::PrismProcessor& processor)
{
    juce::AudioBuffer<float> audio (2, 128);
    juce::MidiBuffer midi;
    processor.processBlock (audio, midi);
}

static void testAuditionSweepUsesNotePitchVelocityAndDoesNotDraw()
{
#if PRISM_MIDI_FX
    // MIDI-FX builds have no hosted-instrument render path; model non-authoring is
    // still covered by the other true mouse gesture tests.
    return;
#else
    Fixture fixture;
    auto probe = std::make_shared<AuditionProbe>();
    prism::ProcessorTestAccess::install (fixture.processor, probe);
    prism::Note low; low.start = 0.5; low.length = 0.30; low.pitch = 60; low.velocity = 0.31f;
    prism::Note high; high.start = 1.0; high.length = 0.30; high.pitch = 64; high.velocity = 0.77f;
    replaceNotes (fixture.processor, { low, high });
    fixture.processor.setFollowHost (false);
    fixture.processor.prepareToPlay (48000.0, 128);
    render (fixture.processor);
    prism::EditorTestAccess::refresh (*fixture.editor);
    prism::EditorTestAccess::setTool (*fixture.editor, 6); // audition
    const int left = juce::ModifierKeys::leftButtonModifier;
    const auto blank = prism::EditorTestAccess::beatPoint (*fixture.editor, 0.10, 60);
    const auto first = prism::EditorTestAccess::notePoint (*fixture.editor, notes (fixture.processor)[0]);
    const auto second = prism::EditorTestAccess::notePoint (*fixture.editor, notes (fixture.processor)[1]);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, blank, blank, left));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, first, blank, left, true));
    render (fixture.processor);
    check (probe->held[60] && ! probe->onsets.empty() && probe->onsets.back().first == 60
           && std::abs (probe->onsets.back().second - 0.31f) < 0.02f,
           "Audition sweep failed to issue note-on with crossed note pitch/velocity");
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, second, blank, left, true));
    render (fixture.processor);
    check (! probe->held[60] && probe->held[64] && probe->onsets.back().first == 64
           && std::abs (probe->onsets.back().second - 0.77f) < 0.02f,
           "Audition sweep failed to release prior note or use next note velocity");
    fixture.canvas->mouseUp (mouse (*fixture.canvas, second, blank, 0, true));
    render (fixture.processor);
    check (! probe->held[64], "Audition mouse-up failed to issue note-off");
    check (notes (fixture.processor).size() == 2, "Audition gesture authored a piano-roll note");
#endif
}

int main (int argc, char** argv)
{
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/prism-tool-gesture017-output");
        output.createDirectory();
        testPaintBrushAndTemplateLength();
        testSlicePreviewCommitAndBlankCancel (output);
        testMuteSweepAndToolCursor();
        testAuditionSweepUsesNotePitchVelocityAndDoesNotDraw();
        std::cout << "ToolGesture017Tests: real paint, slice, mute, audition, cursor, and sub-snap template gestures passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "ToolGesture017Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
