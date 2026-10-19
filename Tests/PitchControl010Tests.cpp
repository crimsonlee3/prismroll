#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <iostream>
#include <memory>
#include <stdexcept>
#if JUCE_MAC
#include <CoreFoundation/CoreFoundation.h>
#endif

static void check (bool condition, const char* message)
{
    if (! condition) throw std::runtime_error (message);
}

namespace prism {
struct EditorTestAccess {
    static void openPitchDialog (PrismEditor& editor, int channel) { editor.showChannelPitchDialog (channel); }
    static juce::AlertWindow* dialog (PrismEditor& editor) { return editor.activeDialog.get(); }
    static void finishDialog (PrismEditor& editor, int result) { editor.finishEmbeddedDialog (result); }
};
}

static juce::MouseEvent mouseEvent (juce::Component& component, float y, float downY)
{
    const auto now = juce::Time::getCurrentTime();
    return { juce::Desktop::getInstance().getMainMouseSource(), { 78.0f, y }, juce::ModifierKeys::leftButtonModifier,
             1, 0, 0, 0, 0, &component, &component, now, { 78.0f, downY }, now, 1, false };
}

static void pumpMessages()
{
#if JUCE_MAC
    // Native headless test, not a nested plug-in modal loop.
    CFRunLoopRunInMode (kCFRunLoopDefaultMode, 0.025, false);
#else
    // The suite calls this once. Posted Return-key callbacks are ahead of this
    // finite stop message, so the actual TextEditor listener is exercised.
    auto* manager = juce::MessageManager::getInstance();
    juce::MessageManager::callAsync ([manager] { manager->stopDispatchLoop(); });
    manager->runDispatchLoop();
#endif
}

static void testPitchFieldAndDialogLayout (const juce::File& output)
{
    auto processor = std::make_unique<prism::PrismProcessor>();
    processor->edit ([] (prism::Document& document) {
        document.channels[0].transposeSemitones = 7;
        document.channels[0].scaleMapping = prism::major;
        document.channels[0].scaleRoot = 5;
    });

    std::unique_ptr<juce::AudioProcessorEditor> owner (processor->createEditorIfNeeded());
    auto& editor = dynamic_cast<prism::PrismEditor&> (*owner);
    prism::EditorTestAccess::openPitchDialog (editor, 0);
    auto* dialog = prism::EditorTestAccess::dialog (editor);
    check (dialog != nullptr, "Pitch settings dialog did not open");
    check (dialog->getNumButtons() == 5, "Pitch settings dialog lost an action button");
    check (dialog->getTextEditor ("amount") == nullptr, "Pitch transpose still uses the legacy text editor");
    check (dialog->getTextEditor ("second") != nullptr, "White-key root editor disappeared");

    auto* field = dynamic_cast<juce::Label*> (dialog->getCustomComponent (0));
    check (field != nullptr, "Pitch dialog did not add a numeric transpose label");
    check (dialog->getLocalBounds().contains (field->getBounds()), "Pitch transpose field is outside the alert bounds");
    for (int i = 0; i < dialog->getNumButtons(); ++i)
    {
        auto* button = dialog->getButton (i);
        check (button != nullptr && dialog->getLocalBounds().contains (button->getBounds()), "A pitch-dialog button is clipped");
    }
    const auto preview = output.getChildFile ("Numeric-Pitch-Dialog-010.png");
    preview.deleteFile();
    auto stream = preview.createOutputStream();
    juce::PNGImageFormat png;
    check (stream != nullptr && png.writeImageToStream (editor.createComponentSnapshot (editor.getLocalBounds(), true), *stream),
           "Could not save the real numeric-pitch dialog preview");
    stream.reset();

    auto& input = static_cast<juce::Component&> (*field);
    input.mouseDown (mouseEvent (input, 16.0f, 16.0f));
    input.mouseDrag (mouseEvent (input, -200.0f, 16.0f));
    input.mouseUp (mouseEvent (input, -200.0f, 16.0f));
    check (field->getText() == "24", "Vertical drag did not clamp transpose at +24 st");
    check (processor->getDocument().channels[0].transposeSemitones == 7,
           "Dragging pitch control changed the document before Apply");

    juce::Component::SafePointer<juce::Label> canceledField (field);
    prism::EditorTestAccess::finishDialog (editor, 0);
    check (canceledField == nullptr, "Closing pitch settings leaked its custom numeric field");
    check (processor->getDocument().channels[0].transposeSemitones == 7,
           "Cancelling pitch settings changed the document");

    prism::EditorTestAccess::openPitchDialog (editor, 0);
    dialog = prism::EditorTestAccess::dialog (editor);
    field = dynamic_cast<juce::Label*> (dialog->getCustomComponent (0));
    check (field != nullptr, "Pitch field did not reopen");
    static_cast<juce::Component&> (*field).mouseDoubleClick (mouseEvent (*field, 14.0f, 14.0f));
    auto* textEditor = field->getCurrentTextEditor();
    check (textEditor != nullptr, "Double-click did not open the numeric text editor");
    textEditor->setText ("-999", false);
    textEditor->keyPressed (juce::KeyPress (juce::KeyPress::returnKey));
    pumpMessages();
    check (field->getText() == "-24", "Typed signed transpose did not clamp at -24 st");
    check (prism::EditorTestAccess::dialog (editor) != nullptr,
           "Return in the numeric field triggered Apply instead of only committing the field");
    check (processor->getDocument().channels[0].transposeSemitones == 7,
           "Typing pitch control changed the document before Apply");

    prism::EditorTestAccess::finishDialog (editor, 1);
    const auto applied = processor->getDocument().channels[0];
    check (applied.transposeSemitones == -24 && applied.scaleMapping == prism::off && applied.scaleRoot == 0,
           "Apply Off did not apply the committed numeric transpose with the existing mapping behavior");
    processor->undo();
    const auto undone = processor->getDocument().channels[0];
    check (undone.transposeSemitones == 7 && undone.scaleMapping == prism::major && undone.scaleRoot == 5,
           "Pitch Apply did not remain one undoable document edit");

    processor->editorBeingDeleted (owner.get());
    owner.reset();
}

int main (int argc, char** argv)
{
    try
    {
        juce::ScopedJuceInitialiser_GUI gui;
        const juce::File output (argc > 1 ? argv[1] : "/tmp/prism-pitch-control010-output");
        output.createDirectory();
        testPitchFieldAndDialogLayout (output);
        std::cout << "PitchControl010Tests: numeric drag/type clamping, Return isolation, cancel/apply undo safety, and intrinsic five-button dialog layout passed\n";
        return 0;
    }
    catch (const std::exception& error)
    {
        std::cerr << "PitchControl010Tests FAILED: " << error.what() << '\n';
        return 1;
    }
}
