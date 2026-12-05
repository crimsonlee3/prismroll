#pragma once
#include <JuceHeader.h>
#include "PluginProcessor.h"

class TrueMIDIEditor : public juce::AudioProcessorEditor,
                       public juce::FileDragAndDropTarget,
                       private juce::ChangeListener,
                       private juce::Timer
{
public:
    explicit TrueMIDIEditor (TrueMIDIProcessor&);
    ~TrueMIDIEditor() override;

    void paint (juce::Graphics&) override;
    void resized() override;

    bool isInterestedInFileDrag (const juce::StringArray& files) override;
    void fileDragEnter (const juce::StringArray&, int, int) override;
    void fileDragExit (const juce::StringArray&) override;
    void filesDropped (const juce::StringArray& files, int, int) override;

    /** A draggable row for one MIDI part. */
    class PartRow : public juce::Component
    {
    public:
        PartRow (TrueMIDIEditor& owner, int index, juce::String name, juce::String detail,
                 juce::File midi, juce::Colour colour, bool canMute);
        void paint (juce::Graphics&) override;
        void resized() override;
        void mouseDown (const juce::MouseEvent&) override;
        void mouseDrag (const juce::MouseEvent&) override;
        void mouseEnter (const juce::MouseEvent&) override { repaint(); }
        void mouseExit (const juce::MouseEvent&) override { repaint(); }

        juce::TextButton muteButton { "M" };

    private:
        TrueMIDIEditor& owner;
        int index;
        juce::String name, detail;
        juce::File midi;
        juce::Colour colour;
        bool dragStarted = false;
    };

private:
    void changeListenerCallback (juce::ChangeBroadcaster*) override;
    void timerCallback() override;
    void rebuildParts();
    void refreshInfo();
    void syncOptionsToControls();
    void chooseFile();
    static bool isSupported (const juce::File&);

    TrueMIDIProcessor& proc;

    juce::Label title, statusText;
    juce::Colour statusColour { juce::Colours::grey };

    juce::ComboBox engineBox, modelBox, previewSourceBox;
    juce::Slider quantizeSlider;
    juce::Label quantizeLabel;
    juce::ToggleButton alignToggle { "Line up with DAW tempo" }, autoToggle { "Transcribe when recording stops" },
                       velocityToggle { "Velocity from audio" };
    juce::TextEditor instrumentsEditor, tokenEditor;
    juce::TextButton saveTokenButton { "Save token" };

    juce::TextButton browseButton { "Choose file..." }, recordButton { "Record" }, transcribeButton { "Transcribe again" },
                     playButton { "Play preview" }, openFolderButton { "Show files" },
                     stopEngineButton { "Stop engine" };
    juce::ToggleButton armToggle { "Record when DAW plays" };
    juce::Label recLabel;

    double progressValue = 0;
    juce::ProgressBar progressBar { progressValue };
    juce::Label progressText;

    juce::Label keyValue, bpmValue, meterValue, engineValue, warningText;
    juce::Rectangle<int> dropArea, infoArea;
    bool dragOver = false;

    juce::Viewport partsViewport;
    juce::Component partsHolder;
    juce::OwnedArray<PartRow> rows;
    int shownResultParts = -1;
    juce::File shownOutputDir;

    std::unique_ptr<juce::FileChooser> chooser;
    juce::TooltipWindow tooltipWindow { this, 600 };

    JUCE_DECLARE_NON_COPYABLE_WITH_LEAK_DETECTOR (TrueMIDIEditor)
};
