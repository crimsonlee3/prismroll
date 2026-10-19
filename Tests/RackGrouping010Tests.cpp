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
        // ChannelRack is implementation-only; test the real child through the
        // editor's existing friendly access instead of exposing rack internals.
        for (int i = 0; i < editor.getNumChildComponents(); ++i)
            if (auto* child = editor.getChildComponent (i);
                child->isVisible() && child->getY() > 0 && child->getY() < 80 && child->getHeight() >= 100)
                return child;
        return nullptr;
    }
    static int rackBars (const PrismEditor& editor) { return editor.rackBars; }
    static void setPage (PrismEditor& editor, int page) { editor.setRackStepPage (page); }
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

struct GridLayout {
    static constexpr int stepsStart = 338;
    static constexpr int stepsPerBeat = 4;
    static constexpr int stepsPerBar = 16;
    static constexpr int beatGap = 2;
    static constexpr int barGap = 6;
    static constexpr int minimumCell = 7;

    explicit GridLayout (const juce::Component& rack, int requestedBars, int firstStepIn)
        : firstStep (firstStepIn)
    {
        const auto available = std::max (0, rack.getWidth() - stepsStart);
        for (const auto bars : { 8, 4, 2, 1 })
            if (bars <= requestedBars && minimumWidth (bars) <= available)
            {
                visibleSteps = bars * stepsPerBar;
                break;
            }
        // Gaps exist only between cells; the last cell reaches the grid edge.
        const auto pitchSpace = std::max (1, available - gapsBefore (visibleSteps - 1));
        cellWidth = (float) pitchSpace / (float) visibleSteps;
    }

    static int minimumWidth (int bars)
    {
        return bars * stepsPerBar * minimumCell
               + bars * (stepsPerBar / stepsPerBeat - 1) * beatGap
               + std::max (0, bars - 1) * barGap;
    }

    int gapsBefore (int visibleStep) const
    {
        const auto beatBoundaries = (firstStep + visibleStep) / stepsPerBeat - firstStep / stepsPerBeat;
        const auto barBoundaries = (firstStep + visibleStep) / stepsPerBar - firstStep / stepsPerBar;
        return (beatBoundaries - barBoundaries) * beatGap + barBoundaries * barGap;
    }

    juce::Rectangle<int> cellBounds (int inWindow) const
    {
        const auto left = (int) std::lround ((float) stepsStart + (float) inWindow * cellWidth + (float) gapsBefore (inWindow));
        const auto right = (int) std::lround ((float) stepsStart + (float) inWindow * cellWidth + (float) gapsBefore (inWindow) + cellWidth);
        return { left, 0, std::max (1, right - left), 1 };
    }

    int firstStep = 0;
    int visibleSteps = stepsPerBar;
    float cellWidth = (float) minimumCell;
};

struct Fixture {
    Fixture()
    {
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native editor missing");
        editor->setSize (1150, 780);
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

static void clickCellStart (juce::Component& rack, const GridLayout& grid, int inWindow)
{
    const auto cell = grid.cellBounds (inWindow);
    const auto point = juce::Point<float> ((float) cell.getX(), 36.0f);
    rack.mouseDown (mouse (rack, point, point, juce::ModifierKeys::leftButtonModifier));
}

static void clickCellEnd (juce::Component& rack, const GridLayout& grid, int inWindow)
{
    const auto cell = grid.cellBounds (inWindow);
    const auto point = juce::Point<float> ((float) (cell.getRight() - 1), 36.0f);
    rack.mouseDown (mouse (rack, point, point, juce::ModifierKeys::leftButtonModifier));
}

static void snapshot (juce::Component& component, const juce::File& file)
{
    file.deleteFile();
    auto stream = file.createOutputStream();
    juce::PNGImageFormat png;
    const auto image = component.createComponentSnapshot (component.getLocalBounds(), true);
    check (stream != nullptr && png.writeImageToStream (image, *stream), "Unable to save grouped rack screenshot");
}

static void testFourBarsAtDefaultWidthAndExactGroupBoundaries (const juce::File& output)
{
    Fixture fixture;
    const auto length8 = juce::Point<float> (169.0f + 3.0f * 24.0f, 6.0f);
    fixture.rack->mouseDown (mouse (*fixture.rack, length8, length8, juce::ModifierKeys::leftButtonModifier));
    check (prism::EditorTestAccess::rackBars (*fixture.editor) == 8, "Eight-bar pattern control did not retain authored pattern length");

    const GridLayout firstPage (*fixture.rack, 8, 0);
    check (firstPage.visibleSteps == 64, "Default 1150px rack must page eight authored bars as four visible 16-step bars");
    check (firstPage.cellWidth >= 7.0f, "Adaptive rack page exposed cells below the seven-pixel minimum");

    // Last pixel of beat one and first pixel of beat two are distinct controls.
    clickCellEnd (*fixture.rack, firstPage, 3);
    check (hasStart (notes (fixture.processor), 3 * 0.25), "End boundary of a four-step beat mapped to the wrong step");
    clickCellStart (*fixture.rack, firstPage, 4);
    check (hasStart (notes (fixture.processor), 4 * 0.25), "Start boundary after a four-step beat mapped to the wrong step");

    // The same exact mapping must hold across the dominant 16-step bar gap.
    clickCellEnd (*fixture.rack, firstPage, 15);
    check (hasStart (notes (fixture.processor), 15 * 0.25), "End boundary of a 16-step bar mapped to the wrong step");
    clickCellStart (*fixture.rack, firstPage, 16);
    check (hasStart (notes (fixture.processor), 16 * 0.25), "Start boundary of the next 16-step bar mapped to the wrong step");
    clickCellEnd (*fixture.rack, firstPage, 63);
    check (hasStart (notes (fixture.processor), 63 * 0.25), "Last visible four-bar-page cell was not independently clickable");

    const auto image = fixture.rack->createComponentSnapshot (fixture.rack->getLocalBounds(), true);
    const auto rowBackground = image.getPixelAt (GridLayout::stepsStart - 5, 36).getARGB();
    const auto beatGapStart = firstPage.cellBounds (3).getRight();
    const auto nextBeatStart = firstPage.cellBounds (4).getX();
    const auto barGapStart = firstPage.cellBounds (15).getRight();
    const auto nextBarStart = firstPage.cellBounds (16).getX();
    check (nextBeatStart - beatGapStart >= GridLayout::beatGap, "Four-step beat separator was not physical whitespace");
    check (nextBarStart - barGapStart >= GridLayout::barGap, "Sixteen-step bar separator was not the dominant physical whitespace");
    snapshot (*fixture.rack, output.getChildFile ("Rack-Grouping-010.png"));
    // The cell outline may antialias into the first gap pixel; the final pixel
    // in each measured gap must remain the row background, not a cell strip.
    check (image.getPixelAt (nextBeatStart - 1, 36).getARGB() == rowBackground, "Beat gap was painted as a continuous cell strip");
    check (image.getPixelAt (nextBarStart - 1, 36).getARGB() == rowBackground, "Bar gap was painted as a continuous cell strip");
}

static void testSecondFourBarPageKeepsExactStartAndEndMapping()
{
    Fixture fixture;
    const auto length8 = juce::Point<float> (169.0f + 3.0f * 24.0f, 6.0f);
    fixture.rack->mouseDown (mouse (*fixture.rack, length8, length8, juce::ModifierKeys::leftButtonModifier));
    prism::EditorTestAccess::setPage (*fixture.editor, 4);

    const GridLayout secondPage (*fixture.rack, 8, 64);
    check (secondPage.visibleSteps == 64, "Second page did not retain a four-bar grouping window");
    clickCellStart (*fixture.rack, secondPage, 0);
    check (hasStart (notes (fixture.processor), 64 * 0.25), "Paged four-bar window start mapped to the wrong authored step");
    clickCellEnd (*fixture.rack, secondPage, 63);
    check (hasStart (notes (fixture.processor), 127 * 0.25), "Paged four-bar window end mapped to the wrong authored step");
}

int main (int argc, char** argv)
{
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/prism-rack-grouping010-output");
        output.createDirectory();
        testFourBarsAtDefaultWidthAndExactGroupBoundaries (output);
        testSecondFourBarPageKeepsExactStartAndEndMapping();
        std::cout << "RackGrouping010Tests: four-bar grouped rack geometry, whitespace, labels screenshot, and exact boundary mapping passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "RackGrouping010Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
