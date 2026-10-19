#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <array>
#include <iostream>
#include <memory>
#include <stdexcept>

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess {
    static void restoreFlDefaults (PrismEditor& editor)
    {
        editor.shortcutProfile = PrismEditor::ShortcutProfile::flStudio;
        editor.addDefaultMappings();
    }

    static juce::String activeToolName (const PrismEditor& editor)
    {
        return PrismEditor::toolName (editor.tool);
    }
};
}

static juce::Component* pianoRoll (juce::Component& editor)
{
    for (int index = 0; index < editor.getNumChildComponents(); ++index)
        if (auto* child = editor.getChildComponent (index); child->getHeight() > 300)
            return child;
    return nullptr;
}

static juce::MouseEvent mouseEvent (juce::Component& component, juce::Point<float> position)
{
    const auto now = juce::Time::getCurrentTime();
    return { juce::Desktop::getInstance().getMainMouseSource(), position, juce::ModifierKeys(), 1, 0, 0, 0, 0,
             &component, &component, now, position, now, 1, false };
}

static juce::Point<float> iconCentre (const juce::Component& roll, int index)
{
    // Mirrors the compact, centered header geometry: after the 58 px keyboard
    // and title, before the octave buttons and fixed 100 px loop control. The test deliberately
    // clicks the child PianoRoll, not the command implementation directly.
    constexpr int keyboardWidth = 58;
    constexpr int stripLeftOffset = 96;
    constexpr int stripPitch = 18;
    constexpr int stripCount = 8;
    const int left = keyboardWidth + stripLeftOffset;
    const int loopX = std::max (left, roll.getWidth() - 104);
    int right = loopX - 6;
    for (int childIndex = 0; childIndex < roll.getNumChildComponents(); ++childIndex)
        if (auto* button = dynamic_cast<juce::TextButton*> (roll.getChildComponent (childIndex));
            button != nullptr && button->getButtonText() == "-12" && button->isVisible()
            && ! button->getBounds().isEmpty())
            right = std::min (right, button->getX() - 6);
    check (right - left >= stripPitch * stripCount, "Piano-roll header is too narrow for the tool strip");
    const int stripX = left + (right - left - stripPitch * stripCount) / 2;
    return { static_cast<float> (stripX + index * stripPitch + stripPitch / 2), 11.0f };
}

static void testHeaderToolIconsAndShortcuts()
{
    auto processor = std::make_unique<prism::PrismProcessor>();
    std::unique_ptr<juce::AudioProcessorEditor> owner (processor->createEditorIfNeeded());
    auto& editor = dynamic_cast<prism::PrismEditor&> (*owner);
    auto* roll = pianoRoll (editor);
    check (roll != nullptr, "Piano-roll child was not created");
    prism::EditorTestAccess::restoreFlDefaults (editor);

    struct ToolSpec { const char* name; juce::juce_wchar key; };
    const std::array<ToolSpec, 8> tools {{
        { "Pencil", 'p' }, { "Paint", 'b' }, { "Slice", 'c' }, { "Delete", 'd' },
        { "Select", 'e' }, { "Mute", 't' }, { "Playback", 'y' }, { "Zoom", 'z' }
    }};

    for (int index = 0; index < static_cast<int> (tools.size()); ++index)
    {
        const auto point = iconCentre (*roll, index);
        roll->mouseMove (mouseEvent (*roll, point));
        check (editor.getTooltip().containsIgnoreCase (tools[static_cast<size_t> (index)].name), "Icon hover did not publish its tool tooltip");
        check (editor.getTooltip().containsIgnoreCase (juce::String::charToString (tools[static_cast<size_t> (index)].key)), "Icon tooltip omitted its FL tool key");

        roll->mouseDown (mouseEvent (*roll, point));
        check (prism::EditorTestAccess::activeToolName (editor) == tools[static_cast<size_t> (index)].name,
               "Header icon click selected the wrong tool");

        check (editor.keyPressed (juce::KeyPress (tools[static_cast<size_t> (index)].key)), "FL tool shortcut was not consumed");
        check (prism::EditorTestAccess::activeToolName (editor) == tools[static_cast<size_t> (index)].name,
               "FL tool shortcut diverged from the clicked icon tool");
    }

    processor->editorBeingDeleted (owner.get());
    owner.reset();
}

int main()
{
    try
    {
        juce::ScopedJuceInitialiser_GUI gui;
        testHeaderToolIconsAndShortcuts();
        std::cout << "ToolIconTests: header vector-icon clicks, tooltips, active names, and FL P/B/C/D/E/T/Y/Z shortcuts passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "ToolIconTests FAILED: " << error.what() << '\n';
        return 1;
    }
}
