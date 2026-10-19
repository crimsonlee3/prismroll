#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <iostream>
#include <stdexcept>
static void check(bool value, const char* text) { if (!value) throw std::runtime_error(text); }
namespace prism {
struct EditorTestAccess {
    static void defaults(PrismEditor& e) { e.shortcutProfile = PrismEditor::ShortcutProfile::flStudio; e.typingKeyboardToPiano = false; e.addDefaultMappings(); }
    static bool previewing(const PrismEditor& e) { return e.transformPreviewActive; }
    static std::size_t shownCount(const PrismEditor& e) { return e.activeSequence()->notes.size(); }
    static double shownStart(const PrismEditor& e) { return e.activeSequence()->notes.front().start; }
    static juce::AlertWindow* dialog(PrismEditor& e) { return e.activeDialog.get(); }
    static void finish(PrismEditor& e, int value) { if (e.activeDialog) e.activeDialog->exitModalState(value); e.finishEmbeddedDialog(value); }
    static void quantize(PrismEditor& e) { e.showTransformDialog(PrismEditor::Transform::quantise); }
    static void refresh(PrismEditor& e) { e.timerCallback(); }
};
}
static void drain() {
#if JUCE_MODAL_LOOPS_PERMITTED
    juce::MessageManager::getInstance()->runDispatchLoopUntil(20);
#endif
}
static const prism::Sequence* sequence(const prism::Document& d) { return prism::sequence(d, d.channels.front().id); }
static juce::Slider* sliderAt(juce::Component& component, int wanted) {
    int seen = 0;
    for (int i = 0; i < component.getNumChildComponents(); ++i) if (auto* slider = dynamic_cast<juce::Slider*>(component.getChildComponent(i))) if (seen++ == wanted) return slider;
    return nullptr;
}
static juce::Component* rollAt(juce::Component& editor) {
    for (int i = 0; i < editor.getNumChildComponents(); ++i) if (auto* child = editor.getChildComponent(i); child->getHeight() > 300) return child;
    return nullptr;
}
int main(int argc, char** argv) {
    try {
        juce::ScopedJuceInitialiser_GUI gui;
        auto p = std::make_unique<prism::PrismProcessor>();
        p->edit([](prism::Document& d) { auto* seq = prism::sequence(d, d.channels[0].id); prism::Note n; n.id = d.nextId++; n.pitch = 60; n.start = 0.13; n.length = 1.0; seq->notes = {n}; });
        std::unique_ptr<juce::AudioProcessorEditor> owner(p->createEditorIfNeeded()); auto& e = dynamic_cast<prism::PrismEditor&>(*owner);
        prism::EditorTestAccess::defaults(e);
        check(e.keyPressed(juce::KeyPress('u', juce::ModifierKeys::altModifier, 0)), "Option+U was not consumed locally");
        check(prism::EditorTestAccess::previewing(e) && prism::EditorTestAccess::dialog(e), "Option+U did not open Chopper preview");
        check(prism::EditorTestAccess::shownCount(e) == 4 && sequence(p->getDocument())->notes.size() == 1, "Initial chop preview edited the processor or failed to show slices");
        auto* controls = prism::EditorTestAccess::dialog(e)->getCustomComponent(0); auto* division = sliderAt(*controls, 0); check(division, "Division control missing");
        const double initial = division->getValue(); division->setValue(division->getMinimum(), juce::sendNotificationSync);
        check(prism::EditorTestAccess::shownCount(e) > 4 && sequence(p->getDocument())->notes.size() == 1, "Changing chop rate did not update only the visible notes");
        division->setValue(initial, juce::sendNotificationSync); check(prism::EditorTestAccess::shownCount(e) == 4, "Preview accumulated transformations instead of using original notes");
        if (argc > 1) { auto folder = juce::File(argv[1]); folder.createDirectory(); auto file = folder.getChildFile("Chopper-Live-Preview.png"); file.deleteFile(); auto out = file.createOutputStream(); juce::PNGImageFormat png; check(out && png.writeImageToStream(e.createComponentSnapshot(e.getLocalBounds(), true), *out), "Preview snapshot failed"); }
        prism::EditorTestAccess::finish(e, 0); drain(); check(sequence(p->getDocument())->notes.size() == 1 && prism::EditorTestAccess::shownCount(e) == 1, "Cancel changed the authored notes");
        e.keyPressed(juce::KeyPress('u', juce::ModifierKeys::altModifier, 0)); prism::EditorTestAccess::finish(e, 1); drain();
        check(sequence(p->getDocument())->notes.size() == 4, "Apply did not commit the previewed slices"); p->undo(); prism::EditorTestAccess::refresh(e);
        check(sequence(p->getDocument())->notes.size() == 1, "Chopper Apply was not one undoable edit");
        prism::EditorTestAccess::quantize(e); controls = prism::EditorTestAccess::dialog(e)->getCustomComponent(0); auto* strength = sliderAt(*controls, 1); check(strength, "Quantize strength missing");
        check(std::abs(prism::EditorTestAccess::shownStart(e) - 0.25) < 1e-9, "Quantize preview did not snap displayed notes");
        strength->setValue(0, juce::sendNotificationSync); check(std::abs(prism::EditorTestAccess::shownStart(e) - 0.13) < 1e-9, "Zero-strength preview did not restore original timing");
        check(std::abs(sequence(p->getDocument())->notes[0].start - 0.13) < 1e-9, "Quantize preview changed playback data");
        p->edit([](prism::Document& d) { prism::Note n; n.id = d.nextId++; n.pitch = 64; prism::sequence(d, d.channels[0].id)->notes.push_back(n); });
        prism::EditorTestAccess::finish(e, 1); drain(); check(sequence(p->getDocument())->notes.size() == 2 && std::abs(sequence(p->getDocument())->notes[0].start - 0.13) < 1e-9, "Apply overwrote notes captured while preview was open");
        p->undo(); prism::EditorTestAccess::refresh(e);
        check(e.keyPressed(juce::KeyPress('u', juce::ModifierKeys::commandModifier, 0)), "Command+U was not consumed");
        check(!prism::EditorTestAccess::dialog(e) && sequence(p->getDocument())->notes.size() == 4, "Command+U did not stay immediate Quick Chop");
        auto* roll = rollAt(e); check(roll, "Piano roll missing");
        e.keyPressed(juce::KeyPress('p')); const auto pencil = roll->getMouseCursor();
        e.keyPressed(juce::KeyPress('c')); const auto slice = roll->getMouseCursor();
        check(pencil != slice && pencil != juce::MouseCursor::NormalCursor && slice != juce::MouseCursor::NormalCursor, "Tool selection did not update distinct custom cursors");
        p->editorBeingDeleted(owner.get()); owner.reset();
        std::cout << "TransformPreviewTests: visible non-cumulative chop/quantize, Cancel, one-undo Apply, take protection, Option/Command U and tool cursors passed\n"; return 0;
    } catch (const std::exception& ex) { std::cerr << "TransformPreviewTests FAILED: " << ex.what() << '\n'; return 1; }
}
