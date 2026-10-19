#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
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
    static void setTool (PrismEditor& editor, int tool) { editor.tool = static_cast<PrismEditor::Tool> (tool); }
    static int tool (const PrismEditor& editor) { return static_cast<int> (editor.tool); }
    static void setSnap (PrismEditor& editor, double beats) { editor.snapBeats = beats; }
    static void setGeometry (PrismEditor& editor, double viewBeat, float zoomX)
    {
        editor.viewBeat = viewBeat;
        editor.zoomX = zoomX;
        editor.horizontalZoomIsFit = false;
    }
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
    // These are deliberately the current ToolGesture017 native roll coordinates:
    // keyboard = 58 px, header = 22 px, then editor-owned view/zoom transforms.
    static juce::Point<float> beatPoint (const PrismEditor& editor, double beat, int pitch)
    {
        return { 58.0f + static_cast<float> ((beat - editor.viewBeat) * editor.zoomX),
                 22.0f + static_cast<float> (editor.topPitch - pitch) * editor.rowHeight + editor.rowHeight * 0.5f };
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

static std::uint64_t imageHash (const juce::Image& image)
{
    std::uint64_t hash = 1469598103934665603ULL;
    for (int y = 0; y < image.getHeight(); ++y)
        for (int x = 0; x < image.getWidth(); ++x) {
            hash ^= image.getPixelAt (x, y).getARGB();
            hash *= 1099511628211ULL;
        }
    return hash;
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

static void writeSnapshot (juce::Component& component, const juce::File& destination)
{
    destination.deleteFile();
    const auto image = component.createComponentSnapshot (component.getLocalBounds(), true);
    juce::PNGImageFormat png;
    auto stream = destination.createOutputStream();
    check (stream != nullptr && png.writeImageToStream (image, *stream), "Could not write Shift slice preview snapshot");
}

static bool close (double left, double right) { return std::abs (left - right) < 1.0e-8; }

static void checkPieces (const std::vector<prism::Note>& value, int pitch, double start, double cut, double end)
{
    std::vector<prism::Note> pieces;
    for (const auto& note : value) if (note.pitch == pitch) pieces.push_back (note);
    check (pieces.size() == 2, "Slice did not create a head and tail for the expected note");
    std::sort (pieces.begin(), pieces.end(), [] (const auto& left, const auto& right) { return left.start < right.start; });
    if (! (close (pieces[0].start, start) && close (pieces[0].length, cut - start)))
        throw std::runtime_error ("Slice head did not retain the exact grid-locked cut position: got "
                                  + std::to_string (pieces[0].start) + "+" + std::to_string (pieces[0].length)
                                  + ", expected " + std::to_string (start) + "+" + std::to_string (cut - start));
    if (! (close (pieces[1].start, cut) && close (pieces[1].length, end - cut)))
        throw std::runtime_error ("Slice tail did not retain the exact grid-locked cut position: got "
                                  + std::to_string (pieces[1].start) + "+" + std::to_string (pieces[1].length)
                                  + ", expected " + std::to_string (cut) + "+" + std::to_string (end - cut));
}

struct Fixture {
    Fixture()
    {
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native editor was not created");
        for (int i = 0; i < editor->getNumChildComponents(); ++i)
            if (auto* child = editor->getChildComponent (i); child->getHeight() > 300) canvas = child;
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

static void testLiveShiftGuideMovesTogglesAndCommitsOnce (const juce::File& output)
{
    Fixture fixture;
    prism::Note high; high.start = 1.0; high.length = 3.0; high.pitch = 72;
    prism::Note low; low.start = 1.0; low.length = 3.0; low.pitch = 68;
    replaceNotes (fixture.processor, { high, low });
    prism::EditorTestAccess::refresh (*fixture.editor);
    prism::EditorTestAccess::setGeometry (*fixture.editor, 0.375, 80.0f);
    prism::EditorTestAccess::setSnap (*fixture.editor, 0.25);
    prism::EditorTestAccess::setTool (*fixture.editor, 2); // slice

    const int left = juce::ModifierKeys::leftButtonModifier;
    const int shiftLeft = left | juce::ModifierKeys::shiftModifier;
    const auto down = prism::EditorTestAccess::beatPoint (*fixture.editor, 1.05, 76);
    const auto diagonal = prism::EditorTestAccess::beatPoint (*fixture.editor, 2.10, 65);
    const auto cellA = prism::EditorTestAccess::beatPoint (*fixture.editor, 1.30, 65); // selected 1.25-beat snap
    const auto cellB = prism::EditorTestAccess::beatPoint (*fixture.editor, 2.70, 65); // selected 2.75-beat snap

    const auto before = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    fixture.canvas->mouseDown (mouse (*fixture.canvas, down, down, left));
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, diagonal, down, left, true));
    const auto freeDiagonal = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    check (changedPixels (before, freeDiagonal) > 20, "Normal diagonal slice preview was not rendered while held");

    // Shift may start in the middle of a held diagonal; it must use the current,
    // not mouse-down, X and draw a vertical selected-grid guide immediately.
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, cellA, down, shiftLeft, true));
    const auto gridA = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    const auto gridAHash = imageHash (gridA);
    check (gridAHash != imageHash (freeDiagonal), "Shift did not replace the diagonal with a vertical grid guide");
    const auto previewNotes = notes (fixture.processor);
    check (previewNotes.size() == 2 && std::all_of (previewNotes.begin(), previewNotes.end(), [] (const auto& note)
          { return close (note.start, 1.0) && close (note.length, 3.0); }),
           "A held slice preview mutated source notes before release");

    // Releasing Shift restores the free diagonal; pressing it again may move the
    // same held blade across cells and back without committing interim cuts.
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, cellA, down, left, true));
    const auto freeAgain = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    check (imageHash (freeAgain) != gridAHash, "Shift toggled mid-drag did not restore the free diagonal");
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, cellB, down, shiftLeft, true));
    const auto gridB = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    check (imageHash (gridB) != gridAHash, "Held Shift guide did not move to a different selected snap cell");
    fixture.canvas->mouseDrag (mouse (*fixture.canvas, cellA, down, shiftLeft, true));
    const auto gridAReturned = fixture.canvas->createComponentSnapshot (fixture.canvas->getLocalBounds(), true);
    check (imageHash (gridAReturned) == gridAHash, "Returning to a selected snap cell did not reproduce its intermediate preview");
    writeSnapshot (*fixture.canvas, output.getChildFile ("SliceShiftGridGuide-010.png"));

    fixture.canvas->mouseExit (mouse (*fixture.canvas, cellA, down, shiftLeft, true));
    fixture.canvas->mouseEnter (mouse (*fixture.canvas, cellA, down, shiftLeft, true));
    check (prism::EditorTestAccess::tool (*fixture.editor) == 2, "Leaving/re-entering the roll changed the selected slice tool");
    check (notes (fixture.processor).size() == 2, "Leaving/re-entering an active slice added a note before release");

    // The final mouse-up intentionally has no Shift bit: retained held-guide state
    // must commit the last displayed guide, not reinterpret release as a new drag.
    fixture.canvas->mouseUp (mouse (*fixture.canvas, cellA, down, 0, true));
    const auto sliced = notes (fixture.processor);
    check (sliced.size() == 4, "Grid guide release did not split exactly the crossed notes");
    checkPieces (sliced, high.pitch, 1.0, 1.25, 4.0);
    checkPieces (sliced, low.pitch, 1.0, 1.25, 4.0);
    fixture.processor.undo();
    const auto restored = notes (fixture.processor);
    check (restored.size() == 2, "Grid guide slice was not one undo transaction");
    const auto highRestored = std::find_if (restored.begin(), restored.end(), [&] (const auto& note) { return note.pitch == high.pitch; });
    const auto lowRestored = std::find_if (restored.begin(), restored.end(), [&] (const auto& note) { return note.pitch == low.pitch; });
    check (highRestored != restored.end() && lowRestored != restored.end()
           && close (highRestored->start, high.start) && close (highRestored->length, high.length)
           && close (lowRestored->start, low.start) && close (lowRestored->length, low.length),
           "Undo did not restore the unmodified source notes");
}

static void testShiftClickAndAltOrSnapOffStayUsable()
{
    const int left = juce::ModifierKeys::leftButtonModifier;
    const int shiftLeft = left | juce::ModifierKeys::shiftModifier;
    const int shiftAltLeft = shiftLeft | juce::ModifierKeys::altModifier;

    // FL's Shift-click is a whole-height vertical selected-grid cut even without
    // a drag. Both notes lie away from the clicked row to prove that full span.
    Fixture click;
    prism::Note high; high.start = 1.0; high.length = 2.0; high.pitch = 76;
    prism::Note low; low.start = 1.0; low.length = 2.0; low.pitch = 60;
    replaceNotes (click.processor, { high, low });
    prism::EditorTestAccess::refresh (*click.editor);
    prism::EditorTestAccess::setGeometry (*click.editor, 0.375, 80.0f);
    prism::EditorTestAccess::setSnap (*click.editor, 0.25);
    prism::EditorTestAccess::setTool (*click.editor, 2);
    const auto clickPoint = prism::EditorTestAccess::beatPoint (*click.editor, 1.30, 68);
    click.canvas->mouseDown (mouse (*click.canvas, clickPoint, clickPoint, shiftLeft));
    check (notes (click.processor).size() == 2, "Shift-click authored notes before mouse-up");
    click.canvas->mouseUp (mouse (*click.canvas, clickPoint, clickPoint, 0));
    const auto clicked = notes (click.processor);
    check (clicked.size() == 4, "Shift-click did not cut across the full piano-roll height");
    checkPieces (clicked, high.pitch, 1.0, 1.25, 3.0);
    checkPieces (clicked, low.pitch, 1.0, 1.25, 3.0);

    // Alt remains a free cut even while Shift keeps the guide vertical. With this
    // fractional nonzero view and exact zoom geometry, 1.375 must not become 1.5.
    Fixture alt;
    prism::Note source; source.start = 1.0; source.length = 2.0; source.pitch = 70;
    replaceNotes (alt.processor, { source });
    prism::EditorTestAccess::refresh (*alt.editor);
    prism::EditorTestAccess::setGeometry (*alt.editor, 0.375, 80.0f);
    prism::EditorTestAccess::setSnap (*alt.editor, 0.25);
    prism::EditorTestAccess::setTool (*alt.editor, 2);
    const auto freePoint = prism::EditorTestAccess::beatPoint (*alt.editor, 1.375, 70);
    alt.canvas->mouseDown (mouse (*alt.canvas, freePoint, freePoint, shiftAltLeft));
    alt.canvas->mouseUp (mouse (*alt.canvas, freePoint, freePoint, 0));
    checkPieces (notes (alt.processor), source.pitch, 1.0, 1.375, 3.0);

    // Snap "none" does not invent a 0.125 fallback: Shift still supplies a
    // vertical guide, but its cut stays at the current pointer's free beat.
    Fixture noSnap;
    replaceNotes (noSnap.processor, { source });
    prism::EditorTestAccess::refresh (*noSnap.editor);
    prism::EditorTestAccess::setGeometry (*noSnap.editor, 0.375, 80.0f);
    prism::EditorTestAccess::setSnap (*noSnap.editor, 0.0);
    prism::EditorTestAccess::setTool (*noSnap.editor, 2);
    const auto noSnapPoint = prism::EditorTestAccess::beatPoint (*noSnap.editor, 1.375, 70);
    noSnap.canvas->mouseDown (mouse (*noSnap.canvas, noSnapPoint, noSnapPoint, shiftLeft));
    noSnap.canvas->mouseUp (mouse (*noSnap.canvas, noSnapPoint, noSnapPoint, 0));
    checkPieces (notes (noSnap.processor), source.pitch, 1.0, 1.375, 3.0);
}

int main (int argc, char** argv)
{
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/prism-slice-grid010-output");
        output.createDirectory();
        testLiveShiftGuideMovesTogglesAndCommitsOnce (output);
        testShiftClickAndAltOrSnapOffStayUsable();
        std::cout << "SliceGrid010Tests: live Shift grid guide, Alt free cut, and snap-off guide passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "SliceGrid010Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
