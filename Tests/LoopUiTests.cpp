#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <cmath>
#include <iostream>
#include <stdexcept>

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess
{
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
    static void select (PrismEditor& editor, Id first, Id second)
    {
        editor.selected.clear();
        editor.selected.insert (first);
        editor.selected.insert (second);
    }
    static bool loopSelected (PrismEditor& editor) { return editor.setLoopToSelectedNotes(); }
    static void nativeCustomRange (PrismEditor& editor, const juce::String& start, const juce::String& end)
    {
        editor.showLoopRangeDialog();
        check (editor.activeDialog != nullptr, "Custom loop dialog was not editor-owned");
        auto* startField = editor.activeDialog->getTextEditor ("amount");
        auto* endField = editor.activeDialog->getTextEditor ("second");
        check (startField != nullptr && endField != nullptr, "Custom loop dialog lacks native beat fields");
        startField->setText (start, false);
        endField->setText (end, false);
        editor.finishEmbeddedDialog (1);
    }
    static void moveHorizontalScrollBar (PrismEditor& editor, double beat)
    {
        editor.horizontalZoomIsFit = false;
        editor.updateHorizontalScrollBar();
        editor.scrollBarMoved (&editor.horizontalScrollBar, beat);
    }
    static double viewBeat (const PrismEditor& editor) { return editor.viewBeat; }
    static bool isNativeHorizontalScrollBarPresent (const PrismEditor& editor)
    {
        return ! editor.horizontalScrollBar.isVertical() && editor.horizontalScrollBar.getHeight() > 0
            && editor.horizontalScrollBar.getWidth() == editor.getWidth() - 58;
    }
    static void setRackBars (PrismEditor& editor, int bars) { editor.setRackBars (bars); }
    static void setRackPage (PrismEditor& editor, int page) { editor.setRackStepPage (page); }
    static void fillEveryTwoSteps (PrismEditor& editor, int channel) { editor.fillRackSteps (channel, 2); }
    static void showRack (PrismEditor& editor) { editor.rackShown = true; editor.resized(); }
    static int rackBars (const PrismEditor& editor) { return editor.rackBars; }
    static int rackPage (const PrismEditor& editor) { return editor.rackStepPage; }
};
}

static std::vector<prism::Note> activeNotes (const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    if (const auto* sequence = prism::sequence (document, document.channels[0].id)) return sequence->notes;
    return {};
}

int main (int argc, char** argv)
{
    try
    {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/PrismRoll-loop-ui-tests");
        output.createDirectory();

        prism::PrismProcessor processor;
        prism::Id firstId = 0, secondId = 0;
        processor.edit ([&] (prism::Document& document)
        {
            auto* sequence = prism::sequence (document, document.channels[0].id);
            sequence->notes.clear();
            prism::activePattern (document)->length = 16.0;
            prism::Note first;
            first.id = document.nextId++; first.start = 2.0; first.length = 1.0; first.pitch = 60;
            sequence->notes.push_back (first); firstId = first.id;
            prism::Note second;
            second.id = document.nextId++; second.start = 6.0; second.length = 1.5; second.pitch = 67;
            sequence->notes.push_back (second); secondId = second.id;
        });

        std::unique_ptr<juce::AudioProcessorEditor> owner (processor.createEditorIfNeeded());
        auto& editor = dynamic_cast<prism::PrismEditor&> (*owner);
        prism::EditorTestAccess::refresh (editor);

        // The contained native dialog fields set only playback range: no score or
        // pattern-length edit is permitted for a custom loop.
        const auto beforeNativeFields = activeNotes (processor);
        const auto beforePatternLength = prism::activePattern (processor.getDocument())->length;
        prism::EditorTestAccess::nativeCustomRange (editor, "1.5", "5.25");
        check (processor.getLoopMode() == prism::PrismProcessor::LoopMode::custom, "Native loop fields did not select custom loop mode");
        check (std::abs (processor.getLoopStart() - 1.5) < 1.0e-9 && std::abs (processor.getLoopEnd() - 5.25) < 1.0e-9,
               "Native loop fields did not set the requested beat range");
        check (activeNotes (processor).size() == beforeNativeFields.size()
                   && std::abs (prism::activePattern (processor.getDocument())->length - beforePatternLength) < 1.0e-9,
               "Custom loop fields changed authored notes or pattern length");

        prism::EditorTestAccess::select (editor, firstId, secondId);
        check (prism::EditorTestAccess::loopSelected (editor), "Loop selected notes was unavailable");
        check (std::abs (processor.getLoopStart() - 2.0) < 1.0e-9 && std::abs (processor.getLoopEnd() - 7.5) < 1.0e-9,
               "Loop selected notes did not use the selected musical span");
        const auto afterLoopSelection = activeNotes (processor);
        check (afterLoopSelection.size() == beforeNativeFields.size()
                   && afterLoopSelection[0].id == beforeNativeFields[0].id
                   && afterLoopSelection[1].id == beforeNativeFields[1].id,
               "Loop selected notes trimmed or rewrote the score");

        prism::EditorTestAccess::moveHorizontalScrollBar (editor, 3.0);
        check (prism::EditorTestAccess::isNativeHorizontalScrollBarPresent (editor), "Piano roll lacks a native horizontal JUCE scrollbar");
        check (std::abs (prism::EditorTestAccess::viewBeat (editor) - 3.0) < 1.0e-9,
               "Horizontal scrollbar did not pan viewBeat");

        // Rack length is a display/edit scope, independent of piano-roll panning.
        processor.edit ([] (prism::Document& document)
        {
            prism::sequence (document, document.channels[0].id)->notes.clear();
            prism::activePattern (document)->length = 4.0;
        });
        prism::EditorTestAccess::refresh (editor);
        prism::EditorTestAccess::setRackBars (editor, 8);
        prism::EditorTestAccess::setRackPage (editor, 7);
        prism::EditorTestAccess::fillEveryTwoSteps (editor, 0);
        const auto filled = activeNotes (processor);
        check (prism::EditorTestAccess::rackBars (editor) == 8 && prism::EditorTestAccess::rackPage (editor) == 7,
               "Rack 8-bar length/page controls did not retain the selected page");
        check (prism::activePattern (processor.getDocument())->length >= 32.0, "Rack 8-bar selection did not extend a four-bar pattern to 32 beats");
        check (filled.size() == 64, "Fill every 2 steps did not create one eighth-note hit across all 8 bars");
        check (std::abs (filled.back().start - 31.5) < 0.001, "Rack fill used the wrong final 8-bar sixteenth position");

        prism::EditorTestAccess::showRack (editor);
        const auto image = editor.createComponentSnapshot (editor.getLocalBounds(), true);
        const auto preview = output.getChildFile ("Loop-Rack-8bar-Preview.png");
        preview.deleteFile();
        auto stream = preview.createOutputStream();
        juce::PNGImageFormat png;
        check (stream != nullptr && png.writeImageToStream (image, *stream), "Could not write loop/rack native preview");

        processor.editorBeingDeleted (owner.get());
        owner.reset();
        std::cout << "LoopUiTests: native loop fields, selected-loop score preservation, JUCE horizontal scroll pan, and 8-bar rack fill passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "LoopUiTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
