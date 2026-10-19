#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess {
    static void showRack (PrismEditor& editor) { editor.rackShown = true; editor.resized(); }
    static juce::Component* rack (PrismEditor& editor)
    {
        // ChannelRack is forward-declared in PluginEditor.h; locate its real
        // child component without depending on its implementation-only type.
        for (int i = 0; i < editor.getNumChildComponents(); ++i)
            if (auto* child = editor.getChildComponent (i);
                child->isVisible() && child->getY() > 0 && child->getY() < 80 && child->getHeight() >= 100)
                return child;
        return nullptr;
    }
    static int rackBars (const PrismEditor& editor) { return editor.rackBars; }
    static int rackSteps (const PrismEditor& editor) { return editor.rackStepCount(); }
    static void setPage (PrismEditor& editor, int page) { editor.setRackStepPage (page); }
    static int page (const PrismEditor& editor) { return editor.rackStepPage; }
    static void openPitchSettings (PrismEditor& editor, int channel) { editor.showChannelPitchDialog (channel); }
    static juce::AlertWindow* dialog (PrismEditor& editor) { return editor.activeDialog.get(); }
    static void finishDialog (PrismEditor& editor, int result) { editor.finishEmbeddedDialog (result); }
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
};
}

static juce::MouseEvent mouse (juce::Component& component, juce::Point<float> position,
                               juce::Point<float> down, int modifiers)
{
    const auto now = juce::Time::getCurrentTime();
    return { juce::Desktop::getInstance().getMainMouseSource(), position, juce::ModifierKeys (modifiers),
             1, 0, 0, 0, 0, &component, &component, now, down, now, 1, false };
}

static std::vector<prism::Note> notes (prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* sequence = prism::sequence (document, document.channels[0].id);
    return sequence != nullptr ? sequence->notes : std::vector<prism::Note> {};
}

static bool hasStart (const std::vector<prism::Note>& source, double start)
{
    return std::any_of (source.begin(), source.end(), [start] (const auto& note) { return std::abs (note.start - start) < 0.02; });
}

static void snapshot (juce::Component& component, const juce::File& file)
{
    file.deleteFile();
    auto stream = file.createOutputStream();
    juce::PNGImageFormat png;
    const auto image = component.createComponentSnapshot (component.getLocalBounds(), true);
    check (stream != nullptr && png.writeImageToStream (image, *stream), "Unable to save native rack screenshot");
}

struct Fixture {
    Fixture()
    {
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native editor missing");
        prism::EditorTestAccess::showRack (*editor);
        rack = prism::EditorTestAccess::rack (*editor);
        check (rack != nullptr && rack->isVisible(), "Native channel rack missing or hidden");
    }
    ~Fixture()
    {
        processor.editorBeingDeleted (owner.get());
        owner.reset();
    }
    prism::PrismProcessor processor;
    std::unique_ptr<juce::AudioProcessorEditor> owner;
    prism::PrismEditor* editor = nullptr;
    juce::Component* rack = nullptr;
};

static juce::Point<float> lengthButton (int bars)
{
    const int slot = bars == 1 ? 0 : bars == 2 ? 1 : bars == 4 ? 2 : 3;
    return { static_cast<float> (169 + slot * 24), 6.0f };
}

static juce::Point<float> exactStepPoint (juce::Component& rack, int visibleSteps, int inWindow)
{
    constexpr int stepsStart = 338;
    const int available = std::max (1, rack.getWidth() - stepsStart);
    const auto gapsBefore = [] (int step) { return (step / 4 - step / 16) * 2 + (step / 16) * 6; };
    const float width = static_cast<float> (available - gapsBefore (visibleSteps - 1)) / visibleSteps;
    return { stepsStart + (inWindow + 0.5f) * width + gapsBefore (inWindow), 36.0f };
}

static int visibleStepsForWidth (const juce::Component& rack, int requested)
{
    constexpr int stepsStart = 338, minimumCell = 7;
    const int available = std::max (0, rack.getWidth() - stepsStart);
    for (const int bars : { 8, 4, 2, 1 })
        if (bars * 16 <= requested && bars * 16 * minimumCell + bars * 3 * 2 + (bars - 1) * 6 <= available)
            return bars * 16;
    return 16;
}

static void testFullSpanModeAndLastBarCells (const juce::File& output)
{
    Fixture fixture;
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.processor.edit ([] (prism::Document& document) {
        auto* pattern = prism::activePattern (document);
        pattern->length = 1.0;
        auto* sequence = prism::sequence (document, document.channels[0].id);
        sequence->notes.clear();
        prism::Note zero; zero.id = document.nextId++; zero.start = 0.0; zero.length = 0.2; zero.pitch = 60;
        sequence->notes.push_back (zero);
    });
    prism::EditorTestAccess::refresh (*fixture.editor);

    fixture.rack->mouseDown (mouse (*fixture.rack, lengthButton (2), lengthButton (2), left));
    check (prism::EditorTestAccess::rackBars (*fixture.editor) == 2 && prism::EditorTestAccess::rackSteps (*fixture.editor) == 32,
           "2-bar rack mode did not expose the full 32-cell timeline");
    const int visible2 = visibleStepsForWidth (*fixture.rack, 32);
    check (visible2 == 32, "2-bar rack mode was unnecessarily paged despite fitting in one view");
    fixture.rack->mouseDown (mouse (*fixture.rack, exactStepPoint (*fixture.rack, visible2, 31), exactStepPoint (*fixture.rack, visible2, 31), left));
    check (hasStart (notes (fixture.processor), 31 * 0.25), "Last cell of 2-bar rack was not independently clickable");
    check (hasStart (notes (fixture.processor), 0.0), "Clicking a later rack cell changed the time-zero step");

    fixture.rack->mouseDown (mouse (*fixture.rack, lengthButton (4), lengthButton (4), left));
    check (prism::EditorTestAccess::rackBars (*fixture.editor) == 4 && prism::EditorTestAccess::rackSteps (*fixture.editor) == 64,
           "4-bar rack mode did not expose the full 64-cell timeline");
    const int visible4 = visibleStepsForWidth (*fixture.rack, 64);
    check (visible4 == 64, "4-bar rack mode was unnecessarily paged despite fitting in one view");
    fixture.rack->mouseDown (mouse (*fixture.rack, exactStepPoint (*fixture.rack, visible4, 63), exactStepPoint (*fixture.rack, visible4, 63), left));
    check (hasStart (notes (fixture.processor), 63 * 0.25), "Last cell of 4-bar rack was not independently clickable");
    check (hasStart (notes (fixture.processor), 0.0), "4-bar last-cell toggle changed the time-zero step");
    snapshot (*fixture.rack, output.getChildFile ("Rack-4Bar-017.png"));
}

static void testEightBarFitAndSafePaging (const juce::File& output)
{
    Fixture fixture;
    // Eight grouped bars need room for real beat/bar gaps. At default width the
    // new dedicated grouping test checks four visible bars; a wider view fits all eight.
    fixture.editor->setSize (1600, 780);
    prism::EditorTestAccess::showRack (*fixture.editor);
    const int left = juce::ModifierKeys::leftButtonModifier;
    fixture.rack->mouseDown (mouse (*fixture.rack, lengthButton (8), lengthButton (8), left));
    check (prism::EditorTestAccess::rackBars (*fixture.editor) == 8 && prism::EditorTestAccess::rackSteps (*fixture.editor) == 128,
           "8-bar mode did not retain all 128 sixteenth cells");
    const int visible8 = visibleStepsForWidth (*fixture.rack, 128);
    check (visible8 == 128, "8-bar rack did not fit all cells when width met WindowCellMin");
    fixture.rack->mouseDown (mouse (*fixture.rack, exactStepPoint (*fixture.rack, visible8, 127), exactStepPoint (*fixture.rack, visible8, 127), left));
    check (hasStart (notes (fixture.processor), 127 * 0.25), "Eight-bar final cell was not independently clickable");
    snapshot (*fixture.rack, output.getChildFile ("Rack-8Bar-017.png"));

    const auto beforeShrink = notes (fixture.processor);
    fixture.editor->setSize (520, 780);
    prism::EditorTestAccess::showRack (*fixture.editor);
    const int narrowVisible = visibleStepsForWidth (*fixture.rack, 128);
    check (narrowVisible >= 16 && narrowVisible < 128, "Narrow rack did not create a full-group page window");
    prism::EditorTestAccess::setPage (*fixture.editor, 1);
    check (prism::EditorTestAccess::page (*fixture.editor) == 1, "Rack page did not advance on narrower view");
    fixture.rack->mouseDown (mouse (*fixture.rack, exactStepPoint (*fixture.rack, narrowVisible, narrowVisible - 1), exactStepPoint (*fixture.rack, narrowVisible, narrowVisible - 1), left));
    check (hasStart (notes (fixture.processor), (16 + narrowVisible - 1) * 0.25), "Narrow rack page did not address its later window independently");

    fixture.rack->mouseDown (mouse (*fixture.rack, lengthButton (2), lengthButton (2), left));
    const auto afterShrink = notes (fixture.processor);
    check (hasStart (afterShrink, 127 * 0.25), "Reducing display length destructively removed an out-of-window rack step");
    check (hasStart (afterShrink, 0.0) == hasStart (beforeShrink, 0.0), "Changing display length rewrote time-zero step state");
    const auto document = fixture.processor.getDocument();
    check (prism::activePattern (document)->length >= 32.0, "Reducing rack display length destructively shortened the pattern");
}

static void testOwnedPitchSettingsDialogAndSingleUndo()
{
    Fixture fixture;
    // This true right-click uses the rack row. Dismiss the native popup before
    // opening its owned dialog deterministically in the test harness.
    const auto row = juce::Point<float> (80.0f, 36.0f);
    fixture.rack->mouseDown (mouse (*fixture.rack, row, row, juce::ModifierKeys::rightButtonModifier));
    juce::PopupMenu::dismissAllActiveMenus();

    prism::EditorTestAccess::openPitchSettings (*fixture.editor, 0);
    auto* dialog = prism::EditorTestAccess::dialog (*fixture.editor);
    check (dialog != nullptr && dialog->getParentComponent() == fixture.editor,
           "Pitch settings dialog is not owned by the plug-in editor");
    auto* amount = dynamic_cast<juce::Label*> (dialog->getCustomComponent (0));
    auto* root = dialog->getTextEditor ("second");
    check (amount != nullptr && root != nullptr, "Owned pitch settings dialog omitted editable transpose/scale fields");
    amount->showEditor();
    check (amount->getCurrentTextEditor() != nullptr, "Numeric transpose field did not enter typed editing");
    amount->getCurrentTextEditor()->setText ("+12", false);
    amount->hideEditor (false);
    root->setText ("D", false);
    prism::EditorTestAccess::finishDialog (*fixture.editor, 3); // Major
    auto document = fixture.processor.getDocument();
    const auto& channel = document.channels[0];
    check (channel.transposeSemitones == 12 && channel.scaleMapping == prism::major && channel.scaleRoot == 2,
           "Pitch settings did not apply +12 and D-major scale fields");
    fixture.processor.undo();
    document = fixture.processor.getDocument();
    const auto& restored = document.channels[0];
    check (restored.transposeSemitones == 0 && restored.scaleMapping == prism::off && restored.scaleRoot == 0,
           "Pitch settings apply was not a single undoable operation");
}

int main (int argc, char** argv)
{
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/prism-rack-grid017-output");
        output.createDirectory();
        testFullSpanModeAndLastBarCells (output);
        testEightBarFitAndSafePaging (output);
        testOwnedPitchSettingsDialogAndSingleUndo();
        std::cout << "RackGrid017Tests: 2/4/8-bar native rack cells, paging, snapshots, and owned pitch settings passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "RackGrid017Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
