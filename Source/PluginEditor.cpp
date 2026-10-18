#include "PluginEditor.h"

#include <algorithm>
#include <cmath>
#include <map>
#include <string>

namespace prism {
namespace {

constexpr int toolbarHeight = 32;
constexpr int footerHeight = 18;
constexpr int keyboardWidth = 58;
constexpr int rollHeaderHeight = 22;
constexpr int velocityHeight = 106;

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

} // namespace

class PrismEditor::PianoRoll final : public juce::Component
{
public:
    explicit PianoRoll (PrismEditor& ownerIn) : owner (ownerIn)
    {
        setWantsKeyboardFocus (true);
        setMouseClickGrabsKeyboardFocus (true);
    }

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
        const auto grid = gridArea();
        const auto keys = keyboardArea();

        if (keys.contains (p))
        {
            mousePitch = yToPitch (p.y);
            owner.auditionOn (mousePitch, 0.8f);
            dragKind = DragKind::keyboard;
            return;
        }

        if (velocityArea().contains (p) && p.x >= keyboardWidth)
        {
            if (auto hit = noteAt (p, true))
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
            if (hit.has_value())
            {
                const auto id = *hit;
                owner.mutate ([id, this] (Document& doc)
                {
                    if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                        std::erase_if (s->notes, [id] (const Note& n) { return n.id == id; });
                });
                owner.selected.erase (id);
            }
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
                owner.mutate ([id, this] (Document& doc)
                {
                    if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                        if (auto it = std::find_if (s->notes.begin(), s->notes.end(), [id] (const Note& n) { return n.id == id; }); it != s->notes.end())
                            it->muted = ! it->muted;
                });
                return;
            }

            if (owner.tool == Tool::audition)
            {
                if (const auto* n = findNote (id))
                {
                    mousePitch = n->pitch;
                    owner.auditionOn (mousePitch, n->velocity);
                    dragKind = DragKind::audition;
                }
                return;
            }

            if (owner.tool == Tool::zoom)
            {
                owner.zoomX = juce::jlimit (24.0f, 220.0f, owner.zoomX * (event.mods.isShiftDown() ? 0.84f : 1.18f));
                repaint();
                return;
            }

            if (owner.tool == Tool::slice)
            {
                const auto* n = findNote (id);
                const auto cut = snappedBeat (xToBeat (p.x), event.mods.isAltDown());
                if (n != nullptr && cut > n->start + 0.02 && cut < n->start + n->length - 0.02)
                {
                    Id newId = 0;
                    owner.mutate ([id, cut, this, &newId] (Document& doc)
                    {
                        if (auto* s = sequenceForChannel (doc, owner.activeChannel()))
                            if (auto it = std::find_if (s->notes.begin(), s->notes.end(), [id] (const Note& note) { return note.id == id; }); it != s->notes.end())
                            {
                                auto tail = *it;
                                tail.id = doc.nextId++;
                                tail.start = cut;
                                tail.length = (it->start + it->length) - cut;
                                it->length = cut - it->start;
                                newId = tail.id;
                                s->notes.push_back (tail);
                            }
                    });
                    owner.selected = { id, newId };
                    owner.setStatus ("Sliced note");
                }
                return;
            }

            if (! owner.selected.contains (id)) {
                if (! event.mods.isCommandDown()) owner.selected.clear();
                owner.selected.insert (id);
            }

            captureDragNotes();
            const auto rect = noteRectangle (*findNote (id), grid);
            resizing = p.x >= rect.getRight() - 5;

            // Shift-drag duplicates; Alt remains the temporary snap bypass.
            if (event.mods.isShiftDown() && ! resizing)
                cloneCapturedNotes();

            if (const auto* clicked = findNote (id)) {
                mousePitch = clicked->pitch;
                owner.auditionOn (mousePitch, clicked->velocity);
                dragPreview = true;
            }

            dragKind = resizing ? DragKind::resize : DragKind::move;
            repaint();
            return;
        }

        if (owner.tool == Tool::select || event.mods.isShiftDown())
        {
            if (! event.mods.isShiftDown()) owner.selected.clear();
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

        if (dragKind == DragKind::marquee)
        {
            marquee = juce::Rectangle<int>::leftTopRightBottom (mouseStart.x, mouseStart.y, p.x, p.y);
            updateMarqueeSelection();
            repaint();
            return;
        }

        if (dragKind == DragKind::velocity)
        {
            updateVelocity (normalisedVelocity (p));
            repaint();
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
            if (dragKind == DragKind::resize)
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
                    if (dragKind == DragKind::resize)
                        it->length = std::max (minimum, base[i].length + deltaBeat);
                    else
                    {
                        it->start = std::max (0.0, base[i].start + deltaBeat);
                        it->pitch = juce::jlimit (0, 127, base[i].pitch + deltaPitch);
                    }
                }
            }
        }, false);
        if (dragKind == DragKind::resize && ! base.empty())
            owner.lastEditedLength = std::max (minimum, base.front().length + deltaBeat);
        if (dragKind == DragKind::move && ! base.empty()) {
            const int next = juce::jlimit (0, 127, base.front().pitch + deltaPitch);
            if (next != mousePitch) { owner.auditionOff (mousePitch); mousePitch = next; owner.auditionOn (mousePitch); }
        }
        repaint();
    }

    void mouseUp (const juce::MouseEvent&) override
    {
        if (dragPreview || dragKind == DragKind::keyboard || dragKind == DragKind::audition) owner.auditionOff (mousePitch);
        dragPreview = false;
        if (dragKind == DragKind::move || dragKind == DragKind::resize || dragKind == DragKind::velocity)
            owner.setStatus ("Edited " + juce::String ((int) dragIds.size()) + " note" + ((dragIds.size() == 1) ? "" : "s"));
        dragKind = DragKind::none;
        gestureTransactionStarted = false;
        marquee = {};
        repaint();
    }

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

    void mouseMove (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (auto hit = noteAt (p, false))
        {
            if (const auto* note = findNote (*hit))
            {
                const auto r = noteRectangle (*note, gridArea());
                setMouseCursor (p.x >= r.getRight() - 6 ? juce::MouseCursor::LeftRightResizeCursor
                                                        : juce::MouseCursor::NormalCursor);
                return;
            }
        }
        setMouseCursor (juce::MouseCursor::NormalCursor);
    }

    void mouseWheelMove (const juce::MouseEvent&, const juce::MouseWheelDetails& wheel) override
    {
        const auto mods = juce::ModifierKeys::getCurrentModifiers();
        if (mods.isCommandDown() && mods.isShiftDown())
            owner.zoomX = juce::jlimit (24.0f, 220.0f, owner.zoomX * (wheel.deltaY > 0 ? 1.12f : 0.89f));
        else if (mods.isCommandDown())
            owner.rowHeight = juce::jlimit (8, 32, owner.rowHeight + (wheel.deltaY > 0 ? 1 : -1));
        else if (mods.isShiftDown())
            owner.viewBeat = std::max (0.0, owner.viewBeat - wheel.deltaY * 3.0);
        else
            owner.topPitch = juce::jlimit (18, 120, owner.topPitch + (wheel.deltaY > 0 ? -3 : 3));
        repaint();
    }

private:
    enum class DragKind { none, keyboard, audition, move, resize, marquee, velocity };
    PrismEditor& owner;
    DragKind dragKind = DragKind::none;
    juce::Point<int> mouseStart;
    juce::Rectangle<int> marquee;
    std::vector<Id> dragIds;
    std::vector<Note> dragNotes;
    int mousePitch = 60;
    bool resizing = false;
    bool dragPreview = false;
    bool gestureTransactionStarted = false;
    float velocityStart = 0.8f;

    juce::Rectangle<int> rollBody() const { return getLocalBounds().withTrimmedTop (rollHeaderHeight).withTrimmedBottom (velocityHeight); }
    juce::Rectangle<int> gridArea() const { return rollBody().withTrimmedLeft (keyboardWidth); }
    juce::Rectangle<int> keyboardArea() const { return rollBody().removeFromLeft (keyboardWidth); }
    juce::Rectangle<int> velocityArea() const { return getLocalBounds().removeFromBottom (velocityHeight); }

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
        owner.setStatus ("Clone drag (Cmd/Ctrl)");
    }

    void updateMarqueeSelection()
    {
        if (auto* s = owner.activeSequence())
        {
            const auto grid = gridArea();
            for (const auto& n : s->notes)
                if (marquee.intersects (noteRectangle (n, grid))) owner.selected.insert (n.id);
        }
    }

    void paintHeader (juce::Graphics& g, juce::Rectangle<int> r)
    {
        g.setColour (panel);
        g.fillRect (r);
        g.setColour (juce::Colours::black.withAlpha (0.65f));
        g.drawLine ((float) r.getX(), (float) r.getBottom() - 0.5f, (float) r.getRight(), (float) r.getBottom() - 0.5f);
        g.setColour (juce::Colours::white.withAlpha (0.76f));
        g.setFont (juce::Font (11.0f));
        g.drawText ("PIANO ROLL", r.removeFromLeft (92), juce::Justification::centredLeft);
        g.setColour (orange.withAlpha (0.9f));
        g.drawText ("Tool: " + PrismEditor::toolName (owner.tool) + " | Alt: free movement | Cmd/Ctrl: clone", r, juce::Justification::centredLeft);
    }

    void paintGrid (juce::Graphics& g, juce::Rectangle<int> grid, juce::Rectangle<int>)
    {
        g.fillAll (graphite);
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
            const auto rounded = (int) std::round (beat * 4.0);
            const bool bar = (rounded % 16) == 0;
            const bool quarter = (rounded % 4) == 0;
            g.setColour (bar ? juce::Colour (0xff596166) : (quarter ? juce::Colour (0xff41484d) : juce::Colour (0xff2d3337)));
            g.drawLine ((float) x + 0.5f, (float) grid.getY(), (float) x + 0.5f, (float) grid.getBottom());
            if (bar)
            {
                g.setColour (juce::Colours::white.withAlpha (0.35f));
                g.setFont (juce::Font (10.0f));
                g.drawText (juce::String ((int) beat / 4 + 1), x + 3, rollHeaderHeight + 1, 30, 12, juce::Justification::left);
            }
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
        // Other channels are intentionally quiet, neutral ghost notes. A double click
        // switches to their channel rather than mutating someone else's sequence.
        for (int c = 0; c < (int) owner.document.channels.size(); ++c)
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
                g.setColour (isSelected ? c.brighter (0.20f) : c);
                g.fillRect (r);
                g.setColour (isSelected ? orange : c.darker (0.55f));
                g.drawRect (r, isSelected ? 2 : 1);
                g.setColour (juce::Colours::black.withAlpha (0.34f));
                g.fillRect (r.removeFromTop (2));
                if (r.getWidth() > 30)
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
            }
        }

        if (! marquee.isEmpty())
        {
            g.setColour (orange.withAlpha (0.12f));
            g.fillRect (marquee);
            g.setColour (orange.withAlpha (0.95f));
            g.drawRect (marquee, 1);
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

class PrismEditor::ChannelRack final : public juce::Component
{
public:
    explicit ChannelRack (PrismEditor& ownerIn) : owner (ownerIn) {}

    void paint (juce::Graphics& g) override
    {
        g.fillAll (juce::Colour (0xff1c2023));
        auto header = getLocalBounds().removeFromTop (22);
        g.setColour (panel);
        g.fillRect (header);
        g.setColour (juce::Colours::white.withAlpha (0.78f));
        g.setFont (juce::Font (9.0f));
        g.drawText ("CHANNEL RACK", 8, 0, 98, 11, juce::Justification::centredLeft);
        g.setColour (lime.withAlpha (0.9f));
        g.drawFittedText ("+ ADD", 104, 0, 48, 11, juce::Justification::centred, 1);
        g.setColour (juce::Colours::white.withAlpha (0.48f));
        g.drawFittedText ("MENU", 156, 0, 42, 11, juce::Justification::centred, 1);
        g.setFont (juce::Font (7.5f));
        g.drawFittedText ("NAME", 30, 11, 156, 10, juce::Justification::centredLeft, 1);
        g.drawFittedText ("PAN", 190, 11, 26, 10, juce::Justification::centred, 1);
        g.drawFittedText ("VOL", 220, 11, 26, 10, juce::Justification::centred, 1);
        g.drawFittedText ("OUT", 250, 11, 32, 10, juce::Justification::centred, 1);
        g.drawFittedText ("SMP", 286, 11, 19, 10, juce::Justification::centred, 1);
        g.drawFittedText ("INS", 308, 11, 19, 10, juce::Justification::centred, 1);
        g.drawFittedText ("16 STEPS / 4 groups / 1 bar", 338, 11, std::max (0, getWidth() - 338), 10,
                          juce::Justification::centredLeft, 1);
        g.setColour (juce::Colours::black.withAlpha (0.55f));
        g.drawLine (0.0f, 21.5f, (float) getWidth(), 21.5f);

        const int rows = std::max (1, (getHeight() - 22) / rowHeight());
        for (int visible = 0; visible < rows; ++visible)
        {
            const int index = offset + visible;
            if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) break;
            paintRow (g, index, 22 + visible * rowHeight());
        }
    }

    void mouseDown (const juce::MouseEvent& event) override
    {
        const auto p = event.getPosition();
        if (p.y < 22)
        {
            if (p.x >= 104 && p.x < 152) { owner.processor.addChannel(); owner.setStatus ("Added channel"); }
            else owner.showRackMenu();
            return;
        }
        const int index = offset + (p.y - 22) / rowHeight();
        if (! juce::isPositiveAndBelow (index, (int) owner.document.channels.size())) return;
        if (event.mods.isRightButtonDown()) { owner.showRackChannelMenu (index, *this); return; }
        const int x = p.x;
        if (x < 30) { toggleChannel (index, true); return; }
        if (x < 188) { owner.setActiveChannel (index); return; }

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
            owner.showRenameChannelDialog (index);
    }

    void mouseDrag (const juce::MouseEvent& event) override
    {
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
    int knobChannel = -1, knobStartY = 0;
    bool knobGain = true, knobTransactionStarted = false;
    float knobStartValue = 0.0f, knobLastValue = 0.0f;

    static constexpr int rowHeight() { return 28; }
    static constexpr int stepsStart() { return 338; }
    static constexpr int stepWidth() { return 15; }
    static constexpr int groupWidth() { return 4 * stepWidth() + 4; }
    int stepAtX (int x) const
    {
        const auto relative = x - stepsStart();
        const auto group = relative / groupWidth();
        return juce::jlimit (0, 15, group * 4 + std::min (3, (relative % groupWidth()) / stepWidth()));
    }

    void paintRow (juce::Graphics& g, int index, int y)
    {
        const auto& ch = owner.document.channels[(size_t) index];
        const bool active = index == owner.activeChannel();
        auto row = juce::Rectangle<int> (0, y, getWidth(), rowHeight());
        g.setColour (active ? juce::Colour (0xff343a3d) : juce::Colour (0xff24282b));
        g.fillRect (row);
        g.setColour (active ? lime : juce::Colour (0xff121416));
        g.fillRect (row.removeFromLeft (4));
        g.setColour (juce::Colours::black.withAlpha (0.65f));
        g.drawLine (0.0f, (float) y + rowHeight() - 0.5f, (float) getWidth(), (float) y + rowHeight() - 0.5f);

        // FL-like mute lamp: the green state is both the control and the status.
        g.setColour (ch.muted ? juce::Colour (0xff303537) : lime.brighter (0.10f));
        g.fillEllipse (9.0f, (float) y + 9.0f, 10.0f, 10.0f);
        g.setColour (juce::Colours::black.withAlpha (0.72f));
        g.drawEllipse (9.0f, (float) y + 9.0f, 10.0f, 10.0f, 1.0f);

        auto name = juce::Rectangle<int> (30, y + 5, 156, 18);
        g.setColour (active ? juce::Colour (0xff454d4b) : juce::Colour (0xff303539));
        g.fillRoundedRectangle (name.toFloat(), 2.0f);
        g.setColour (juce::Colour (ch.argb).brighter (0.10f));
        g.drawRoundedRectangle (name.toFloat(), 2.0f, 1.0f);
        g.setColour (juce::Colour (ch.argb));
        g.fillRect (33, y + 8, 5, 12);
        g.setColour (juce::Colours::white.withAlpha (0.82f));
        g.setFont (juce::Font (10.0f));
        g.drawText (externalUtf8 (ch.name), name.reduced (12, 0), juce::Justification::centredLeft, true);
        knob (g, { 190, y + 4, 26, 20 }, ch.pan, true, "P");
        knob (g, { 220, y + 4, 26, 20 }, ch.gain, false, "V");
        button (g, { 250, y + 6, 32, 16 }, juce::String (ch.outputPair + 1), false, juce::Colour (0xff90999e));
        button (g, { 286, y + 6, 19, 16 }, "S", false, juce::Colour (0xff86a9bc));
        button (g, { 308, y + 6, 19, 16 }, "I", false, juce::Colour (0xffa389bd));

        const auto* s = sequenceForChannel (owner.document, index);
        for (int group = 0; group < 4; ++group)
        {
            const auto groupX = stepsStart() + group * groupWidth();
            g.setColour ((group & 1) ? juce::Colour (0xff212629) : juce::Colour (0xff191d20));
            g.fillRoundedRectangle ((float) groupX, (float) y + 5.0f, (float) groupWidth() - 2.0f, 18.0f, 3.0f);
            for (int inGroup = 0; inGroup < 4; ++inGroup)
            {
                const auto step = group * 4 + inGroup;
                const bool present = s != nullptr && std::any_of (s->notes.begin(), s->notes.end(), [step] (const Note& n) { return std::abs (n.start - step * 0.25) < 0.02; });
                auto r = juce::Rectangle<int> (groupX + inGroup * stepWidth() + 1, y + 8, stepWidth() - 2, 12);
                g.setColour (present ? stepRed : juce::Colour (0xff394044));
                g.fillRoundedRectangle (r.toFloat(), 2.0f);
                g.setColour (juce::Colours::black.withAlpha (0.65f));
                g.drawRoundedRectangle (r.toFloat(), 2.0f, 1.0f);
            }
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
        const auto angle = juce::MathConstants<float>::pi * (1.25f + normalised * 1.5f);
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
        step = juce::jlimit (0, 15, step);
        owner.setActiveChannel (index);
        owner.mutate ([index, step] (Document& doc)
        {
            if (auto* s = sequenceForChannel (doc, index))
            {
                auto found = std::find_if (s->notes.begin(), s->notes.end(), [step] (const Note& n) { return std::abs (n.start - step * 0.25) < 0.02; });
                if (found != s->notes.end()) s->notes.erase (found);
                else
                {
                    Note n;
                    n.id = doc.nextId++;
                    n.start = (double) step * 0.25;
                    n.length = 0.23;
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
    }
    roll = std::make_unique<PianoRoll> (*this);
    rack = std::make_unique<ChannelRack> (*this);
    addAndMakeVisible (*roll);
    addAndMakeVisible (*rack);
    tempoEditor.setInputRestrictions (7, "0123456789.");
    tempoEditor.setJustification (juce::Justification::centred);
    tempoEditor.setSelectAllWhenFocused (true);
    tempoEditor.onReturnKey = [this] { commitTempoEditor(); };
    tempoEditor.onFocusLost = [this] { commitTempoEditor(); };
    addAndMakeVisible (tempoEditor);
    setWantsKeyboardFocus (true);
    setSize (1150, 780);
    // Fit the first pattern (including ghost lanes), so the slide phrase is visible.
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

    commandManager.registerAllCommandsForTarget (this);
    commandManager.setFirstCommandTarget (this);
    addDefaultMappings();
    loadKeyMappings();
    addKeyListener (commandManager.getKeyMappings());
    startTimerHz (12);
}

PrismEditor::~PrismEditor()
{
    stopTimer();
    releasePreviewKeys();
    tempoEditor.onReturnKey = {};
    tempoEditor.onFocusLost = {};
    if (activeDialog != nullptr)
    {
        if (activeDialog->isCurrentlyModal()) activeDialog->exitModalState (0);
        removeChildComponent (activeDialog.get());
        activeDialog.reset();
        dialogFinished = {};
    }
    removeKeyListener (commandManager.getKeyMappings());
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
    g.drawText ("ROLL", 62, 0, 36, toolbarHeight, juce::Justification::centredLeft);
    drawTopButton ({ 105, 6, 48, 20 }, rackShown ? "RACK" : "RACK+", rackShown);

    const auto channelName = juce::isPositiveAndBelow (activeChannel(), (int) document.channels.size())
        ? externalUtf8 (document.channels[(size_t) activeChannel()].name) : juce::String ("Channel");
    drawTopButton ({ 160, 6, 150, 20 }, "CH " + juce::String (activeChannel() + 1) + "  " + channelName);
    drawTopButton ({ 316, 6, 92, 20 }, "SNAP " + snapLabel (snapBeats));
    drawTopButton ({ 414, 6, 32, 20 }, processor.isPlaying() ? "STOP" : "PLAY", processor.isPlaying());
    drawTopButton ({ 452, 6, 44, 20 }, "REC", processor.isRecording(), juce::Colour (0xffd75a50));
    drawTopButton ({ 502, 6, 57, 20 }, processor.isFollowingHost() ? "HOST" : "LOCAL", ! processor.isFollowingHost());
    g.setColour (juce::Colours::white.withAlpha (0.65f));
    g.setFont (juce::Font (9.0f));
    g.drawText (processor.isFollowingHost() ? "HOST BPM" : "BPM", 565, 0, 31, toolbarHeight, juce::Justification::centred);
    drawTopButton ({ 654, 6, 56, 20 }, "TOOLS");
    drawZoomControl ({ 716, 6, 25, 20 }, true, false);
    drawZoomControl ({ 744, 6, 25, 20 }, true, true);
    drawZoomControl ({ 772, 6, 25, 20 }, false, false);
    drawZoomControl ({ 800, 6, 25, 20 }, false, true);
    drawTopButton ({ 831, 6, 64, 20 }, "EXPORT");

    auto footer = getLocalBounds().removeFromBottom (footerHeight);
    g.setColour (juce::Colour (0xff22262a));
    g.fillRect (footer);
    g.setColour (juce::Colours::white.withAlpha (0.55f));
    g.setFont (juce::Font (10.0f));
    const auto status = statusText.isNotEmpty() ? statusText : processor.getStatus();
    g.drawText (status + " | Tools: P B C D E T Y Z | S slide | O porta | Alt free | Cmd/Ctrl-wheel vertical zoom",
                footer.reduced (7, 0), juce::Justification::centredLeft, true);

    if (activeDialog != nullptr)
        g.fillAll (juce::Colours::black.withAlpha (0.38f));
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
    tempoEditor.setBounds (596, 7, 52, 18);
    if (activeDialog != nullptr)
    {
        const auto available = getLocalBounds().reduced (24);
        activeDialog->setBounds (available.withSizeKeepingCentre (std::min (440, std::max (280, available.getWidth())),
                                                                   std::min (330, std::max (150, available.getHeight()))));
    }
}

void PrismEditor::mouseDown (const juce::MouseEvent& event)
{
    if (event.getPosition().y >= toolbarHeight) return;
    const auto x = event.getPosition().x;
    if (x >= 105 && x < 153) { rackShown = ! rackShown; resized(); repaint(); return; }
    if (x >= 160 && x < 310) { showChannelMenu(); return; }
    if (x >= 316 && x < 408) { showSnapMenu(); return; }
    if (x >= 414 && x < 446) { processor.setLocalPlaying (! processor.isPlaying()); setStatus ("Local play toggled (host transport unchanged)"); return; }
    if (x >= 452 && x < 496)
    {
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
    if (x >= 502 && x < 559) { processor.setFollowHost (! processor.isFollowingHost()); setStatus (processor.isFollowingHost() ? "Following host transport" : "Local transport mode"); repaint(); return; }
    if (x >= 565 && x < 648 && ! processor.isFollowingHost()) { tempoEditor.grabKeyboardFocus(); tempoEditor.selectAll(); return; }
    if (x >= 654 && x < 710) { showToolsMenu(); return; }
    if (x >= 716 && x < 741) { zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 0.84f); roll->repaint(); return; }
    if (x >= 744 && x < 769) { zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 1.18f); roll->repaint(); return; }
    if (x >= 772 && x < 797) { rowHeight = juce::jlimit (8, 32, rowHeight - 1); roll->repaint(); return; }
    if (x >= 800 && x < 825) { rowHeight = juce::jlimit (8, 32, rowHeight + 1); roll->repaint(); return; }
    if (x >= 831 && x < 895) { showExportMenu(); return; }
}

void PrismEditor::mouseMove (const juce::MouseEvent& event)
{
    const auto p = event.getPosition();
    if (p.y < toolbarHeight && p.x >= 452 && p.x < 496)
        setTooltip (processor.isFollowingHost()
                        ? "Arm PrismRoll recording. Start Logic transport to record; this never toggles Logic's Record button."
                        : "Arm PrismRoll recording and start the local transport.");
    else
        setTooltip ({ });
}

void PrismEditor::visibilityChanged()
{
    if (! isVisible()) releasePreviewKeys();
}

void PrismEditor::focusLost (FocusChangeType)
{
    // Only release editor auditions. Transport and pattern playback are untouched.
    releasePreviewKeys();
}

void PrismEditor::timerCallback()
{
    auto latest = processor.getDocument();
    if (latest.revision != lastRevision)
    {
        document = std::move (latest);
        lastRevision = document.revision;
        if (! juce::isPositiveAndBelow (activeChannel(), (int) document.channels.size())) processor.setActiveChannel (0);
        rack->repaint();
    }
    const auto newStatus = processor.getStatus();
    if (newStatus != lastProcessorStatus) { lastProcessorStatus = newStatus; setStatus (newStatus); }
    updateTempoEditor();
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
    processor.edit (operation, checkpoint);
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
    for (auto p : previewKeys) processor.audition (p, false, 0.0f, activeChannel());
    previewKeys.clear();
}

void PrismEditor::deleteSelected()
{
    if (selected.empty()) return;
    const auto ids = selected;
    mutate ([this, ids] (Document& doc)
    {
        if (auto* s = activeSequence (doc))
            std::erase_if (s->notes, [&] (const Note& n) { return ids.contains (n.id); });
    });
    selected.clear();
    setStatus ("Deleted selected notes");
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

void PrismEditor::showChannelMenu()
{
    juce::PopupMenu menu;
    for (int i = 0; i < (int) document.channels.size(); ++i)
        menu.addItem (i + 1, juce::String (i + 1) + "  " + externalUtf8 (document.channels[(size_t) i].name), true, i == activeChannel());
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this), [safeThis] (int result)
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
    menu.addItem (1, "Select " + externalUtf8 (document.channels[(size_t) channel].name));
    menu.addItem (6, "Rename...");
    menu.addSeparator();
    menu.addItem (2, "Load Sample...");
    menu.addItem (3, "Load Instrument...", canHostInstrument);
    menu.addItem (4, "Open Instrument Editor", canHostInstrument);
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
            else if (result == 2) self->chooseFile (channel, false);
            else if (result == 3) self->showInstrumentMenu (channel, *self);
            else if (result == 4) self->processor.openInstrumentEditor (channel);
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
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this), [safeThis, values] (int result)
    {
        if (auto* self = safeThis.getComponent(); self != nullptr && result > 0)
        {
            self->snapBeats = values[result - 1];
            self->setStatus (self->snapBeats <= 0.0 ? "Snap off: free placement and resize" : "Snap " + snapLabel (self->snapBeats));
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
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this), [safeThis] (int result)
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
    menu.addSeparator();
    menu.addItem (2, "Render Audio Stems to Folder...");
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    menu.showMenuAsync (juce::PopupMenu::Options().withTargetComponent (this), [safeThis] (int result)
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
    const auto width = std::min (440, std::max (280, available.getWidth()));
    const auto height = std::min (330, std::max (150, available.getHeight()));
    activeDialog->setBounds (available.withSizeKeepingCentre (width, height));
    auto* shown = activeDialog.get();
    juce::Component::SafePointer<PrismEditor> safeThis (this);
    shown->enterModalState (true, juce::ModalCallbackFunction::create ([safeThis] (int result)
    {
        if (auto* self = safeThis.getComponent()) self->finishEmbeddedDialog (result);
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
    if (selected.empty()) { setStatus ("Select notes before " + transformName (transform).toLowerCase()); return; }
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
        for (int group = 1; group <= 16; ++group) groups.add ("Color / MIDI group " + juce::String (group));
        alert->addComboBox ("colour", groups, "Colour group");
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

void PrismEditor::addDefaultMappings()
{
    auto* mappings = commandManager.getKeyMappings();
    mappings->resetToDefaultMappings();
    auto add = [mappings] (Command command, const juce::KeyPress& key) { mappings->addKeyPress (command, key); };
    auto modified = [] (juce::juce_wchar character, juce::ModifierKeys modifiers)
    {
        return juce::KeyPress ((int) character, modifiers, character);
    };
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
    add (selectAll, modified ('a', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (copyNotes, modified ('c', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (pasteNotes, modified ('v', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (undoEdit, modified ('z', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (redoEdit, modified ('z', juce::ModifierKeys (juce::ModifierKeys::commandModifier | juce::ModifierKeys::shiftModifier)));
    add (duplicateNotes, modified ('b', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (zoomIn, modified ('+', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (zoomOut, modified ('-', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (transformArpeggiate, modified ('a', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
    add (transformChop, modified ('u', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
    add (quickChopCommand, modified ('u', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (transformQuantise, modified ('q', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
    add (transformStrum, modified ('s', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
    add (transformLegato, modified ('l', juce::ModifierKeys (juce::ModifierKeys::commandModifier)));
    add (randomiseUnavailable, modified ('r', juce::ModifierKeys (juce::ModifierKeys::altModifier)));
}

void PrismEditor::loadKeyMappings()
{
    if (auto* props = processor.preferences().getUserSettings())
        if (auto xml = props->getXmlValue ("PrismRollEditorKeyMappingsV01"))
            commandManager.getKeyMappings()->restoreFromXml (*xml);
}

void PrismEditor::saveKeyMappings()
{
    if (auto* props = processor.preferences().getUserSettings())
    {
        if (auto xml = commandManager.getKeyMappings()->createXml (true))
            props->setValue ("PrismRollEditorKeyMappingsV01", xml.get());
        props->saveIfNeeded();
    }
}

bool PrismEditor::textEditorHasFocus() const
{
    for (auto* c = juce::Component::getCurrentlyFocusedComponent(); c != nullptr; c = c->getParentComponent())
        if (dynamic_cast<juce::TextEditor*> (c) != nullptr) return true;
    return false;
}

bool PrismEditor::keyPressed (const juce::KeyPress& key)
{
    if (textEditorHasFocus()) return false;
    const auto character = juce::CharacterFunctions::toLowerCase (key.getTextCharacter());
    const auto mods = key.getModifiers();
    if (mods.isAnyModifierKeyDown()) return false; // KeyPressMappingSet handles configured commands.

    // A compact keyboard piano preview; it only uses processor.audition and never
    // changes document playback. Black-key letters deliberately mirror tracker/DAW layouts.
    const std::map<juce::juce_wchar, int> previewMap {
        // Tool letters P/B/C/E/D/T/Y/S/O intentionally remain commands.  The
        // remaining tracker-style keys still provide a practical live preview.
        { 'x', 50 }, { 'v', 53 }, { 'g', 54 }, { 'h', 56 }, { 'n', 57 }, { 'j', 58 }, { 'm', 59 },
        { 'q', 60 }, { '2', 61 }, { 'w', 62 }, { '3', 63 }, { 'r', 65 },
        { '5', 66 }, { '6', 68 }, { '7', 70 }, { 'u', 71 }
    };
    if (auto it = previewMap.find (character); it != previewMap.end())
    {
        auditionOn (it->second);
        return true;
    }
    return false;
}

bool PrismEditor::keyStateChanged (bool isKeyDown)
{
    if (! isKeyDown) releasePreviewKeys();
    return false;
}

void PrismEditor::getAllCommands (juce::Array<juce::CommandID>& commands)
{
    const Command all[] = { toolPencil, toolPaint, toolSlice, toolDelete, toolSelect, toolMute, toolAudition, toolZoom, toolSlide, toolPortamento,
                            selectAll, copyNotes, pasteNotes, undoEdit, redoEdit, zoomIn, zoomOut, toggleRack,
                            transformChop, transformQuantise, transformStrum, transformArpeggiate, transformLegato, randomiseUnavailable, quickChopCommand, duplicateNotes,
                            renameChannel };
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
        case toolPortamento: set ("Portamento flag", "Store portamento flags; native portamento voice transitions are still pending"); break;
        case selectAll: set ("Select all", "Select all notes in this channel"); break;
        case copyNotes: set ("Copy", "Copy selected notes"); break;
        case pasteNotes: set ("Paste", "Paste copied notes"); break;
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
        case transformStrum: set ("Strum", "Strum selected notes (numeric spacing dialog)", "Transforms"); break;
        case transformArpeggiate: set ("Arpeggiate", "Arpeggiate selected notes (numeric grid dialog)", "Transforms"); break;
        case transformLegato: set ("Quick legato", "Legato selected notes", "Transforms"); break;
        case randomiseUnavailable: set ("Randomizer unavailable", "Reserved Alt-R shortcut; randomizer is not implemented in this native editor", "Transforms"); break;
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
        case toolSlide: tool = tool == Tool::slide ? Tool::pencil : Tool::slide; break;
        case toolPortamento: tool = tool == Tool::portamento ? Tool::pencil : Tool::portamento; break;
        case selectAll: selectAllNotes(); return true;
        case copyNotes: copySelection(); return true;
        case pasteNotes: pasteSelection(); return true;
        case undoEdit: processor.undo(); document = processor.getDocument(); lastRevision = document.revision; selected.clear(); setStatus ("Undo"); break;
        case redoEdit: processor.redo(); document = processor.getDocument(); lastRevision = document.revision; selected.clear(); setStatus ("Redo"); break;
        case zoomIn: zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 1.18f); break;
        case zoomOut: zoomX = juce::jlimit (24.0f, 220.0f, zoomX * 0.84f); break;
        case toggleRack: rackShown = ! rackShown; resized(); break;
        case quickChopCommand: runTransform (Transform::chop, snapBeats > 0.0 ? snapBeats : lastEditedLength); return true;
        case duplicateNotes: duplicateSelection(); return true;
        case renameChannel: showRenameChannelDialog (activeChannel()); return true;
        case transformChop: showTransformDialog (Transform::chop); return true;
        case transformQuantise: showTransformDialog (Transform::quantise); return true;
        case transformStrum: showTransformDialog (Transform::strum); return true;
        case transformArpeggiate: showTransformDialog (Transform::arpeggiate); return true;
        case transformLegato: runTransform (Transform::legato, snapBeats); return true;
        case randomiseUnavailable: setStatus ("Randomizer is not implemented in this native editor"); return true;
        default: return false;
    }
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
