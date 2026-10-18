#pragma once

#include "PluginProcessor.h"
#include <juce_gui_basics/juce_gui_basics.h>
#include <set>

namespace prism {

/**
    Native, deliberately dense piano-roll editor for PrismRoll.  It is an editor
    for the shared engine Document; it does not own a second copy of musical data.
*/
class PrismEditor final : public juce::AudioProcessorEditor,
                          private juce::Timer,
                          public juce::SettableTooltipClient,
                          public juce::ApplicationCommandTarget
{
public:
    explicit PrismEditor (PrismProcessor&);
    ~PrismEditor() override;

    // Exposed so host-side command tests and integrations can invoke the active-row rename.
    static constexpr juce::CommandID renameChannelCommand = 0x505220;
    // Appended after the pre-existing range: stable editor-local workflow commands.
    static constexpr juce::CommandID cutNotesCommand = 0x505221;
    static constexpr juce::CommandID deleteNotesCommand = 0x505222;
    static constexpr juce::CommandID selectNoneCommand = 0x505223;
    static constexpr juce::CommandID invertSelectionCommand = 0x505224;
    static constexpr juce::CommandID toggleTypingKeyboardCommand = 0x505225;
    static constexpr juce::CommandID toggleGhostNotesCommand = 0x505226;
    static constexpr juce::CommandID resetKeyMappingsCommand = 0x505227;
    static constexpr juce::CommandID quickQuantiseCommandID = 0x505228;
    // Kept appended to the existing command range so saved key mappings remain stable.
    static constexpr juce::CommandID stretchHalfCommand = 0x505229;
    static constexpr juce::CommandID stretchDoubleCommand = 0x50522a;

    void paint (juce::Graphics&) override;
    void resized() override;
    void mouseDown (const juce::MouseEvent&) override;
    void mouseDrag (const juce::MouseEvent&) override;
    void mouseUp (const juce::MouseEvent&) override;
    void mouseMove (const juce::MouseEvent&) override;
    void visibilityChanged() override;
    void focusLost (FocusChangeType) override;
    bool keyPressed (const juce::KeyPress&) override;
    bool keyStateChanged (bool isKeyDown) override;

    // ApplicationCommandTarget: mappings are persisted in ApplicationProperties.
    void getAllCommands (juce::Array<juce::CommandID>&) override;
    void getCommandInfo (juce::CommandID, juce::ApplicationCommandInfo&) override;
    bool perform (const InvocationInfo&) override;
    ApplicationCommandTarget* getNextCommandTarget() override { return nullptr; }

private:
    friend struct EditorTestAccess;
    class PianoRoll;
    class ChannelRack;

    // FL-style single-key tools, Shift-drag cloning and Alt snap bypass.
    enum class Tool { pencil, paint, slice, deleteNotes, select, mute, audition, zoom, slide, portamento };
    enum class Transform { chop, quantise, strum, arpeggiate, legato };
    enum Command : juce::CommandID {
        toolPencil = 0x505200, toolPaint, toolSlice, toolDelete, toolSelect,
        toolMute, toolAudition, toolZoom, toolSlide, toolPortamento,
        selectAll, copyNotes, pasteNotes, undoEdit, redoEdit, zoomIn, zoomOut,
        toggleRack, transformChop, transformQuantise, transformStrum,
        transformArpeggiate, transformLegato, randomiseUnavailable, quickChopCommand, duplicateNotes,
        renameChannel = renameChannelCommand,
        cutNotes = cutNotesCommand, deleteNotes = deleteNotesCommand, selectNone = selectNoneCommand,
        invertSelection = invertSelectionCommand, toggleTypingKeyboard = toggleTypingKeyboardCommand,
        toggleGhostNotes = toggleGhostNotesCommand, resetKeyMappings = resetKeyMappingsCommand,
        quickQuantiseCommand = quickQuantiseCommandID,
        stretchHalf = stretchHalfCommand, stretchDouble = stretchDoubleCommand
    };

    PrismProcessor& processor;
    Document document;
    std::set<Id> selected;
    std::vector<Note> clipboard;
    std::set<Id> previewKeys;
    // Physical key code -> pitch: ignores OS repeat and releases only keys that rose.
    std::map<int, int> heldTypingKeys;
    std::unique_ptr<PianoRoll> roll;
    std::unique_ptr<ChannelRack> rack;
    std::unique_ptr<juce::FileChooser> chooser;
    // Runtime-only convenience: do not turn a system plug-in folder into a session default.
    juce::File lastInstrumentFolder;
    // Per-user sample location, intentionally separate from an instrument bundle folder.
    juce::File lastSampleDirectory;
    // Kept as a child of this editor so plug-in-host windows can never obscure it.
    std::unique_ptr<juce::AlertWindow> activeDialog;
    std::function<void (int)> dialogFinished;
    juce::TextEditor tempoEditor;
    juce::ApplicationCommandManager commandManager;

    Tool tool = Tool::pencil;
    double snapBeats = 0.25;
    double viewBeat = 0.0;
    float zoomX = 76.0f;
    int topPitch = 84;
    int rowHeight = 17;
    double lastEditedLength = 0.25;
    bool rackShown = false;
    bool typingKeyboardToPiano = false; // Explicit FL-style opt-in; default is off.
    bool ghostNotesVisible = true;
    bool noteLabelsVisible = true;
    bool altDragCopies = true;
    // The native file drag must begin from mouseDrag, never from a click.
    bool midiDragPress = false;
    bool midiDragStarted = false;
    juce::String statusText;
    juce::String lastProcessorStatus;
    std::uint64_t lastRevision = 0;

    void timerCallback() override;
    void setActiveChannel (int);
    int activeChannel() const noexcept;
    const Sequence* activeSequence() const;
    Sequence* activeSequence (Document&);
    void mutate (const std::function<void (Document&)>&, bool checkpoint = true);
    void setStatus (const juce::String&);
    void auditionOn (int pitch, float velocity = 0.8f);
    void auditionOff (int pitch);
    void releasePreviewKeys();
    void deleteSelected();
    void copySelection();
    void pasteSelection();
    void duplicateSelection();
    void selectAllNotes();
    void selectNoNotes();
    void invertSelectedNotes();
    void showChannelMenu();
    void showRackMenu();
    void showRackChannelMenu (int, juce::Component&);
    void showRenameChannelDialog (int);
    void showPortamentoTimeDialog (int);
    void showInstrumentMenu (int, juce::Component&);
    void showSnapMenu();
    void showToolsMenu();
    void showExportMenu();
    void showMainMenu();
    void showFileMenu();
    void showEditMenu();
    void showViewMenu();
    void showHelpersMenu();
    void showSelectMenu();
    void showOptionsMenu();
    void showResetKeyMappingsDialog();
    void showKeyMappingDialog();
    void showEmbeddedDialog (std::unique_ptr<juce::AlertWindow>, std::function<void (int)>);
    void finishEmbeddedDialog (int);
    void showTransformDialog (Transform);
    void runTransform (Transform, double amount, float secondary = 0.0f);
    void showNoteProperties (Id);
    void chooseFile (int channel, bool plugin, const juce::File& initialDirectory = {});
    void exportMidi();
    void importMidi();
    void saveScore();
    void loadScore();
    void renderStems();
    void stretchSelection (double factor);
    void showStretchDialog();
    void commitTempoEditor();
    void updateTempoEditor();
    void saveKeyMappings();
    void loadKeyMappings();
    void addDefaultMappings();
    static void externalMidiDragFinished();
    bool dispatchConfiguredCommand (const juce::KeyPress&);
    bool textEditorHasFocus() const;
    static juce::String toolName (Tool);
    static juce::String transformName (Transform);

    JUCE_DECLARE_NON_COPYABLE_WITH_LEAK_DETECTOR (PrismEditor)
};

} // namespace prism
