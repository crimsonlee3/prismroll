#include "PluginEditor.h"

#include <algorithm>
#include <cmath>
#include <limits>
#include <map>
#include <string>

namespace prism {
namespace {

constexpr int toolbarHeight = 32;
constexpr int footerHeight = 18;
constexpr int keyboardWidth = 58;
constexpr int rollHeaderHeight = 22;
constexpr int velocityHeight = 106;
constexpr int rulerHeight = 16;
constexpr int horizontalScrollBarHeight = 10;

const juce::Colour graphite { 0xff171a1d };
const juce::Colour panel { 0xff24282c };
const juce::Colour panelLight { 0xff30353a };
const juce::Colour gridDark { 0xff1d2023 };
const juce::Colour gridLight { 0xff25292d };
const juce::Colour lime { 0xff79be67 };
const juce::Colour limeDark { 0xff487a42 };
const juce::Colour orange { 0xffe8a64c };
const juce::Colour ghost { 0xff9aa1a6 };
const juce::Colour stepRed { 0xffc76058 };
constexpr auto lastSampleDirectorySetting = "PrismRollLastSampleDirectoryV01";
constexpr auto altDragCopySetting = "PrismRollAltDragCopyV013";
constexpr auto shortcutProfileSetting = "PrismRollShortcutProfileV02";
constexpr auto shortcutSchemaSetting = "PrismRollShortcutSchemaV02";
constexpr int shortcutSchemaVersion = 5;

template <typename Processor>
double processorBeatsPerBar (const Processor& p)
{
    // The processor getter is arriving alongside this editor work. This keeps
    // the editor source-compatible during that handoff while calling it whenever
    // it is publicly available.
    if constexpr (requires (const Processor& candidate) { candidate.getBeatsPerBar(); })
    {
        const auto beats = static_cast<double> (p.getBeatsPerBar());
        if (std::isfinite (beats) && beats > 0.0) return beats;
    }
    return 4.0;
}

// The loop API is supplied by the processor. Keeping these tiny adapters here
// lets an editor built against an older processor remain usable during a staged
// binary hand-off; current processors always take the first branch.
template <typename Processor>
int processorLoopMode (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getLoopMode(); })
        return static_cast<int> (p.getLoopMode());
    return 1; // Whole pattern is the only honest fallback when no loop API exists.
}

template <typename Processor>
void setProcessorLoopMode (Processor& p, int mode)
{
    if constexpr (requires (Processor& candidate) { candidate.setLoopMode (candidate.getLoopMode()); })
        p.setLoopMode (static_cast<decltype (p.getLoopMode())> (mode));
    else
        juce::ignoreUnused (p, mode);
}

template <typename Processor>
void setProcessorLoopRange (Processor& p, double startBeat, double endBeat)
{
    if constexpr (requires (Processor& candidate) { candidate.setLoopRange (0.0, 1.0); })
        p.setLoopRange (startBeat, endBeat);
    else
        juce::ignoreUnused (p, startBeat, endBeat);
}

template <typename Processor>
double processorLoopStart (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getLoopStart(); }) return p.getLoopStart();
    return 0.0;
}

template <typename Processor>
double processorLoopEnd (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getLoopEnd(); }) return p.getLoopEnd();
    return 0.0;
}

template <typename Processor>
double processorEffectiveLoopStart (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getEffectiveLoopStart(); }) return p.getEffectiveLoopStart();
    return 0.0;
}

template <typename Processor>
double processorEffectiveLoopEnd (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getEffectiveLoopEnd(); }) return p.getEffectiveLoopEnd();
    return 0.0;
}

template <typename Processor>
bool processorEffectiveLoopEnabled (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.isEffectiveLoopEnabled(); }) return p.isEffectiveLoopEnabled();
    return false;
}

template <typename Processor>
bool recordCountInClickEnabled (const Processor& p)
{
    if constexpr (requires (const Processor& candidate) { candidate.getRecordCountInClickEnabled(); })
        return p.getRecordCountInClickEnabled();
    return false;
}

template <typename Processor>
void setRecordCountInClickEnabled (Processor& p, bool enabled)
{
    if constexpr (requires (Processor& candidate) { candidate.setRecordCountInClickEnabled (true); })
        p.setRecordCountInClickEnabled (enabled);
    else
        juce::ignoreUnused (p, enabled);
}

enum class RackDropKind { none, audio, plugin };

RackDropKind rackDropKind (const juce::String& path)
{
    const auto extension = juce::File (path).getFileExtension().toLowerCase();
    if (extension == ".vst3" || extension == ".component") return RackDropKind::plugin;
    static constexpr const char* audioExtensions[] = { ".wav", ".wave", ".aif", ".aiff", ".flac", ".mp3", ".ogg", ".m4a", ".caf" };
    for (const auto* candidate : audioExtensions)
        if (extension == candidate) return RackDropKind::audio;
    return RackDropKind::none;
}

bool blackKey (int pitch)
{
    switch ((pitch % 12 + 12) % 12)
    {
        case 1: case 3: case 6: case 8: case 10: return true;
        default: return false;
    }
}

juce::String pitchName (int pitch)
{
    static constexpr const char* names[] = { "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B" };
    // FL octave display: MIDI 60 is C5. The underlying MIDI pitch is unchanged.
    return juce::String (names[(pitch % 12 + 12) % 12]) + juce::String (pitch / 12);
}

double snapValue (double value, double snap)
{
    if (snap <= 0.0) return value;
    return std::round (value / snap) * snap;
}

juce::String snapLabel (double beats)
{
    if (beats <= 0.0) return "Off";
    if (std::abs (beats - 4.0) < 0.0001) return "1 bar";
    if (std::abs (beats - 2.0) < 0.0001) return "1/2 bar";
    if (std::abs (beats - 1.0) < 0.0001) return "1 beat";
    if (std::abs (beats - 0.5) < 0.0001) return "1/2 beat";
    if (std::abs (beats - 0.25) < 0.0001) return "1/4 beat";
    if (std::abs (beats - 0.125) < 0.0001) return "1/8 beat";
    if (std::abs (beats - 0.0625) < 0.0001) return "1/16 beat";
    if (std::abs (beats - 1.0 / 3.0) < 0.0001) return "1/3 beat";
    if (std::abs (beats - 1.0 / 6.0) < 0.0001) return "1/6 beat";
    return juce::String (beats, 3) + " beats";
}

juce::File defaultVst3BrowseFolder()
{
    return { "/Library/Audio/Plug-Ins/VST3" };
}

juce::File defaultAuBrowseFolder()
{
    const juce::File systemFolder { "/Library/Audio/Plug-Ins/Components" };
    if (systemFolder.isDirectory()) return systemFolder;
    return juce::File::getSpecialLocation (juce::File::userHomeDirectory)
        .getChildFile ("Library/Audio/Plug-Ins/Components");
}

juce::File defaultSampleBrowseFolder()
{
    const auto home = juce::File::getSpecialLocation (juce::File::userHomeDirectory);
    const auto music = home.getChildFile ("Music");
    const auto samples = music.getChildFile ("Samples");
    if (samples.isDirectory()) return samples;
    if (music.isDirectory()) return music;
    return home;
}

juce::String externalUtf8 (const std::string& text)
{
    return juce::String::fromUTF8 (text.c_str());
}

juce::Colour noteColour (const Note& note)
{
    static const juce::Colour palette[] = { lime, juce::Colour (0xff78abcf), juce::Colour (0xffc278a9),
                                            juce::Colour (0xffd3ad54), juce::Colour (0xff9b82c7) };
    return palette[juce::jlimit (0, 4, note.color)];
}

const Sequence* sequenceForChannel (const Document& doc, int channelIndex)
{
    if (! juce::isPositiveAndBelow (channelIndex, (int) doc.channels.size())) return nullptr;
    return prism::sequence (doc, doc.channels[(size_t) channelIndex].id);
}

Sequence* sequenceForChannel (Document& doc, int channelIndex)
{
    if (! juce::isPositiveAndBelow (channelIndex, (int) doc.channels.size())) return nullptr;
    return prism::sequence (doc, doc.channels[(size_t) channelIndex].id);
}

struct DialogValues
{
    juce::String amount, second, velocity, pan, channelName;
    int colour = 1, slide = 1, portamento = 1;
};

struct MusicalRate
{
    const char* label;
    double beats;
    bool triplet;
};

// Exact musical rates, never a percentage-derived approximation. These labels
// correspond to quarter-note beats, so the value passed to the engine is stable.
static constexpr MusicalRate musicalRates[] = {
    { "1/32 note / 1/8 beat", 0.125, false },
    { "1/16 note / 1/4 beat", 0.25, false },
    { "1/8 note / 1/2 beat", 0.5, false },
    { "1/4 note / 1 beat", 1.0, false },
    { "1/2 note / 2 beats", 2.0, false },
    { "1 bar / 4 beats", 4.0, false },
    { "1/32 triplet / 1/12 beat", 1.0 / 12.0, true },
    { "1/16 triplet / 1/6 beat", 1.0 / 6.0, true },
    { "1/8 triplet / 1/3 beat", 1.0 / 3.0, true },
    { "1/4 triplet / 2/3 beat", 2.0 / 3.0, true },
    { "1/2 triplet / 4/3 beats", 4.0 / 3.0, true }
};

class MusicalGridControls final : public juce::Component
{
public:
    MusicalGridControls (bool showStrengthIn, double initialBeats)
        : showStrength (showStrengthIn)
    {
        familyLabel.setText ("Grid family", juce::dontSendNotification);
        addAndMakeVisible (familyLabel);
        family.addItem ("Straight notes", 1);
        family.addItem ("Triplet notes", 2);
        family.setTooltip ("Choose straight notes or triplets before choosing the exact division.");
        addAndMakeVisible (family);

        divisionLabel.setText ("Exact musical division", juce::dontSendNotification);
        addAndMakeVisible (divisionLabel);
        division.setSliderStyle (juce::Slider::LinearHorizontal);
        division.setTextBoxStyle (juce::Slider::TextBoxRight, false, 160, 20);
        division.textFromValueFunction = [this] (double) { return juce::String (rateForSlider().label); };
        division.setTooltip ("Choose an exact straight or triplet musical division.");
        addAndMakeVisible (division);
        family.onChange = [this] { updateDivisionRange (rateForSlider().beats); if (onChanged) onChanged(); };
        division.onValueChange = [this] { if (onChanged) onChanged(); };
        const auto nearest = nearestRate (initialBeats);
        family.setSelectedId (musicalRates[(size_t) nearest].triplet ? 2 : 1, juce::dontSendNotification);
        updateDivisionRange (initialBeats);

        if (showStrength)
        {
            strength.setRange (0.0, 100.0, 1.0);
            strength.setValue (100.0, juce::dontSendNotification);
            strength.setSliderStyle (juce::Slider::LinearHorizontal);
            strength.setTextBoxStyle (juce::Slider::TextBoxRight, false, 46, 20);
            strength.onValueChange = [this] { updateStrengthText(); if (onChanged) onChanged(); };
            addAndMakeVisible (strengthLabel);
            addAndMakeVisible (strength);
            updateStrengthText();
        }
        setSize (338, showStrength ? 128 : 86);
    }

    double gridBeats() const
    {
        return rateForSlider().beats;
    }

    float strengthNormalised() const { return (float) (strength.getValue() / 100.0); }
    std::function<void()> onChanged;

    void resized() override
    {
        auto area = getLocalBounds();
        familyLabel.setBounds (area.removeFromTop (16));
        family.setBounds (area.removeFromTop (23));
        divisionLabel.setBounds (area.removeFromTop (18));
        division.setBounds (area.removeFromTop (25));
        if (showStrength)
        {
            strengthLabel.setBounds (area.removeFromTop (18));
            strength.setBounds (area.removeFromTop (24));
        }
    }

private:
    int nearestRate (double beats) const
    {
        int nearest = 0;
        for (int i = 1; i < (int) std::size (musicalRates); ++i)
            if (std::abs (musicalRates[(size_t) i].beats - beats)
                < std::abs (musicalRates[(size_t) nearest].beats - beats)) nearest = i;
        return nearest;
    }

    int numberOfRatesInSelectedFamily() const
    {
        const bool triplet = family.getSelectedId() == 2;
        return (int) std::count_if (std::begin (musicalRates), std::end (musicalRates), [triplet] (const MusicalRate& rate) { return rate.triplet == triplet; });
    }

    const MusicalRate& rateForSlider() const
    {
        const bool triplet = family.getSelectedId() == 2;
        int wanted = juce::jlimit (0, std::max (0, numberOfRatesInSelectedFamily() - 1), (int) std::round (division.getValue()));
        for (const auto& rate : musicalRates)
            if (rate.triplet == triplet && wanted-- == 0) return rate;
        return musicalRates[0];
    }

    void updateDivisionRange (double wantedBeats)
    {
        const bool triplet = family.getSelectedId() == 2;
        int closest = 0, index = 0;
        double closestDistance = std::numeric_limits<double>::max();
        for (const auto& rate : musicalRates)
            if (rate.triplet == triplet)
            {
                const auto distance = std::abs (rate.beats - wantedBeats);
                if (distance < closestDistance) { closestDistance = distance; closest = index; }
                ++index;
            }
        division.setRange (0.0, (double) std::max (0, index - 1), 1.0);
        division.setValue (closest, juce::dontSendNotification);
    }

    void updateStrengthText()
    {
        strengthLabel.setText ("Quantize strength: " + juce::String ((int) std::round (strength.getValue())) + "%",
                               juce::dontSendNotification);
    }

    bool showStrength = false;
    juce::Label familyLabel, divisionLabel, strengthLabel;
    juce::ComboBox family;
    juce::Slider division, strength;
};

class PitchTransposeField final : public juce::Label
{
public:
    explicit PitchTransposeField (std::shared_ptr<DialogValues> dialogValues)
        : values (std::move (dialogValues))
    {
        setEditable (false, true, false);
        setJustificationType (juce::Justification::centred);
        setColour (juce::Label::textColourId, juce::Colour (0xffedf2f4));
        setSize (156, 28);
        setValue (valueFromText (values->amount, 0));
    }

    void mouseDown (const juce::MouseEvent& event) override
    {
        if (! event.mods.isLeftButtonDown()) return;
        dragging = true;
        dragStartY = (int) std::round (event.getPosition().y);
        dragStartValue = value;
    }

    void mouseDrag (const juce::MouseEvent& event) override
    {
        if (! dragging || ! event.mods.isLeftButtonDown()) return;
        setValue (dragStartValue + (dragStartY - (int) std::round (event.getPosition().y)) / 4);
    }

    void mouseUp (const juce::MouseEvent& event) override
    {
        dragging = false;
        juce::Label::mouseUp (event);
    }

protected:
    void paint (juce::Graphics& g) override
    {
        const auto bounds = getLocalBounds();
        g.setColour (juce::Colour (0xff1c2226));
        g.fillRect (bounds);
        g.setColour ((isMouseOverOrDragging() || hasKeyboardFocus (true)) ? juce::Colour (0xff69c6d7)
                                                                           : juce::Colour (0xff536169));
        g.drawRect (bounds, 1);
        g.setColour (findColour (juce::Label::textColourId));
        g.setFont (15.0f);
        g.drawText (getText(), bounds.reduced (6, 0), juce::Justification::centred, true);
    }

    void editorShown (juce::TextEditor* editor) override
    {
        juce::Label::editorShown (editor);
        editor->setInputRestrictions (8, "+-0123456789");
        // Return commits this field and cannot reach AlertWindow's Apply Off shortcut.
        editor->setEscapeAndReturnKeysConsumed (true);
    }

    void textWasEdited() override { setValue (valueFromText (getText(), value)); }

private:
    static int valueFromText (const juce::String& text, int fallback)
    {
        const auto trimmed = text.trim();
        if (trimmed.isEmpty()) return fallback;
        const int signLength = trimmed[0] == '+' || trimmed[0] == '-' ? 1 : 0;
        const auto digits = trimmed.substring (signLength);
        if (digits.isEmpty() || ! digits.containsOnly ("0123456789")) return fallback;
        return juce::jlimit (-24, 24, trimmed.getIntValue());
    }

    void setValue (int newValue)
    {
        value = juce::jlimit (-24, 24, newValue);
        values->amount = juce::String (value);
        setText (values->amount, juce::dontSendNotification);
    }

    std::shared_ptr<DialogValues> values;
    int value = 0, dragStartValue = 0, dragStartY = 0;
    bool dragging = false;
};

// finishEmbeddedDialog explicitly captures values while the editor still owns
// this child. Destructor capture is only a teardown safety net.
class CapturingAlert final : public juce::AlertWindow
{
public:
    CapturingAlert (const juce::String& title, std::shared_ptr<DialogValues> v)
        : AlertWindow (title, {}, juce::MessageBoxIconType::NoIcon), values (std::move (v)) {}

    ~CapturingAlert() override { capture(); }

    void capture()
    {
        if (auto* e = getTextEditor ("amount")) values->amount = e->getText();
        if (auto* e = getTextEditor ("second")) values->second = e->getText();
        if (auto* e = getTextEditor ("velocity")) values->velocity = e->getText();
        if (auto* e = getTextEditor ("pan")) values->pan = e->getText();
        if (auto* e = getTextEditor ("channelName")) values->channelName = e->getText();
        if (auto* c = getComboBoxComponent ("colour")) values->colour = c->getSelectedId();
        if (auto* c = getComboBoxComponent ("slide")) values->slide = c->getSelectedId();
        if (auto* c = getComboBoxComponent ("portamento")) values->portamento = c->getSelectedId();
    }
private:
    std::shared_ptr<DialogValues> values;
};

class ShortcutCapture final : public juce::KeyListener
{
public:
    juce::KeyPress captured;
    bool keyPressed (const juce::KeyPress& key, juce::Component* origin) override {
        if (key.getKeyCode() == juce::KeyPress::returnKey || key.getKeyCode() == juce::KeyPress::escapeKey || key.getKeyCode() == juce::KeyPress::tabKey) return false;
        captured = key;
        if (auto* field = dynamic_cast<juce::TextEditor*> (origin)) field->setText (key.getTextDescription(), false);
        return true;
    }
};

} // namespace

class PrismEditor::PianoRoll final : public juce::Component
{
public:
    explicit PianoRoll (PrismEditor& ownerIn) : owner (ownerIn)
    {
        setWantsKeyboardFocus (true);
        setMouseClickGrabsKeyboardFocus (true);

        auto configureOctaveButton = [this] (juce::TextButton& button, const juce::String& name,
                                             const juce::String& tooltip, Command command)
        {
            button.setName (name);
            button.setTooltip (tooltip);
            button.setWantsKeyboardFocus (false);
            button.setMouseClickGrabsKeyboardFocus (false);
            button.setColour (juce::TextButton::buttonColourId, juce::Colour (0xff343a3e));
            button.setColour (juce::TextButton::buttonOnColourId, limeDark);
            button.setColour (juce::TextButton::textColourOffId, juce::Colours::white.withAlpha (0.84f));
            button.setColour (juce::TextButton::textColourOnId, juce::Colours::black);
            button.onClick = [this, command]
            {
                owner.perform (InvocationInfo (command));
                // A mouse click explicitly returned to this piano roll. Keep the
                // next arrow shortcut local, but never pull focus through a modal.
                if (owner.activeDialog == nullptr && ! owner.transformPreviewActive)
                    grabKeyboardFocus();
            };
            addAndMakeVisible (button);
        };
        configureOctaveButton (octaveDownButton, "Octave down 12 semitones",
                               "Transpose selected notes, or all active-channel notes, down one octave (-12 semitones)",
                               transposeOctaveDown);
        configureOctaveButton (octaveUpButton, "Octave up 12 semitones",
                               "Transpose selected notes, or all active-channel notes, up one octave (+12 semitones)",
                               transposeOctaveUp);
    }

    bool keyPressed (const juce::KeyPress& key) override { return owner.keyPressed (key); }
    bool keyStateChanged (bool isDown) override { return owner.keyStateChanged (isDown); }
    void resized() override { layoutHeaderControls(); }

    void paint (juce::Graphics& g) override
    {
        auto bounds = getLocalBounds();
        g.fillAll (graphite);
        auto header = bounds.removeFromTop (rollHeaderHeight);
        auto velocity = bounds.removeFromBottom (velocityHeight);
        auto keyboard = bounds.removeFromLeft (keyboardWidth);
        auto grid = bounds;

        paintHeader (g, header);
        paintGrid (g, grid, keyboard);
        paintLoopRange (g, grid);
        paintKeyboard (g, keyboard, grid);
        paintVelocity (g, velocity);
        paintNotes (g, grid);
        paintPlayhead (g, grid, velocity);

        g.setColour (juce::Colours::black.withAlpha (0.65f));
        g.drawRect (getLocalBounds(), 1);
    }

    void mouseDown (const juce::MouseEvent& event) override
    {
        grabKeyboardFocus();
        const auto p = event.getPosition();
        mouseStart = p;
        dragKind = DragKind::none;
        gestureTransactionStarted = false;
        if (dragPreview) { owner.auditionOff (mousePitch); dragPreview = false; }
        if (p.y < rollHeaderHeight)
        {
            if (loopControlBounds().contains (p))
                owner.showLoopMenu (*this);
            else if (const auto index = toolStripIndexAt (p); index >= 0)
                owner.perform (InvocationInfo (commandForHeaderTool (toolForStripIndex (index))));
            else if (p.x < 29)
                owner.perform (InvocationInfo (toolSlide));
            else if (p.x < keyboardWidth)
                owner.perform (InvocationInfo (toolPortamento));
            return;
        }
        const auto grid = gridArea();
        const auto keys = keyboardArea();

        if (keys.contains (p))
        {
            mousePitch = yToPitch (p.y);
            owner.auditionOn (mousePitch, 0.8f);
            dragKind = DragKind::keyboard;
            return;
        }

        // The bar/loop ruler is display and navigation information only. Never
        // turn a ruler click into an accidental pencil-note insertion.
        if (rulerArea().contains (p)) return;

        if (velocityArea().contains (p) && p.x >= keyboardWidth)
        {
            // Normal lane drags paint any crossed velocity stem, including when
            // the press begins in blank space. Shift retains the former selected
            // group-stem adjustment for precise relative edits.
            if (! event.mods.isShiftDown())
            {
                // A velocity-lane press on a stem is also an audition gesture.
                // Use the stored velocity rather than a generic preview level.
                if (auto hit = noteAt (p, true))
                    if (const auto* note = findNote (*hit))
                    {
                        mousePitch = note->pitch;
                        owner.auditionOn (mousePitch, note->velocity);
                        dragPreview = true;
                    }
                dragKind = DragKind::velocityPaint;
                lastVelocityPoint = p;
                velocityPainted.clear();
                paintVelocitySwept (p, p);
                repaint();
            }
            else if (auto hit = noteAt (p, true))
            {
                if (! owner.selected.contains (*hit))
                {
                    owner.selected.clear();
                    owner.selected.insert (*hit);
                }
                captureDragNotes();
                velocityStart = findDragVelocity (*hit).value_or (0.8f);
                dragKind = DragKind::velocity;
                updateVelocity (normalisedVelocity (p));
                repaint();
            }
            return;
        }

        if (! grid.contains (p)) return;
        const auto hit = noteAt (p, false);
        if (event.mods.isRightButtonDown())
        {
            dragKind = DragKind::erase;
            lastErasePoint = p;
            eraseSwept (p, p);
            return;
        }

        // Ctrl/Cmd selection wins over the active drawing tool, even over a note.
        const bool modifierSelection = event.mods.isCommandDown() || event.mods.isCtrlDown();
        if (modifierSelection)
        {
            marquee = juce::Rectangle<int> (p.x, p.y, 1, 1);
            marqueeBase = owner.selected;
            marqueeToggle = event.mods.isShiftDown();
            if (! marqueeToggle) owner.selected.clear();
            dragKind = DragKind::marquee;
            return;
        }

        // Modifier selection and right erase take precedence over this handle.
        if (auto stretchHandle = visibleSelectionStretchHandle(); stretchHandle.has_value() && stretchHandle->contains (p))
        {
            beginStretchDrag();
            return;
        }

        // Paint is a brush, never the pencil's move/resize fallback.  A note
        // under the brush is useful as a length template, but is not itself
        // moved or duplicated when the press begins there.
        if (owner.tool == Tool::paint)
        {
            if (hit.has_value())
                if (const auto* templateNote = findNote (*hit)) owner.lastEditedLength = templateNote->length;
            paintedBrushPositions.clear();
            lastPaintPoint = p;
            dragKind = DragKind::paint;
            paintAt (p, event.mods.isAltDown());
            repaint();
            return;
        }

        // Slice owns every press in the grid, including empty space.  It only
        // draws a provisional line until mouse-up, so it can never fall through
        // into pencil insertion.
        if (owner.tool == Tool::slice)
        {
            sliceStart = sliceEnd = p;
            sliceAltBypass = event.mods.isAltDown();
            sliceGridLocked = event.mods.isShiftDown();
            dragKind = DragKind::slice;
            repaint();
            return;
        }

        if (hit.has_value())
        {
            const auto id = *hit;
            if (owner.tool == Tool::deleteNotes)
            {
                owner.mutate ([id, this] (Document& doc)
                {
                    if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                        std::erase_if (s->notes, [id] (const Note& n) { return n.id == id; });
                });
                owner.selected.erase (id);
                return;
            }

            if (owner.tool == Tool::mute)
            {
                mutedIds.clear();
                lastMutePoint = p;
                dragKind = DragKind::mute;
                toggleMutedNotes ({ id });
                return;
            }

            if (owner.tool == Tool::audition)
            {
                beginAudition (id);
                return;
            }

            if (owner.tool == Tool::zoom)
            {
                owner.zoomX = juce::jlimit (24.0f, 220.0f, owner.zoomX * (event.mods.isShiftDown() ? 0.84f : 1.18f));
                owner.horizontalZoomIsFit = false;
                repaint();
                return;
            }

            if (! owner.selected.contains (id)) {
                owner.selected.clear();
                owner.selected.insert (id);
            }

            captureDragNotes();
            const auto rect = noteRectangle (*findNote (id), grid);
            resizing = p.x >= rect.getRight() - 5;
            resizingFront = ! resizing && rect.getWidth() > 12 && p.x <= rect.getX() + 5;
            resizing = resizing || resizingFront;

            // Shift is the legacy clone modifier.  Alt cloning is intentionally
            // sampled only on mouse-down, so pressing Alt later still just bypasses snap.
            if (resizing && ! resizingFront && event.mods.isShiftDown() && dragIds.size() > 1)
            {
                beginStretchDrag();
                return;
            }
            if (! resizing && (event.mods.isShiftDown() || (event.mods.isAltDown() && owner.altDragCopies)))
                cloneCapturedNotes();

            if (const auto* clicked = findNote (id)) {
                // A template click deliberately keeps sub-snap lengths.  Snap
                // affects new-note placement, not the source duration.
                owner.lastEditedLength = clicked->length;
                mousePitch = clicked->pitch;
                owner.auditionOn (mousePitch, clicked->velocity);
                dragPreview = true;
            }

            dragKind = resizing ? DragKind::resize : DragKind::move;
            repaint();
            return;
        }

        // These tools are intentionally non-creating in blank space.  Audition
        // still enters its drag state so a sweep started in empty space can
        // sound a crossed note, but it never authors one.
        if (owner.tool == Tool::deleteNotes || owner.tool == Tool::mute || owner.tool == Tool::zoom)
            return;
        if (owner.tool == Tool::audition)
        {
            auditionedId.reset();
            dragKind = DragKind::audition;
            return;
        }

        if (owner.tool == Tool::select || event.mods.isShiftDown())
        {
            marqueeBase = owner.selected;
            marqueeToggle = event.mods.isShiftDown();
            if (! marqueeToggle) owner.selected.clear();
            marquee = juce::Rectangle<int> (p.x, p.y, 1, 1);
            dragKind = DragKind::marquee;
            return;
        }

        const auto pitch = yToPitch (p.y);
        const auto start = snappedBeat (xToBeat (p.x), event.mods.isAltDown());
        // A deliberately shortened Alt-resize becomes the next pencil-note length;
        // snap controls placement, not an unwanted replacement default duration.
        const auto length = std::max (1.0 / ticksPerQuarter, owner.lastEditedLength);
        Id made = 0;
        const bool makeSlide = owner.tool == Tool::slide;
        const bool makePortamento = owner.tool == Tool::portamento;
        owner.mutate ([this, start, length, pitch, makeSlide, makePortamento, &made] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
            {
                Note n;
                n.id = doc.nextId++;
                n.start = std::max (0.0, start);
                n.length = length;
                n.pitch = pitch;
                n.velocity = 0.8f;
                n.slide = makeSlide;
                n.portamento = makePortamento;
                s->notes.push_back (n);
                made = n.id;
            }
        });
        owner.selected.clear();
        if (made != 0) owner.selected.insert (made);
        // Creating the note above made the one checkpoint for this whole drag.
        gestureTransactionStarted = true;
        captureDragNotes();
        mousePitch = pitch;
        owner.auditionOn (mousePitch);
        dragPreview = true;
        dragKind = DragKind::move;
        repaint();
    }

    void mouseDrag (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (dragKind == DragKind::keyboard)
        {
            const auto next = yToPitch (p.y);
            if (next != mousePitch)
            {
                owner.auditionOff (mousePitch);
                mousePitch = next;
                owner.auditionOn (mousePitch);
            }
            return;
        }

        if (dragKind == DragKind::paint)
        {
            paintSwept (lastPaintPoint, p, event.mods.isAltDown());
            lastPaintPoint = p;
            repaint();
            return;
        }

        if (dragKind == DragKind::slice)
        {
            sliceEnd = p;
            sliceAltBypass = event.mods.isAltDown();
            // Sample modifiers on every drag event: Shift can be pressed and
            // released while the blade is held, and Alt must still opt out of
            // the selected snap even in the vertical-guide mode.
            sliceGridLocked = event.mods.isShiftDown();
            repaint();
            return;
        }

        if (dragKind == DragKind::mute)
        {
            toggleMutedSwept (lastMutePoint, p);
            lastMutePoint = p;
            repaint();
            return;
        }

        if (dragKind == DragKind::audition)
        {
            if (const auto hit = noteAt (p, false)) beginAudition (*hit);
            else endAudition();
            return;
        }

        if (dragKind == DragKind::marquee)
        {
            marquee = juce::Rectangle<int>::leftTopRightBottom (std::min (mouseStart.x, p.x), std::min (mouseStart.y, p.y),
                                                                 std::max (mouseStart.x, p.x) + 1, std::max (mouseStart.y, p.y) + 1);
            updateMarqueeSelection();
            repaint();
            return;
        }

        if (dragKind == DragKind::erase)
        {
            eraseSwept (lastErasePoint, p);
            lastErasePoint = p;
            repaint();
            return;
        }

        if (dragKind == DragKind::velocity)
        {
            updateVelocity (normalisedVelocity (p));
            repaint();
            return;
        }

        if (dragKind == DragKind::velocityPaint)
        {
            paintVelocitySwept (lastVelocityPoint, p);
            lastVelocityPoint = p;
            repaint();
            return;
        }

        if (dragKind == DragKind::stretch)
        {
            updateStretch (event);
            return;
        }

        if (dragKind != DragKind::move && dragKind != DragKind::resize) return;
        const auto rawBeat = (double) (p.x - mouseStart.x) / owner.zoomX;
        const auto deltaBeat = event.mods.isAltDown() ? rawBeat : snapValue (rawBeat, owner.snapBeats);
        const auto deltaPitch = (int) std::round ((double) (mouseStart.y - p.y) / owner.rowHeight);
        const auto ids = dragIds;
        const auto base = dragNotes;
        const auto minimum = minimumNoteLength (event.mods.isAltDown());

        bool changed = false;
        for (const auto& note : base)
        {
            if (dragKind == DragKind::resize && resizingFront)
            {
                const auto end = note.start + note.length;
                if (std::abs (juce::jlimit (0.0, end - minimum, note.start + deltaBeat) - note.start) > 0.0000001) { changed = true; break; }
            }
            else if (dragKind == DragKind::resize)
            {
                if (std::abs (std::max (minimum, note.length + deltaBeat) - note.length) > 0.0000001) { changed = true; break; }
            }
            else if (std::abs (std::max (0.0, note.start + deltaBeat) - note.start) > 0.0000001
                     || juce::jlimit (0, 127, note.pitch + deltaPitch) != note.pitch) { changed = true; break; }
        }
        if (! changed) return;

        beginGestureTransaction();

        owner.mutate ([this, ids, base, deltaBeat, deltaPitch, minimum] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
            {
                for (size_t i = 0; i < ids.size(); ++i)
                {
                    auto it = std::find_if (s->notes.begin(), s->notes.end(), [id = ids[i]] (const Note& n) { return n.id == id; });
                    if (it == s->notes.end()) continue;
                    if (dragKind == DragKind::resize && resizingFront)
                    {
                        // front edge: the end stays put, the start moves
                        const auto end = base[i].start + base[i].length;
                        it->start = juce::jlimit (0.0, std::max (0.0, end - minimum), base[i].start + deltaBeat);
                        it->length = end - it->start;
                    }
                    else if (dragKind == DragKind::resize)
                        it->length = std::max (minimum, base[i].length + deltaBeat);
                    else
                    {
                        it->start = std::max (0.0, base[i].start + deltaBeat);
                        it->pitch = juce::jlimit (0, 127, base[i].pitch + deltaPitch);
                    }
                }
            }
        }, false);
        if (dragKind == DragKind::resize && ! resizingFront && ! base.empty())
            owner.lastEditedLength = std::max (minimum, base.front().length + deltaBeat);
        if (dragKind == DragKind::move && ! base.empty()) {
            const int next = juce::jlimit (0, 127, base.front().pitch + deltaPitch);
            if (next != mousePitch) { owner.auditionOff (mousePitch); mousePitch = next; owner.auditionOn (mousePitch, base.front().velocity); }
        }
        repaint();
    }

    void mouseUp (const juce::MouseEvent& event) override
    {
        if (dragKind == DragKind::slice)
        {
            sliceEnd = event.getPosition();
            // Commit the last visible held guide. Mouse-up events can omit the
            // modifier bits; do not turn an Alt/free preview into a snapped cut.
            commitSlice();
        }
        if (dragKind == DragKind::audition) endAudition();
        if (dragPreview || dragKind == DragKind::keyboard) owner.auditionOff (mousePitch);
        dragPreview = false;
        if (dragKind == DragKind::move || dragKind == DragKind::resize || dragKind == DragKind::velocity)
            owner.setStatus ("Edited " + juce::String ((int) dragIds.size()) + " note" + ((dragIds.size() == 1) ? "" : "s"));
        else if (dragKind == DragKind::paint)
            owner.setStatus ("Painted " + juce::String ((int) paintedBrushPositions.size()) + " snapped position" + (paintedBrushPositions.size() == 1 ? "" : "s"));
        else if (dragKind == DragKind::slice && ! slicedIds.empty())
            owner.setStatus ("Sliced " + juce::String ((int) slicedIds.size()) + " note" + (slicedIds.size() == 1 ? "" : "s"));
        else if (dragKind == DragKind::mute && ! mutedIds.empty())
            owner.setStatus ("Toggled mute on " + juce::String ((int) mutedIds.size()) + " note" + (mutedIds.size() == 1 ? "" : "s"));
        else if (dragKind == DragKind::velocityPaint)
            owner.setStatus ("Painted velocity on " + juce::String ((int) velocityPainted.size()) + " note" + (velocityPainted.size() == 1 ? "" : "s"));
        else if (dragKind == DragKind::stretch)
            owner.setStatus ("Stretched " + juce::String ((int) dragIds.size()) + " selected notes");
        else if (dragKind == DragKind::erase && ! erasedIds.empty())
            owner.setStatus ("Erased " + juce::String ((int) erasedIds.size()) + " note" + ((erasedIds.size() == 1) ? "" : "s"));
        dragKind = DragKind::none;
        gestureTransactionStarted = false;
        erasedIds.clear();
        mutedIds.clear();
        slicedIds.clear();
        paintedBrushPositions.clear();
        velocityPainted.clear();
        marquee = {};
        repaint();
    }

    void mouseEnter (const juce::MouseEvent& event) override
    {
        updateToolCursor (event.getPosition());
    }

    void mouseExit (const juce::MouseEvent&) override
    {
        // Leaving an audition sweep must not leave a host/preview voice held.
        if (dragKind == DragKind::audition) endAudition();
    }

    void focusGained (FocusChangeType) override { refreshToolCursor(); }
    void visibilityChanged() override { if (isVisible()) refreshToolCursor(); }

    void mouseDoubleClick (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (auto hit = noteAt (p, false))
        {
            owner.showNoteProperties (*hit);
            return;
        }
        if (auto other = ghostChannelAt (p))
            owner.setActiveChannel (*other);
    }

    void refreshToolCursor() {
        const auto point = getMouseXYRelative();
        if (getLocalBounds().contains (point))
            updateToolCursor (point);
        else {
            owner.setTooltip ({});
            setMouseCursor (cursorForTool (owner.tool));
        }
    }
    static juce::MouseCursor cursorForTool(Tool value) {
        static const std::array<juce::MouseCursor, 10> cursors = [] {
            std::array<juce::MouseCursor, 10> result;
            for (int index = 0; index < 10; ++index) {
                juce::Image image(juce::Image::ARGB, 32, 32, true); juce::Graphics g(image);
                drawToolGlyph(g, {4, 4, 27, 27}, index < 8 ? static_cast<Tool>(index) : Tool::pencil, juce::Colours::white);
                g.setColour(juce::Colour(0xfffac473)); g.drawLine(0, 2, 5, 2); g.drawLine(2, 0, 2, 5);
                if (index >= 8) { g.drawLine(20, 3, 28, 3); g.drawLine(28, 3, 28, 10); }
                result[static_cast<std::size_t>(index)] = juce::MouseCursor(image, 2, 2);
            }
            return result;
        }();
        return cursors[static_cast<std::size_t>(value)];
    }

    void mouseMove (const juce::MouseEvent& event) override
    {
        updateToolCursor (event.getPosition());
    }

    void mouseWheelMove (const juce::MouseEvent&, const juce::MouseWheelDetails& wheel) override
    {
        const auto mods = juce::ModifierKeys::getCurrentModifiers();
        // JUCE's command modifier is Ctrl on some hosts, but native Linux test
        // and embedding paths can still report Ctrl explicitly.
        const bool commandOrControl = mods.isCommandDown() || mods.isCtrlDown();
        if (commandOrControl && mods.isShiftDown())
        {
            owner.zoomX = juce::jlimit (24.0f, 220.0f, owner.zoomX * (wheel.deltaY > 0 ? 1.12f : 0.89f));
            owner.horizontalZoomIsFit = false;
            owner.updateHorizontalScrollBar();
        }
        else if (commandOrControl)
            owner.rowHeight = juce::jlimit (8, 32, owner.rowHeight + (wheel.deltaY > 0 ? 1 : -1));
        else if (std::abs (wheel.deltaX) > 0.0001f || mods.isShiftDown())
            owner.setViewBeat (owner.viewBeat - (std::abs (wheel.deltaX) > 0.0001f ? wheel.deltaX : wheel.deltaY) * 3.0);
        else
            owner.topPitch = juce::jlimit (18, 120, owner.topPitch + (wheel.deltaY > 0 ? -3 : 3));
        repaint();
    }

private:
    enum class DragKind { none, keyboard, audition, paint, slice, mute, move, resize, stretch, marquee, velocity, velocityPaint, erase };
    PrismEditor& owner;
    DragKind dragKind = DragKind::none;
    juce::Point<int> mouseStart;
    juce::Rectangle<int> marquee;
    std::vector<Id> dragIds;
    std::vector<Note> dragNotes;
    int mousePitch = 60;
    bool resizing = false, resizingFront = false;  // front = drag the note's start edge (0.1.14)
    bool dragPreview = false;
    bool gestureTransactionStarted = false;
    float velocityStart = 0.8f;
    juce::Point<int> lastErasePoint;
    juce::Point<int> lastPaintPoint;
    juce::Point<int> lastMutePoint;
    juce::Point<int> lastVelocityPoint;
    std::set<Id> erasedIds;
    std::set<Id> mutedIds;
    std::set<Id> slicedIds;
    // Quantised tick + row is stable across slow, fast, and overlapping brush
    // callbacks.  It is deliberately gesture-local so a later brush can edit
    // the same musical position.
    std::set<std::pair<long long, int>> paintedBrushPositions;
    std::set<Id> velocityPainted;
    std::set<Id> marqueeBase;
    std::optional<Id> auditionedId;
    int auditionPitch = 60;
    float auditionVelocity = 0.8f;
    juce::TextButton octaveDownButton { "-12" };
    juce::TextButton octaveUpButton { "+12" };
    juce::Point<int> sliceStart, sliceEnd;
    bool sliceAltBypass = false;
    bool sliceGridLocked = false;
    bool marqueeToggle = false;
    double stretchAnchorStart = 0.0;
    double stretchOriginalEnd = 0.0;
    bool stretchEndpointWasOffscreen = false;

    juce::Rectangle<int> rollBody() const { return getLocalBounds().withTrimmedTop (rollHeaderHeight).withTrimmedBottom (velocityHeight); }
    juce::Rectangle<int> gridArea() const { return rollBody().withTrimmedLeft (keyboardWidth); }
    juce::Rectangle<int> keyboardArea() const { return rollBody().removeFromLeft (keyboardWidth); }
    juce::Rectangle<int> velocityArea() const { return getLocalBounds().removeFromBottom (velocityHeight); }
    juce::Rectangle<int> rulerArea() const { return gridArea().withHeight (std::min (rulerHeight, gridArea().getHeight())); }
    juce::Rectangle<int> loopControlBounds() const
    {
        return { std::max (keyboardWidth + 96, getWidth() - 104), 3,
                 std::max (0, std::min (100, getWidth() - keyboardWidth - 8)), 16 };
    }

    juce::Rectangle<int> octaveControlsBounds() const
    {
        constexpr int buttonWidth = 31;
        constexpr int buttonGap = 2;
        const auto loop = loopControlBounds();
        const auto controls = juce::Rectangle<int> (loop.getX() - (buttonWidth * 2 + buttonGap + 3), 2,
                                                    buttonWidth * 2 + buttonGap, rollHeaderHeight - 4);
        // Do not cover the title/active-tool label at an unusually narrow size.
        return controls.getX() >= keyboardWidth + 96 ? controls : juce::Rectangle<int> {};
    }

    void layoutHeaderControls()
    {
        const auto controls = octaveControlsBounds();
        constexpr int buttonWidth = 31;
        constexpr int buttonGap = 2;
        if (controls.isEmpty())
        {
            octaveDownButton.setBounds ({ });
            octaveUpButton.setBounds ({ });
            octaveDownButton.setVisible (false);
            octaveUpButton.setVisible (false);
            return;
        }
        octaveDownButton.setBounds (controls.withWidth (buttonWidth));
        octaveUpButton.setBounds (controls.withTrimmedLeft (buttonWidth + buttonGap));
        octaveDownButton.setVisible (true);
        octaveUpButton.setVisible (true);
    }

    static constexpr int toolStripCount = 8;
    static constexpr int toolStripPitch = 18;

    juce::Rectangle<int> toolStripBounds() const
    {
        const int left = keyboardWidth + 96; // the PIANO ROLL title and active tool name
        const auto octaveControls = octaveControlsBounds();
        const int right = octaveControls.isEmpty() ? loopControlBounds().getX() - 6
                                                   : octaveControls.getX() - 6;
        const int width = toolStripCount * toolStripPitch;
        if (right - left < width) return {};
        return { left + (right - left - width) / 2, 2, width, rollHeaderHeight - 4 };
    }

    juce::Rectangle<int> toolButtonBounds (int index) const
    {
        const auto strip = toolStripBounds();
        return { strip.getX() + index * toolStripPitch, strip.getY(), toolStripPitch - 1, strip.getHeight() };
    }

    int toolStripIndexAt (juce::Point<int> point) const
    {
        const auto strip = toolStripBounds();
        if (! strip.contains (point)) return -1;
        const int index = (point.x - strip.getX()) / toolStripPitch;
        return juce::isPositiveAndBelow (index, toolStripCount) ? index : -1;
    }

    static Tool toolForStripIndex (int index)
    {
        switch (index)
        {
            case 0: return Tool::pencil;
            case 1: return Tool::paint;
            case 2: return Tool::slice;
            case 3: return Tool::deleteNotes;
            case 4: return Tool::select;
            case 5: return Tool::mute;
            case 6: return Tool::audition;
            case 7: return Tool::zoom;
            default: return Tool::pencil;
        }
    }

    static Command commandForHeaderTool (Tool value)
    {
        switch (value)
        {
            case Tool::pencil: return toolPencil;
            case Tool::paint: return toolPaint;
            case Tool::slice: return toolSlice;
            case Tool::deleteNotes: return toolDelete;
            case Tool::select: return toolSelect;
            case Tool::mute: return toolMute;
            case Tool::audition: return toolAudition;
            case Tool::zoom: return toolZoom;
            case Tool::slide: return toolSlide;
            case Tool::portamento: return toolPortamento;
        }
        return toolPencil;
    }

    static juce::String headerToolKey (Tool value)
    {
        switch (value)
        {
            case Tool::pencil: return "P";
            case Tool::paint: return "B";
            case Tool::slice: return "C";
            case Tool::deleteNotes: return "D";
            case Tool::select: return "E";
            case Tool::mute: return "T";
            case Tool::audition: return "Y";
            case Tool::zoom: return "Z";
            default: return {};
        }
    }

    static juce::String headerToolTooltip (Tool value)
    {
        switch (value)
        {
            case Tool::pencil: return "Pencil tool (P) — add and move notes";
            case Tool::paint: return "Paint tool (B) — paint notes";
            case Tool::slice: return "Slice tool (C) — Shift vertical/grid-lock; Alt free";
            case Tool::deleteNotes: return "Delete tool (D) — delete clicked notes";
            case Tool::select: return "Select tool (E) — marquee select notes";
            case Tool::mute: return "Mute tool (T) — toggle note muting";
            case Tool::audition: return "Playback tool (Y) — audition clicked notes";
            case Tool::zoom: return "Zoom tool (Z) — click to zoom; Shift-click out";
            default: return {};
        }
    }

    static void drawToolGlyph (juce::Graphics& g, juce::Rectangle<int> button, Tool value, juce::Colour colour)
    {
        const auto r = button.reduced (3).toFloat();
        const auto x = r.getX(), y = r.getY(), w = r.getWidth(), h = r.getHeight();
        const auto stroke = juce::PathStrokeType (1.25f, juce::PathStrokeType::curved, juce::PathStrokeType::rounded);
        g.setColour (colour);

        switch (value)
        {
            case Tool::pencil:
            {
                juce::Path pencil;
                pencil.startNewSubPath (x + 1.0f, y + h - 2.0f);
                pencil.lineTo (x + 2.0f, y + h - 5.0f);
                pencil.lineTo (x + w - 3.0f, y + 1.0f);
                pencil.lineTo (x + w - 1.0f, y + 3.0f);
                pencil.lineTo (x + 4.0f, y + h - 2.0f);
                pencil.closeSubPath();
                g.strokePath (pencil, stroke);
                break;
            }
            case Tool::paint:
            {
                g.drawLine (x + 3.0f, y + 2.0f, x + w - 3.0f, y + h - 4.0f, 1.6f);
                juce::Path brush;
                brush.addRoundedRectangle (x + w - 4.5f, y + h - 5.0f, 4.5f, 3.5f, 1.0f);
                g.fillPath (brush);
                break;
            }
            case Tool::slice:
            {
                g.drawEllipse (x + 0.5f, y + 1.0f, 3.5f, 3.5f, 1.1f);
                g.drawEllipse (x + 0.5f, y + h - 4.5f, 3.5f, 3.5f, 1.1f);
                juce::Path blades;
                blades.startNewSubPath (x + 3.8f, y + 3.0f); blades.lineTo (x + w - 0.5f, y + h - 1.0f);
                blades.startNewSubPath (x + 3.8f, y + h - 3.0f); blades.lineTo (x + w - 0.5f, y + 1.0f);
                g.strokePath (blades, stroke);
                break;
            }
            case Tool::deleteNotes:
            {
                juce::Path eraser;
                eraser.startNewSubPath (x + 2.0f, y + h - 3.0f);
                eraser.lineTo (x + w - 4.0f, y + 1.0f);
                eraser.lineTo (x + w - 1.0f, y + 4.0f);
                eraser.lineTo (x + 5.0f, y + h - 1.0f);
                eraser.closeSubPath();
                g.strokePath (eraser, stroke);
                g.drawLine (x + 1.0f, y + h - 0.5f, x + w - 1.0f, y + h - 0.5f, 1.0f);
                break;
            }
            case Tool::select:
            {
                juce::Path pointer;
                pointer.startNewSubPath (x + 1.5f, y + 0.5f);
                pointer.lineTo (x + 1.5f, y + h - 1.0f);
                pointer.lineTo (x + 5.0f, y + h - 4.0f);
                pointer.lineTo (x + 7.0f, y + h - 0.5f);
                pointer.lineTo (x + 9.0f, y + h - 1.8f);
                pointer.lineTo (x + 6.8f, y + h - 5.0f);
                pointer.lineTo (x + w - 0.5f, y + h - 5.0f);
                pointer.closeSubPath();
                g.fillPath (pointer);
                break;
            }
            case Tool::mute:
            {
                juce::Path speaker;
                speaker.startNewSubPath (x + 1.0f, y + h * 0.42f);
                speaker.lineTo (x + 4.0f, y + h * 0.42f);
                speaker.lineTo (x + 7.0f, y + 1.5f);
                speaker.lineTo (x + 7.0f, y + h - 1.5f);
                speaker.lineTo (x + 4.0f, y + h * 0.58f);
                speaker.lineTo (x + 1.0f, y + h * 0.58f);
                speaker.closeSubPath();
                g.fillPath (speaker);
                g.drawLine (x + 1.5f, y + 1.0f, x + w - 0.5f, y + h - 1.0f, 1.5f);
                break;
            }
            case Tool::audition:
            {
                juce::Path play;
                play.startNewSubPath (x + 2.0f, y + 1.0f);
                play.lineTo (x + 2.0f, y + h - 1.0f);
                play.lineTo (x + 8.5f, y + h * 0.5f);
                play.closeSubPath();
                g.fillPath (play);
                juce::Path sound;
                sound.startNewSubPath (x + 9.5f, y + 3.0f); sound.quadraticTo (x + w - 0.5f, y + h * 0.5f, x + 9.5f, y + h - 3.0f);
                g.strokePath (sound, stroke);
                break;
            }
            case Tool::zoom:
            {
                g.drawEllipse (x + 1.0f, y + 1.0f, 6.5f, 6.5f, 1.25f);
                g.drawLine (x + 6.0f, y + 6.0f, x + w - 0.5f, y + h - 0.5f, 1.5f);
                g.drawLine (x + 2.5f, y + 4.25f, x + 6.0f, y + 4.25f, 1.0f);
                g.drawLine (x + 4.25f, y + 2.5f, x + 4.25f, y + 6.0f, 1.0f);
                break;
            }
            default: break;
        }
    }

    double xToBeat (int x) const { return owner.viewBeat + ((double) (x - keyboardWidth) / owner.zoomX); }
    int beatToX (double beat) const { return keyboardWidth + (int) std::round ((beat - owner.viewBeat) * owner.zoomX); }
    int yToPitch (int y) const { return juce::jlimit (0, 127, owner.topPitch - (y - rollHeaderHeight) / owner.rowHeight); }
    int pitchToY (int pitch) const { return rollHeaderHeight + (owner.topPitch - pitch) * owner.rowHeight; }
    double snappedBeat (double beat, bool bypass) const { return bypass ? beat : snapValue (beat, owner.snapBeats); }
    double minimumNoteLength (bool bypassSnap) const
    {
        const auto oneTick = 1.0 / ticksPerQuarter;
        return bypassSnap || owner.snapBeats <= 0.0 ? oneTick : std::max (oneTick, owner.snapBeats);
    }

    void updateToolCursor (juce::Point<int> p)
    {
        if (p.y < rollHeaderHeight)
        {
            if (const auto index = toolStripIndexAt (p); index >= 0)
                owner.setTooltip (headerToolTooltip (toolForStripIndex (index)));
            else
                owner.setTooltip ({ });
            setMouseCursor (toolStripIndexAt (p) >= 0 ? juce::MouseCursor::PointingHandCursor
                                                       : juce::MouseCursor::NormalCursor);
            return;
        }

        owner.setTooltip (owner.tool == Tool::slice ? "Shift vertical/grid-lock; Alt free" : juce::String {});
        const bool canResize = owner.tool == Tool::pencil || owner.tool == Tool::paint
                            || owner.tool == Tool::slide || owner.tool == Tool::portamento;
        if (canResize)
        {
            if (auto handle = visibleSelectionStretchHandle(); handle.has_value() && handle->contains (p))
            {
                setMouseCursor (juce::MouseCursor::LeftRightResizeCursor);
                return;
            }
            if (auto hit = noteAt (p, false))
                if (const auto* note = findNote (*hit))
                {
                    const auto r = noteRectangle (*note, gridArea());
                    const bool edge = p.x >= r.getRight() - 6 || (r.getWidth() > 12 && p.x <= r.getX() + 5);
                    setMouseCursor (edge ? juce::MouseCursor::LeftRightResizeCursor : cursorForTool (owner.tool));
                    return;
                }
        }
        setMouseCursor (cursorForTool (owner.tool));
    }

    void paintAt (juce::Point<int> p, bool bypassSnap)
    {
        if (! gridArea().contains (p)) return;
        const auto start = std::max (0.0, snappedBeat (xToBeat (p.x), bypassSnap));
        const auto pitch = yToPitch (p.y);
        const auto key = std::pair { (long long) std::llround (start * ticksPerQuarter), pitch };
        if (! paintedBrushPositions.insert (key).second) return;

        // Never stack a second painted note at an occupied snapped cell.  This
        // includes an ordinary template note under the initial brush press.
        if (const auto* sequence = owner.activeSequence())
            if (std::any_of (sequence->notes.begin(), sequence->notes.end(), [start, pitch] (const Note& n)
                { return n.pitch == pitch && std::abs (n.start - start) < 0.5 / ticksPerQuarter; })) return;

        const auto length = std::max (1.0 / ticksPerQuarter, owner.lastEditedLength);
        beginGestureTransaction();
        owner.mutate ([this, start, length, pitch] (Document& doc)
        {
            if (auto* sequence = sequenceForChannel (doc, owner.activeChannel()))
            {
                Note note;
                note.id = doc.nextId++;
                note.start = start;
                note.length = length;
                note.pitch = pitch;
                note.velocity = 0.8f;
                sequence->notes.push_back (note);
            }
        }, false);
    }

    void paintSwept (juce::Point<int> from, juce::Point<int> to, bool bypassSnap)
    {
        const auto gridStep = owner.snapBeats > 0.0 ? owner.snapBeats : 0.25;
        const auto xStep = std::max (1.0, gridStep * owner.zoomX);
        const auto yStep = std::max (1, owner.rowHeight);
        const auto count = std::max (1, (int) std::ceil (std::max (std::abs (to.x - from.x) / xStep,
                                                                     std::abs (to.y - from.y) / (double) yStep)));
        for (int i = 1; i <= count; ++i)
        {
            const auto t = (double) i / (double) count;
            paintAt ({ (int) std::lround (from.x + (to.x - from.x) * t),
                      (int) std::lround (from.y + (to.y - from.y) * t) }, bypassSnap);
        }
    }

    void toggleMutedNotes (const std::vector<Id>& hits)
    {
        std::vector<Id> fresh;
        fresh.reserve (hits.size());
        for (const auto id : hits)
            if (mutedIds.insert (id).second) fresh.push_back (id);
        if (fresh.empty()) return;

        beginGestureTransaction();
        owner.mutate ([this, fresh] (Document& doc)
        {
            if (auto* sequence = sequenceForChannel (doc, owner.activeChannel()))
                for (const auto id : fresh)
                    if (auto note = std::find_if (sequence->notes.begin(), sequence->notes.end(), [id] (const Note& n) { return n.id == id; }); note != sequence->notes.end())
                        note->muted = ! note->muted;
        }, false);
    }

    void toggleMutedSwept (juce::Point<int> from, juce::Point<int> to)
    {
        const auto* sequence = owner.activeSequence();
        if (sequence == nullptr) return;
        const juce::Line<float> segment (from.toFloat(), to.toFloat());
        std::vector<Id> hits;
        for (const auto& note : sequence->notes)
        {
            if (mutedIds.contains (note.id)) continue;
            const auto r = noteRectangle (note, gridArea()).toFloat();
            const bool crosses = r.contains (from.toFloat()) || r.contains (to.toFloat())
                || segment.intersects ({ r.getTopLeft(), r.getTopRight() })
                || segment.intersects ({ r.getTopRight(), r.getBottomRight() })
                || segment.intersects ({ r.getBottomRight(), r.getBottomLeft() })
                || segment.intersects ({ r.getBottomLeft(), r.getTopLeft() });
            if (crosses) hits.push_back (note.id);
        }
        toggleMutedNotes (hits);
    }

    void beginAudition (Id id)
    {
        if (auditionedId.has_value() && *auditionedId == id) return;
        endAudition();
        if (const auto* note = findNote (id))
        {
            auditionedId = id;
            auditionPitch = note->pitch;
            auditionVelocity = note->velocity;
            owner.auditionOn (auditionPitch, auditionVelocity);
        }
        dragKind = DragKind::audition;
    }

    void endAudition()
    {
        if (! auditionedId.has_value()) return;
        owner.auditionOff (auditionPitch);
        auditionedId.reset();
    }

    struct SliceGuide
    {
        juce::Point<double> from, to;
        // A Shift guide owns one musical position.  Preserve that exact beat
        // through clipping so a pixel round-trip cannot move a selected-grid cut.
        std::optional<double> lockedBeat;
    };

    SliceGuide sliceGuide() const
    {
        const auto grid = gridArea();
        const auto distance = std::hypot ((double) sliceEnd.x - sliceStart.x,
                                          (double) sliceEnd.y - sliceStart.y);
        const bool click = distance < 2.0;
        if (sliceGridLocked)
        {
            // With snap off, snappedBeat is deliberately the current free beat:
            // never substitute an arbitrary visual-grid fallback such as 1/8.
            const auto beat = snappedBeat (xToBeat (sliceEnd.x), sliceAltBypass);
            const auto x = (double) keyboardWidth + (beat - owner.viewBeat) * owner.zoomX;
            return { { x, click ? (double) grid.getY() : (double) sliceStart.y },
                     { x, click ? (double) grid.getBottom() : (double) sliceEnd.y }, beat };
        }

        if (click)
            return { { (double) sliceStart.x, (double) grid.getY() },
                     { (double) sliceStart.x, (double) grid.getBottom() }, {} };
        return { { (double) sliceStart.x, (double) sliceStart.y },
                 { (double) sliceEnd.x, (double) sliceEnd.y }, {} };
    }

    void commitSlice()
    {
        const auto* sequence = owner.activeSequence();
        if (sequence == nullptr) return;

        const auto guide = sliceGuide();
        const auto from = guide.from;
        const auto to = guide.to;
        const auto grid = gridArea();

        struct Cut { Id id; double beat; };
        std::vector<Cut> cuts;
        const auto dx = to.x - from.x;
        const auto dy = to.y - from.y;
        for (const auto& note : sequence->notes)
        {
            const auto bounds = noteRectangle (note, grid);
            double low = 0.0, high = 1.0;
            const auto clip = [&] (double p, double q)
            {
                if (std::abs (p) < 1.0e-9) return q >= 0.0;
                const auto t = q / p;
                if (p < 0.0) { if (t > high) return false; low = std::max (low, t); }
                else         { if (t < low) return false; high = std::min (high, t); }
                return true;
            };
            if (! clip (-dx, from.x - bounds.getX()) || ! clip (dx, bounds.getRight() - from.x)
                || ! clip (-dy, from.y - bounds.getY()) || ! clip (dy, bounds.getBottom() - from.y) || low > high) continue;

            const auto x = from.x + dx * ((low + high) * 0.5);
            const auto cut = guide.lockedBeat.value_or (snappedBeat (xToBeat ((int) std::lround (x)), sliceAltBypass));
            const auto tick = 1.0 / ticksPerQuarter;
            if (cut > note.start + tick && cut < note.start + note.length - tick)
                cuts.push_back ({ note.id, cut });
        }
        if (cuts.empty()) return;

        std::vector<Id> tails;
        beginGestureTransaction();
        owner.mutate ([this, cuts, &tails] (Document& doc)
        {
            if (auto* notes = sequenceForChannel (doc, owner.activeChannel()))
                for (const auto& cut : cuts)
                    if (auto it = std::find_if (notes->notes.begin(), notes->notes.end(), [&] (const Note& n) { return n.id == cut.id; }); it != notes->notes.end())
                    {
                        // Copying the complete source note deliberately retains
                        // velocity, colour, native slide, portamento and mute
                        // flags. Only the two timeline spans and the new ID vary.
                        auto tail = *it;
                        tail.id = doc.nextId++;
                        tail.start = cut.beat;
                        tail.length = (it->start + it->length) - cut.beat;
                        it->length = cut.beat - it->start;
                        tails.push_back (tail.id);
                        notes->notes.push_back (tail);
                    }
        }, false);
        for (const auto& cut : cuts) slicedIds.insert (cut.id);
        owner.selected.clear();
        for (const auto& cut : cuts) owner.selected.insert (cut.id);
        for (const auto id : tails) owner.selected.insert (id);
    }

    std::optional<juce::Rectangle<int>> visibleSelectionStretchHandle() const
    {
        if (owner.selected.size() < 2) return {};
        const auto* sequence = owner.activeSequence();
        if (sequence == nullptr) return {};

        double rightBeat = -1.0;
        int top = gridArea().getBottom(), bottom = gridArea().getY();
        for (const auto& note : sequence->notes)
            if (owner.selected.contains (note.id))
            {
                rightBeat = std::max (rightBeat, note.start + note.length);
                const auto r = noteRectangle (note, gridArea());
                top = std::min (top, r.getY());
                bottom = std::max (bottom, r.getBottom());
            }
        if (rightBeat < 0.0 || bottom <= top) return {};
        const auto grid = gridArea();
        const auto x = juce::jlimit (grid.getX() + 4, grid.getRight() - 4, beatToX (rightBeat));
        return juce::Rectangle<int> (x - 5, juce::jlimit (grid.getY(), grid.getBottom() - 12, top), 10,
                                     std::max (12, bottom - top));
    }

    void beginStretchDrag()
    {
        captureDragNotes();
        if (dragNotes.size() < 2) return;
        stretchAnchorStart = dragNotes.front().start;
        stretchOriginalEnd = dragNotes.front().start + dragNotes.front().length;
        for (const auto& note : dragNotes)
        {
            stretchAnchorStart = std::min (stretchAnchorStart, note.start);
            stretchOriginalEnd = std::max (stretchOriginalEnd, note.start + note.length);
        }
        const auto grid = gridArea();
        const auto endX = beatToX (stretchOriginalEnd);
        stretchEndpointWasOffscreen = endX < grid.getX() || endX > grid.getRight();
        dragKind = DragKind::stretch;
        gestureTransactionStarted = false;
        repaint();
    }

    void updateStretch (const juce::MouseEvent& event)
    {
        if (dragNotes.size() < 2 || stretchOriginalEnd <= stretchAnchorStart) return;
        const auto rawTarget = stretchEndpointWasOffscreen
            ? stretchOriginalEnd + (double) (event.getPosition().x - mouseStart.x) / owner.zoomX
            : xToBeat (event.getPosition().x);
        const auto minEnd = stretchAnchorStart + 1.0 / ticksPerQuarter;
        const auto targetEnd = std::max (minEnd, snappedBeat (rawTarget, event.mods.isAltDown()));
        const auto factor = (targetEnd - stretchAnchorStart) / (stretchOriginalEnd - stretchAnchorStart);
        if (factor <= 0.0) return;

        beginGestureTransaction();
        const auto ids = dragIds;
        const auto base = dragNotes;
        const auto anchor = stretchAnchorStart;
        const auto oldEnd = stretchOriginalEnd;
        const auto oneTick = 1.0 / ticksPerQuarter;
        owner.mutate ([this, ids, base, anchor, oldEnd, factor, oneTick] (Document& doc)
        {
            const auto newEnd = anchor + (oldEnd - anchor) * factor;
            // Grow before mutating notes: normalize() must never trim a legitimate stretch.
            if (auto* pattern = activePattern (doc))
                pattern->length = std::max (pattern->length, std::ceil (newEnd / 4.0) * 4.0);
            if (auto* sequence = sequenceForChannel (doc, owner.activeChannel()))
                for (size_t i = 0; i < ids.size(); ++i)
                    if (auto it = std::find_if (sequence->notes.begin(), sequence->notes.end(), [id = ids[i]] (const Note& n) { return n.id == id; }); it != sequence->notes.end())
                    {
                        it->start = std::max (0.0, anchor + (base[i].start - anchor) * factor);
                        it->length = std::max (oneTick, base[i].length * factor);
                    }
        }, false);
        repaint();
    }

    float normalisedVelocity (juce::Point<int> p) const
    {
        const auto lane = velocityArea();
        const auto drawableHeight = std::max (1, lane.getHeight() - 23);
        return juce::jlimit (0.01f, 1.0f, (float) (lane.getBottom() - 3 - p.y) / (float) drawableHeight);
    }

    void beginGestureTransaction()
    {
        if (! gestureTransactionStarted)
        {
            owner.processor.beginTransaction();
            gestureTransactionStarted = true;
        }
    }

    void updateVelocity (float targetVelocity)
    {
        if (dragNotes.empty()) return;
        const auto delta = targetVelocity - velocityStart;
        bool changed = false;
        for (const auto& note : dragNotes)
            if (std::abs (juce::jlimit (0.01f, 1.0f, note.velocity + delta) - note.velocity) > 0.00001f) { changed = true; break; }
        if (! changed) return;

        beginGestureTransaction();
        const auto ids = dragIds;
        const auto base = dragNotes;
        owner.mutate ([this, ids, base, delta] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                for (size_t i = 0; i < ids.size(); ++i)
                    if (auto it = std::find_if (s->notes.begin(), s->notes.end(), [id = ids[i]] (const Note& n) { return n.id == id; }); it != s->notes.end())
                        it->velocity = juce::jlimit (0.01f, 1.0f, base[i].velocity + delta);
        }, false);
    }

    void paintVelocitySwept (juce::Point<int> from, juce::Point<int> to)
    {
        const auto* sequence = owner.activeSequence();
        if (sequence == nullptr) return;

        const auto left = std::min (from.x, to.x) - 6;
        const auto right = std::max (from.x, to.x) + 6;
        const auto dx = to.x - from.x;
        std::vector<std::pair<Id, float>> updates;
        updates.reserve (sequence->notes.size());

        for (const auto& note : sequence->notes)
        {
            const auto stemX = beatToX (note.start);
            if (stemX < left || stemX > right) continue;
            const auto t = dx == 0 ? 1.0 : juce::jlimit (0.0, 1.0, (double) (stemX - from.x) / (double) dx);
            const auto interpolatedY = (int) std::round ((double) from.y + ((double) to.y - from.y) * t);
            const auto target = normalisedVelocity ({ stemX, interpolatedY });
            if (std::abs (target - note.velocity) > 0.00001f)
            {
                updates.emplace_back (note.id, target);
                velocityPainted.insert (note.id);
            }
        }
        if (updates.empty()) return;

        beginGestureTransaction();
        owner.mutate ([this, updates] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                for (const auto& [id, velocity] : updates)
                    if (auto it = std::find_if (s->notes.begin(), s->notes.end(), [id] (const Note& n) { return n.id == id; }); it != s->notes.end())
                        it->velocity = velocity;
        }, false);
    }

    const Note* findNote (Id id) const
    {
        if (auto* s = owner.activeSequence())
            if (auto it = std::find_if (s->notes.begin(), s->notes.end(), [id] (const Note& n) { return n.id == id; }); it != s->notes.end()) return &*it;
        return nullptr;
    }

    juce::Rectangle<int> noteRectangle (const Note& n, juce::Rectangle<int> grid) const
    {
        const auto x = beatToX (n.start);
        const auto y = pitchToY (n.pitch) + 1;
        return { x, y, std::max (5, (int) std::round (n.length * owner.zoomX)), std::max (4, owner.rowHeight - 2) };
    }

    std::optional<Id> noteAt (juce::Point<int> p, bool allowVelocity) const
    {
        if (auto* s = owner.activeSequence())
        {
            const auto grid = gridArea();
            for (auto it = s->notes.rbegin(); it != s->notes.rend(); ++it)
            {
                auto area = noteRectangle (*it, grid);
                if (allowVelocity)
                {
                    const auto x = beatToX (it->start);
                    area = { x - 6, velocityArea().getY(), 13, velocityArea().getHeight() };
                }
                if (area.contains (p)) return it->id;
            }
        }
        return {};
    }

    void eraseSwept (juce::Point<int> from, juce::Point<int> to)
    {
        auto* current = owner.activeSequence();
        if (current == nullptr) return;
        const auto grid = gridArea();
        const juce::Line<float> segment (from.toFloat(), to.toFloat());
        std::vector<Id> hits;
        for (const auto& note : current->notes)
        {
            if (erasedIds.contains (note.id)) continue;
            const auto r = noteRectangle (note, grid).toFloat();
            const bool crosses = r.contains (from.toFloat()) || r.contains (to.toFloat())
                || segment.intersects ({ r.getTopLeft(), r.getTopRight() })
                || segment.intersects ({ r.getTopRight(), r.getBottomRight() })
                || segment.intersects ({ r.getBottomRight(), r.getBottomLeft() })
                || segment.intersects ({ r.getBottomLeft(), r.getTopLeft() });
            if (crosses) hits.push_back (note.id);
        }
        if (hits.empty()) return;
        beginGestureTransaction();
        for (const auto id : hits) erasedIds.insert (id);
        owner.mutate ([this, hits] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                std::erase_if (s->notes, [&] (const Note& n) { return std::find (hits.begin(), hits.end(), n.id) != hits.end(); });
        }, false);
        for (const auto id : hits) owner.selected.erase (id);
    }

    std::optional<int> ghostChannelAt (juce::Point<int> p) const
    {
        const auto grid = gridArea();
        for (int c = 0; c < (int) owner.document.channels.size(); ++c)
        {
            if (c == owner.activeChannel()) continue;
            if (auto* s = sequenceForChannel (owner.document, c))
                for (const auto& n : s->notes)
                    if (noteRectangle (n, grid).contains (p)) return c;
        }
        return {};
    }

    void captureDragNotes()
    {
        dragIds.clear();
        dragNotes.clear();
        if (auto* s = owner.activeSequence())
            for (const auto& n : s->notes)
                if (owner.selected.contains (n.id)) { dragIds.push_back (n.id); dragNotes.push_back (n); }
    }

    std::optional<float> findDragVelocity (Id id) const
    {
        for (const auto& n : dragNotes) if (n.id == id) return n.velocity;
        return {};
    }

    void cloneCapturedNotes()
    {
        const auto originals = dragNotes;
        std::vector<Note> clones;
        owner.mutate ([this, originals, &clones] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
            {
                for (const auto& original : originals)
                {
                    auto found = std::find_if (s->notes.begin(), s->notes.end(), [&] (const Note& n) { return n.id == original.id; });
                    if (found == s->notes.end()) continue;
                    auto copy = *found;
                    copy.id = doc.nextId++;
                    s->notes.push_back (copy);
                    clones.push_back (copy);
                }
            }
        });
        owner.selected.clear();
        dragIds.clear();
        dragNotes = clones;
        for (const auto& n : clones) { owner.selected.insert (n.id); dragIds.push_back (n.id); }
        // The clone mutation is the gesture checkpoint; subsequent drag updates use it.
        gestureTransactionStarted = true;
        owner.setStatus ("Clone drag (Shift)");
    }

    void updateMarqueeSelection()
    {
        std::set<Id> inside;
        if (auto* s = owner.activeSequence())
            for (const auto& n : s->notes)
                if (marquee.intersects (noteRectangle (n, gridArea()))) inside.insert (n.id);
        owner.selected = marqueeBase;
        if (marqueeToggle)
            for (const auto id : inside)
                if (owner.selected.contains (id)) owner.selected.erase (id); else owner.selected.insert (id);
        else
            owner.selected = std::move (inside);
    }

    void paintHeader (juce::Graphics& g, juce::Rectangle<int> r)
    {
        g.setColour (panel);
        g.fillRect (r);
        g.setColour (juce::Colours::black.withAlpha (0.65f));
        g.drawLine ((float) r.getX(), (float) r.getBottom() - 0.5f, (float) r.getRight(), (float) r.getBottom() - 0.5f);
        g.setColour (juce::Colours::white.withAlpha (0.76f));
        g.setFont (juce::Font (11.0f));
        auto keyboardHeader = r.removeFromLeft (keyboardWidth);
        auto slideButton = keyboardHeader.removeFromLeft (29).reduced (3, 3);
        g.setColour (owner.tool == Tool::slide ? orange : juce::Colour (0xff3a4044));
        g.fillRoundedRectangle (slideButton.toFloat(), 2.0f);
        juce::Path slideGlyph;
        slideGlyph.startNewSubPath ((float) slideButton.getX() + 4.0f, (float) slideButton.getBottom() - 3.0f);
        slideGlyph.lineTo ((float) slideButton.getRight() - 4.0f, (float) slideButton.getBottom() - 3.0f);
        slideGlyph.lineTo ((float) slideButton.getRight() - 4.0f, (float) slideButton.getY() + 3.0f);
        slideGlyph.closeSubPath();
        g.setColour (juce::Colours::black.withAlpha (0.80f));
        g.fillPath (slideGlyph);
        auto portamentoButton = keyboardHeader.reduced (3, 3);
        g.setColour (owner.tool == Tool::portamento ? orange : juce::Colour (0xff3a4044));
        g.fillRoundedRectangle (portamentoButton.toFloat(), 2.0f);
        g.setColour (owner.tool == Tool::portamento ? juce::Colours::black : juce::Colours::white.withAlpha (0.76f));
        g.drawFittedText ("P", portamentoButton, juce::Justification::centred, 1);
        g.drawText ("PIANO ROLL", r.removeFromLeft (92), juce::Justification::centredLeft);
        const auto loopButton = loopControlBounds();
        g.setColour (orange.withAlpha (0.9f));
        g.setFont (juce::Font (9.0f, juce::Font::bold));
        g.drawFittedText (PrismEditor::toolName (owner.tool).toUpperCase(), r.removeFromLeft (64), juce::Justification::centredLeft, 1);

        for (int index = 0; index < toolStripCount; ++index)
        {
            const auto value = toolForStripIndex (index);
            const auto button = toolButtonBounds (index);
            const bool active = owner.tool == value;
            g.setColour (active ? lime.withAlpha (0.96f) : juce::Colour (0xff343a3e));
            g.fillRoundedRectangle (button.toFloat(), 2.0f);
            g.setColour (active ? orange.withAlpha (0.95f) : juce::Colours::white.withAlpha (0.16f));
            g.drawRoundedRectangle (button.toFloat(), 2.0f, active ? 1.0f : 0.75f);
            drawToolGlyph (g, button, value, active ? juce::Colours::black.withAlpha (0.88f)
                                                      : juce::Colours::white.withAlpha (0.74f));
        }

        const auto mode = processorLoopMode (owner.processor);
        const auto label = mode == 0 ? "LOOP DAW" : (mode == 1 ? "LOOP PAT" : "LOOP RANGE");
        g.setColour (mode == 2 ? orange.withAlpha (0.92f) : limeDark.withAlpha (0.92f));
        g.fillRoundedRectangle (loopButton.toFloat(), 2.5f);
        g.setColour (juce::Colours::white.withAlpha (0.42f));
        g.drawRoundedRectangle (loopButton.toFloat(), 2.5f, 1.0f);
        g.setColour (juce::Colours::black.withAlpha (0.88f));
        g.setFont (juce::Font (9.0f, juce::Font::bold));
        g.drawFittedText (label, loopButton.reduced (3, 0), juce::Justification::centred, 1);
    }

    void paintGrid (juce::Graphics& g, juce::Rectangle<int> grid, juce::Rectangle<int>)
    {
        juce::Graphics::ScopedSaveState state (g);
        g.reduceClipRegion (grid);
        g.setColour (graphite); g.fillRect (grid);
        const int visibleRows = grid.getHeight() / owner.rowHeight + 1;
        for (int row = 0; row < visibleRows; ++row)
        {
            const auto p = owner.topPitch - row;
            auto rr = juce::Rectangle<int> (grid.getX(), rollHeaderHeight + row * owner.rowHeight, grid.getWidth(), owner.rowHeight);
            const bool root = (p % 12 + 12) % 12 == 0;
            g.setColour (root ? juce::Colour (0xff292e31) : ((row & 1) ? gridDark : gridLight));
            g.fillRect (rr);
            g.setColour (juce::Colours::black.withAlpha (0.38f));
            g.drawLine ((float) rr.getX(), (float) rr.getBottom() - 0.5f, (float) rr.getRight(), (float) rr.getBottom() - 0.5f);
        }

        // With snapping off, retain useful quarter-note visual guides without forcing
        // editing onto them.  Otherwise the painted grid exactly matches the snap.
        const auto gridStep = owner.snapBeats > 0.0 ? owner.snapBeats : 0.25;
        const auto start = std::floor (owner.viewBeat / gridStep) * gridStep;
        const auto end = owner.viewBeat + (double) grid.getWidth() / owner.zoomX + gridStep;
        for (double beat = start; beat <= end; beat += gridStep)
        {
            const auto x = beatToX (beat);
            const bool quarter = std::abs (beat - std::round (beat)) < 0.0001;
            g.setColour (quarter ? juce::Colour (0xff41484d) : juce::Colour (0xff2d3337));
            g.drawLine ((float) x + 0.5f, (float) grid.getY(), (float) x + 0.5f, (float) grid.getBottom());
        }

        // Draw bar boundaries independently of the edit snap: 3/4, 5/4, etc.
        // must remain visible even when the current snap does not land on a bar.
        const auto beatsPerBar = owner.beatsPerBar();
        const auto firstBar = std::max (0, (int) std::floor (owner.viewBeat / beatsPerBar));
        const auto lastBar = (int) std::ceil ((owner.viewBeat + (double) grid.getWidth() / owner.zoomX) / beatsPerBar);
        for (int bar = firstBar; bar <= lastBar; ++bar)
        {
            const auto x = beatToX ((double) bar * beatsPerBar);
            g.setColour (juce::Colour (0xff596166));
            g.drawLine ((float) x + 0.5f, (float) grid.getY(), (float) x + 0.5f, (float) grid.getBottom());
            g.setColour (juce::Colours::white.withAlpha (0.42f));
            g.setFont (juce::Font (10.0f));
            g.drawText (juce::String (bar + 1), x + 3, rollHeaderHeight + 1, 30, 12, juce::Justification::left);
        }
    }

    void paintLoopRange (juce::Graphics& g, juce::Rectangle<int> grid)
    {
        if (! processorEffectiveLoopEnabled (owner.processor)) return;
        const auto start = processorEffectiveLoopStart (owner.processor);
        const auto end = processorEffectiveLoopEnd (owner.processor);
        if (! std::isfinite (start) || ! std::isfinite (end) || end <= start) return;

        const auto left = beatToX (start);
        const auto right = beatToX (end);
        if (right < grid.getX() || left > grid.getRight()) return;

        juce::Graphics::ScopedSaveState state (g);
        g.reduceClipRegion (grid);
        const auto range = juce::Rectangle<int> (left, grid.getY(), std::max (1, right - left), grid.getHeight()).getIntersection (grid);
        g.setColour (lime.withAlpha (0.075f));
        g.fillRect (range);
        g.setColour (lime.withAlpha (0.88f));
        g.setFont (juce::Font (8.5f, juce::Font::bold));
        if (left >= grid.getX() && left <= grid.getRight())
        {
            g.drawLine ((float) left + 0.5f, (float) grid.getY(), (float) left + 0.5f, (float) grid.getBottom(), 1.4f);
            g.drawText ("LOOP IN", left + 3, grid.getY() + 2, 45, rulerHeight - 2, juce::Justification::centredLeft);
        }
        if (right >= grid.getX() && right <= grid.getRight())
        {
            g.drawLine ((float) right + 0.5f, (float) grid.getY(), (float) right + 0.5f, (float) grid.getBottom(), 1.4f);
            g.drawText ("LOOP OUT", right - 47, grid.getY() + 2, 44, rulerHeight - 2, juce::Justification::centredRight);
        }
    }

    void paintKeyboard (juce::Graphics& g, juce::Rectangle<int> keyboard, juce::Rectangle<int>)
    {
        const int rows = keyboard.getHeight() / owner.rowHeight + 1;
        for (int row = 0; row < rows; ++row)
        {
            const auto p = owner.topPitch - row;
            auto r = juce::Rectangle<int> (keyboard.getX(), rollHeaderHeight + row * owner.rowHeight, keyboard.getWidth(), owner.rowHeight);
            g.setColour (juce::Colour (0xffb7bbba));
            g.fillRect (r);
            g.setColour (juce::Colours::black.withAlpha (0.58f));
            g.drawRect (r, 1);
            if (blackKey (p)) {
                auto black = r.withWidth (keyboardWidth * 2 / 3);
                g.setColour (juce::Colour (0xff202326)); g.fillRect (black);
                g.setColour (juce::Colours::white.withAlpha (0.12f)); g.drawLine ((float) black.getX(), (float) black.getY() + 1, (float) black.getRight(), (float) black.getY() + 1);
            }
            if (! blackKey (p))
            {
                g.setColour (juce::Colours::black.withAlpha (0.76f));
                g.setFont (juce::Font (9.0f));
                g.drawText (pitchName (p), r.reduced (4, 0), juce::Justification::centredRight);
            }
        }
        g.setColour (juce::Colour (0xff4f565b));
        g.drawLine ((float) keyboard.getRight() - 0.5f, (float) keyboard.getY(), (float) keyboard.getRight() - 0.5f, (float) keyboard.getBottom());
    }

    void paintNotes (juce::Graphics& g, juce::Rectangle<int> grid)
    {
        juce::Graphics::ScopedSaveState state (g);
        g.reduceClipRegion (grid);
        // Other channels are intentionally quiet, neutral ghost notes. A double click
        // switches to their channel rather than mutating someone else's sequence.
        if (owner.ghostNotesVisible) for (int c = 0; c < (int) owner.document.channels.size(); ++c)
        {
            if (c == owner.activeChannel()) continue;
            if (auto* s = sequenceForChannel (owner.document, c))
                for (const auto& n : s->notes)
                {
                    auto r = noteRectangle (n, grid);
                    if (! r.intersects (grid)) continue;
                    g.setColour (ghost.withAlpha (0.25f));
                    g.fillRect (r);
                    g.setColour (ghost.withAlpha (0.40f));
                    g.drawRect (r, 1);
                }
        }

        if (auto* s = owner.activeSequence())
        {
            for (const auto& n : s->notes)
            {
                auto r = noteRectangle (n, grid);
                if (! r.intersects (grid)) continue;
                const bool isSelected = owner.selected.contains (n.id);
                auto c = noteColour (n);
                if (n.muted) c = c.interpolatedWith (juce::Colour (0xff596066), 0.72f);
                g.setColour (isSelected ? c.brighter (0.20f) : c);
                g.fillRect (r);
                g.setColour (isSelected ? orange : c.darker (0.55f));
                g.drawRect (r, isSelected ? 2 : 1);
                g.setColour (juce::Colours::black.withAlpha (0.34f));
                g.fillRect (r.removeFromTop (2));
                if (owner.noteLabelsVisible && r.getWidth() > 30)
                {
                    g.setColour (juce::Colours::black.withAlpha (0.58f));
                    g.setFont (juce::Font (9.0f));
                    g.drawText (pitchName (n.pitch), r.reduced (3, 0), juce::Justification::centredLeft);
                }
                if (n.slide)
                {
                    juce::Path triangle;
                    triangle.startNewSubPath ((float) r.getRight() - 8.0f, (float) r.getBottom() - 2.0f);
                    triangle.lineTo ((float) r.getRight() - 2.0f, (float) r.getBottom() - 2.0f);
                    triangle.lineTo ((float) r.getRight() - 2.0f, (float) r.getY() + 3.0f);
                    triangle.closeSubPath();
                    g.setColour (orange);
                    g.fillPath (triangle);
                }
                if (n.muted)
                {
                    g.setColour (juce::Colours::black.withAlpha (0.72f));
                    g.drawLine ((float) r.getX() + 2.0f, (float) r.getBottom() - 2.0f,
                                (float) r.getRight() - 2.0f, (float) r.getY() + 2.0f, 1.5f);
                    g.setColour (juce::Colours::white.withAlpha (0.68f));
                    g.setFont (juce::Font (8.0f, juce::Font::bold));
                    g.drawText ("M", r.reduced (2, 0), juce::Justification::centredRight);
                }
            }
        }

        if (auto handle = visibleSelectionStretchHandle())
        {
            // The handle is a group boundary, not a per-note resize affordance.
            const auto lineX = (float) handle->getCentreX() + 0.5f;
            g.setColour (orange.withAlpha (0.90f));
            g.drawLine (lineX, (float) handle->getY(), lineX, (float) handle->getBottom(), 1.0f);
            juce::Path grip;
            grip.startNewSubPath (lineX - 4.0f, (float) handle->getY());
            grip.lineTo (lineX + 4.0f, (float) handle->getY());
            grip.lineTo (lineX, (float) handle->getY() + 5.0f);
            grip.closeSubPath();
            g.fillPath (grip);
        }

        if (! marquee.isEmpty())
        {
            g.setColour (orange.withAlpha (0.12f));
            g.fillRect (marquee);
            g.setColour (orange.withAlpha (0.95f));
            g.drawRect (marquee, 1);
        }

        if (dragKind == DragKind::slice)
        {
            const auto guide = sliceGuide();
            const juce::Point<float> from { (float) guide.from.x, (float) guide.from.y };
            const juce::Point<float> to { (float) guide.to.x, (float) guide.to.y };
            g.setColour (orange.withAlpha (0.20f));
            g.drawLine (from.x, from.y, to.x, to.y, 4.0f);
            g.setColour (orange.withAlpha (0.96f));
            g.drawLine (from.x, from.y, to.x, to.y, 1.2f);
        }
    }

    void paintVelocity (juce::Graphics& g, juce::Rectangle<int> lane)
    {
        g.setColour (juce::Colour (0xff1a1d20));
        g.fillRect (lane);
        g.setColour (juce::Colour (0xff4c5358));
        g.drawLine ((float) lane.getX(), (float) lane.getY() + 0.5f, (float) lane.getRight(), (float) lane.getY() + 0.5f);
        g.setColour (juce::Colours::white.withAlpha (0.52f));
        g.setFont (juce::Font (10.0f));
        g.drawText ("VELOCITY", 5, lane.getY() + 3, keyboardWidth - 7, 14, juce::Justification::centredRight);
        for (int i = 1; i < 4; ++i)
        {
            const auto y = lane.getY() + i * lane.getHeight() / 4;
            g.setColour (juce::Colours::white.withAlpha (0.07f));
            g.drawLine ((float) keyboardWidth, (float) y, (float) lane.getRight(), (float) y);
        }
        if (auto* s = owner.activeSequence())
        {
            for (const auto& n : s->notes)
            {
                const auto x = beatToX (n.start);
                const int w = 3;
                const auto h = (int) std::round (n.velocity * (lane.getHeight() - 23));
                auto r = juce::Rectangle<int> (x, lane.getBottom() - h - 3, w, h);
                g.setColour (owner.selected.contains (n.id) ? orange : noteColour (n).withAlpha (0.78f));
                g.fillRect (r);
                g.fillEllipse ((float) x - 2, (float) r.getY() - 2, 6.0f, 6.0f);
            }
        }
    }

    void paintPlayhead (juce::Graphics& g, juce::Rectangle<int> grid, juce::Rectangle<int> velocity)
    {
        if (! owner.processor.isPlaying()) return;
        const auto x = beatToX (owner.processor.getPlayheadBeat());
        if (x < grid.getX() || x > grid.getRight()) return;
        g.setColour (juce::Colour (0xff9ee47e).withAlpha (0.72f));
        g.drawLine ((float) x + 0.5f, (float) grid.getY(), (float) x + 0.5f, (float) velocity.getBottom(), 1.5f);
        juce::Path marker;
        marker.startNewSubPath ((float) x - 4.0f, (float) grid.getY());
        marker.lineTo ((float) x + 4.0f, (float) grid.getY());
        marker.lineTo ((float) x, (float) grid.getY() + 6.0f);
        marker.closeSubPath();
        g.fillPath (marker);
    }
};

class PrismEditor::ChannelRack final : public juce::Component,
                                       public juce::FileDragAndDropTarget
{
public:
    explicit ChannelRack (PrismEditor& ownerIn) : owner (ownerIn) {}

    bool isInterestedInFileDrag (const juce::StringArray& files) override
    {
        // MIDI FX only forwards MIDI. It has no audio engine or hosted-instrument
        // output, so accepting media here would create a misleading silent row.
        if (owner.processor.isMidiEffect()) return false;
        return std::any_of (files.begin(), files.end(), [] (const juce::String& path) { return rackDropKind (path) != RackDropKind::none; });
    }

    void fileDragEnter (const juce::StringArray&, int x, int y) override { setDropHover (x, y); }
    void fileDragMove (const juce::StringArray&, int x, int y) override { setDropHover (x, y); }
    void fileDragExit (const juce::StringArray&) override
    {
        fileDropActive = false;
        dropRow = -1;
        dropCreatesRows = false;
        repaint();
    }

    void filesDropped (const juce::StringArray& files, int x, int y) override
    {
        if (owner.processor.isMidiEffect())
        {
            fileDragExit (files);
            owner.setStatus ("Audio and plugin file drops are unavailable in PrismRoll MIDI FX; load the target in Logic's Instrument slot");
            return;
        }
        const auto initialTarget = rowAtPoint (x, y);
        if (initialTarget == -2)
        {
            fileDragExit (files);
            owner.setStatus ("Drop audio onto a rack row, +ADD, or empty rack space");
            return;
        }
        int target = initialTarget;
        int loaded = 0, added = 0, unsupportedPlugins = 0;
        bool first = true;
        int firstLoadedChannel = -1;

        for (const auto& path : files)
        {
            const auto kind = rackDropKind (path);
            if (kind == RackDropKind::none) continue;
            if (kind == RackDropKind::plugin && owner.processor.isMidiEffect())
            {
                ++unsupportedPlugins;
                continue;
            }

            // A row drop replaces that row with its first file. Additional files,
            // and every file dropped on +ADD/blank space, receive new rows.
            if (target < 0 || ! first)
            {
                owner.processor.addChannel();
                owner.document = owner.processor.getDocument();
                owner.lastRevision = owner.document.revision;
                target = (int) owner.document.channels.size() - 1;
                ++added;
            }

            const juce::File file (path);
            const bool accepted = kind == RackDropKind::plugin ? owner.processor.loadPlugin (target, file)
                                                               : owner.processor.loadSample (target, file);
            if (accepted)
            {
                ++loaded;
                if (firstLoadedChannel < 0) firstLoadedChannel = target;
                if (kind == RackDropKind::audio)
                {
                    const auto parent = file.getParentDirectory();
                    if (parent.isDirectory())
                    {
                        owner.lastSampleDirectory = parent;
                        if (auto* props = owner.processor.preferences().getUserSettings())
                        {
                            props->setValue (lastSampleDirectorySetting, parent.getFullPathName());
                            props->saveIfNeeded();
                        }
                    }
                }
            }
            first = false;
        }

        fileDragExit (files);
        owner.document = owner.processor.getDocument();
        owner.lastRevision = owner.document.revision;
        if (firstLoadedChannel >= 0) owner.setActiveChannel (firstLoadedChannel);
        if (loaded > 0)
            owner.setStatus ("Dropped " + juce::String (loaded) + " file" + (loaded == 1 ? "" : "s")
                             + (added > 0 ? "; added " + juce::String (added) + " rack row" + (added == 1 ? "" : "s") : ""));
        else if (unsupportedPlugins > 0)
            owner.setStatus ("Plugin-file drops are unavailable in PrismRoll MIDI FX; load the target in Logic's Instrument slot");
        else
            owner.setStatus ("Could not load dropped file");
        repaint();
    }

    void paint (juce::Graphics& g) override
    {
        g.fillAll (juce::Colour (0xff282524));
        auto header = getLocalBounds().removeFromTop (22);
        g.setColour (juce::Colour (0xff34302d));
        g.fillRect (header);
        g.setColour (juce::Colours::white.withAlpha (0.78f));
        g.setFont (juce::Font (9.0f));
        g.drawText ("CHANNEL RACK", 8, 0, 98, 11, juce::Justification::centredLeft);
        const auto addButton = juce::Rectangle<int> (102, 1, 52, 14);
        g.setColour ((fileDropActive && dropCreatesRows) ? lime.brighter (0.20f) : lime);
        g.fillRoundedRectangle (addButton.toFloat(), 2.0f);
        g.setColour (lime.brighter (0.36f));
        g.drawRoundedRectangle (addButton.toFloat(), 2.0f, 1.0f);
        g.setColour (juce::Colours::black.withAlpha (0.86f));
        g.drawFittedText ("+ ADD", addButton, juce::Justification::centred, 1);
        for (const auto bars : { 1, 2, 4, 8 })
        {
            const auto r = rackLengthButton (bars);
            g.setColour (owner.rackBars == bars ? lime.withAlpha (0.90f) : juce::Colour (0xff2c3135));
            g.fillRoundedRectangle (r.toFloat(), 2.0f);
            g.setColour (juce::Colours::white.withAlpha (0.30f));
            g.drawRoundedRectangle (r.toFloat(), 2.0f, 1.0f);
            g.setColour (owner.rackBars == bars ? juce::Colours::black : juce::Colours::white.withAlpha (0.74f));
            g.drawFittedText (juce::String (bars) + "B", r, juce::Justification::centred, 1);
        }
        button (g, rackPageBackButton(), "<", false, lime);
        button (g, rackPageNextButton(), ">", false, lime);
        const auto visibleSteps = visibleStepCount();
        const auto firstStep = firstVisibleStep();
        const auto firstBar = firstStep / 16 + 1;
        const auto lastBar = (firstStep + visibleSteps - 1) / 16 + 1;
        g.setColour (juce::Colours::white.withAlpha (0.55f));
        g.drawFittedText ((visibleSteps >= owner.rackStepCount() ? "ALL " : "BARS ")
                              + juce::String (firstBar) + (firstBar == lastBar ? "" : "-" + juce::String (lastBar))
                              + "/" + juce::String (owner.rackBars),
                          rackPageLabelBounds(), juce::Justification::centred, 1);
        g.setFont (juce::Font (7.5f));
        g.drawFittedText ("NAME", 30, 11, 156, 10, juce::Justification::centredLeft, 1);
        g.drawFittedText ("PAN", 190, 11, 26, 10, juce::Justification::centred, 1);
        g.drawFittedText ("VOL", 220, 11, 26, 10, juce::Justification::centred, 1);
        g.drawFittedText ("OUT", 250, 11, 32, 10, juce::Justification::centred, 1);
        g.drawFittedText ("SMP", 286, 11, 19, 10, juce::Justification::centred, 1);
        g.drawFittedText ("INS", 308, 11, 19, 10, juce::Justification::centred, 1);
        // The ruler follows the real cell geometry rather than treating a multi-bar
        // pattern as one uninterrupted strip.  Labels stay centred over their own
        // 16-step bar when an eight-bar pattern is paged four (or fewer) bars at once.
        for (int barStart = 0; barStart < visibleSteps; barStart += stepsPerBar())
        {
            const auto barEnd = std::min (visibleSteps, barStart + stepsPerBar());
            const auto labelBounds = juce::Rectangle<int> (stepBounds (barStart).getX(), 11,
                                                            std::max (1, stepBounds (barEnd - 1).getRight() - stepBounds (barStart).getX()), 10);
            g.drawFittedText ("BAR " + juce::String (firstStep / stepsPerBar() + barStart / stepsPerBar() + 1),
                              labelBounds, juce::Justification::centred, 1);
        }
        g.setColour (juce::Colours::black.withAlpha (0.55f));
        g.drawLine (0.0f, 21.5f, (float) getWidth(), 21.5f);

        const int rows = std::max (1, (getHeight() - 22) / rowHeight());
        for (int visible = 0; visible < rows; ++visible)
        {
            const int index = offset + visible;
            if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) break;
            paintRow (g, index, 22 + visible * rowHeight());
        }
        if (fileDropActive && dropCreatesRows)
        {
            const auto emptyY = 22 + std::max (0, (int) owner.document.channels.size() - offset) * rowHeight();
            auto dropArea = juce::Rectangle<int> (4, juce::jlimit (22, getHeight() - 22, emptyY), std::max (0, getWidth() - 8), 20);
            g.setColour (lime.withAlpha (0.13f));
            g.fillRoundedRectangle (dropArea.toFloat(), 3.0f);
            g.setColour (lime.withAlpha (0.84f));
            g.drawRoundedRectangle (dropArea.toFloat(), 3.0f, 1.0f);
            g.setFont (juce::Font (9.0f));
            g.drawFittedText ("DROP TO ADD RACK ROW", dropArea, juce::Justification::centred, 1);
        }
    }

    void mouseDown (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (p.y < 22)
        {
            if (p.x >= 104 && p.x < 152) { owner.processor.addChannel(); owner.setStatus ("Added channel"); }
            else if (auto bars = rackLengthAt (p); bars > 0) owner.setRackBars (bars);
            else if (rackPageBackButton().contains (p)) owner.setRackStepPage (owner.rackStepPage - pageAdvanceBars());
            else if (rackPageNextButton().contains (p)) owner.setRackStepPage (owner.rackStepPage + pageAdvanceBars());
            else owner.showRackMenu();
            return;
        }
        const int index = offset + (p.y - 22) / rowHeight();
        if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) return;
        // FL: right-click the green light = solo (0.1.14); right-click elsewhere = channel menu
        if (event.mods.isRightButtonDown() && p.x < 30) { toggleChannel (index, false); return; }
        if (event.mods.isRightButtonDown()) { owner.showRackChannelMenu (index, *this); return; }
        const int x = p.x;
        if (x < 30) { toggleChannel (index, true); return; }
        if (x < 188)
        {
            if (event.mods.isCommandDown() || event.mods.isCtrlDown())
            {
                if (owner.exportRackChannels.contains (index)) owner.exportRackChannels.erase (index);
                else owner.exportRackChannels.insert (index);
                owner.selectedMidiDragMode = !owner.exportRackChannels.empty(); owner.sampleDragMode = false; owner.patchDragMode = false; owner.repaint();
                owner.setStatus (juce::String ((int) owner.exportRackChannels.size()) + " rack row"
                                 + (owner.exportRackChannels.size() == 1 ? " selected for MIDI drag" : "s selected for MIDI drag"));
                repaint();
            }
            else
            {
                owner.setActiveChannel (index);
                dragOutChannel = index;   // 0.1.15: drag the name out of PrismRoll = new Logic track (sound + MIDI)
            }
            return;
        }

        if (x >= 190 && x < 216) { beginKnobDrag (index, false, p); return; }
        if (x >= 220 && x < 246) { beginKnobDrag (index, true, p); return; }
        if (x >= 250 && x < 282)
        {
            owner.mutate ([index] (Document& doc)
            {
                if (juce::isPositiveAndBelow (index, (int) doc.channels.size()))
                    doc.channels[(size_t) index].outputPair = (doc.channels[(size_t) index].outputPair + 1) % outputPairs;
            });
            owner.setStatus ("Channel " + juce::String (index + 1) + " output route updated");
            return;
        }
        if (x >= 286 && x < 305) { owner.chooseFile (index, false); return; }
        if (x >= 308 && x < 327) { owner.showInstrumentMenu (index, *this); return; }
        if (x >= stepsStart()) { toggleStep (index, stepAtX (x)); return; }
    }

    void mouseDoubleClick (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (p.y < 22) return;
        const int index = offset + (p.y - 22) / rowHeight();
        if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) return;
        const int rowY = 22 + (index - offset) * rowHeight();
        if (juce::Rectangle<int> (30, rowY + 5, 156, 18).contains (p))
        {
            // double-click = open the instrument (FL-style); sample channels keep rename (right-click > Rename too)
            const auto& ch = owner.document.channels[(size_t) index];
            if (ch.destination == Destination::hosted && ! owner.processor.isMidiEffect())
                owner.processor.openInstrumentEditor (index);
            else
                owner.showRenameChannelDialog (index);
        }
    }

    void mouseDrag (const juce::MouseEvent& event) override
    {
        if (dragOutChannel >= 0 && ! owner.getLocalBounds().contains (event.getEventRelativeTo (&owner).getPosition()))
        {
            const int channel = dragOutChannel;
            dragOutChannel = -1;
            owner.startExternalTrackDrag (channel);   // left the PrismRoll window: hand the channel to Logic
            return;
        }
        if (knobChannel < 0) return;
        const auto delta = (float) (knobStartY - event.getPosition().y) / 80.0f;
        const auto value = knobGain ? juce::jlimit (0.0f, 1.0f, knobStartValue + delta)
                                    : juce::jlimit (-1.0f, 1.0f, knobStartValue + delta * 2.0f);
        if (std::abs (value - knobLastValue) < 0.0001f) return;
        if (! knobTransactionStarted) { owner.processor.beginTransaction(); knobTransactionStarted = true; }
        knobLastValue = value;
        const auto index = knobChannel;
        const auto gain = knobGain;
        owner.mutate ([index, gain, value] (Document& doc)
        {
            if (juce::isPositiveAndBelow (index, (int) doc.channels.size()))
                if (gain) doc.channels[(size_t) index].gain = value;
                else doc.channels[(size_t) index].pan = value;
        }, false);
        owner.setStatus (gain ? "Channel volume " + juce::String ((int) std::round (value * 100.0f)) + "%"
                              : "Channel pan " + juce::String ((int) std::round (value * 100.0f)));
    }

    void mouseUp (const juce::MouseEvent&) override
    {
        knobChannel = -1;
        dragOutChannel = -1;
        knobTransactionStarted = false;
    }

    void mouseWheelMove (const juce::MouseEvent&, const juce::MouseWheelDetails& wheel) override
    {
        const int maxOffset = std::max (0, (int) owner.document.channels.size() - std::max (1, (getHeight() - 22) / rowHeight()));
        offset = juce::jlimit (0, maxOffset, offset + (wheel.deltaY < 0 ? 1 : -1));
        repaint();
    }

private:
    PrismEditor& owner;
    int offset = 0;
    int knobChannel = -1, knobStartY = 0, dragOutChannel = -1;
    bool knobGain = true, knobTransactionStarted = false;
    bool fileDropActive = false, dropCreatesRows = false;
    int dropRow = -1;
    float knobStartValue = 0.0f, knobLastValue = 0.0f;

    static constexpr int rowHeight() { return 28; }
    static constexpr int stepsStart() { return 338; }
    static constexpr int stepsPerBeat() { return 4; }
    static constexpr int stepsPerBar() { return 16; }
    // These are deliberately gaps in the geometry, not just separator strokes:
    // a dense multi-bar pattern must still read as FL-style beats and bars.
    static constexpr int beatGapPixels() { return 2; }
    static constexpr int barGapPixels() { return 6; }
    static constexpr int minimumStepPitch() { return 7; }

    static int gridGapWidthForBars (int bars)
    {
        return bars * (stepsPerBar() / stepsPerBeat() - 1) * beatGapPixels()
               + std::max (0, bars - 1) * barGapPixels();
    }

    static int minimumGridWidthForBars (int bars)
    {
        return bars * stepsPerBar() * minimumStepPitch() + gridGapWidthForBars (bars);
    }

    int visibleBarCount() const
    {
        const auto available = std::max (0, getWidth() - stepsStart());
        for (const auto bars : { 8, 4, 2, 1 })
            if (bars <= owner.rackBars && minimumGridWidthForBars (bars) <= available)
                return bars;
        // The editor's practical minimum width fits this case. Retain one whole
        // bar as a fallback so the rack never renders partial beat groups.
        return 1;
    }

    int visibleStepCount() const
    {
        return std::min (owner.rackStepCount(), visibleBarCount() * stepsPerBar());
    }

    int firstVisibleStep() const
    {
        const auto visible = visibleStepCount();
        const auto maximum = std::max (0, owner.rackStepCount() - visible);
        return std::min (owner.rackStepPage * 16, maximum / 16 * 16);
    }

    int pageAdvanceBars() const { return std::max (1, visibleStepCount() / stepsPerBar()); }

    int gapsBeforeStep (int visibleStep) const
    {
        const auto first = firstVisibleStep();
        const auto crossedBeatBoundaries = (first + visibleStep) / stepsPerBeat() - first / stepsPerBeat();
        const auto crossedBarBoundaries = (first + visibleStep) / stepsPerBar() - first / stepsPerBar();
        return (crossedBeatBoundaries - crossedBarBoundaries) * beatGapPixels()
               + crossedBarBoundaries * barGapPixels();
    }

    float stepWidth() const
    {
        const auto visible = visibleStepCount();
        const auto available = std::max (1, getWidth() - stepsStart());
        // The final cell owns the right edge; only gaps before that last cell
        // consume width. Do not create a phantom bar separator after it.
        const auto internalGaps = gapsBeforeStep (std::max (0, visible - 1));
        return std::max (1.0f, (float) (available - internalGaps) / (float) std::max (1, visible));
    }

    float stepLeft (int visibleStep) const
    {
        return (float) stepsStart() + (float) visibleStep * stepWidth() + (float) gapsBeforeStep (visibleStep);
    }

    int stepX (int visibleStep) const
    {
        return (int) std::lround (stepLeft (visibleStep));
    }

    juce::Rectangle<int> stepBounds (int visibleStep) const
    {
        const auto left = stepX (visibleStep);
        const auto right = (int) std::lround (stepLeft (visibleStep) + stepWidth());
        return { left, 0, std::max (1, right - left), 1 };
    }

    static juce::Rectangle<int> rackLengthButton (int bars)
    {
        const int position = bars == 1 ? 0 : (bars == 2 ? 1 : (bars == 4 ? 2 : 3));
        return { 158 + position * 24, 1, 22, 10 };
    }
    static juce::Rectangle<int> rackPageBackButton() { return { 256, 1, 17, 10 }; }
    static juce::Rectangle<int> rackPageLabelBounds() { return { 274, 1, 47, 10 }; }
    static juce::Rectangle<int> rackPageNextButton() { return { 322, 1, 15, 10 }; }
    int rackLengthAt (juce::Point<int> p) const
    {
        for (const auto bars : { 1, 2, 4, 8 }) if (rackLengthButton (bars).contains (p)) return bars;
        return 0;
    }

    int rowAtPoint (int x, int y) const
    {
        if (y < 22) return (x >= 102 && x < 154) ? -1 : -2;
        const auto index = offset + (y - 22) / rowHeight();
        return juce::isPositiveAndBelow (index, (int) owner.document.channels.size()) ? index : -1;
    }

    void setDropHover (int x, int y)
    {
        const auto target = rowAtPoint (x, y);
        fileDropActive = target != -2;
        dropCreatesRows = target == -1;
        dropRow = target >= 0 ? target : -1;
        repaint();
    }

    int stepAtX (int x) const
    {
        const auto visible = visibleStepCount();
        const auto first = firstVisibleStep();
        if (x <= stepsStart()) return first;
        // Cell rectangles are half-open. A real beat/bar gap selects the cell
        // immediately to its left, while the exact next-cell start selects that
        // next step. This keeps every click deterministic without erasing gaps.
        for (int inWindow = 0; inWindow < visible; ++inWindow)
        {
            const auto cell = stepBounds (inWindow);
            if (x < cell.getX()) return first + std::max (0, inWindow - 1);
            if (x < cell.getRight()) return first + inWindow;
        }
        return first + visible - 1;
    }

    void paintRow (juce::Graphics& g, int index, int y)
    {
        const auto& ch = owner.document.channels[(size_t) index];
        const bool active = index == owner.activeChannel();
        auto row = juce::Rectangle<int> (0, y, getWidth(), rowHeight());
        const bool dropTarget = fileDropActive && dropRow == index;
        const auto rowBackground = dropTarget ? juce::Colour (0xff40513d) : (active ? juce::Colour (0xff3b3834) : juce::Colour (0xff2c2927));
        g.setColour (rowBackground);
        g.fillRect (row);
        if (dropTarget)
        {
            g.setColour (lime.withAlpha (0.92f));
            g.drawRect (row.reduced (1), 1);
        }
        g.setColour (active ? lime : juce::Colour (0xff121416));
        g.fillRect (row.removeFromLeft (4));
        g.setColour (juce::Colours::black.withAlpha (0.65f));
        g.drawLine (0.0f, (float) y + rowHeight() - 0.5f, (float) getWidth(), (float) y + rowHeight() - 0.5f);

        // FL-like mute lamp: the green state is both the control and the status.
        g.setColour (ch.muted ? juce::Colour (0xff303537) : lime.brighter (0.10f));
        g.fillEllipse (9.0f, (float) y + 9.0f, 10.0f, 10.0f);
        g.setColour (juce::Colours::black.withAlpha (0.72f));
        g.drawEllipse (9.0f, (float) y + 9.0f, 10.0f, 10.0f, 1.0f);
        if (ch.solo)  // soloed: orange ring around the lamp
        {
            g.setColour (orange);
            g.drawEllipse (6.5f, (float) y + 6.5f, 15.0f, 15.0f, 2.0f);
        }

        auto name = juce::Rectangle<int> (30, y + 5, 156, 18);
        const bool exportSelected = owner.exportRackChannels.contains (index);
        g.setColour (exportSelected ? orange.withAlpha (0.48f) : (active ? juce::Colour (0xff454d4b) : juce::Colour (0xff303539)));
        g.fillRoundedRectangle (name.toFloat(), 2.0f);
        g.setColour (exportSelected ? orange : juce::Colour (ch.argb).brighter (0.10f));
        g.drawRoundedRectangle (name.toFloat(), 2.0f, 1.0f);
        g.setColour (juce::Colour (ch.argb));
        g.fillRect (33, y + 8, 5, 12);
        g.setColour (juce::Colours::white.withAlpha (0.82f));
        g.setFont (juce::Font (10.0f));
        g.drawText ((exportSelected ? "MIDI  " : "") + externalUtf8 (ch.name), name.reduced (12, 0), juce::Justification::centredLeft, true);
        knob (g, { 190, y + 4, 26, 20 }, ch.pan, true, "P");
        knob (g, { 220, y + 4, 26, 20 }, ch.gain, false, "V");
        button (g, { 250, y + 6, 32, 16 }, juce::String (ch.outputPair + 1), false, juce::Colour (0xff90999e));
        button (g, { 286, y + 6, 19, 16 }, "S", false, juce::Colour (0xff86a9bc));
        button (g, { 308, y + 6, 19, 16 }, "I", false, juce::Colour (0xffa389bd));

        const auto* s = sequenceForChannel (owner.document, index);
        const auto visible = visibleStepCount();
        const auto first = firstVisibleStep();
        for (int groupStart = 0; groupStart < visible; groupStart += stepsPerBeat())
        {
            const auto group = (first + groupStart) / stepsPerBeat();
            const auto groupEnd = std::min (visible, groupStart + stepsPerBeat());
            const auto groupLeft = stepBounds (groupStart).getX();
            const auto groupRight = stepBounds (groupEnd - 1).getRight();
            g.setColour ((group & 1) ? juce::Colour (0xff22292d) : juce::Colour (0xff1b2023));
            g.fillRoundedRectangle ((float) groupLeft, (float) y + 5.0f, (float) std::max (1, groupRight - groupLeft), 18.0f, 2.0f);
            for (int inGroup = 0; inGroup < stepsPerBeat(); ++inGroup)
            {
                const auto inWindow = groupStart + inGroup;
                if (inWindow >= visible) break;
                const auto step = first + inWindow;
                const auto beat = (double) step * owner.rackStepBeats();
                const bool present = s != nullptr && std::any_of (s->notes.begin(), s->notes.end(), [beat] (const Note& n) { return std::abs (n.start - beat) < 0.02; });
                auto r = stepBounds (inWindow).withY (y + 8).withHeight (12);
                g.setColour (present ? stepRed : ((group & 1) ? juce::Colour (0xff394044) : juce::Colour (0xff343b3f)));
                g.fillRoundedRectangle (r.toFloat(), 2.0f);
                g.setColour (juce::Colours::black.withAlpha (0.65f));
                g.drawRoundedRectangle (r.toFloat(), 2.0f, 1.0f);
            }
        }
        // Cell outlines are antialiased, so clear the measured separators after
        // they are drawn. These remain actual row-colour whitespace at every
        // four-step beat, with a wider six-pixel break between 16-step bars.
        g.setColour (rowBackground);
        for (int groupStart = stepsPerBeat(); groupStart < visible; groupStart += stepsPerBeat())
        {
            const auto previousRight = stepBounds (groupStart - 1).getRight();
            const auto nextLeft = stepBounds (groupStart).getX();
            g.fillRect (previousRight, y + 5, std::max (0, nextLeft - previousRight), 18);
        }
    }

    static void button (juce::Graphics& g, juce::Rectangle<int> r, const juce::String& text, bool lit, juce::Colour accent)
    {
        g.setColour (lit ? accent : juce::Colour (0xff202428));
        g.fillRoundedRectangle (r.toFloat(), 2.0f);
        g.setColour (lit ? juce::Colours::black.withAlpha (0.6f) : juce::Colours::white.withAlpha (0.30f));
        g.drawRoundedRectangle (r.toFloat(), 2.0f, 1.0f);
        g.setColour (lit ? juce::Colours::black : juce::Colours::white.withAlpha (0.68f));
        g.setFont (juce::Font (8.0f));
        g.drawFittedText (text, r, juce::Justification::centred, 1);
    }

    static void knob (juce::Graphics& g, juce::Rectangle<int> r, float value, bool bipolar, const juce::String& label)
    {
        const auto centre = r.getCentre().toFloat();
        const float radius = 8.0f;
        g.setColour (juce::Colour (0xff171a1c));
        g.fillEllipse (centre.x - radius, centre.y - radius, radius * 2.0f, radius * 2.0f);
        g.setColour (juce::Colour (0xff778083));
        g.drawEllipse (centre.x - radius, centre.y - radius, radius * 2.0f, radius * 2.0f, 1.0f);
        const auto normalised = bipolar ? (value + 1.0f) * 0.5f : value;
        // 0 = 7 o'clock, 1 = 5 o'clock (screen y points down: 0.75 pi = down-left). Was 1.25 pi: zero pointed at 10:30.
        const auto angle = juce::MathConstants<float>::pi * (0.75f + normalised * 1.5f);
        g.setColour (lime);
        g.drawLine (centre.x, centre.y, centre.x + std::cos (angle) * 6.0f, centre.y + std::sin (angle) * 6.0f, 1.6f);
        g.setColour (juce::Colours::white.withAlpha (0.48f));
        g.setFont (juce::Font (7.0f));
        g.drawText (label, r.withTrimmedTop (15), juce::Justification::centred);
    }

    void beginKnobDrag (int index, bool gain, juce::Point<int> point)
    {
        if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) return;
        knobChannel = index;
        knobGain = gain;
        knobStartY = point.y;
        knobStartValue = gain ? owner.document.channels[(size_t) index].gain : owner.document.channels[(size_t) index].pan;
        knobLastValue = knobStartValue;
        knobTransactionStarted = false;
        owner.setActiveChannel (index);
    }

    void toggleChannel (int index, bool mute)
    {
        owner.mutate ([index, mute] (Document& doc)
        {
            if (! juce::isPositiveAndBelow (index, (int) doc.channels.size())) return;
            if (mute) doc.channels[(size_t) index].muted = ! doc.channels[(size_t) index].muted;
            else doc.channels[(size_t) index].solo = ! doc.channels[(size_t) index].solo;
        });
    }

    void toggleStep (int index, int step)
    {
        step = juce::jlimit (0, owner.rackStepCount() - 1, step);
        const auto stepBeats = owner.rackStepBeats();
        owner.setActiveChannel (index);
        owner.mutate ([index, step, stepBeats] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, index))
            {
                const auto beat = (double) step * stepBeats;
                auto found = std::find_if (s->notes.begin(), s->notes.end(), [beat] (const Note& n) { return std::abs (n.start - beat) < 0.02; });
                if (found != s->notes.end()) s->notes.erase (found);
                else
                {
                    Note n;
                    n.id = doc.nextId++;
                    n.start = beat;
                    n.length = std::max (1.0 / ticksPerQuarter, stepBeats * 0.92);
                    const auto& channel = doc.channels[(size_t) index];
                    n.pitch = channel.sample ? channel.sample->rootKey : 60;
                    n.velocity = 0.8f;
                    s->notes.push_back (n);
                }
            }
        });
    }
};

PrismEditor::PrismEditor (PrismProcessor& p)
    : AudioProcessorEditor (&p), processor (p)
{
    document = processor.getDocument();
    lastRevision = document.revision;
    if (auto* props = processor.preferences().getUserSettings())
    {
        const juce::File rememberedFolder { props->getValue (lastSampleDirectorySetting) };
        if (rememberedFolder.isDirectory()) lastSampleDirectory = rememberedFolder;
        altDragCopies = props->getBoolValue (altDragCopySetting, true);
        shortcutProfile = props->getValue (shortcutProfileSetting, "FL Studio").equalsIgnoreCase ("Logic")
                            ? ShortcutProfile::logic : ShortcutProfile::flStudio;
    }
    roll = std::make_unique<PianoRoll> (*this);
    rack = std::make_unique<ChannelRack> (*this);
    addAndMakeVisible (*roll);
    addAndMakeVisible (*rack);
    horizontalScrollBar.setAutoHide (false);
    horizontalScrollBar.setSingleStepSize (std::max (0.125, snapBeats));
    horizontalScrollBar.setColour (juce::ScrollBar::backgroundColourId, juce::Colour (0xff171a1d));
    horizontalScrollBar.setColour (juce::ScrollBar::trackColourId, juce::Colour (0xff202428));
    horizontalScrollBar.setColour (juce::ScrollBar::thumbColourId, limeDark.brighter (0.12f));
    horizontalScrollBar.addListener (this);
    addAndMakeVisible (horizontalScrollBar);
    tempoEditor.setInputRestrictions (7, "0123456789.");
    tempoEditor.setJustification (juce::Justification::centred);
    tempoEditor.setSelectAllWhenFocused (true);
    tempoEditor.onReturnKey = [this] { commitTempoEditor(); };
    tempoEditor.onFocusLost = [this] { commitTempoEditor(); };
    addAndMakeVisible (tempoEditor);
    setWantsKeyboardFocus (true);
    lastBeatsPerBar = beatsPerBar();
    setSize (1150, 780);
    // Fit the first pattern vertically; horizontal fitting is always exactly four
    // bars on first open and is calculated after the roll has its final bounds.
    int lowest = 127, highest = 0;
    if (const auto* pattern = activePattern (document)) for (const auto& seq : pattern->sequences) for (const auto& n : seq.notes) {
        lowest = std::min (lowest, n.pitch); highest = std::max (highest, n.pitch);
    }
    if (lowest <= highest) {
        const int initialRollHeight = getHeight() - toolbarHeight - footerHeight;
        const int height = std::max (100, initialRollHeight - rollHeaderHeight - velocityHeight);
        rowHeight = juce::jlimit (10, 20, height / std::max (1, highest - lowest + 5));
        topPitch = std::min (127, highest + 2);
    }
    lastProcessorStatus = processor.getStatus();
    updateTempoEditor();
    // setSize() normally reaches resized(), but apply the startup four-bar fit
    // explicitly after final roll bounds and initial vertical fitting are known.
    refitHorizontalZoom();

    commandManager.registerAllCommandsForTarget (this);
    commandManager.setFirstCommandTarget (this);
    addDefaultMappings();
    loadKeyMappings();
    startTimerHz (12);
}

PrismEditor::~PrismEditor()
{
    stopTimer();
    horizontalScrollBar.removeListener (this);
    clearHandledShortcutKeys();
    releasePreviewKeys();
    // Hosted AU/VST editors are embedded children of this editor. Release their
    // native views while our component hierarchy is still alive.
    processor.closeInstrumentEditors();
    tempoEditor.onReturnKey = {};
    tempoEditor.onFocusLost = {};
    if (activeDialog != nullptr)
    {
        if (activeDialog->isCurrentlyModal()) activeDialog->exitModalState (0);
        removeChildComponent (activeDialog.get());
        activeDialog.reset();
        dialogFinished = {};
    }
    commandManager.setFirstCommandTarget (nullptr);
    saveKeyMappings();
}

void PrismEditor::paint (juce::Graphics& g)
{
    g.fillAll (graphite);
    auto top = getLocalBounds().removeFromTop (toolbarHeight);
    g.setColour (juce::Colour (0xff202428));
    g.fillRect (top);
    g.setColour (juce::Colour (0xff41484d));
    g.drawLine (0.0f, (float) toolbarHeight - 0.5f, (float) getWidth(), (float) toolbarHeight - 0.5f);

    auto drawTopButton = [&] (juce::Rectangle<int> r, const juce::String& text, bool lit = false, juce::Colour activeColour = lime)
    {
        g.setColour (lit ? activeColour.withAlpha (0.86f) : juce::Colour (0xff2c3135));
        g.fillRoundedRectangle (r.toFloat(), 2.0f);
        g.setColour (lit ? juce::Colours::black.withAlpha (0.7f) : juce::Colours::white.withAlpha (0.22f));
        g.drawRoundedRectangle (r.toFloat(), 2.0f, 1.0f);
        g.setColour (lit ? juce::Colours::black : juce::Colours::white.withAlpha (0.82f));
        g.setFont (juce::Font (10.0f));
        g.drawFittedText (text, r.reduced (3, 0), juce::Justification::centred, 1);
    };

    auto drawZoomControl = [&] (juce::Rectangle<int> r, bool horizontal, bool zoomIn)
    {
        drawTopButton (r, {});
        const auto cx = (float) r.getX() + 9.0f;
        const auto cy = (float) r.getY() + 8.0f;
        g.setColour (juce::Colours::white.withAlpha (0.76f));
        g.drawEllipse (cx - 3.4f, cy - 3.4f, 6.8f, 6.8f, 1.0f);
        g.drawLine (cx + 2.4f, cy + 2.4f, cx + 5.2f, cy + 5.2f, 1.0f);
        g.drawLine (cx - 1.8f, cy, cx + 1.8f, cy, 1.0f);
        if (zoomIn) g.drawLine (cx, cy - 1.8f, cx, cy + 1.8f, 1.0f);

        juce::Path axis;
        if (horizontal)
        {
            const auto y = (float) r.getBottom() - 3.5f;
            axis.startNewSubPath ((float) r.getX() + 3.0f, y);
            axis.lineTo ((float) r.getRight() - 3.0f, y);
            axis.startNewSubPath ((float) r.getX() + 3.0f, y);
            axis.lineTo ((float) r.getX() + 5.5f, y - 2.0f);
            axis.startNewSubPath ((float) r.getX() + 3.0f, y);
            axis.lineTo ((float) r.getX() + 5.5f, y + 2.0f);
            axis.startNewSubPath ((float) r.getRight() - 3.0f, y);
            axis.lineTo ((float) r.getRight() - 5.5f, y - 2.0f);
            axis.startNewSubPath ((float) r.getRight() - 3.0f, y);
            axis.lineTo ((float) r.getRight() - 5.5f, y + 2.0f);
        }
        else
        {
            const auto x = (float) r.getRight() - 3.5f;
            axis.startNewSubPath (x, (float) r.getY() + 3.0f);
            axis.lineTo (x, (float) r.getBottom() - 3.0f);
            axis.startNewSubPath (x, (float) r.getY() + 3.0f);
            axis.lineTo (x - 2.0f, (float) r.getY() + 5.5f);
            axis.startNewSubPath (x, (float) r.getY() + 3.0f);
            axis.lineTo (x + 2.0f, (float) r.getY() + 5.5f);
            axis.startNewSubPath (x, (float) r.getBottom() - 3.0f);
            axis.lineTo (x - 2.0f, (float) r.getBottom() - 5.5f);
            axis.startNewSubPath (x, (float) r.getBottom() - 3.0f);
            axis.lineTo (x + 2.0f, (float) r.getBottom() - 5.5f);
        }
        g.strokePath (axis, juce::PathStrokeType (1.0f));
    };

    g.setColour (lime);
    g.setFont (juce::Font (13.0f, juce::Font::bold));
    g.drawText ("PRISM", 8, 0, 58, toolbarHeight, juce::Justification::centredLeft);
    g.setColour (juce::Colours::white.withAlpha (0.62f));
    g.setFont (juce::Font (10.0f));
    g.drawText ("ROLL ▾", 62, 0, 36, toolbarHeight, juce::Justification::centredLeft);
    drawTopButton ({ 105, 6, 48, 20 }, rackShown ? "RACK" : "RACK+", rackShown);

    const auto channelName = juce::isPositiveAndBelow (activeChannel(), (int) document.channels.size())
        ? externalUtf8 (document.channels[(size_t) activeChannel()].name) : juce::String ("Channel");
    drawTopButton ({ 160, 6, 150, 20 }, "CH " + juce::String (activeChannel() + 1) + "  " + channelName);
    drawTopButton ({ 316, 6, 92, 20 }, "SNAP " + snapLabel (snapBeats));
    {
        const bool counting = processor.isHostPreRollActive();
        const auto label = counting ? juce::String ((int) std::ceil (processor.getHostPreRollRemainingBeats() - 1.0e-6))
                                    : juce::String (processor.isPlaying() ? "STOP" : "PLAY");
        drawTopButton ({ 414, 6, 32, 20 }, label, processor.isPlaying() || counting);   // shows the beats left while counting in
    }
    drawTopButton ({ 452, 6, 41, 20 }, "REC", processor.isRecording(), juce::Colour (0xffd75a50));
    const auto countIn = processor.getRecordCountInBars();
    const auto countRemaining = processor.getRecordCountInRemainingBeats();
    // Count-in is the processor's legacy quarter-note 4/8-beat count, not a
    // time-signature-relative number of displayed bars.
    const auto countLabel = countIn == 0 ? juce::String ("COUNT 0")
        : (processor.isRecording() ? (countRemaining > 0.01 ? "COUNT " + juce::String ((int) std::ceil (countRemaining)) : "COUNT READY")
                                   : "COUNT " + juce::String (countIn * 4));
    drawTopButton ({ 497, 6, 50, 20 }, countLabel, countIn != 0, juce::Colour (0xffd75a50));
    drawTopButton ({ 551, 6, 54, 20 }, processor.isFollowingHost() ? "HOST" : "LOCAL", ! processor.isFollowingHost());
    g.setColour (juce::Colours::white.withAlpha (0.65f));
    g.setFont (juce::Font (9.0f));
    g.drawText (processor.isFollowingHost() ? "HOST" : "BPM", 609, 0, 31, toolbarHeight, juce::Justification::centred);
    drawTopButton ({ 702, 6, 52, 20 }, "TOOLS");
    drawZoomControl ({ 760, 6, 21, 20 }, true, false);
    drawZoomControl ({ 785, 6, 21, 20 }, true, true);
    drawZoomControl ({ 810, 6, 21, 20 }, false, false);
    drawZoomControl ({ 835, 6, 21, 20 }, false, true);
    drawTopButton ({ 862, 6, 55, 20 }, "EXPORT");
    drawTopButton ({ 922, 6, 25, 20 }, juce::String::fromUTF8 ("\xe2\x86\xb6"));
    drawTopButton ({ 951, 6, 25, 20 }, juce::String::fromUTF8 ("\xe2\x86\xb7"));
    drawTopButton ({ 981, 6, 65, 20 }, "QUANT", false, orange);
    drawTopButton ({ 1050, 6, 94, 20 }, patchDragMode ? "DRAG INSTR" : sampleDragMode ? "DRAG SAMPLE" : (selectedMidiDragMode && !exportRackChannels.empty() ? "DRAG " + juce::String ((int) exportRackChannels.size()) + " MIDI" : "DRAG MIDI"), patchDragMode || sampleDragMode || selectedMidiDragMode, orange);
    juce::Path dragIndicator;
    dragIndicator.startNewSubPath (1132.0f, 14.0f);
    dragIndicator.lineTo (1138.0f, 14.0f);
    dragIndicator.lineTo (1135.0f, 18.0f);
    dragIndicator.closeSubPath();
    g.setColour (juce::Colours::white.withAlpha (0.72f));
    g.fillPath (dragIndicator);

    auto footer = getLocalBounds().removeFromBottom (footerHeight);
    g.setColour (juce::Colour (0xff22262a));
    g.fillRect (footer);
    g.setColour (juce::Colours::white.withAlpha (0.55f));
    g.setFont (juce::Font (10.0f));
    const auto status = statusText.isNotEmpty() ? statusText : processor.getStatus();
    g.drawText (status + " | Tools: P B C D E T Y Z | Shift/Alt clone | Alt free | Cmd/Ctrl-wheel vertical zoom",
                footer.reduced (7, 0), juce::Justification::centredLeft, true);

    if (activeDialog != nullptr)
        g.fillAll (juce::Colours::black.withAlpha (transformPreviewActive ? 0.14f : 0.38f));
}

void PrismEditor::resized()
{
    auto area = getLocalBounds();
    area.removeFromTop (toolbarHeight);
    area.removeFromBottom (footerHeight);
    const int rackHeight = rackShown ? std::min (150, std::max (106, getHeight() / 5)) : 0;
    rack->setVisible (rackShown);
    rack->setBounds (area.removeFromTop (rackHeight));
    roll->setBounds (area);
    // Overlaying the thin native bar keeps the keyboard/grid width unchanged;
    // velocityHeight deliberately remains 106 px for existing lane gestures.
    horizontalScrollBar.setBounds (area.getX() + keyboardWidth, area.getBottom() - horizontalScrollBarHeight,
                                   std::max (0, area.getWidth() - keyboardWidth), horizontalScrollBarHeight);
    horizontalScrollBar.toFront (false);
    if (horizontalZoomIsFit) refitHorizontalZoom(); else updateHorizontalScrollBar();
    tempoEditor.setBounds (640, 7, 56, 18);
    if (activeDialog != nullptr)
    {
        const auto available = getLocalBounds().reduced (24);
        activeDialog->setBounds (available.withSizeKeepingCentre (std::min (440, std::max (280, available.getWidth())),
                                                                   std::min (330, std::max (150, available.getHeight()))));
    }
}

bool PrismEditor::isInterestedInFileDrag (const juce::StringArray& files)
{
    return rack != nullptr && rack->isInterestedInFileDrag (files);
}

void PrismEditor::fileDragEnter (const juce::StringArray& files, int x, int y)
{
    if (rack != nullptr)
    {
        const auto point = rack->getLocalPoint (this, juce::Point<int> (x, y));
        rack->fileDragEnter (files, point.x, point.y);
    }
}

void PrismEditor::fileDragMove (const juce::StringArray& files, int x, int y)
{
    if (rack != nullptr)
    {
        const auto point = rack->getLocalPoint (this, juce::Point<int> (x, y));
        rack->fileDragMove (files, point.x, point.y);
    }
}

void PrismEditor::fileDragExit (const juce::StringArray& files)
{
    if (rack != nullptr) rack->fileDragExit (files);
}

void PrismEditor::filesDropped (const juce::StringArray& files, int x, int y)
{
    if (rack != nullptr)
    {
        const auto point = rack->getLocalPoint (this, juce::Point<int> (x, y));
        rack->filesDropped (files, point.x, point.y);
    }
}

void PrismEditor::mouseDown (const juce::MouseEvent& event)
{
    if (event.getPosition().y >= toolbarHeight) return;
    const auto x = event.getPosition().x;
    if (x < 100) { showMainMenu(); return; }
    if (x >= 105 && x < 153) { rackShown = ! rackShown; resized(); repaint(); return; }
    if (x >= 160 && x < 310) { showChannelMenu(); return; }
    if (x >= 316 && x < 408) { showSnapMenu(); return; }
    if (x >= 414 && x < 446)
    {
        // 0.1.15: following Logic -> PLAY counts in inside PrismRoll, then starts Logic (MMC); STOP stops Logic.
        if (processor.isFollowingHost() && processor.hasTransportOutput())
        {
            if (processor.isPlaying() || processor.isHostPreRollActive()) { processor.stopHost(); setStatus ("Stop sent to Logic"); }
            else
            {
                processor.startHostWithCountIn (false);
                setStatus (processor.getRecordCountInBars() > 0
                                ? "Counting in " + juce::String (processor.getRecordCountInBars()) + " bar(s), then Logic plays"
                                : "Play sent to Logic");
            }
            repaint();
            return;
        }
        processor.setLocalPlaying (! processor.isPlaying()); setStatus ("Local play toggled (host transport unchanged)"); return;
    }
    if (x >= 452 && x < 493)
    {
        if (processor.isFollowingHost() && processor.hasTransportOutput() && ! processor.isPlaying()
            && ! processor.isHostPreRollActive() && ! processor.isRecording())
        {
            // Logic stopped: arm, count in inside PrismRoll, then start Logic; capture begins with Logic.
            processor.startHostWithCountIn (true);
            setStatus (processor.getRecordCountInBars() > 0
                           ? "Recording: counting in " + juce::String (processor.getRecordCountInBars()) + " bar(s), then Logic plays"
                           : "Recording: Logic started");
            repaint();
            return;
        }
        const auto armed = ! processor.isRecording();
        processor.setRecording (armed);
        if (armed && ! processor.isFollowingHost())
        {
            processor.setLocalPlaying (true);
            setStatus ("Recording armed; local transport started");
        }
        else if (armed)
            setStatus ("Recording armed; start Logic transport (Logic Record is not changed)");
        else
            setStatus ("Recording disarmed");
        repaint();
        return;
    }
    if (x >= 497 && x < 547)
    {
        const int cycle[] = { 0, 1, 2, 4 };  // Off, 1, 2, 4 bars
        int at = 0;
        for (int i = 0; i < 4; ++i) if (cycle[i] == processor.getRecordCountInBars()) at = i;
        const auto next = cycle[(at + 1) % 4];
        processor.setRecordCountInBars (next);
        setStatus (next == 0 ? "Record count-in off" : "Record count-in: " + juce::String (next * 4) + " beats");
        repaint();
        return;
    }
    if (x >= 551 && x < 605) { processor.setFollowHost (! processor.isFollowingHost()); setStatus (processor.isFollowingHost() ? "Following host transport" : "Local transport mode"); repaint(); return; }
    if (x >= 609 && x < 696 && ! processor.isFollowingHost()) { tempoEditor.grabKeyboardFocus(); tempoEditor.selectAll(); return; }
    if (x >= 702 && x < 754) { showToolsMenu(); return; }
    if (x >= 760 && x < 781) { setHorizontalZoomBars (horizontalZoomBars * 2); return; }
    if (x >= 785 && x < 806) { setHorizontalZoomBars (horizontalZoomBars / 2); return; }
    if (x >= 810 && x < 831) { rowHeight = juce::jlimit (8, 32, rowHeight - 1); roll->repaint(); return; }
    if (x >= 835 && x < 856) { rowHeight = juce::jlimit (8, 32, rowHeight + 1); roll->repaint(); return; }
    if (x >= 862 && x < 917) { showExportMenu(); return; }
    if (x >= 922 && x < 947) { perform (InvocationInfo (undoEdit)); return; }
    if (x >= 951 && x < 976) { perform (InvocationInfo (redoEdit)); return; }
    if (x >= 981 && x < 1046) { showTransformDialog (Transform::quantise); return; }
    if (x >= 1050 && x < 1144) { midiDragPress = true; midiDragStarted = false; return; }
}

void PrismEditor::externalMidiDragFinished() {}

void PrismEditor::startExternalMidiDrag (const std::vector<int>& channels)
{
    if (channels.empty()) { setStatus ("Choose one or more rack rows before dragging MIDI"); return; }
    const auto file = channels.size() == 1 && channels.front() == activeChannel()
        ? processor.createMidiDragFile (activeChannel(), false)
        : processor.createMidiDragFileForChannels (channels);
    if (! file.existsAsFile())
    {
        setStatus ("Could not prepare MIDI drag file");
        return;
    }
    const bool started = juce::DragAndDropContainer::performExternalDragDropOfFiles (
        juce::StringArray { file.getFullPathName() }, false, this, PrismEditor::externalMidiDragFinished);
    if (! started) setStatus ("Native MIDI drag could not start");
    else setStatus ("Dragging MIDI for " + juce::String ((int) channels.size()) + " rack channel"
                    + (channels.size() == 1 ? "" : "s") + " to the host");
}

void PrismEditor::startExternalSampleDrag ()
{
    const auto file = processor.createSampleDragFile (activeChannel());
    if (! file.existsAsFile()) { setStatus ("No source sample available to drag"); return; }
    if (! juce::DragAndDropContainer::performExternalDragDropOfFiles (juce::StringArray {file.getFullPathName()}, false, this, PrismEditor::externalMidiDragFinished))
        setStatus ("Native sample drag could not start");
    else setStatus ("Dragging sample audio into Logic. Create Quick Sampler, then drag MIDI onto that track.");
}

void PrismEditor::startExternalTrackDrag (int channel)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;
    const bool sampleChannel = document.channels[(size_t) channel].destination == Destination::sample;
    if (! sampleChannel && document.channels[(size_t) channel].destination != Destination::hosted)
    {
        setStatus ("This channel has no instrument or sample to send to Logic");
        return;
    }
    const auto file = sampleChannel ? processor.createQuickSamplerTrackLoopDragFile (channel)
                                    : processor.createLogicTrackLoopDragFile (channel);
    if (! file.existsAsFile()) { setStatus (processor.getStatus()); return; }
    if (! juce::DragAndDropContainer::performExternalDragDropOfFiles (juce::StringArray { file.getFullPathName() }, false, this, PrismEditor::externalMidiDragFinished))
        setStatus ("Native Logic track drag could not start");
    else setStatus (processor.getStatus());
}

void PrismEditor::startExternalPatchDrag ()
{
    const auto bundle = processor.createLogicPatchDragFile (activeChannel());
    if (! bundle.isDirectory()) { setStatus (processor.getStatus()); return; }
    if (! juce::DragAndDropContainer::performExternalDragDropOfFiles (juce::StringArray { bundle.getFullPathName() }, false, this, PrismEditor::externalMidiDragFinished))
        setStatus ("Native instrument drag could not start");
    else setStatus ("Drop below Logic's last track to create the instrument track. Then switch to DRAG MIDI and drop the notes on it.");
}

void PrismEditor::showMidiDragMenu (juce::Component& target)
{
    juce::PopupMenu menu;
    const auto activeName = juce::isPositiveAndBelow (activeChannel(), (int) document.channels.size())
        ? externalUtf8 (document.channels[(size_t) activeChannel()].name) : juce::String ("Channel");
    menu.addItem (1, "MIDI for current channel: " + activeName, true, !sampleDragMode && !selectedMidiDragMode);
    menu.addItem (2, "MIDI for selected rack channels (" + juce::String ((int) exportRackChannels.size()) + ")", ! exportRackChannels.empty(), !sampleDragMode && selectedMidiDragMode);
    const bool canDragSample = juce::isPositiveAndBelow(activeChannel(), (int)document.channels.size()) && document.channels[(size_t)activeChannel()].destination == Destination::sample && document.channels[(size_t)activeChannel()].sample;
    menu.addItem (5, "Source sample audio for Quick Sampler", canDragSample, sampleDragMode);
    const bool canDragPatch = juce::isPositiveAndBelow(activeChannel(), (int)document.channels.size()) && document.channels[(size_t)activeChannel()].destination == Destination::hosted;
    menu.addItem (6, "Instrument + current sound as new Logic track (AU, alpha)", canDragPatch, patchDragMode);
    menu.addSeparator();
    menu.addItem (3, "Clear rack MIDI selection", ! exportRackChannels.empty());
    menu.addItem (4, "Cmd/Ctrl-click rack names to select MIDI rows", false);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (&target), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1 || result == 2 || result == 5 || result == 6) {
                self->sampleDragMode = result == 5; self->selectedMidiDragMode = result == 2; self->patchDragMode = result == 6;
                self->setStatus (result == 6 ? "Instrument drag ready: drag the top-right handle below Logic's last track"
                                 : result == 5 ? "Sample drag ready: drag the top-right handle into Logic Quick Sampler" : "MIDI drag ready: drag the top-right handle onto the destination instrument track");
                self->repaint();
            }
            else if (result == 3)
            {
                self->exportRackChannels.clear(); self->selectedMidiDragMode = false;
                self->setStatus ("Rack MIDI selection cleared");
                if (self->rack != nullptr) self->rack->repaint();
                self->repaint();
            }
        }
    });
}

void PrismEditor::mouseDrag (const juce::MouseEvent& event)
{
    if (! midiDragPress || midiDragStarted || ! event.mouseWasDraggedSinceMouseDown()
        || event.getDistanceFromDragStart() <= 3) return;
    midiDragStarted = true;
    if (patchDragMode) startExternalPatchDrag();
    else if (sampleDragMode) startExternalSampleDrag();
    else if (selectedMidiDragMode && !exportRackChannels.empty()) startExternalMidiDrag ({exportRackChannels.begin(), exportRackChannels.end()});
    else startExternalMidiDrag ({ activeChannel() });
    midiDragPress = false;
}

void PrismEditor::mouseUp (const juce::MouseEvent&)
{
    if (midiDragPress && ! midiDragStarted) showMidiDragMenu (*this);
    midiDragPress = false;
    midiDragStarted = false;
}

void PrismEditor::mouseMove (const juce::MouseEvent& event)
{
    const auto p = event.getPosition();
    if (p.y < toolbarHeight && p.x >= 452 && p.x < 493)
        setTooltip (processor.isFollowingHost()
                        ? "Arm PrismRoll recording. Start Logic transport to record; this never toggles Logic's Record button."
                        : "Arm PrismRoll recording and start the local transport.");
    else if (p.y < toolbarHeight && p.x >= 497 && p.x < 547)
        setTooltip (processor.getRecordCountInBars() == 0 ? "Record count-in: click to cycle Off, 1, 2, 4 bars."
                                                          : "Record count-in: " + juce::String (processor.getRecordCountInRemainingBeats(), 1) + " beats remaining; click to change.");
    else if (p.y < toolbarHeight && p.x >= 1050 && p.x < 1144)
        setTooltip ("Click to choose current/selected MIDI or sample audio; drag to transfer. Ctrl/Cmd-click rack names to select MIDI rows. MIDI alone does not load instruments.");
    else
        setTooltip ({ });
}

void PrismEditor::visibilityChanged()
{
    if (! isVisible())
    {
        clearHandledShortcutKeys();
        releasePreviewKeys();
    }
    else if (roll != nullptr) roll->refreshToolCursor();
}

void PrismEditor::focusGained (FocusChangeType)
{
    if (roll != nullptr) roll->refreshToolCursor();
}

void PrismEditor::focusLost (FocusChangeType)
{
    clearHandledShortcutKeys();
    // Only release editor auditions. Transport and pattern playback are untouched.
    releasePreviewKeys();
}

void PrismEditor::timerCallback()
{
    if (const bool counting = processor.isHostPreRollActive(); counting || wasCountingIn)
    {
        wasCountingIn = counting;
        repaint (0, 0, getWidth(), toolbarHeight);   // PLAY button shows the beats left in the count-in
    }
    const auto currentBeatsPerBar = beatsPerBar();
    if (std::abs (currentBeatsPerBar - lastBeatsPerBar) > 0.0001)
    {
        lastBeatsPerBar = currentBeatsPerBar;
        if (horizontalZoomIsFit) refitHorizontalZoom();
        setStatus ("Time signature changed: " + juce::String (currentBeatsPerBar, 3) + " beats per bar");
    }
    auto latest = processor.getDocument();
    if (!transformPreviewActive && latest.revision != lastRevision)
    {
        document = std::move (latest);
        lastRevision = document.revision;
        if (! juce::isPositiveAndBelow (activeChannel(), (int) document.channels.size())) processor.setActiveChannel (0);
        rack->repaint();
    }
    const auto newStatus = processor.getStatus();
    if (newStatus != lastProcessorStatus) { lastProcessorStatus = newStatus; setStatus (newStatus); }
    updateTempoEditor();
    updateHorizontalScrollBar();
    roll->repaint();
    repaint (0, 0, getWidth(), toolbarHeight);
}

int PrismEditor::activeChannel() const noexcept { return processor.getActiveChannel(); }

void PrismEditor::setActiveChannel (int index)
{
    if (! juce::isPositiveAndBelow (index, (int) document.channels.size())) return;
    releasePreviewKeys();
    processor.setActiveChannel (index);
    selected.clear();
    setStatus ("Editing channel " + juce::String (index + 1) + ": " + externalUtf8 (document.channels[(size_t) index].name));
    rack->repaint();
    roll->repaint();
    repaint();
}

const Sequence* PrismEditor::activeSequence() const { return sequenceForChannel (document, activeChannel()); }
Sequence* PrismEditor::activeSequence (Document& doc) { return sequenceForChannel (doc, activeChannel()); }

void PrismEditor::mutate (const std::function<void (Document&)>& operation, bool checkpoint)
{
    // FL behaviour: a pattern grows (to whole bars) to fit notes drawn or moved past its end. Without this the
    // engine's normalisation wraps such notes back to bar 1 (start modulo length) - "can't go past 4 bars" (0.1.14).
    const double barBeats = std::max (1.0, beatsPerBar());
    processor.edit ([operation, barBeats] (Document& doc)
    {
        operation (doc);
        for (auto& pattern : doc.patterns)
        {
            double end = 0.0;
            for (const auto& sequence : pattern.sequences)
                for (const auto& note : sequence.notes)
                    if (std::isfinite (note.start) && std::isfinite (note.length))
                        end = std::max (end, note.start + note.length);
            if (end > pattern.length + 1.0e-6)
                pattern.length = std::min (512.0, std::ceil (end / barBeats - 1.0e-9) * barBeats);  // up to 128 bars of 4/4
        }
    }, checkpoint);
    document = processor.getDocument();
    lastRevision = document.revision;
    rack->repaint();
}

void PrismEditor::setStatus (const juce::String& text) { statusText = text; repaint(); }

void PrismEditor::auditionOn (int pitch, float velocity)
{
    pitch = juce::jlimit (0, 127, pitch);
    if (previewKeys.insert (pitch).second) processor.audition (pitch, true, velocity, activeChannel());
}

void PrismEditor::auditionOff (int pitch)
{
    if (previewKeys.erase (pitch) != 0) processor.audition (pitch, false, 0.0f, activeChannel());
}

void PrismEditor::releasePreviewKeys()
{
    for (const auto& [physicalKey, pitch] : heldTypingKeys)
        processor.audition (pitch, false, 0.0f, activeChannel(), true);
    heldTypingKeys.clear();
    for (auto p : previewKeys) processor.audition (p, false, 0.0f, activeChannel());
    previewKeys.clear();
}

void PrismEditor::deleteSelected()
{
    const auto ids = selected;
    mutate ([this, ids] (Document& doc)
    {
        if (auto* s = activeSequence (doc))
            std::erase_if (s->notes, [&] (const Note& n) { return ids.empty() || ids.contains (n.id); });
    });
    selected.clear();
    setStatus (ids.empty() ? "Deleted all notes in this channel" : "Deleted selected notes");
}

void PrismEditor::copySelection()
{
    clipboard.clear();
    if (auto* s = activeSequence())
        for (const auto& n : s->notes) if (selected.contains (n.id)) clipboard.push_back (n);
    setStatus ("Copied " + juce::String ((int) clipboard.size()) + " notes");
}

void PrismEditor::pasteSelection()
{
    if (clipboard.empty()) { setStatus ("Clipboard is empty"); return; }
    const auto copies = clipboard;
    const auto pasteOffset = snapBeats > 0.0 ? snapBeats : std::max (1.0 / ticksPerQuarter, lastEditedLength);
    selected.clear();
    mutate ([this, copies, pasteOffset] (Document& doc)
    {
        if (auto* s = activeSequence (doc))
            for (auto n : copies)
            {
                n.id = doc.nextId++;
                n.start = std::max (0.0, n.start + pasteOffset);
                s->notes.push_back (n);
                selected.insert (n.id);
            }
    });
    setStatus ("Pasted " + juce::String ((int) copies.size()) + " notes");
}

void PrismEditor::duplicateSelection()
{
    std::vector<Note> copies;
    if (const auto* seq = activeSequence()) for (const auto& note : seq->notes)
        if (selected.empty() || selected.contains (note.id)) copies.push_back (note);
    if (copies.empty()) return;
    double first = copies.front().start, last = first;
    for (const auto& note : copies) { first = std::min (first, note.start); last = std::max (last, note.start + note.length); }
    const double grid = snapBeats > 0.0 ? snapBeats : std::max (1.0 / ticksPerQuarter, lastEditedLength);
    const double offset = std::max (grid, std::ceil ((last - first) / grid) * grid);
    selected.clear();
    mutate ([this, copies, offset] (Document& doc) {
        if (auto* seq = activeSequence (doc)) for (auto note : copies) {
            note.id = doc.nextId++; note.start += offset; selected.insert (note.id); seq->notes.push_back (note);
        }
        if (auto* pattern = activePattern (doc)) for (const auto& seq : pattern->sequences) for (const auto& note : seq.notes)
            pattern->length = std::max (pattern->length, std::ceil ((note.start + note.length) / 4.0) * 4.0);
    });
    setStatus ("Duplicated " + juce::String ((int) copies.size()) + " notes");
}

void PrismEditor::selectAllNotes()
{
    selected.clear();
    if (auto* s = activeSequence()) for (const auto& n : s->notes) selected.insert (n.id);
    roll->repaint();
}

void PrismEditor::selectNoNotes()
{
    selected.clear();
    setStatus ("Selection cleared");
    roll->repaint();
}

void PrismEditor::invertSelectedNotes()
{
    std::set<Id> inverted;
    if (const auto* s = activeSequence())
        for (const auto& n : s->notes) if (! selected.contains (n.id)) inverted.insert (n.id);
    selected = std::move (inverted);
    setStatus ("Selection inverted");
    roll->repaint();
}

void PrismEditor::showChannelMenu()
{
    juce::PopupMenu menu;
    for (int i = 0; i < (int) document.channels.size(); ++i)
        menu.addItem (i + 1, juce::String (i + 1) + "  " + externalUtf8 (document.channels[(size_t) i].name), true, i == activeChannel());
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (160).withWidth (150).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result > 0) self->setActiveChannel (result - 1);
    });
}

void PrismEditor::showRackMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Add sampler channel");
    menu.addItem (2, "Load optional slide demo (Undo restores pattern)");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (rack.get()), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) { self->processor.addChannel(); self->setStatus ("Added sampler channel"); }
            else if (result == 2) { self->processor.loadDemo(); self->document = self->processor.getDocument(); self->lastRevision = self->document.revision; self->selected.clear(); self->setStatus ("Loaded slide demo"); }
        }
    });
}

void PrismEditor::showRackChannelMenu (int channel, juce::Component& target)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;
    const bool canHostInstrument = ! processor.isMidiEffect();
    juce::PopupMenu menu;
    menu.addItem (2, "Load Sample...");
    menu.addItem (3, "Load Instrument...", canHostInstrument);
    menu.addSeparator();
    menu.addItem (6, "Rename...");
    menu.addItem (18, "Solo  (or right-click the green light)", true, document.channels[(size_t) channel].solo);
    menu.addItem (14, "Duplicate channel", document.channels.size() < static_cast<size_t>(maxChannels) && !processor.isRecording());
    menu.addItem (11, "Delete channel");
    menu.addItem (13, "Pitch settings...  (" + juce::String (document.channels[(size_t) channel].transposeSemitones) + " st)");
    menu.addSeparator();
    menu.addItem (4, "Show plugin window", canHostInstrument && document.channels[(size_t) channel].destination == Destination::hosted);
#if JUCE_MAC
    if (document.channels[(size_t) channel].destination == Destination::hosted)
        menu.addItem (17, "Send instrument + MIDI to Logic helper...", canHostInstrument && !processor.isRecording());
#endif
    menu.addItem (1, "Select " + externalUtf8 (document.channels[(size_t) channel].name));
    if (document.channels[(size_t) channel].destination == Destination::sample && document.channels[(size_t) channel].sample) {
        const int root = document.channels[(size_t) channel].sample->rootKey;
        menu.addItem (15, "Sample root...  " + juce::MidiMessage::getMidiNoteName(root, true, true, 5) + " / MIDI " + juce::String(root));
        menu.addItem (16, "Detect sample root again", !processor.isRecording() && !document.channels[(size_t) channel].sample->isPreviewTone);
    }
    menu.addItem (7, "Sampler portamento time...", canHostInstrument && document.channels[(size_t) channel].destination == Destination::sample);
    if (canHostInstrument && document.channels[(size_t) channel].destination == Destination::sample)
        menu.addItem (10, "Cut itself", true, document.channels[(size_t) channel].cutItself);
    if (document.channels[(size_t) channel].destination == Destination::sample)
    {
        const auto& sample = document.channels[(size_t) channel].sample;
#if JUCE_MAC
        const bool helperEnabled = sample != nullptr && !sample->isPreviewTone;
#else
        juce::ignoreUnused(sample);
        const bool helperEnabled = false;
#endif
        menu.addItem (12, "Send sample + MIDI to Logic helper...", helperEnabled);
    }
    menu.addSeparator();
    menu.addItem (8, "Fill each step (" + juce::String (rackBars) + " rack bars)");
    menu.addItem (9, "Fill every 2 steps / eighth notes (" + juce::String (rackBars) + " rack bars)");
    if (! canHostInstrument)
    {
        menu.addSeparator();
        menu.addItem (5, "MIDI FX: load the target in Logic's Instrument slot", false);
    }
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (&target), [safeThis, channel] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->setActiveChannel (channel);
            else if (result == 6) self->showRenameChannelDialog (channel);
            else if (result == 18) self->mutate ([channel] (Document& doc)
                 {
                     if (juce::isPositiveAndBelow (channel, (int) doc.channels.size()))
                         doc.channels[(size_t) channel].solo = ! doc.channels[(size_t) channel].solo;
                 });
            else if (result == 13) self->showChannelPitchDialog (channel);
            else if (result == 14) {
                self->releasePreviewKeys();
                self->processor.duplicateChannel(channel);
                self->document = self->processor.getDocument(); self->lastRevision = self->document.revision;
                self->selected.clear(); self->rack->repaint(); self->roll->repaint(); self->repaint();
                self->setStatus(self->processor.getStatus());
            }
            else if (result == 17) { self->processor.sendInstrumentToLogicHelper(channel); self->setStatus(self->processor.getStatus()); }
            else if (result == 15) self->showSampleRootDialog(channel);
            else if (result == 16) { self->processor.detectSampleRoot(channel); self->setStatus(self->processor.getStatus()); }
            else if (result == 11) {
                self->releasePreviewKeys();
                if (self->processor.removeChannel(channel)) {
                    self->document = self->processor.getDocument(); self->lastRevision = self->document.revision;
                    self->selected.clear(); self->exportRackChannels.clear(); self->selectedMidiDragMode = false;
                    self->rack->repaint(); self->roll->repaint(); self->repaint();
                    self->setStatus("Deleted channel. Undo restores the instrument and its notes.");
                }
            }
            else if (result == 2) self->chooseFile (channel, false);
            else if (result == 3) self->showInstrumentMenu (channel, *self);
            else if (result == 4) self->processor.openInstrumentEditor (channel);
            else if (result == 7) self->showPortamentoTimeDialog (channel);
            else if (result == 8) self->fillRackSteps (channel, 1);
            else if (result == 9) self->fillRackSteps (channel, 2);
            else if (result == 12) self->processor.sendSampleToLogicHelper (channel);
            else if (result == 10) {
                self->mutate ([channel] (Document& d) {
                    if (juce::isPositiveAndBelow (channel, (int) d.channels.size())) d.channels[(size_t) channel].cutItself = !d.channels[(size_t) channel].cutItself;
                });
                self->setStatus (self->document.channels[(size_t) channel].cutItself ? "Cut itself ON: each new note fades the prior sample voice" : "Cut itself OFF: sample channel is polyphonic");
            }
        }
    });
}

void PrismEditor::showRenameChannelDialog (int channel)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;

    auto values = std::make_shared<DialogValues>();
    values->channelName = externalUtf8 (document.channels[(size_t) channel].name);
    auto alert = std::make_unique<CapturingAlert> ("Rename Channel", values);
    alert->addTextEditor ("channelName", values->channelName, "Channel name");
    alert->addButton ("Rename", 1, juce::KeyPress (juce::KeyPress::returnKey));
    alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (alert), [safeThis, values, channel] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1)
        {
            const auto name = values->channelName.trim();
            if (name.isEmpty()) { self->setStatus ("Channel name cannot be empty"); return; }
            self->mutate ([channel, name] (Document& doc)
            {
                if (juce::isPositiveAndBelow (channel, (int) doc.channels.size()))
                    doc.channels[(size_t) channel].name = name.toStdString();
            });
            self->setStatus ("Renamed channel " + juce::String (channel + 1) + " to " + name);
        }
    });
}

void PrismEditor::showSampleRootDialog (int channel)
{
    if (!juce::isPositiveAndBelow(channel, (int)document.channels.size())) return;
    const auto& row = document.channels[(size_t)channel];
    if (row.destination != Destination::sample || !row.sample) return;
    const Id channelId = row.id;
    auto values = std::make_shared<DialogValues>();
    values->colour = row.sample->rootKey + 1;
    auto alert = std::make_unique<CapturingAlert>("Sample Root Note", values);
    juce::StringArray notes;
    for (int midi = 0; midi < 128; ++midi)
        notes.add(juce::MidiMessage::getMidiNoteName(midi, true, true, 5) + " (FL) / "
                  + juce::MidiMessage::getMidiNoteName(midi, true, true, 3) + " (Logic) / MIDI " + juce::String(midi));
    alert->addComboBox("colour", notes, "Key that plays this sample at its original speed");
    alert->getComboBoxComponent("colour")->setSelectedId(values->colour, juce::dontSendNotification);
    alert->addTextBlock("Root mapping changes keyboard playback, not the WAV or piano-roll notes. Automatic detection can be overridden here.");
    alert->addButton("Apply", 1, juce::KeyPress(juce::KeyPress::returnKey));
    alert->addButton("Cancel", 0, juce::KeyPress(juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis(this);
    showEmbeddedDialog(std::move(alert), [safeThis, values, channel, channelId](int result) {
        if (auto* self = safeThis.getComponent(); self && result == 1) {
            const auto d = self->processor.getDocument();
            if (!juce::isPositiveAndBelow(channel, (int)d.channels.size()) || d.channels[(size_t)channel].id != channelId) {
                self->setStatus("Channel changed while the root dialog was open."); return;
            }
            self->releasePreviewKeys();
            self->processor.setSampleRoot(channel, values->colour - 1);
            self->document = self->processor.getDocument(); self->lastRevision = self->document.revision;
            self->rack->repaint(); self->roll->repaint(); self->setStatus(self->processor.getStatus());
        }
    });
}

void PrismEditor::showChannelPitchDialog (int channel)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;
    static constexpr std::array<const char*, 12> rootNames { "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B" };
    const auto& current = document.channels[(size_t) channel];
    auto values = std::make_shared<DialogValues>();
    values->amount = juce::String (current.transposeSemitones);
    values->second = rootNames[(size_t) juce::jlimit (0, 11, current.scaleRoot)];
    auto alert = std::make_unique<CapturingAlert> ("Channel Pitch Settings", values);
    auto transpose = std::make_shared<PitchTransposeField> (values);
    transpose->setName ("Transpose (semitones)");
    transpose->setTooltip ("Drag vertically: -24 to +24 semitones. Double-click to type a signed value.");
    alert->addCustomComponent (transpose.get());
    alert->addTextEditor ("second", values->second, "White-key target root C through B");
    alert->addTextBlock ("Off is the default. Major/Natural minor maps only C-major white keys; black keys are ignored.");
    alert->addButton ("Apply Off", 1, juce::KeyPress (juce::KeyPress::returnKey));
    alert->addButton ("Reset 0", 2);
    alert->addButton ("Major", 3);
    alert->addButton ("Natural minor", 4);
    alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (alert), [safeThis, values, channel, transpose] (int result)
    {
        // AlertWindow does not own custom components. Keep this field alive
        // until the parent detaches it and this completion callback finishes.
        juce::ignoreUnused (transpose);
        if (auto* self = safeThis.getComponent(); self != nullptr && result != 0)
        {
            if (result == 2)
            {
                self->mutate ([channel] (Document& doc)
                {
                    if (juce::isPositiveAndBelow (channel, (int) doc.channels.size()))
                    {
                        auto& target = doc.channels[(size_t) channel];
                        target.transposeSemitones = 0;
                        target.scaleMapping = off;
                        target.scaleRoot = 0;
                    }
                });
                self->setStatus ("Channel pitch reset: 0 st; white-key mapping Off");
                return;
            }

            const auto text = values->amount.trim();
            const auto semitones = text.getIntValue();
            if (text.isEmpty() || ! text.containsOnly ("+-0123456789") || semitones < -24 || semitones > 24)
            {
                self->setStatus ("Transpose must be an integer from -24 to +24 st");
                return;
            }

            int root = 0;
            ScaleMapping mapping = off;
            if (result == 3 || result == 4)
            {
                auto rootText = values->second.trim().toUpperCase();
                if (rootText == "DB") rootText = "C#";
                else if (rootText == "EB") rootText = "D#";
                else if (rootText == "GB") rootText = "F#";
                else if (rootText == "AB") rootText = "G#";
                else if (rootText == "BB") rootText = "A#";
                bool matched = false;
                for (int i = 0; i < (int) rootNames.size(); ++i)
                    if (rootText == rootNames[(size_t) i]) { root = i; matched = true; break; }
                if (! matched)
                {
                    self->setStatus ("White-key root must be C, C#, D, D#, E, F, F#, G, G#, A, A#, or B");
                    return;
                }
                mapping = result == 3 ? major : naturalMinor;
            }

            self->mutate ([channel, semitones, mapping, root] (Document& doc)
            {
                if (juce::isPositiveAndBelow (channel, (int) doc.channels.size()))
                {
                    auto& target = doc.channels[(size_t) channel];
                    target.transposeSemitones = semitones;
                    target.scaleMapping = mapping;
                    target.scaleRoot = root;
                }
            });
            const auto signedSt = (semitones > 0 ? "+" : "") + juce::String (semitones) + " st";
            const auto scale = mapping == off ? "Off" : (juce::String (rootNames[(size_t) root]) + " " + (mapping == major ? "Major" : "Natural minor"));
            self->setStatus ("Channel pitch: " + signedSt + "; white-key mapping " + scale
                             + (mapping == off ? "" : " (black keys ignored; source notes remain raw)"));
        }
    });
}

void PrismEditor::showPortamentoTimeDialog (int channel)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;
    auto values = std::make_shared<DialogValues>();
    values->amount = juce::String (document.channels[(size_t) channel].portamentoSeconds * 1000.0, 1);
    auto alert = std::make_unique<CapturingAlert> ("Sampler portamento", values);
    alert->addTextEditor ("amount", values->amount, "Glide time in ms (1-2000)");
    alert->addButton ("Apply", 1, juce::KeyPress (juce::KeyPress::returnKey));
    alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (alert), [safeThis, values, channel] (int result) {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1) {
            const auto milliseconds = values->amount.getDoubleValue();
            if (! std::isfinite (milliseconds) || milliseconds < 1 || milliseconds > 2000) { self->setStatus ("Glide time must be 1-2000 ms"); return; }
            self->mutate ([channel, milliseconds] (Document& d) {
                if (juce::isPositiveAndBelow (channel, (int) d.channels.size())) d.channels[(size_t) channel].portamentoSeconds = milliseconds / 1000.0;
            });
            self->setStatus ("Native sampler portamento: " + juce::String (milliseconds, 1) + " ms");
        }
    });
}

void PrismEditor::showInstrumentMenu (int channel, juce::Component& target)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;

    juce::PopupMenu menu;
    if (processor.isMidiEffect())
    {
        menu.addItem (3, "Internal instrument hosting is unavailable in PrismRoll MIDI FX", false);
        menu.addSeparator();
        menu.addItem (4, "Load the target instrument in Logic's Instrument slot", false);
        menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (&target));
        return;
    }

    constexpr int catalogBase = 100;
    const auto catalog = processor.getInstalledAUInstruments();
    if (catalog.empty())
    {
        menu.addItem (3, "No installed Audio Unit instruments were found", false);
    }
    else
    {
        menu.addSectionHeader ("Audio Unit Instruments");
        for (int i = 0; i < (int) catalog.size(); ++i)
        {
            const auto& description = catalog[(size_t) i];
            auto label = description.name.trim();
            if (label.isEmpty()) label = description.fileOrIdentifier;
            const auto vendor = description.manufacturerName.trim();
            if (vendor.isNotEmpty()) label << " - " << vendor;
            menu.addItem (catalogBase + i, label);
        }
    }

    juce::PopupMenu browse;
    browse.addItem (1, "Browse VST3...");
    browse.addItem (2, "Browse Audio Unit component...");
    menu.addSeparator();
    menu.addSubMenu ("Browse Instrument File", browse);

    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (&target), [safeThis, channel, catalog] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) { self->chooseFile (channel, true, defaultVst3BrowseFolder()); return; }
            if (result == 2) { self->chooseFile (channel, true, defaultAuBrowseFolder()); return; }
            if (result < catalogBase || result >= catalogBase + (int) catalog.size()) return;

            const auto& description = catalog[(size_t) (result - catalogBase)];
            self->setActiveChannel (channel);
            if (self->processor.loadPluginDescription (channel, description))
                self->setStatus (self->processor.getStatus());
            else
                self->setStatus ("Could not load instrument: " + description.name);
        }
    });
}

void PrismEditor::showSnapMenu()
{
    juce::PopupMenu menu;
    const double values[] = { 0.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625, 1.0 / 3.0, 1.0 / 6.0 };
    const char* names[] = { "Off (free)", "1 bar (4 beats)", "1/2 bar (2 beats)", "1 beat (quarter note)",
                            "1/2 beat (eighth note)", "1/4 beat (sixteenth note)", "1/8 beat (thirty-second note)",
                            "1/16 beat (sixty-fourth note)", "1/3 beat (eighth-note triplet)", "1/6 beat (sixteenth-note triplet)" };
    for (int i = 0; i < 10; ++i) menu.addItem (i + 1, names[i], true, std::abs (snapBeats - values[i]) < 0.0001);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (316).withWidth (92).withHeight (toolbarHeight)), [safeThis, values] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result > 0)
        {
            self->snapBeats = values[result - 1];
            self->setStatus (self->snapBeats <= 0.0 ? "Snap off: free placement and resize" : "Snap " + snapLabel (self->snapBeats));
        }
    });
}

void PrismEditor::showMainMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "File");
    menu.addItem (2, "Edit");
    menu.addItem (3, "Tools");
    menu.addItem (4, "View");
    menu.addItem (5, "Helpers");
    menu.addItem (6, "Select");
    menu.addItem (7, "Options");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->showFileMenu();
            else if (result == 2) self->showEditMenu();
            else if (result == 3) self->showToolsMenu();
            else if (result == 4) self->showViewMenu();
            else if (result == 5) self->showHelpersMenu();
            else if (result == 6) self->showSelectMenu();
            else if (result == 7) self->showOptionsMenu();
        }
    });
}

void PrismEditor::showFileMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Import MIDI file...");
    menu.addItem (2, "Export MIDI file...");
    menu.addSeparator();
    menu.addItem (3, "Save score...");
    menu.addItem (4, "Open score...");
    menu.addSeparator();
    menu.addItem (5, "Render audio stems to folder...");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->importMidi();
            else if (result == 2) self->exportMidi();
            else if (result == 3) self->saveScore();
            else if (result == 4) self->loadScore();
            else if (result == 5) self->renderStems();
        }
    });
}

void PrismEditor::showEditMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Undo"); menu.addItem (2, "Redo"); menu.addSeparator();
    menu.addItem (3, "Cut"); menu.addItem (4, "Copy"); menu.addItem (5, "Paste");
    menu.addItem (6, "Delete"); menu.addItem (7, "Duplicate"); menu.addSeparator();
    menu.addItem (8, "Select all");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            static constexpr Command commands[] = { undoEdit, redoEdit, cutNotes, copyNotes, pasteNotes, deleteNotes, duplicateNotes, selectAll };
            if (result >= 1 && result <= (int) std::size (commands)) self->perform (InvocationInfo (commands[result - 1]));
        }
    });
}

void PrismEditor::showViewMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Ghost notes", true, ghostNotesVisible);
    menu.addItem (2, "Note labels", true, noteLabelsVisible);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) { self->ghostNotesVisible = ! self->ghostNotesVisible; self->setStatus (self->ghostNotesVisible ? "Ghost notes shown" : "Ghost notes hidden"); }
            else if (result == 2) { self->noteLabelsVisible = ! self->noteLabelsVisible; self->setStatus (self->noteLabelsVisible ? "Note labels shown" : "Note labels hidden"); }
            self->roll->repaint();
        }
    });
}

void PrismEditor::showHelpersMenu()
{
    juce::PopupMenu menu, shortcutProfiles;
    menu.addItem (1, "Typing keyboard to piano", true, typingKeyboardToPiano);
    menu.addItem (2, "Reset keyboard mappings...");
    menu.addItem (4, "Configure shortcuts...");
    shortcutProfiles.addItem (5, "FL Studio", true, shortcutProfile == ShortcutProfile::flStudio);
    shortcutProfiles.addItem (6, "Logic", true, shortcutProfile == ShortcutProfile::logic);
    menu.addSubMenu ("Shortcut preset", shortcutProfiles);
    menu.addSeparator();
    menu.addItem (3, "No waveform helper loaded", false);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->perform (InvocationInfo (toggleTypingKeyboard));
            else if (result == 2) self->showResetKeyMappingsDialog();
            else if (result == 4) self->showKeyMappingDialog();
            else if (result == 5) self->setShortcutProfile (ShortcutProfile::flStudio);
            else if (result == 6) self->setShortcutProfile (ShortcutProfile::logic);
        }
    });
}

void PrismEditor::showSelectMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "All"); menu.addItem (2, "None"); menu.addItem (3, "Invert");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->perform (InvocationInfo (selectAll));
            else if (result == 2) self->perform (InvocationInfo (selectNone));
            else if (result == 3) self->perform (InvocationInfo (invertSelection));
        }
    });
}

void PrismEditor::showOptionsMenu()
{
    juce::PopupMenu menu, channels, countIn, shortcutProfiles;
    channels.addItem (100, "All channels", true, processor.getMidiInputChannel() == 0);
    for (int channel = 1; channel <= 16; ++channel)
        channels.addItem (100 + channel, "Channel " + juce::String (channel), true, processor.getMidiInputChannel() == channel);
    countIn.addItem (200, "COUNT 0 (Off)", true, processor.getRecordCountInBars() == 0);
    countIn.addItem (201, "COUNT 1 bar (4 beats)", true, processor.getRecordCountInBars() == 1);
    countIn.addItem (202, "COUNT 2 bars (8 beats)", true, processor.getRecordCountInBars() == 2);
    countIn.addItem (204, "COUNT 4 bars (16 beats)", true, processor.getRecordCountInBars() == 4);
    shortcutProfiles.addItem (300, "FL Studio", true, shortcutProfile == ShortcutProfile::flStudio);
    shortcutProfiles.addItem (301, "Logic", true, shortcutProfile == ShortcutProfile::logic);
    menu.addSubMenu ("MIDI input channel", channels);
    menu.addItem (1, "Input monitoring", true, processor.isInputMonitoring());
    menu.addSubMenu ("Record count-in", countIn);
    if (! processor.isMidiEffect()) menu.addItem (3, "Count-in click", true, recordCountInClickEnabled (processor));
    menu.addItem (5, "Count-in stays in step with Logic (recommended)", true, processor.getCountInFollowsHost());
    menu.addSeparator();
    menu.addItem (2, "Alt-drag copy (note body)", true, altDragCopies);
    menu.addSubMenu ("Shortcut preset", shortcutProfiles);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (0).withWidth (100).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result >= 100 && result <= 116)
            {
                const int input = result - 100;
                self->processor.setMidiInputChannel (input);
                self->setStatus (input == 0 ? "Recording input: all MIDI channels (new capture only)"
                                            : "Recording input: MIDI channel " + juce::String (input) + " (new capture only)");
            }
            else if (result == 1)
            {
                self->processor.setInputMonitoring (! self->processor.isInputMonitoring());
                self->setStatus (self->processor.isInputMonitoring() ? "Input monitoring on" : "Input monitoring off: live MIDI is still captured while recording");
            }
            else if (result >= 200 && result <= 204)
            {
                self->processor.setRecordCountInBars (result - 200);
                self->setStatus (result == 200 ? "Record count-in off"
                                               : "Record count-in: " + juce::String ((result - 200) * 4) + " beats");
            }
            else if (result == 5)
            {
                self->processor.setCountInFollowsHost (! self->processor.getCountInFollowsHost());
                self->setStatus (self->processor.getCountInFollowsHost()
                                     ? "Count-in stays in step with Logic: notes land where Logic's playlist is"
                                     : "FL-style count-in: the pattern waits at beat 1 (Logic keeps playing)");
            }
            else if (result == 3)
            {
                setRecordCountInClickEnabled (self->processor, ! recordCountInClickEnabled (self->processor));
                self->setStatus (recordCountInClickEnabled (self->processor) ? "Count-in click enabled" : "Count-in click disabled");
            }
            else if (result == 2)
            {
                self->altDragCopies = ! self->altDragCopies;
                if (auto* props = self->processor.preferences().getUserSettings())
                {
                    props->setValue (altDragCopySetting, self->altDragCopies);
                    props->saveIfNeeded();
                }
                self->setStatus (self->altDragCopies ? "Alt-drag copy enabled for note bodies" : "Alt-drag copy disabled");
            }
            else if (result == 300) self->setShortcutProfile (ShortcutProfile::flStudio);
            else if (result == 301) self->setShortcutProfile (ShortcutProfile::logic);
        }
    });
}

void PrismEditor::showToolsMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Pencil  (P)", true, tool == Tool::pencil);
    menu.addItem (2, "Paint  (B)", true, tool == Tool::paint);
    menu.addItem (3, "Slice  (C)", true, tool == Tool::slice);
    menu.addItem (4, "Delete  (D)", true, tool == Tool::deleteNotes);
    menu.addItem (5, "Select  (E)", true, tool == Tool::select);
    menu.addItem (6, "Mute  (T)", true, tool == Tool::mute);
    menu.addItem (7, "Audition  (Y)", true, tool == Tool::audition);
    menu.addItem (8, "Zoom  (Z)", true, tool == Tool::zoom);
    menu.addSeparator();
    menu.addItem (9, "Slide notes  (S)", true, tool == Tool::slide);
    menu.addItem (10, "Portamento notes  (O)", true, tool == Tool::portamento);
    menu.addSeparator();
    menu.addItem (24, "Arpeggiate...  (Alt-A)");
    menu.addItem (20, "Chopper...  (Alt-U)");
    menu.addItem (21, "Quick chop  (Cmd/Ctrl-U)");
    menu.addItem (25, "Legato  (Cmd/Ctrl-L)");
    menu.addSeparator();
    menu.addItem (22, "Quantise...");
    menu.addItem (23, "Strum...");
    menu.addSeparator();
    menu.addItem (26, "Stretch selection to half duration");
    menu.addItem (27, "Stretch selection to twice duration");
    menu.addSeparator();
    juce::PopupMenu unavailable;
    unavailable.addItem (1, "Articulate... (not implemented)", false);
    unavailable.addItem (2, "Flam... (not implemented)", false);
    unavailable.addItem (3, "Flip... (not implemented)", false);
    unavailable.addItem (4, "Randomize... (not implemented)", false);
    unavailable.addItem (5, "Riff machine / Claw machine (not implemented)", false);
    unavailable.addItem (6, "Scale levels / LFO (not implemented)", false);
    menu.addSubMenu ("Additional FL tools (not implemented)", unavailable);
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (702).withWidth (52).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            switch (result)
            {
                case 1: self->tool = Tool::pencil; break;
                case 2: self->tool = Tool::paint; break;
                case 3: self->tool = Tool::slice; break;
                case 4: self->tool = Tool::deleteNotes; break;
                case 5: self->tool = Tool::select; break;
                case 6: self->tool = Tool::mute; break;
                case 7: self->tool = Tool::audition; break;
                case 8: self->tool = Tool::zoom; break;
                case 9: self->tool = Tool::slide; break;
                case 10: self->tool = Tool::portamento; break;
                case 20: self->showTransformDialog (Transform::chop); return;
                case 21: self->runTransform (Transform::chop, self->snapBeats > 0.0 ? self->snapBeats : self->lastEditedLength); return;
                case 22: self->showTransformDialog (Transform::quantise); return;
                case 23: self->showTransformDialog (Transform::strum); return;
                case 24: self->showTransformDialog (Transform::arpeggiate); return;
                case 25: self->runTransform (Transform::legato, self->snapBeats); return;
                case 26: self->stretchSelection (0.5); return;
                case 27: self->stretchSelection (2.0); return;
                default: return;
            }
            self->setStatus ("Tool: " + toolName (self->tool));
            self->repaint();
        }
    });
}

void PrismEditor::showExportMenu()
{
    juce::PopupMenu menu;
    menu.addItem (1, "Export MIDI File...");
    menu.addItem (3, "Drag current-channel MIDI: use the DRAG MIDI toolbar handle", false);
    menu.addSeparator();
    menu.addItem (2, "Render Audio Stems to Folder...");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this).withTargetScreenArea (getScreenBounds().withTrimmedLeft (862).withWidth (55).withHeight (toolbarHeight)), [safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent())
        {
            if (result == 1) self->exportMidi();
            else if (result == 2) self->renderStems();
        }
    });
}

void PrismEditor::commitTempoEditor()
{
    if (processor.isFollowingHost()) { updateTempoEditor(); return; }
    const auto entered = tempoEditor.getText().getDoubleValue();
    if (entered < 20.0 || entered > 400.0)
    {
        setStatus ("BPM must be between 20 and 400");
        updateTempoEditor();
        return;
    }
    processor.setLocalTempo (entered);
    setStatus ("Local BPM " + juce::String (entered, 2));
    updateTempoEditor();
}

void PrismEditor::updateTempoEditor()
{
    const auto local = ! processor.isFollowingHost();
    tempoEditor.setEnabled (true);
    tempoEditor.setReadOnly (! local);
    tempoEditor.setTooltip (local ? "Local BPM: type a value from 20 to 400, then press Return"
                                  : "Host BPM is shown read-only while Host mode is enabled");
    if (! tempoEditor.hasKeyboardFocus (true))
    {
        const auto bpm = local ? processor.getLocalTempo() : processor.getActualTempo();
        const auto text = juce::String (bpm, bpm == std::round (bpm) ? 0 : 2);
        if (tempoEditor.getText() != text) tempoEditor.setText (text, juce::dontSendNotification);
    }
}

double PrismEditor::beatsPerBar() const
{
    return processorBeatsPerBar (processor);
}

double PrismEditor::visibleRollBeats() const
{
    if (roll == nullptr || zoomX <= 0.0f) return 0.0;
    return (double) std::max (1, roll->getWidth() - keyboardWidth) / zoomX;
}

double PrismEditor::scrollableEndBeat() const
{
    double end = std::max (beatsPerBar() * 4.0, visibleRollBeats());
    if (const auto* pattern = activePattern (document)) end = std::max (end, pattern->length);
    if (const auto* sequence = activeSequence())
        for (const auto& note : sequence->notes) end = std::max (end, note.start + note.length);
    if (processorEffectiveLoopEnabled (processor)) end = std::max (end, processorEffectiveLoopEnd (processor));
    // Leave one viewport beyond authored material so panning remains a useful
    // view operation rather than changing the document/pattern length.
    return std::max (end + visibleRollBeats(), visibleRollBeats() * 2.0);
}

void PrismEditor::setViewBeat (double requestedBeat)
{
    const auto visible = visibleRollBeats();
    const auto maximum = std::max (0.0, scrollableEndBeat() - visible);
    viewBeat = juce::jlimit (0.0, maximum, requestedBeat);
    updateHorizontalScrollBar();
    if (roll != nullptr) roll->repaint();
}

void PrismEditor::updateHorizontalScrollBar()
{
    const auto visible = visibleRollBeats();
    if (visible <= 0.0) return;
    const auto total = std::max (visible, scrollableEndBeat());
    horizontalScrollBar.setSingleStepSize (std::max (0.125, snapBeats > 0.0 ? snapBeats : 0.25));
    horizontalScrollBar.setRangeLimits (0.0, total, juce::dontSendNotification);
    horizontalScrollBar.setCurrentRange (juce::jlimit (0.0, std::max (0.0, total - visible), viewBeat), visible,
                                         juce::dontSendNotification);
}

void PrismEditor::scrollBarMoved (juce::ScrollBar* bar, double newRangeStart)
{
    if (bar != &horizontalScrollBar) return;
    const auto maximum = std::max (0.0, scrollableEndBeat() - visibleRollBeats());
    viewBeat = juce::jlimit (0.0, maximum, newRangeStart);
    if (roll != nullptr) roll->repaint();
}

int PrismEditor::rackStepCount() const noexcept
{
    return juce::jlimit (1, 8, rackBars) * 16;
}

double PrismEditor::rackStepBeats() const
{
    return beatsPerBar() / 16.0;
}

void PrismEditor::setRackBars (int bars)
{
    static constexpr int choices[] = { 1, 2, 4, 8 };
    int closest = choices[0];
    for (const auto candidate : choices)
        if (std::abs (candidate - bars) < std::abs (closest - bars)) closest = candidate;
    rackBars = closest;
    rackStepPage = juce::jlimit (0, rackBars - 1, rackStepPage);

    const auto minimumLength = (double) rackBars * beatsPerBar();
    bool needsExtension = false;
    if (const auto* pattern = activePattern (document)) needsExtension = pattern->length + 0.0001 < minimumLength;
    if (needsExtension)
        mutate ([minimumLength] (Document& doc)
        {
            if (auto* pattern = activePattern (doc)) pattern->length = std::max (pattern->length, minimumLength);
        });
    setStatus ("Rack display: " + juce::String (rackBars) + " bar" + (rackBars == 1 ? "" : "s")
               + (needsExtension ? " (pattern extended; notes preserved)" : " (display only; notes preserved)"));
    if (rack != nullptr) rack->repaint();
}

void PrismEditor::setRackStepPage (int page)
{
    rackStepPage = juce::jlimit (0, std::max (0, rackBars - 1), page);
    if (rack != nullptr) rack->repaint();
}

void PrismEditor::fillRackSteps (int channel, int stepInterval)
{
    if (! juce::isPositiveAndBelow (channel, (int) document.channels.size())) return;
    stepInterval = std::max (1, stepInterval);
    const auto stepBeats = rackStepBeats();
    const auto count = rackStepCount();
    const auto requiredLength = (double) rackBars * beatsPerBar();
    int added = 0;
    mutate ([channel, stepInterval, stepBeats, count, requiredLength, &added] (Document& doc)
    {
        if (auto* pattern = activePattern (doc)) pattern->length = std::max (pattern->length, requiredLength);
        if (auto* s = sequenceForChannel (doc, channel))
            for (int step = 0; step < count; step += stepInterval)
            {
                const auto beat = (double) step * stepBeats;
                const bool exists = std::any_of (s->notes.begin(), s->notes.end(), [beat] (const Note& n) { return std::abs (n.start - beat) < 0.02; });
                if (exists) continue;
                Note note;
                note.id = doc.nextId++;
                note.start = beat;
                note.length = std::max (1.0 / ticksPerQuarter, stepBeats * 0.92);
                note.pitch = doc.channels[(size_t) channel].sample ? doc.channels[(size_t) channel].sample->rootKey : 60;
                note.velocity = 0.8f;
                s->notes.push_back (note);
                ++added;
            }
    });
    setStatus ("Filled " + juce::String (added) + " hit" + (added == 1 ? "" : "s") + " on channel "
               + juce::String (channel + 1) + " across " + juce::String (rackBars) + " rack bar" + (rackBars == 1 ? "" : "s"));
    if (rack != nullptr) rack->repaint();
}

void PrismEditor::refitHorizontalZoom()
{
    if (roll == nullptr) return;
    const auto gridWidth = std::max (1, roll->getWidth() - keyboardWidth);
    zoomX = std::max (4.0f, (float) gridWidth / (float) (horizontalZoomBars * beatsPerBar()));
    setViewBeat (viewBeat);
    updateHorizontalScrollBar();
    roll->repaint();
}

void PrismEditor::setHorizontalZoomBars (int requestedBars)
{
    static constexpr int presets[] = { 1, 2, 4, 8, 16 };
    int closest = presets[0];
    for (const auto candidate : presets)
        if (std::abs (candidate - requestedBars) < std::abs (closest - requestedBars)) closest = candidate;
    horizontalZoomBars = closest;
    horizontalZoomIsFit = true;
    refitHorizontalZoom();
    setStatus ("Horizontal zoom: " + juce::String (horizontalZoomBars) + " bar" + (horizontalZoomBars == 1 ? "" : "s") + " to fill grid");
}

void PrismEditor::showLoopMenu (juce::Component& target)
{
    juce::PopupMenu menu;
    const auto mode = processorLoopMode (processor);
    menu.addSectionHeader ("Playback loop (does not change pattern length)");
    menu.addItem (1, "Follow DAW cycle", true, mode == 0);
    menu.addItem (2, "Whole pattern", true, mode == 1);
    menu.addSeparator();
    menu.addItem (3, "2 bars from bar 1", true, mode == 2 && std::abs ((processorLoopEnd (processor) - processorLoopStart (processor)) - beatsPerBar() * 2.0) < 0.001);
    menu.addItem (4, "4 bars from bar 1", true, mode == 2 && std::abs ((processorLoopEnd (processor) - processorLoopStart (processor)) - beatsPerBar() * 4.0) < 0.001);
    menu.addItem (5, "Loop selected notes", ! selected.empty());
    menu.addItem (6, "Custom range / bar settings...");
    menu.addSeparator();
    menu.addItem (7, "DAW cycle locators are read-only here", false);

    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (&target), [safeThis] (int result)
    {
        auto* self = safeThis.getComponent();
        if (self == nullptr || result == 0) return;
        const auto bar = self->beatsPerBar();
        if (result == 1)
        {
            setProcessorLoopMode (self->processor, 0);
            self->setStatus ("Loop follows DAW cycle when available; otherwise the whole pattern plays");
        }
        else if (result == 2)
        {
            setProcessorLoopMode (self->processor, 1);
            self->setStatus ("Loop set to the whole pattern (authored notes unchanged)");
        }
        else if (result == 3 || result == 4)
        {
            setProcessorLoopRange (self->processor, 0.0, bar * (result == 3 ? 2.0 : 4.0));
            setProcessorLoopMode (self->processor, 2);
            self->setStatus ("Custom playback loop: " + juce::String (result == 3 ? 2 : 4) + " bars from bar 1");
        }
        else if (result == 5)
        {
            self->setLoopToSelectedNotes();
        }
        else if (result == 6)
            self->showLoopRangeDialog();
        self->updateHorizontalScrollBar();
        if (self->roll != nullptr) self->roll->repaint();
        self->repaint();
    });
}

bool PrismEditor::setLoopToSelectedNotes()
{
    const auto* sequence = activeSequence();
    if (sequence == nullptr) return false;
    bool found = false;
    double first = 0.0, last = 0.0;
    for (const auto& note : sequence->notes)
        if (selected.contains (note.id))
        {
            if (! found) { first = note.start; last = note.start + note.length; found = true; }
            else { first = std::min (first, note.start); last = std::max (last, note.start + note.length); }
        }
    if (! found) { setStatus ("Select notes before choosing Loop selected notes"); return false; }
    // A tiny selection is still a valid immediate playback loop. Use a tick
    // guard only to satisfy the processor's non-zero-range contract.
    setProcessorLoopRange (processor, std::max (0.0, first), std::max (first + 1.0 / ticksPerQuarter, last));
    setProcessorLoopMode (processor, 2);
    setStatus ("Custom loop set to selected-note span (document length unchanged)");
    updateHorizontalScrollBar();
    if (roll != nullptr) roll->repaint();
    repaint();
    return true;
}

void PrismEditor::showLoopRangeDialog()
{
    const auto currentStart = processorLoopMode (processor) == 2 ? processorLoopStart (processor) : 0.0;
    const auto currentEnd = processorLoopMode (processor) == 2 ? processorLoopEnd (processor) : beatsPerBar() * 2.0;
    auto values = std::make_shared<DialogValues>();
    values->amount = juce::String (std::max (0.0, currentStart), 3);
    values->second = juce::String (std::max (currentStart + 1.0 / ticksPerQuarter, currentEnd), 3);
    auto alert = std::make_unique<CapturingAlert> ("Custom playback loop", values);
    alert->setMessage ("Start and end are beats from pattern start. This loops playback immediately; it never trims notes or edits DAW cycle locators.");
    alert->addTextEditor ("amount", values->amount, "Start beat (0 or greater)");
    alert->addTextEditor ("second", values->second, "End beat (greater than start)");
    alert->addButton ("Apply custom loop", 1, juce::KeyPress (juce::KeyPress::returnKey));
    alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (alert), [safeThis, values] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1)
        {
            const auto start = values->amount.getDoubleValue();
            const auto end = values->second.getDoubleValue();
            if (! std::isfinite (start) || ! std::isfinite (end) || start < 0.0 || end <= start)
            {
                self->setStatus ("Loop end must be greater than a non-negative start beat");
                return;
            }
            setProcessorLoopRange (self->processor, start, end);
            setProcessorLoopMode (self->processor, 2);
            self->setStatus ("Custom playback loop set; DAW cycle locators were not changed");
            self->updateHorizontalScrollBar();
            self->roll->repaint();
        }
    });
}

void PrismEditor::showEmbeddedDialog (std::unique_ptr<juce::AlertWindow> dialog, std::function<void (int)> finished)
{
    // Only one in-editor modal is meaningful.  Unlike an OS/desktop alert, this
    // child is painted above the plug-in UI and cannot end up behind an AU host.
    if (activeDialog != nullptr) return;
    activeDialog = std::move (dialog);
    dialogFinished = std::move (finished);
    addAndMakeVisible (*activeDialog);
    activeDialog->setAlwaysOnTop (true);

    const auto available = getLocalBounds().reduced (24);
    const auto natural = activeDialog->getBounds();
    const auto maxWidth = std::max (1, available.getWidth());
    const auto maxHeight = std::max (1, available.getHeight());
    const auto width = juce::jlimit (std::min (280, maxWidth), maxWidth, natural.getWidth());
    const auto height = juce::jlimit (std::min (150, maxHeight), maxHeight, natural.getHeight());
    const auto fitted = available.withSizeKeepingCentre (width, height);
    if (activeDialog->getBounds() != fitted)
        activeDialog->setBounds (fitted);
    auto* shown = activeDialog.get();
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    juce::Component::SafePointer<juce::AlertWindow> safeDialog (shown);
    shown->enterModalState (true, juce::ModalCallbackFunction::create ([safeThis, safeDialog] (int result)
    {
        // A manual cancel or editor teardown can destroy this dialog before its
        // queued callback runs. Never let that old callback dismiss a new one.
        if (auto* self = safeThis.getComponent(); self != nullptr && safeDialog != nullptr
            && self->activeDialog.get() == safeDialog.getComponent())
            self->finishEmbeddedDialog (result);
    }), false);
}

void PrismEditor::finishEmbeddedDialog (int result)
{
    if (activeDialog == nullptr) return;
    if (auto* captured = dynamic_cast<CapturingAlert*> (activeDialog.get())) captured->capture();

    // The child remains owned by the editor; remove it before invoking user work.
    // This avoids JUCE's delete-on-dismiss path and makes editor destruction safe.
    auto callback = std::move (dialogFinished);
    removeChildComponent (activeDialog.get());
    activeDialog.reset();
    if (callback) callback (result);
    repaint();
}

void PrismEditor::showTransformDialog (Transform transform)
{
    if (activeSequence() == nullptr || activeSequence()->notes.empty()) { setStatus ("No notes to " + transformName (transform).toLowerCase()); return; }
    if (activeDialog != nullptr) return;
    if (transform == Transform::chop || transform == Transform::quantise)
    {
        document = processor.getDocument(); lastRevision = document.revision;
        transformPreviewOriginal = document; transformPreviewSelection = selected;
        transformPreviewRow = activeChannel(); transformPreviewActive = true;
        auto controls = std::make_shared<MusicalGridControls> (transform == Transform::quantise, snapBeats);
        auto alert = std::make_unique<juce::AlertWindow> (transformName (transform), "Live note preview. Apply commits; Cancel keeps the original notes.", juce::MessageBoxIconType::NoIcon);
        alert->addCustomComponent (controls.get());
        alert->addButton ("Apply", 1, juce::KeyPress (juce::KeyPress::returnKey));
        alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
        juce::Component::SafePointer<PrismEditor> safeThis (this);
        std::weak_ptr<MusicalGridControls> weakControls = controls;
        controls->onChanged = [safeThis, weakControls, transform] {
            if (auto* self = safeThis.getComponent()) if (auto current = weakControls.lock())
                self->updateTransformPreview(transform, current->gridBeats(), transform == Transform::quantise ? current->strengthNormalised() : 0.0f);
        };
        showEmbeddedDialog (std::move (alert), [safeThis, controls, transform] (int result)
        {
            controls->onChanged = {};
            if (auto* self = safeThis.getComponent()) {
                auto latest = self->processor.getDocument();
                const bool unchanged = latest.revision == self->transformPreviewOriginal.revision && self->activeChannel() == self->transformPreviewRow;
                self->transformPreviewActive = false;
                self->document = std::move(latest); self->lastRevision = self->document.revision;
                self->selected = self->transformPreviewSelection;
                if (result == 1 && unchanged)
                    self->runTransform(transform, controls->gridBeats(), transform == Transform::quantise ? controls->strengthNormalised() : 0.0f);
                else self->setStatus(result == 1 ? "Pattern changed while previewing; reopen the tool to avoid overwriting your take." : "Preview cancelled - original notes retained");
                self->roll->repaint(); self->repaint();
            }
        });
        updateTransformPreview(transform, controls->gridBeats(), transform == Transform::quantise ? controls->strengthNormalised() : 0.0f);
        if (activeDialog) activeDialog->setTopLeftPosition(std::max(24, getWidth() - activeDialog->getWidth() - 24), std::max(toolbarHeight + 24, roll->getY() + 26));
        return;
    }

    auto values = std::make_shared<DialogValues>();
    auto alert = std::make_unique<CapturingAlert> (transformName (transform), values);
    if (transform != Transform::legato)
        alert->addTextEditor ("amount", juce::String (snapBeats, 3), transform == Transform::strum ? "Spacing (beats)" : "Grid (beats)");
    if (transform == Transform::quantise)
        alert->addTextEditor ("second", "1.0", "Strength 0..1");
    if (transform == Transform::strum)
        alert->addTextEditor ("second", "0.0", "Velocity slope -1..1");
    alert->addButton ("Apply", 1, juce::KeyPress (juce::KeyPress::returnKey));
    alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (alert), [safeThis, values, transform] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1)
        {
            const auto amount = values->amount.isEmpty() ? self->snapBeats : values->amount.getDoubleValue();
            self->runTransform (transform, std::max (0.01, amount), values->second.getFloatValue());
        }
    });
}

void PrismEditor::updateTransformPreview (Transform transform, double amount, float secondary)
{
    if (!transformPreviewActive) return;
    document = transformPreviewOriginal;
    std::vector<Id> ids(transformPreviewSelection.begin(), transformPreviewSelection.end());
    if (auto* seq = sequenceForChannel(document, transformPreviewRow)) {
        if (ids.empty()) for (const auto& n : seq->notes) ids.push_back(n.id);
        if (transform == Transform::chop) quickChop(seq->notes, ids, amount, document.nextId);
        else if (transform == Transform::quantise) quantize(seq->notes, ids, amount, juce::jlimit(0.0f, 1.0f, secondary));
        selected = transformPreviewSelection;
        for (const auto& n : seq->notes) if (transformPreviewSelection.empty() || n.id >= transformPreviewOriginal.nextId) selected.insert(n.id);
    }
    roll->repaint(); repaint();
}

void PrismEditor::runTransform (Transform transform, double amount, float secondary)
{
    std::vector<Id> ids (selected.begin(), selected.end());
    if (ids.empty()) if (const auto* seq = activeSequence()) for (const auto& note : seq->notes) ids.push_back (note.id);
    mutate ([this, transform, amount, secondary, ids] (Document& doc)
    {
        if (auto* s = activeSequence (doc))
        {
            const std::span<const Id> pick (ids.data(), ids.size());
            switch (transform)
            {
                case Transform::chop:       quickChop (s->notes, pick, amount, doc.nextId); break;
                case Transform::quantise:   quantize (s->notes, pick, amount, juce::jlimit (0.0f, 1.0f, secondary)); break;
                case Transform::strum:      strum (s->notes, pick, amount, juce::jlimit (-1.0f, 1.0f, secondary)); break;
                case Transform::arpeggiate: arpeggiate (s->notes, pick, amount, doc.nextId); break;
                case Transform::legato:     quickLegato (s->notes, pick); break;
            }
        }
    });
    setStatus (transformName (transform) + " applied");
}

void PrismEditor::showNoteProperties (Id id)
{
    if (auto* s = activeSequence())
    {
        auto it = std::find_if (s->notes.begin(), s->notes.end(), [id] (const Note& n) { return n.id == id; });
        if (it == s->notes.end()) return;
        const auto note = *it;
        auto values = std::make_shared<DialogValues>();
        auto alert = std::make_unique<CapturingAlert> ("Note properties", values);
        alert->addTextEditor ("velocity", juce::String (note.velocity, 3), "Velocity 0..1");
        alert->addTextEditor ("pan", juce::String (note.pan, 3), "Pan -1..1");
        juce::StringArray groups;
        for (int group = 1; group <= 16; ++group) groups.add ("MIDI channel " + juce::String (group) + " / color " + juce::String (group));
        alert->addComboBox ("colour", groups, "MIDI channel / color");
        alert->getComboBoxComponent ("colour")->setSelectedId (note.color + 1);
        alert->addComboBox ("slide", { "Slide off", "Slide on" }, "Slide");
        alert->getComboBoxComponent ("slide")->setSelectedId (note.slide ? 2 : 1);
        alert->addComboBox ("portamento", { "Portamento off", "Portamento on" }, "Portamento");
        alert->getComboBoxComponent ("portamento")->setSelectedId (note.portamento ? 2 : 1);
        alert->addButton ("Apply", 1, juce::KeyPress (juce::KeyPress::returnKey));
        alert->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
        juce::Component::SafePointer<PrismEditor> safeThis (this);
        showEmbeddedDialog (std::move (alert), [safeThis, values, id] (int result)
        {
            if (auto* self = safeThis.getComponent(); self != nullptr && result == 1)
            {
                self->mutate ([self, values, id] (Document& doc)
                {
                    if (auto* seq = self->activeSequence (doc))
                        if (auto it = std::find_if (seq->notes.begin(), seq->notes.end(), [id] (const Note& n) { return n.id == id; }); it != seq->notes.end())
                        {
                            it->velocity = juce::jlimit (0.01f, 1.0f, values->velocity.getFloatValue());
                            it->pan = juce::jlimit (-1.0f, 1.0f, values->pan.getFloatValue());
                            it->color = juce::jlimit (0, 15, values->colour - 1);
                            it->slide = values->slide == 2;
                            it->portamento = values->portamento == 2;
                        }
                });
                self->setStatus ("Note properties updated");
            }
        });
    }
}

void PrismEditor::chooseFile (int channel, bool plugin, const juce::File& initialDirectory)
{
    const auto title = plugin ? "Load Instrument" : "Load Sample";
    const auto initialFolder = plugin
        ? (lastInstrumentFolder.isDirectory() ? lastInstrumentFolder : initialDirectory)
        : (lastSampleDirectory.isDirectory() ? lastSampleDirectory : defaultSampleBrowseFolder());
    chooser = std::make_unique<juce::FileChooser> (title, initialFolder,
                                                    plugin ? "*.vst3;*.component" : "*.wav;*.aif;*.aiff;*.mp3;*.flac;*.ogg");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::openMode | juce::FileBrowserComponent::canSelectFiles,
                          [safeThis, channel, plugin] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            const auto file = picker.getResult();
            if (file == juce::File {}) return;
            if (plugin)
            {
                const auto parent = file.getParentDirectory();
                if (parent.isDirectory()) self->lastInstrumentFolder = parent;
                self->processor.loadPlugin (channel, file);
            }
            else
            {
                self->processor.loadSample (channel, file);
                const auto parent = file.getParentDirectory();
                // loadSample has no result value; a chosen existing file is the completed
                // load request. Cancellations and non-files never replace the remembered folder.
                if (file.existsAsFile() && parent.isDirectory())
                {
                    self->lastSampleDirectory = parent;
                    if (auto* props = self->processor.preferences().getUserSettings())
                    {
                        props->setValue (lastSampleDirectorySetting, parent.getFullPathName());
                        props->saveIfNeeded();
                    }
                }
            }
            self->setStatus (self->processor.getStatus());
        }
    });
}

void PrismEditor::exportMidi()
{
    chooser = std::make_unique<juce::FileChooser> ("Export MIDI", juce::File {}, "*.mid");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::saveMode | juce::FileBrowserComponent::canSelectFiles | juce::FileBrowserComponent::warnAboutOverwriting,
                          [safeThis] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            auto f = picker.getResult();
            if (f == juce::File
 {}) return;
            if (f.getFileExtension().isEmpty()) f = f.withFileExtension (".mid");
            self->processor.exportMidi (f, true);
            self->setStatus (self->processor.getStatus());
        }
    });
}

void PrismEditor::importMidi()
{
    chooser = std::make_unique<juce::FileChooser> ("Import MIDI", juce::File {}, "*.mid;*.midi");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::openMode | juce::FileBrowserComponent::canSelectFiles,
                          [safeThis] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            const auto file = picker.getResult();
            if (file != juce::File {})
            {
                self->processor.importMidi (file, self->activeChannel());
                self->document = self->processor.getDocument();
                self->lastRevision = self->document.revision;
                self->setStatus (self->processor.getStatus());
            }
        }
    });
}

void PrismEditor::saveScore()
{
    chooser = std::make_unique<juce::FileChooser> ("Save score", juce::File {}, "*.prismscore");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::saveMode | juce::FileBrowserComponent::canSelectFiles | juce::FileBrowserComponent::warnAboutOverwriting,
                          [safeThis] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            auto file = picker.getResult();
            if (file == juce::File {}) return;
            if (file.getFileExtension().isEmpty()) file = file.withFileExtension (".prismscore");
            self->processor.saveScore (file, self->activeChannel());
            self->setStatus (self->processor.getStatus());
        }
    });
}

void PrismEditor::loadScore()
{
    chooser = std::make_unique<juce::FileChooser> ("Open score", juce::File {}, "*.prismscore");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::openMode | juce::FileBrowserComponent::canSelectFiles,
                          [safeThis] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            const auto file = picker.getResult();
            if (file != juce::File {})
            {
                self->processor.loadScore (file, self->activeChannel());
                self->document = self->processor.getDocument();
                self->lastRevision = self->document.revision;
                self->setStatus (self->processor.getStatus());
            }
        }
    });
}

void PrismEditor::renderStems()
{
    chooser = std::make_unique<juce::FileChooser> ("Choose stems folder", juce::File {}, "*");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    chooser->launchAsync (juce::FileBrowserComponent::openMode | juce::FileBrowserComponent::canSelectDirectories,
                          [safeThis] (const juce::FileChooser& picker)
    {
        if (auto* self = safeThis.getComponent())
        {
            const auto folder = picker.getResult();
            if (folder == juce::File {}) return;
            self->processor.renderStems (folder);
            self->setStatus (self->processor.getStatus());
        }
    });
}

void PrismEditor::stretchSelection (double factor)
{
    if (factor <= 0.0 || selected.empty())
    {
        setStatus ("Select notes before stretching");
        return;
    }
    const auto* source = activeSequence();
    if (source == nullptr) return;

    std::vector<Note> originals;
    for (const auto& note : source->notes)
        if (selected.contains (note.id)) originals.push_back (note);
    if (originals.empty())
    {
        setStatus ("Select notes before stretching");
        return;
    }

    double minStart = originals.front().start;
    double maxEnd = originals.front().start + originals.front().length;
    for (const auto& note : originals)
    {
        minStart = std::min (minStart, note.start);
        maxEnd = std::max (maxEnd, note.start + note.length);
    }
    const auto span = maxEnd - minStart;
    if (span <= 0.0) return;

    const auto ids = selected;
    const auto oneTick = 1.0 / ticksPerQuarter;
    const auto newMaxEnd = minStart + span * factor;
    mutate ([this, ids, originals, minStart, factor, newMaxEnd, oneTick] (Document& doc)
    {
        // Pattern extension occurs first so the document normalizer cannot clip the
        // newly stretched right edge.
        if (auto* pattern = activePattern (doc))
            pattern->length = std::max (pattern->length, std::ceil (newMaxEnd / 4.0) * 4.0);
        if (auto* target = activeSequence (doc))
            for (const auto& original : originals)
                if (ids.contains (original.id))
                    if (auto it = std::find_if (target->notes.begin(), target->notes.end(), [id = original.id] (const Note& n) { return n.id == id; }); it != target->notes.end())
                    {
                        it->start = std::max (0.0, minStart + (original.start - minStart) * factor);
                        it->length = std::max (oneTick, original.length * factor);
                    }
    });
    setStatus ("Stretched " + juce::String ((int) originals.size()) + " selected note" + (originals.size() == 1 ? "" : "s")
               + (factor < 1.0 ? " to half duration" : " to twice duration"));
    roll->repaint();
}

void PrismEditor::transposeOrShiftNotes (int semitones, double beatDelta)
{
    // Octave controls are immediate edits, not transform previews. A modal child
    // owns focus and may be previewing a document, so it must remain undisturbed.
    if (activeDialog != nullptr || transformPreviewActive) return;
    const bool editorHadKeyboardFocus = hasKeyboardFocus (true) && ! textEditorHasFocus();

    const auto* source = activeSequence();
    if (source == nullptr || source->notes.empty())
    {
        setStatus ("No notes to edit");
        return;
    }

    // An empty selection intentionally means the active channel's whole score.
    // A non-empty selection with stale IDs has no target; do not unexpectedly
    // change every note in that situation.
    std::vector<Note> targets;
    targets.reserve (source->notes.size());
    for (const auto& note : source->notes)
        if (selected.empty() || selected.contains (note.id)) targets.push_back (note);
    if (targets.empty())
    {
        setStatus ("No selected notes to edit");
        return;
    }

    int lowPitch = targets.front().pitch;
    int highPitch = targets.front().pitch;
    double earliestStart = targets.front().start;
    double latestEnd = targets.front().start + targets.front().length;
    std::vector<Id> ids;
    ids.reserve (targets.size());
    for (const auto& note : targets)
    {
        ids.push_back (note.id);
        lowPitch = std::min (lowPitch, note.pitch);
        highPitch = std::max (highPitch, note.pitch);
        earliestStart = std::min (earliestStart, note.start);
        latestEnd = std::max (latestEnd, note.start + note.length);
    }

    // Clamp the requested *group* interval once. Clamping notes individually
    // would collapse chord intervals at MIDI 0/127 or beat zero.
    const int appliedSemitones = juce::jlimit (-lowPitch, 127 - highPitch, semitones);
    const double appliedBeatDelta = std::max (-earliestStart, beatDelta);
    if (appliedSemitones == 0 && std::abs (appliedBeatDelta) < 0.0000001)
    {
        setStatus ("Notes are already at the edit boundary");
        return;
    }

    const auto shiftedEnd = latestEnd + appliedBeatDelta;
    mutate ([this, ids, appliedSemitones, appliedBeatDelta, shiftedEnd] (Document& doc)
    {
        // Rightward moves remain an authored time shift, rather than wrapping at
        // the current pattern edge during Document::normalize().
        if (appliedBeatDelta > 0.0)
            if (auto* pattern = activePattern (doc))
                pattern->length = std::max (pattern->length, std::ceil (shiftedEnd / 4.0) * 4.0);

        if (auto* target = activeSequence (doc))
            for (const auto id : ids)
                if (auto it = std::find_if (target->notes.begin(), target->notes.end(), [id] (const Note& note) { return note.id == id; }); it != target->notes.end())
                {
                    it->pitch += appliedSemitones;
                    it->start += appliedBeatDelta;
                }
    });

    const auto count = juce::String ((int) targets.size()) + " note" + (targets.size() == 1 ? "" : "s");
    if (appliedSemitones != 0 && std::abs (appliedBeatDelta) > 0.0000001)
        setStatus ("Transposed and shifted " + count);
    else if (appliedSemitones != 0)
        setStatus ("Transposed " + count + " by " + juce::String (appliedSemitones) + " semitone" + (std::abs (appliedSemitones) == 1 ? "" : "s"));
    else
        setStatus ("Shifted " + count + " by " + juce::String (appliedBeatDelta, 3) + " beats");
    roll->repaint();
    retainPianoRollKeyboardFocusAfterTranspose (editorHadKeyboardFocus);
}

void PrismEditor::addDefaultMappings()
{
    auto* mappings = commandManager.getKeyMappings();
    mappings->resetToDefaultMappings();
    auto add = [mappings] (Command command, const juce::KeyPress& key) { mappings->addKeyPress (command, key); };
    auto modified = [] (juce::juce_wchar character, juce::ModifierKeys modifiers)
    {
        return juce::KeyPress ((int) character, modifiers, character);
    };
    auto commandAlias = [&] (Command command, juce::juce_wchar character, bool shift = false, bool alt = false)
    {
        int flags = juce::ModifierKeys::commandModifier;
        if (shift) flags |= juce::ModifierKeys::shiftModifier;
        if (alt) flags |= juce::ModifierKeys::altModifier;
        add (command, modified (character, juce::ModifierKeys (flags)));
        flags = juce::ModifierKeys::ctrlModifier;
        if (shift) flags |= juce::ModifierKeys::shiftModifier;
        if (alt) flags |= juce::ModifierKeys::altModifier;
        add (command, modified (character, juce::ModifierKeys (flags)));
    };
    auto arrow = [&] (Command command, int keyCode, int flags)
    {
        add (command, juce::KeyPress (keyCode, juce::ModifierKeys (flags), 0));
    };

    if (shortcutProfile == ShortcutProfile::flStudio)
    {
        add (toolPencil, juce::KeyPress ('p'));
        add (toolPaint, juce::KeyPress ('b'));
        add (toolSlice, juce::KeyPress ('c'));
        add (toolDelete, juce::KeyPress ('d'));
        add (toolSelect, juce::KeyPress ('e'));
        add (toolMute, juce::KeyPress ('t'));
        add (toolAudition, juce::KeyPress ('y'));
        add (toolZoom, juce::KeyPress ('z'));
        add (toolSlide, juce::KeyPress ('s'));
        add (toolPortamento, juce::KeyPress ('o'));
        add (transformArpeggiate, modified ('a', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
        add (transformChop, modified ('u', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
        add (transformQuantise, modified ('q', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
        add (transformStrum, modified ('s', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
        add (randomiseUnavailable, modified ('r', juce::ModifierKeys (juce::ModifierKeys::altModifier)));

        // Verified FL piano-roll defaults. Deliberately do not take Ctrl-left/right:
        // FL reserves those for time selection rather than moving notes.
        arrow (transposeSemitoneUp, juce::KeyPress::upKey, juce::ModifierKeys::shiftModifier);
        arrow (transposeSemitoneDown, juce::KeyPress::downKey, juce::ModifierKeys::shiftModifier);
        for (const auto modifier : { juce::ModifierKeys::ctrlModifier, juce::ModifierKeys::commandModifier })
        {
            arrow (transposeOctaveUp, juce::KeyPress::upKey, modifier);
            arrow (transposeOctaveDown, juce::KeyPress::downKey, modifier);
        }
        // Option-Shift is a local alternative for hosts where Cmd/Ctrl-arrow is
        // intercepted by the operating system or the host. Keep the familiar
        // Cmd/Ctrl aliases above intact.
        arrow (transposeOctaveUp, juce::KeyPress::upKey, juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
        arrow (transposeOctaveDown, juce::KeyPress::downKey, juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
    }
    else
    {
        // This is intentionally a small Logic-style preset, not a reproduction of
        // Logic's global key-command system. Option is Alt in JUCE's modifier API.
        arrow (transposeSemitoneUp, juce::KeyPress::upKey, juce::ModifierKeys::altModifier);
        arrow (transposeSemitoneDown, juce::KeyPress::downKey, juce::ModifierKeys::altModifier);
        arrow (transposeOctaveUp, juce::KeyPress::upKey, juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
        arrow (transposeOctaveDown, juce::KeyPress::downKey, juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier);
    }

    arrow (shiftNotesLeft, juce::KeyPress::leftKey, juce::ModifierKeys::shiftModifier);
    arrow (shiftNotesRight, juce::KeyPress::rightKey, juce::ModifierKeys::shiftModifier);
    add (deleteNotes, juce::KeyPress (juce::KeyPress::deleteKey));
    add (deleteNotes, juce::KeyPress (juce::KeyPress::backspaceKey));
    commandAlias (selectNone, 'd');
    add (invertSelection, modified ('i', juce::ModifierKeys (juce::ModifierKeys::shiftModifier)));
    commandAlias (toggleTypingKeyboard, 't');
    add (toggleGhostNotes, modified ('v', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
    commandAlias (selectAll, 'a');
    commandAlias (copyNotes, 'c');
    commandAlias (cutNotes, 'x');
    commandAlias (pasteNotes, 'v');
    commandAlias (undoEdit, 'z');
    commandAlias (redoEdit, 'z', true);
    commandAlias (duplicateNotes, 'b');
    commandAlias (zoomIn, '+');
    commandAlias (zoomOut, '-');
    commandAlias (quickChopCommand, 'u');
    add (quickQuantiseCommand, modified ('q', juce::ModifierKeys (juce::ModifierKeys::commandModifier | juce::ModifierKeys::altModifier)));
    add (quickQuantiseCommand, modified ('q', juce::ModifierKeys (juce::ModifierKeys::ctrlModifier | juce::ModifierKeys::altModifier)));
    commandAlias (transformLegato, 'l');
}

void PrismEditor::loadKeyMappings()
{
    if (auto* props = processor.preferences().getUserSettings())
    {
        auto* mappings = commandManager.getKeyMappings();
        std::vector<std::pair<juce::CommandID, juce::KeyPress>> defaults;
        juce::Array<juce::CommandID> commands; getAllCommands (commands);
        for (auto id : commands) for (const auto& key : mappings->getKeyPressesAssignedToCommand (id)) defaults.emplace_back (id, key);
        const auto mappingKey = shortcutProfile == ShortcutProfile::flStudio ? "PrismRollEditorKeyMappingsFLV02"
                                                                              : "PrismRollEditorKeyMappingsLogicV02";
        bool restored = false;
        if (auto xml = props->getXmlValue (mappingKey)) { mappings->restoreFromXml (*xml); restored = true; }
        // Migrate pre-profile custom mappings into the FL profile only. Logic gets
        // its own defaults rather than inheriting a conflicting FL command set.
        if (! restored && shortcutProfile == ShortcutProfile::flStudio)
            if (auto legacy = props->getXmlValue ("PrismRollEditorKeyMappingsV01")) { mappings->restoreFromXml (*legacy); restored = true; }

        const auto storedSchemaVersion = props->getIntValue (shortcutSchemaSetting, 0);
        if (storedSchemaVersion < shortcutSchemaVersion)
        {
            // Version migration adds only genuinely missing defaults. Existing
            // custom assignments and key collisions remain untouched.
            for (const auto& [id, key] : defaults)
                if (mappings->getKeyPressesAssignedToCommand (id).isEmpty() && mappings->findCommandForKeyPress (key) == 0)
                    mappings->addKeyPress (id, key);

            // Existing FL maps normally already have Cmd/Ctrl octave assignments,
            // so the generic missing-command migration above deliberately leaves
            // them alone. Add only this new alias, and only when no custom command
            // owns it; addKeyPress would otherwise remove that custom assignment.
            if (shortcutProfile == ShortcutProfile::flStudio && storedSchemaVersion < 5)
            {
                const auto addOctaveAlternativeIfFree = [mappings] (Command command, int keyCode)
                {
                    const auto optionShift = juce::ModifierKeys (juce::ModifierKeys::altModifier
                                                                   | juce::ModifierKeys::shiftModifier);
                    const juce::KeyPress key (keyCode, optionShift, 0);
                    if (mappings->findCommandForKeyPress (key) == 0)
                        mappings->addKeyPress (command, key);
                };
                addOctaveAlternativeIfFree (transposeOctaveUp, juce::KeyPress::upKey);
                addOctaveAlternativeIfFree (transposeOctaveDown, juce::KeyPress::downKey);
            }
            saveKeyMappings();
        }
    }
}

void PrismEditor::saveKeyMappings()
{
    if (auto* props = processor.preferences().getUserSettings())
    {
        if (auto xml = commandManager.getKeyMappings()->createXml (true))
            props->setValue (shortcutProfile == ShortcutProfile::flStudio ? "PrismRollEditorKeyMappingsFLV02"
                                                                           : "PrismRollEditorKeyMappingsLogicV02", xml.get());
        props->setValue (shortcutProfileSetting, shortcutProfileName());
        props->setValue (shortcutSchemaSetting, shortcutSchemaVersion);
        props->saveIfNeeded();
    }
}

juce::String PrismEditor::shortcutProfileName() const
{
    return shortcutProfile == ShortcutProfile::flStudio ? "FL Studio" : "Logic";
}

void PrismEditor::setShortcutProfile (ShortcutProfile profile)
{
    if (shortcutProfile == profile) return;
    saveKeyMappings(); // preserve the current profile's custom bindings first.
    shortcutProfile = profile;
    addDefaultMappings();
    loadKeyMappings();
    if (auto* props = processor.preferences().getUserSettings())
    {
        props->setValue (shortcutProfileSetting, shortcutProfileName());
        props->saveIfNeeded();
    }
    setStatus (shortcutProfileName() + " shortcut preset selected");
}

bool PrismEditor::textEditorHasFocus() const
{
    if (auto* focused = juce::Component::getCurrentlyFocusedComponent(); focused != nullptr && ! isParentOf (focused) && focused != this) return false;
    for (auto* c = juce::Component::getCurrentlyFocusedComponent(); c != nullptr; c = c->getParentComponent())
        if (dynamic_cast<juce::TextEditor*> (c) != nullptr) return true;
    return false;
}

void PrismEditor::retainPianoRollKeyboardFocusAfterTranspose (bool editorHadKeyboardFocus)
{
    // Never take focus from the host/another app. This only repairs a focus loss
    // that occurred during a local edit which entered with this editor focused.
    if (editorHadKeyboardFocus && roll != nullptr && activeDialog == nullptr
        && ! transformPreviewActive && ! textEditorHasFocus())
        roll->grabKeyboardFocus();
}

void PrismEditor::rememberHandledShortcutKey (int keyCode)
{
    if (keyCode == 0) return;
    if (std::find (heldShortcutKeys.begin(), heldShortcutKeys.end(), keyCode) != heldShortcutKeys.end()) return;
    if (auto slot = std::find (heldShortcutKeys.begin(), heldShortcutKeys.end(), 0); slot != heldShortcutKeys.end())
        *slot = keyCode;
}

bool PrismEditor::consumeReleasedShortcutKeys()
{
    bool consumed = false;
    for (auto& keyCode : heldShortcutKeys)
        if (keyCode != 0 && ! juce::KeyPress::isKeyCurrentlyDown (keyCode))
        {
            keyCode = 0;
            consumed = true;
        }
    return consumed;
}

void PrismEditor::clearHandledShortcutKeys() noexcept
{
    heldShortcutKeys.fill (0);
}

bool PrismEditor::dispatchConfiguredCommand (const juce::KeyPress& key)
{
    const auto command = commandManager.getKeyMappings()->findCommandForKeyPress (key);
    return command != 0 && perform (InvocationInfo (command));
}

void PrismEditor::showResetKeyMappingsDialog()
{
    auto dialog = std::make_unique<juce::AlertWindow> ("Reset keyboard mappings", "Restore the built-in FL-style shortcuts and Control/Command aliases? Your custom mappings will be replaced.", juce::MessageBoxIconType::NoIcon);
    dialog->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    dialog->addButton ("Reset", 1, juce::KeyPress (juce::KeyPress::returnKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (dialog), [safeThis] (int result) {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1) {
            self->addDefaultMappings(); self->saveKeyMappings(); self->setStatus ("FL-style keyboard defaults restored");
        }
    });
}

void PrismEditor::showKeyMappingDialog()
{
    juce::Array<juce::CommandID> commands; getAllCommands (commands);
    juce::StringArray names;
    for (auto id : commands) { juce::ApplicationCommandInfo info (id); getCommandInfo (id, info); names.add (info.shortName); }
    auto values = std::make_shared<DialogValues>();
    auto capture = std::make_shared<ShortcutCapture>();
    auto dialog = std::make_unique<CapturingAlert> ("Configure piano-roll shortcut", values);
    dialog->setMessage ("Choose an action, click the key field, then press its shortcut. Binding replaces any existing assignment of that key; other shortcuts remain. Reset defaults is available in Helpers.");
    dialog->addComboBox ("colour", names, "Action");
    dialog->getComboBoxComponent ("colour")->setSelectedId (1);
    dialog->addTextEditor ("amount", "Click here and press a shortcut", "Shortcut");
    dialog->getTextEditor ("amount")->addKeyListener (capture.get());
    dialog->addButton ("Bind", 1, juce::KeyPress (juce::KeyPress::returnKey));
    dialog->addButton ("Cancel", 0, juce::KeyPress (juce::KeyPress::escapeKey));
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    showEmbeddedDialog (std::move (dialog), [safeThis, values, capture, commands] (int result) {
        if (auto* self = safeThis.getComponent(); self != nullptr && result == 1) {
            if (capture->captured.getKeyCode() == 0 || ! juce::isPositiveAndBelow (values->colour - 1, commands.size())) { self->setStatus ("No valid shortcut was captured"); return; }
            self->commandManager.getKeyMappings()->addKeyPress (commands[values->colour - 1], capture->captured);
            self->saveKeyMappings(); self->setStatus ("Shortcut saved: " + capture->captured.getTextDescription());
        }
    });
}

bool PrismEditor::keyPressed (const juce::KeyPress& key)
{
    if (textEditorHasFocus()) return false;
    const auto dispatchAndRemember = [this, &key]
    {
        if (! dispatchConfiguredCommand (key)) return false;
        rememberHandledShortcutKey (key.getKeyCode());
        return true;
    };
    // Do not fall through from any recognized command into QWERTY audition.
    if (! typingKeyboardToPiano || key.getModifiers().isAnyModifierKeyDown()) return dispatchAndRemember();
    const auto character = juce::CharacterFunctions::toLowerCase (key.getTextCharacter());
    // Explicit typing-keyboard preview; it only uses processor.audition and never
    // changes document playback. Repeated OS key-downs share one physical key entry.
    const std::map<juce::juce_wchar, int> previewMap {
        { 'z', 48 }, { 's', 49 }, { 'x', 50 }, { 'd', 51 }, { 'c', 52 }, { 'v', 53 }, { 'g', 54 }, { 'b', 55 }, { 'h', 56 }, { 'n', 57 }, { 'j', 58 }, { 'm', 59 },
        { 'q', 60 }, { '2', 61 }, { 'w', 62 }, { '3', 63 }, { 'e', 64 }, { 'r', 65 },
        { '5', 66 }, { 't', 67 }, { '6', 68 }, { 'y', 69 }, { '7', 70 }, { 'u', 71 }, { 'i', 72 }, { '9', 73 }, { 'o', 74 }, { '0', 75 }, { 'p', 76 }
    };
    if (auto it = previewMap.find (character); it != previewMap.end())
    {
        const int physicalKey = key.getKeyCode() != 0 ? key.getKeyCode() : (int) character;
        if (heldTypingKeys.emplace (physicalKey, it->second).second)
            processor.audition (it->second, true, 0.8f, activeChannel(), true);
        return true;
    }
    return dispatchAndRemember();
}

bool PrismEditor::keyStateChanged (bool isKeyDown)
{
    if (isKeyDown) return false;
    std::vector<int> released;
    for (const auto& [physicalKey, pitch] : heldTypingKeys)
        if (! juce::KeyPress::isKeyCurrentlyDown (physicalKey))
        {
            processor.audition (pitch, false, 0.0f, activeChannel(), true);
            released.push_back (physicalKey);
        }
    for (const auto physicalKey : released) heldTypingKeys.erase (physicalKey);
    // JUCE only reports state changes, not the released key. Return handled only
    // for a physical key whose command key-down was consumed above, avoiding any
    // blanket interception of host shortcuts or text input.
    const bool shortcutReleased = consumeReleasedShortcutKeys();
    return ! released.empty() || shortcutReleased;
}

void PrismEditor::getAllCommands (juce::Array<juce::CommandID>& commands)
{
    const Command all[] = { toolPencil, toolPaint, toolSlice, toolDelete, toolSelect, toolMute, toolAudition, toolZoom, toolSlide, toolPortamento,
                            selectAll, copyNotes, pasteNotes, undoEdit, redoEdit, zoomIn, zoomOut, toggleRack,
                            transformChop, transformQuantise, transformStrum, transformArpeggiate, transformLegato, randomiseUnavailable, quickChopCommand, duplicateNotes,
                            renameChannel, cutNotes, deleteNotes, selectNone, invertSelection, toggleTypingKeyboard,
                            toggleGhostNotes, resetKeyMappings, quickQuantiseCommand, stretchHalf, stretchDouble,
                            transposeSemitoneUp, transposeSemitoneDown, transposeOctaveUp, transposeOctaveDown,
                            shiftNotesLeft, shiftNotesRight };
    commands.addArray (all, (int) std::size (all));
}

void PrismEditor::getCommandInfo (juce::CommandID command, juce::ApplicationCommandInfo& result)
{
    auto set = [&] (const juce::String& name, const juce::String& description, const juce::String& category = "Piano roll")
    {
        result.setInfo (name, description, category, 0);
        result.setActive (true);
    };
    switch (command)
    {
        case toolPencil: set ("Pencil tool", "Add and move notes"); break;
        case toolPaint: set ("Paint tool", "Paint notes"); break;
        case toolSlice: set ("Slice tool", "Split a clicked note at the cursor"); break;
        case toolDelete: set ("Delete tool", "Delete clicked notes"); break;
        case toolSelect: set ("Select tool", "Marquee select notes"); break;
        case toolMute: set ("Mute tool", "Toggle note muting"); break;
        case toolAudition: set ("Playback tool", "Audition clicked notes"); break;
        case toolZoom: set ("Zoom tool", "Click to zoom, Shift-click to zoom out"); break;
        case toolSlide: set ("Slide tool", "Add notes with a slide marker"); break;
        case toolPortamento: set ("Portamento note", "Short pitch glide from the previous same-color note in the internal sampler"); break;
        case selectAll: set ("Select all", "Select all notes in this channel"); break;
        case selectNone: set ("Select none", "Clear the current note selection"); break;
        case invertSelection: set ("Invert selection", "Select unselected notes in this channel"); break;
        case cutNotes: set ("Cut", "Copy selected notes then delete them"); break;
        case copyNotes: set ("Copy", "Copy selected notes"); break;
        case pasteNotes: set ("Paste", "Paste copied notes"); break;
        case deleteNotes: set ("Delete", "Delete selected notes, or all notes when nothing is selected"); break;
        case undoEdit: set ("Undo", "Undo document edit"); break;
        case redoEdit: set ("Redo", "Redo document edit"); break;
        case zoomIn: set ("Zoom in", "Increase horizontal piano-roll zoom"); break;
        case zoomOut: set ("Zoom out", "Decrease horizontal piano-roll zoom"); break;
        case toggleRack: set ("Toggle channel rack", "Show or hide the channel rack"); break;
        case transformChop: set ("Chopper", "Chop selected notes (numeric grid dialog)", "Transforms"); break;
        case quickChopCommand: set ("Quick chop", "Chop immediately using the current snap", "Transforms"); break;
        case duplicateNotes: set ("Duplicate", "Duplicate selected notes immediately after the selection", "Piano roll"); break;
        case renameChannel: set ("Rename channel", "Rename the active channel in an editor-owned dialog", "Channel rack"); break;
        case transformQuantise: set ("Quantise", "Quantise selected notes (numeric grid dialog)", "Transforms"); break;
        case quickQuantiseCommand: set ("Quick quantize", "Quantise immediately using the current snap", "Transforms"); break;
        case stretchHalf: set ("Stretch selection to half duration", "Scale selected notes from their left edge to half duration", "Transforms"); break;
        case stretchDouble: set ("Stretch selection to twice duration", "Scale selected notes from their left edge to twice duration", "Transforms"); break;
        case transposeSemitoneUp: set ("Transpose up one semitone", "Transpose selected notes, or all active-channel notes, up one semitone"); break;
        case transposeSemitoneDown: set ("Transpose down one semitone", "Transpose selected notes, or all active-channel notes, down one semitone"); break;
        case transposeOctaveUp: set ("Transpose up one octave", "Transpose selected notes, or all active-channel notes, up 12 semitones"); break;
        case transposeOctaveDown: set ("Transpose down one octave", "Transpose selected notes, or all active-channel notes, down 12 semitones"); break;
        case shiftNotesLeft: set ("Shift notes left", "Shift selected notes, or all active-channel notes, left by the current snap"); break;
        case shiftNotesRight: set ("Shift notes right", "Shift selected notes, or all active-channel notes, right by the current snap"); break;
        case transformStrum: set ("Strum", "Strum selected notes (numeric spacing dialog)", "Transforms"); break;
        case transformArpeggiate: set ("Arpeggiate", "Arpeggiate selected notes (numeric grid dialog)", "Transforms"); break;
        case transformLegato: set ("Quick legato", "Legato selected notes", "Transforms"); break;
        case randomiseUnavailable: set ("Randomizer unavailable", "Reserved Alt-R shortcut; randomizer is not implemented in this native editor", "Transforms"); break;
        case toggleTypingKeyboard: set ("Typing keyboard to piano", "Toggle explicit QWERTY piano preview", "Helpers"); break;
        case toggleGhostNotes: set ("Ghost notes", "Show or hide notes from other channels", "View"); break;
        case resetKeyMappings: set ("Reset keyboard mappings", "Restore built-in FL-style editor mappings", "Helpers"); break;
        default: break;
    }
}

bool PrismEditor::perform (const InvocationInfo& info)
{
    switch (info.commandID)
    {
        case toolPencil: tool = Tool::pencil; break;
        case toolPaint: tool = Tool::paint; break;
        case toolSlice: tool = Tool::slice; break;
        case toolDelete: tool = Tool::deleteNotes; break;
        case toolSelect: tool = Tool::select; break;
        case toolMute: tool = Tool::mute; break;
        case toolAudition: tool = Tool::audition; break;
        case toolZoom: tool = Tool::zoom; break;
        case toolSlide: tool = tool == Tool::slide ? Tool::pencil : Tool::slide; setStatus ("Slide: overlap a held normal note. Native sampler only; arbitrary hosted instruments do not interpret FL slide notes."); break;
        case toolPortamento: tool = tool == Tool::portamento ? Tool::pencil : Tool::portamento; setStatus ("Portamento: short pitch glide from the preceding same-color sampler note. Set glide time in the Rack channel menu; hosted instruments use their own glide settings."); break;
        case selectAll: selectAllNotes(); return true;
        case selectNone: selectNoNotes(); return true;
        case invertSelection: invertSelectedNotes(); return true;
        case cutNotes: copySelection(); deleteSelected(); return true;
        case copyNotes: copySelection(); return true;
        case pasteNotes: pasteSelection(); return true;
        case deleteNotes: deleteSelected(); return true;
        case undoEdit: processor.undo(); document = processor.getDocument(); lastRevision = document.revision; selected.clear(); setStatus ("Undo"); break;
        case redoEdit: processor.redo(); document = processor.getDocument(); lastRevision = document.revision; selected.clear(); setStatus ("Redo"); break;
        case zoomIn: zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 1.18f); break;
        case zoomOut: zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 0.84f); break;
        case toggleRack: rackShown = ! rackShown; resized(); break;
        case quickChopCommand: runTransform (Transform::chop, snapBeats > 0.0 ? snapBeats : lastEditedLength); return true;
        case quickQuantiseCommand: runTransform (Transform::quantise, snapBeats > 0.0 ? snapBeats : lastEditedLength, 1.0f); return true;
        case stretchHalf: stretchSelection (0.5); return true;
        case stretchDouble: stretchSelection (2.0); return true;
        case transposeSemitoneUp: transposeOrShiftNotes (1, 0.0); return true;
        case transposeSemitoneDown: transposeOrShiftNotes (-1, 0.0); return true;
        case transposeOctaveUp: transposeOrShiftNotes (12, 0.0); return true;
        case transposeOctaveDown: transposeOrShiftNotes (-12, 0.0); return true;
        case shiftNotesLeft: transposeOrShiftNotes (0, -(snapBeats > 0.0 ? snapBeats : 0.25)); return true;
        case shiftNotesRight: transposeOrShiftNotes (0, snapBeats > 0.0 ? snapBeats : 0.25); return true;
        case duplicateNotes: duplicateSelection(); return true;
        case renameChannel: showRenameChannelDialog (activeChannel()); return true;
        case transformChop: showTransformDialog (Transform::chop); return true;
        case transformQuantise: showTransformDialog (Transform::quantise); return true;
        case transformStrum: showTransformDialog (Transform::strum); return true;
        case transformArpeggiate: showTransformDialog (Transform::arpeggiate); return true;
        case transformLegato: runTransform (Transform::legato, snapBeats); return true;
        case randomiseUnavailable: setStatus ("Randomizer is not implemented in this native editor"); return true;
        case toggleTypingKeyboard:
            typingKeyboardToPiano = ! typingKeyboardToPiano;
            if (! typingKeyboardToPiano) releasePreviewKeys();
            setStatus (typingKeyboardToPiano ? "Typing keyboard to piano enabled" : "Typing keyboard to piano disabled");
            break;
        case toggleGhostNotes:
            ghostNotesVisible = ! ghostNotesVisible;
            setStatus (ghostNotesVisible ? "Ghost notes shown" : "Ghost notes hidden");
            roll->repaint();
            return true;
        case resetKeyMappings: showResetKeyMappingsDialog(); return true;
        default: return false;
    }
    roll->refreshToolCursor();
    roll->repaint();
    repaint();
    return true;
}

juce::String PrismEditor::toolName (Tool value)
{
    switch (value)
    {
        case Tool::pencil: return "Pencil";
        case Tool::paint: return "Paint";
        case Tool::slice: return "Slice";
        case Tool::deleteNotes: return "Delete";
        case Tool::select: return "Select";
        case Tool::mute: return "Mute";
        case Tool::audition: return "Playback";
        case Tool::zoom: return "Zoom";
        case Tool::slide: return "Slide";
        case Tool::portamento: return "Portamento";
    }
    return "Pencil";
}

juce::String PrismEditor::transformName (Transform value)
{
    switch (value)
    {
        case Transform::chop: return "Chopper";
        case Transform::quantise: return "Quantise";
        case Transform::strum: return "Strum";
        case Transform::arpeggiate: return "Arpeggiate";
        case Transform::legato: return "Quick legato";
    }
    return "Transform";
}

} // namespace prism
