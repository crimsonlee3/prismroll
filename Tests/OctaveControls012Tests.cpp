#include "PluginProcessor.h"
#include "PluginEditor.h"

#include <algorithm>
#include <array>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

#if JUCE_MAC
 #include <CoreFoundation/CoreFoundation.h>
#endif

#if JUCE_LINUX
namespace juce::detail
{
bool dispatchNextMessageOnSystemQueue (bool returnIfNoPendingMessages);
}
#endif

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess {
    static void useProfileDefaults (PrismEditor& editor, bool logic)
    {
        editor.shortcutProfile = logic ? PrismEditor::ShortcutProfile::logic : PrismEditor::ShortcutProfile::flStudio;
        editor.commandManager.getKeyMappings()->clearAllKeyPresses();
        editor.addDefaultMappings();
    }

    static void selectOnly (PrismEditor& editor, Id id)
    {
        editor.selected.clear();
        editor.selected.insert (id);
    }

    static void clearSelection (PrismEditor& editor) { editor.selected.clear(); }
    static void refresh (PrismEditor& editor) { editor.timerCallback(); }
    static std::size_t previewCount (const PrismEditor& editor) { return editor.previewKeys.size(); }
    static std::size_t heldShortcutCount (const PrismEditor& editor)
    {
        return (std::size_t) std::count_if (editor.heldShortcutKeys.begin(), editor.heldShortcutKeys.end(), [] (int key) { return key != 0; });
    }
    static std::size_t heldTypingCount (const PrismEditor& editor) { return editor.heldTypingKeys.size(); }

    static void enableTypingKeyboard (PrismEditor& editor, bool enabled) { editor.typingKeyboardToPiano = enabled; }

    static juce::CommandID mappedCommand (const PrismEditor& editor, const juce::KeyPress& key)
    {
        return editor.commandManager.getKeyMappings()->findCommandForKeyPress (key);
    }

    static bool commandHasKey (const PrismEditor& editor, juce::CommandID command, const juce::KeyPress& key)
    {
        return editor.commandManager.getKeyMappings()->containsMapping (command, key);
    }

    static void installLegacyFlMapAndReload (PrismEditor& editor)
    {
        editor.shortcutProfile = PrismEditor::ShortcutProfile::flStudio;
        auto* mappings = editor.commandManager.getKeyMappings();
        mappings->clearAllKeyPresses();
        editor.addDefaultMappings();

        const auto control = juce::ModifierKeys (juce::ModifierKeys::ctrlModifier);
        const auto command = juce::ModifierKeys (juce::ModifierKeys::commandModifier);
        const auto optionShift = juce::ModifierKeys (juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
        mappings->clearAllKeyPresses();
        mappings->addKeyPress (PrismEditor::transposeOctaveUpCommand, juce::KeyPress (juce::KeyPress::upKey, control, 0));
        mappings->addKeyPress (PrismEditor::transposeOctaveUpCommand, juce::KeyPress (juce::KeyPress::upKey, command, 0));
        mappings->addKeyPress (PrismEditor::transposeOctaveDownCommand, juce::KeyPress (juce::KeyPress::downKey, control, 0));
        mappings->addKeyPress (PrismEditor::transposeOctaveDownCommand, juce::KeyPress (juce::KeyPress::downKey, command, 0));
        // Simulate a user's existing custom binding occupying the new up alias.
        mappings->addKeyPress (PrismEditor::transposeSemitoneUpCommand, juce::KeyPress (juce::KeyPress::upKey, optionShift, 0));
        auto legacyXml = mappings->createXml (true);
        check (legacyXml != nullptr, "Could not serialize legacy FL key map");

        auto* properties = editor.processor.preferences().getUserSettings();
        check (properties != nullptr, "Editor preferences are unavailable");
        properties->setValue ("PrismRollEditorKeyMappingsFLV02", legacyXml.get());
        properties->setValue ("PrismRollShortcutProfileV02", "FL Studio");
        properties->setValue ("PrismRollShortcutSchemaV02", 4);

        // Recreate the constructor's default-then-restore sequence exactly.
        editor.addDefaultMappings();
        editor.loadKeyMappings();
    }
};
}

class FocusHost final : public juce::DocumentWindow
{
public:
    FocusHost() : DocumentWindow ("PrismRoll octave focus test", juce::Colours::black, closeButton)
    {
        setUsingNativeTitleBar (false);
        setResizable (false, false);
    }

    void closeButtonPressed() override {}
};

static void dispatchNativeEvents()
{
    constexpr auto eventSliceMilliseconds = 20;

#if JUCE_LINUX
    const auto deadline = juce::Time::currentTimeMillis() + eventSliceMilliseconds;
    do
    {
        if (! juce::detail::dispatchNextMessageOnSystemQueue (true))
            juce::Thread::sleep (1);
    }
    while (juce::Time::currentTimeMillis() < deadline);
#elif JUCE_MAC
    CFRunLoopRunInMode (kCFRunLoopDefaultMode, eventSliceMilliseconds / 1000.0, true);
#else
    juce::Thread::sleep (eventSliceMilliseconds);
#endif
}

static bool waitForShownPeer (FocusHost& host)
{
    auto* messages = juce::MessageManager::getInstanceWithoutCreating();
    check (messages != nullptr, "GUI message manager is unavailable for native focus test");

    for (int elapsed = 0; elapsed < 1000; elapsed += 20)
    {
        dispatchNativeEvents();
        if (auto* peer = host.getPeer(); host.isShowing() && peer != nullptr && peer->isShowing())
            return true;
    }

    return false;
}

static bool hasNativePianoRollFocus (FocusHost& host, juce::Component& editor, juce::Component& roll)
{
    if (auto* peer = host.getPeer())
        return host.isShowing()
            && peer->isShowing()
            && peer->isFocused()
            && juce::Component::getCurrentlyFocusedComponent() == &roll
            && roll.hasKeyboardFocus (false)
            && editor.hasKeyboardFocus (true);

    return false;
}

static bool waitForNativePianoRollFocus (FocusHost& host, juce::Component& editor, juce::Component& roll)
{
    auto* messages = juce::MessageManager::getInstanceWithoutCreating();
    check (messages != nullptr, "GUI message manager is unavailable for native focus test");

    for (int elapsed = 0; elapsed < 1000; elapsed += 20)
    {
        // Request focus from the platform peer, then let its native focus event
        // return through JUCE before assigning the focused child.
        host.toFront (true);
        dispatchNativeEvents();

        if (auto* peer = host.getPeer(); peer != nullptr && peer->isShowing() && peer->isFocused())
        {
            roll.grabKeyboardFocus();
            dispatchNativeEvents();
        }

        if (hasNativePianoRollFocus (host, editor, roll))
            return true;
    }

    return false;
}

static std::vector<prism::Note> activeNotes (const prism::PrismProcessor& processor)
{
    const auto document = processor.getDocument();
    const auto* sequence = prism::sequence (document, document.channels.front().id);
    return sequence != nullptr ? sequence->notes : std::vector<prism::Note> {};
}

static void makeFixtureNotes (prism::PrismProcessor& processor)
{
    processor.edit ([] (prism::Document& document)
    {
        auto* sequence = prism::sequence (document, document.channels.front().id);
        sequence->notes.clear();
        for (const auto& [start, pitch] : std::array<std::pair<double, int>, 3> {{{ 0.0, 48 }, { 1.0, 60 }, { 2.0, 72 }}})
        {
            prism::Note note;
            note.id = document.nextId++;
            note.start = start;
            note.length = 0.5;
            note.pitch = pitch;
            note.velocity = 0.8f;
            sequence->notes.push_back (note);
        }
    });
}

static juce::Component* pianoRoll (juce::Component& editor)
{
    for (int index = 0; index < editor.getNumChildComponents(); ++index)
        if (auto* child = editor.getChildComponent (index); child->getHeight() > 300)
            return child;
    return nullptr;
}

static juce::TextButton* octaveButton (juce::Component& component, const juce::String& text)
{
    if (auto* button = dynamic_cast<juce::TextButton*> (&component); button != nullptr && button->getButtonText() == text)
        return button;
    for (int index = 0; index < component.getNumChildComponents(); ++index)
        if (auto* found = octaveButton (*component.getChildComponent (index), text)) return found;
    return nullptr;
}

static juce::MouseEvent mouseEvent (juce::Component& component, int modifiers)
{
    const auto now = juce::Time::getCurrentTime();
    const auto point = component.getLocalBounds().getCentre().toFloat();
    return { juce::Desktop::getInstance().getMainMouseSource(), point, juce::ModifierKeys (modifiers), 1, 0, 0, 0, 0,
             &component, &component, now, point, now, 1, false };
}

static void clickButton (juce::Component& button)
{
    // Button's overrides are protected, but JUCE dispatches them through its
    // public Component interface exactly as a front-most child hit would.
    button.mouseDown (mouseEvent (button, juce::ModifierKeys::leftButtonModifier));
    button.mouseUp (mouseEvent (button, 0));
}

struct Fixture
{
    Fixture()
    {
        // The migration case authors a deliberately incomplete custom key map.
        // Keep it fixture-local rather than writing it into the user's settings
        // and making later workflow tests depend on this test's execution order.
        juce::PropertiesFile::Options options;
        options.applicationName = "PrismRoll-Octave012Test-" + juce::Uuid().toString();
        options.filenameSuffix = ".settings";
        options.folderName = "PrismRoll-Tests";
        options.osxLibrarySubFolder = "Application Support";
        options.doNotSave = true;
        processor.preferences().setStorageParameters (options);
        makeFixtureNotes (processor);
        owner.reset (processor.createEditorIfNeeded());
        editor = dynamic_cast<prism::PrismEditor*> (owner.get());
        check (editor != nullptr, "Native editor was not created");
    }

    ~Fixture()
    {
        if (host != nullptr)
        {
            host->clearContentComponent();
            host->setVisible (false);
        }
        processor.editorBeingDeleted (owner.get());
        owner.reset();
    }

    void showInFocusHost (juce::Component& roll)
    {
        host = std::make_unique<FocusHost>();
        host->setContentNonOwned (owner.get(), true);
        host->setVisible (true);
        check (waitForShownPeer (*host), "Focus host native peer did not become visible");
        check (waitForNativePianoRollFocus (*host, *owner, roll), "Focus host could not focus the piano roll natively");
    }

    prism::PrismProcessor processor;
    std::unique_ptr<juce::AudioProcessorEditor> owner;
    prism::PrismEditor* editor = nullptr;
    std::unique_ptr<FocusHost> host;
};

static void testVisibleMouseOctaveButtons()
{
    Fixture fixture;
    auto& editor = *fixture.editor;
    prism::EditorTestAccess::useProfileDefaults (editor, false);
    auto* roll = pianoRoll (editor);
    check (roll != nullptr, "Piano-roll component is missing");

    auto* up = octaveButton (*roll, "+12");
    auto* down = octaveButton (*roll, "-12");
    check (up != nullptr && down != nullptr && up->isVisible() && down->isVisible(), "Visible compact +/-12 octave buttons are missing");
    check (up->getTooltip().containsIgnoreCase ("octave") && down->getTooltip().containsIgnoreCase ("octave"),
           "Octave buttons do not expose explanatory tooltips");

    const auto before = activeNotes (fixture.processor);
    prism::EditorTestAccess::selectOnly (editor, before[1].id);
    clickButton (*up);
    auto changed = activeNotes (fixture.processor);
    check (changed[0].pitch == before[0].pitch && changed[1].pitch == before[1].pitch + 12 && changed[2].pitch == before[2].pitch,
           "Mouse +12 button did not transpose only the selected note by one octave");
    check (prism::EditorTestAccess::previewCount (editor) == 0, "Octave button unexpectedly auditioned or held a preview note");

    fixture.processor.undo();
    prism::EditorTestAccess::refresh (editor);
    prism::EditorTestAccess::clearSelection (editor);
    clickButton (*down);
    changed = activeNotes (fixture.processor);
    for (std::size_t index = 0; index < changed.size(); ++index)
        check (changed[index].pitch == before[index].pitch - 12, "Mouse -12 button did not transpose all active-channel notes");
    fixture.processor.undo();
    prism::EditorTestAccess::refresh (editor);
    check (activeNotes (fixture.processor)[1].pitch == before[1].pitch, "Mouse octave edit was not one undo transaction");
}

static void testKeyboardProfilesAndUndoRedo()
{
    Fixture fixture;
    auto& editor = *fixture.editor;
    const auto before = activeNotes (fixture.processor);
    const auto optionShift = juce::ModifierKeys (juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);

    prism::EditorTestAccess::useProfileDefaults (editor, false);
    prism::EditorTestAccess::selectOnly (editor, before[1].id);
    const juce::KeyPress flAlternative (juce::KeyPress::upKey, optionShift, 0);
    for (int press = 0; press < 3; ++press)
    {
        check (editor.keyPressed (flAlternative), "FL Option-Shift-Up octave alternative escaped the editor");
        check (editor.keyStateChanged (false), "Handled FL octave key-up escaped the editor");
    }
    auto changed = activeNotes (fixture.processor);
    check (changed[0].pitch == before[0].pitch && changed[1].pitch == before[1].pitch + 36 && changed[2].pitch == before[2].pitch,
           "Three FL Option-Shift-Up presses were not exact +36 selected-note transposition");
    check (prism::EditorTestAccess::heldShortcutCount (editor) == 0, "Released octave shortcut remained tracked");
    check (! editor.keyStateChanged (false), "Unrelated key release was consumed without an editor-owned shortcut");

    for (int undo = 0; undo < 3; ++undo) { fixture.processor.undo(); prism::EditorTestAccess::refresh (editor); }
    check (activeNotes (fixture.processor)[1].pitch == before[1].pitch, "Repeated octave presses did not undo one edit at a time");
    for (int redo = 0; redo < 3; ++redo) { fixture.processor.redo(); prism::EditorTestAccess::refresh (editor); }
    check (activeNotes (fixture.processor)[1].pitch == before[1].pitch + 36, "Repeated octave presses did not redo one edit at a time");
    for (int undo = 0; undo < 3; ++undo) { fixture.processor.undo(); prism::EditorTestAccess::refresh (editor); }

    for (const auto modifier : { juce::ModifierKeys::ctrlModifier, juce::ModifierKeys::commandModifier })
    {
        const juce::KeyPress originalFlAlias (juce::KeyPress::upKey, juce::ModifierKeys (modifier), 0);
        check (prism::EditorTestAccess::commandHasKey (editor, prism::PrismEditor::transposeOctaveUpCommand, originalFlAlias),
               "Existing FL Ctrl/Cmd-Up octave alias was removed");
        check (editor.keyPressed (originalFlAlias), "Existing FL Ctrl/Cmd-Up octave alias escaped the editor");
        check (activeNotes (fixture.processor)[1].pitch == before[1].pitch + 12, "Existing FL Ctrl/Cmd-Up no longer transposes exactly one octave");
        check (editor.keyStateChanged (false), "Handled original FL octave key-up escaped the editor");
        fixture.processor.undo();
        prism::EditorTestAccess::refresh (editor);
    }

    prism::EditorTestAccess::useProfileDefaults (editor, true);
    prism::EditorTestAccess::selectOnly (editor, before[1].id);
    const juce::KeyPress logicAlternative (juce::KeyPress::downKey, optionShift, 0);
    check (editor.keyPressed (logicAlternative), "Logic Option-Shift-Down octave shortcut escaped the editor");
    changed = activeNotes (fixture.processor);
    check (changed[0].pitch == before[0].pitch && changed[1].pitch == before[1].pitch - 12 && changed[2].pitch == before[2].pitch,
           "Logic Option-Shift-Down was not exact selected-note octave transposition");
    check (editor.keyStateChanged (false), "Handled Logic octave key-up escaped the editor");
    fixture.processor.undo();
    prism::EditorTestAccess::refresh (editor);

    prism::EditorTestAccess::clearSelection (editor);
    check (editor.keyPressed (juce::KeyPress (juce::KeyPress::upKey, optionShift, 0)), "Logic Option-Shift-Up octave shortcut escaped the editor");
    changed = activeNotes (fixture.processor);
    for (std::size_t index = 0; index < changed.size(); ++index)
        check (changed[index].pitch == before[index].pitch + 12, "No-selection Logic octave edit did not apply to all active-channel notes");
    check (prism::EditorTestAccess::previewCount (editor) == 0, "Keyboard octave edit unexpectedly auditioned a note");
    fixture.processor.undo();
    prism::EditorTestAccess::refresh (editor);
}

static void testFocusedRepeatAndScopedKeyReleases()
{
    Fixture fixture;
    auto& editor = *fixture.editor;
    prism::EditorTestAccess::useProfileDefaults (editor, false);
    auto* roll = pianoRoll (editor);
    check (roll != nullptr, "Focused piano-roll component is missing");
    fixture.showInFocusHost (*roll);
    auto* peer = fixture.host->getPeer();
    check (peer != nullptr && peer->isShowing() && peer->isFocused(), "Focus host native peer is not visible and focused");
    check (juce::Component::getCurrentlyFocusedComponent() == roll
               && roll->hasKeyboardFocus (false)
               && editor.hasKeyboardFocus (true),
           "Native focus did not reach the piano roll through its editor");

    const auto before = activeNotes (fixture.processor);
    prism::EditorTestAccess::selectOnly (editor, before[1].id);
    const auto optionShift = juce::ModifierKeys (juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
    for (int press = 0; press < 3; ++press)
    {
        check (editor.keyPressed (juce::KeyPress (juce::KeyPress::upKey, optionShift, 0)), "Focused octave key-down escaped the editor");
        check (editor.keyStateChanged (false), "Focused octave key-up escaped the editor");
        prism::EditorTestAccess::refresh (editor); // asynchronous document/timer refresh must not hand focus to the host.
        check (roll->hasKeyboardFocus (false) && editor.hasKeyboardFocus (true), "Octave edit or async refresh lost piano-roll focus");
    }
    check (activeNotes (fixture.processor)[1].pitch == before[1].pitch + 36, "Focused repeated octave keypresses were not +36");

    prism::EditorTestAccess::enableTypingKeyboard (editor, true);
    check (editor.keyPressed (juce::KeyPress ('x', 0, 'x')), "Typing keyboard note was not consumed");
    check (prism::EditorTestAccess::heldTypingCount (editor) == 1, "Typing keyboard note was not tracked for release");
    check (editor.keyPressed (juce::KeyPress (juce::KeyPress::upKey, optionShift, 0)),
           "Octave shortcut was not consumed while a typing note was held");
    check (prism::EditorTestAccess::heldShortcutCount (editor) == 1,
           "Octave shortcut was not tracked while a typing note was held");
    check (editor.keyStateChanged (false), "Shared typing and octave key release was not consumed");
    check (prism::EditorTestAccess::heldTypingCount (editor) == 0,
           "Typing keyboard note remained held after the shared release");
    check (prism::EditorTestAccess::heldShortcutCount (editor) == 0,
           "Octave shortcut remained tracked after the shared release");
    check (! editor.keyStateChanged (false), "Unrelated release was consumed after both editor-owned releases");
}

static void testLegacyFlMapMigration()
{
    Fixture fixture;
    auto& editor = *fixture.editor;
    prism::EditorTestAccess::installLegacyFlMapAndReload (editor);
    const auto optionShift = juce::ModifierKeys (juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
    const auto control = juce::ModifierKeys (juce::ModifierKeys::ctrlModifier);
    const auto command = juce::ModifierKeys (juce::ModifierKeys::commandModifier);

    check (prism::EditorTestAccess::mappedCommand (editor, juce::KeyPress (juce::KeyPress::upKey, optionShift, 0))
               == prism::PrismEditor::transposeSemitoneUpCommand,
           "Saved custom FL Option-Shift-Up assignment was overwritten by octave migration");
    check (prism::EditorTestAccess::mappedCommand (editor, juce::KeyPress (juce::KeyPress::downKey, optionShift, 0))
               == prism::PrismEditor::transposeOctaveDownCommand,
           "Free saved-FL Option-Shift-Down alias was not migrated to octave down");
    for (const auto modifier : { control, command })
    {
        check (prism::EditorTestAccess::commandHasKey (editor, prism::PrismEditor::transposeOctaveUpCommand,
                                                        juce::KeyPress (juce::KeyPress::upKey, modifier, 0)),
               "Migration removed an existing FL octave-up alias");
        check (prism::EditorTestAccess::commandHasKey (editor, prism::PrismEditor::transposeOctaveDownCommand,
                                                        juce::KeyPress (juce::KeyPress::downKey, modifier, 0)),
               "Migration removed an existing FL octave-down alias");
    }
}

int main()
{
    try
    {
        juce::ScopedJuceInitialiser_GUI gui;
        testVisibleMouseOctaveButtons();
        testKeyboardProfilesAndUndoRedo();
        testFocusedRepeatAndScopedKeyReleases();
        testLegacyFlMapMigration();
        std::cout << "OctaveControls012Tests: visible +/-12 buttons, FL/Logic Option-Shift octave aliases, retained focused repeats, exact selected/all transforms, undo/redo, safe FL-map migration, and scoped key-up consumption passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "OctaveControls012Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
