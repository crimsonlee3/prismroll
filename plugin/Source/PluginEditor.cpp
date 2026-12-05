#include "PluginEditor.h"

using namespace juce;

namespace
{
const Colour bg { 0xff15171c }, panel { 0xff1f232b }, panelHi { 0xff2a2f3a }, text { 0xffe8eaf0 },
             dim { 0xff8a92a3 }, accent { 0xff5b8cff }, rec { 0xffff4d5e }, good { 0xff3ddc97 }, warn { 0xffffb84d };

Colour partColour (int i)
{
    static const uint32 c[] = { 0xff5b8cff, 0xffff7a59, 0xff3ddc97, 0xffc77dff, 0xffffc94d,
                                0xff4dd6ff, 0xffff5fa2, 0xffa3e635, 0xfff97316, 0xff94a3b8 };
    return Colour (c[(size_t) i % 10]);
}

String noteName (int n) { return MidiMessage::getMidiNoteName (n, true, true, 3); }

void styleLabel (Label& l, float size, Colour c, bool bold = false)
{
    l.setFont (FontOptions (size, bold ? Font::bold : Font::plain));
    l.setColour (Label::textColourId, c);
}
} // namespace

//==============================================================================
TrueMIDIEditor::PartRow::PartRow (TrueMIDIEditor& o, int i, String n, String d, File m, Colour c, bool canMute)
    : owner (o), index (i), name (std::move (n)), detail (std::move (d)), midi (std::move (m)), colour (c)
{
    if (canMute)
    {
        addAndMakeVisible (muteButton);
        muteButton.setClickingTogglesState (true);
        muteButton.setTooltip ("Mute this part in the preview");
        muteButton.setColour (TextButton::buttonOnColourId, warn.darker (0.3f));
        muteButton.onClick = [this]
        { owner.proc.getPreview().setMuted (index, muteButton.getToggleState()); };
    }
    setMouseCursor (MouseCursor::DraggingHandCursor);
}

void TrueMIDIEditor::PartRow::paint (Graphics& g)
{
    auto r = getLocalBounds().toFloat().reduced (2, 2);
    g.setColour (isMouseOver (true) ? panelHi : panel);
    g.fillRoundedRectangle (r, 6);
    g.setColour (colour);
    g.fillRoundedRectangle (r.removeFromLeft (6), 3);

    auto t = getLocalBounds().reduced (14, 4).withTrimmedRight (muteButton.isVisible() ? 110 : 80);
    g.setColour (text);
    g.setFont (FontOptions (14.0f, Font::bold));
    g.drawText (name, t.removeFromTop (t.getHeight() / 2), Justification::bottomLeft, true);
    g.setColour (dim);
    g.setFont (FontOptions (12.0f));
    g.drawText (detail, t, Justification::topLeft, true);

    // drag handle
    auto h = getLocalBounds().removeFromRight (72).reduced (8, 10).toFloat();
    g.setColour (colour.withAlpha (0.18f));
    g.fillRoundedRectangle (h, 5);
    g.setColour (colour.brighter (0.4f));
    g.setFont (FontOptions (12.0f, Font::bold));
    g.drawText ("MIDI  >>", h, Justification::centred);
}

void TrueMIDIEditor::PartRow::resized()
{
    muteButton.setBounds (getWidth() - 72 - 34, (getHeight() - 24) / 2, 28, 24);
}

void TrueMIDIEditor::PartRow::mouseDown (const MouseEvent&) { dragStarted = false; }

void TrueMIDIEditor::PartRow::mouseDrag (const MouseEvent& e)
{
    if (dragStarted || e.getDistanceFromDragStart() < 6 || ! midi.existsAsFile())
        return;
    dragStarted = true;
    DragAndDropContainer::performExternalDragDropOfFiles ({ midi.getFullPathName() }, false, this);
}

//==============================================================================
TrueMIDIEditor::TrueMIDIEditor (TrueMIDIProcessor& p) : AudioProcessorEditor (&p), proc (p)
{
    setSize (880, 720);
    setResizable (true, true);
    setResizeLimits (720, 520, 1600, 1200);

    getLookAndFeel().setColour (ComboBox::backgroundColourId, panel);
    getLookAndFeel().setColour (ComboBox::outlineColourId, panelHi);
    getLookAndFeel().setColour (TextButton::buttonColourId, panelHi);
    getLookAndFeel().setColour (TextEditor::backgroundColourId, panel);
    getLookAndFeel().setColour (TextEditor::outlineColourId, panelHi);
    getLookAndFeel().setColour (ProgressBar::backgroundColourId, panel);
    getLookAndFeel().setColour (ProgressBar::foregroundColourId, accent);

    title.setText ("TrueMIDI", dontSendNotification);
    styleLabel (title, 22.0f, text, true);
    styleLabel (statusText, 12.0f, dim);
    addAndMakeVisible (title);
    addAndMakeVisible (statusText);
    stopEngineButton.setTooltip ("Stops the background engine to free memory and CPU. It starts again when you "
                                 "transcribe. It also stops by itself after 10 minutes without work.");
    stopEngineButton.onClick = [this] { proc.stopEngine(); };
    addAndMakeVisible (stopEngineButton);

    // --- settings
    engineBox.addItem ("Engine: Auto (best available)", 1);
    engineBox.addItem ("Engine: MuScriptor (multi-instrument)", 2);
    engineBox.addItem ("Engine: Classic (stems + Basic Pitch)", 3);
    engineBox.onChange = [this]
    {
        const char* ids[] = { "auto", "muscriptor", "classic" };
        proc.options.engine = ids[jlimit (0, 2, engineBox.getSelectedId() - 1)];
    };
    modelBox.addItem ("Model: Small (fast)", 1);
    modelBox.addItem ("Model: Medium", 2);
    modelBox.addItem ("Model: Large (best, slow)", 3);
    modelBox.onChange = [this]
    {
        const char* ids[] = { "small", "medium", "large" };
        proc.options.modelSize = ids[jlimit (0, 2, modelBox.getSelectedId() - 1)];
    };
    quantizeSlider.setRange (0, 100, 1);
    quantizeSlider.setTextValueSuffix ("%");
    quantizeSlider.setSliderStyle (Slider::LinearHorizontal);
    quantizeSlider.setTextBoxStyle (Slider::TextBoxRight, false, 48, 20);
    quantizeSlider.onValueChange = [this] { proc.options.quantize = (float) quantizeSlider.getValue() / 100.0f; };
    quantizeLabel.setText ("Quantize", dontSendNotification);
    styleLabel (quantizeLabel, 12.0f, dim);
    alignToggle.onClick = [this] { proc.options.alignToDaw = alignToggle.getToggleState(); };
    alignToggle.setTooltip ("On: MIDI uses the DAW tempo with bar 1 at the start of the audio, so it lines up "
                            "when dropped where the audio starts. Off: keeps the song's own tempo map.");
    autoToggle.onClick = [this] { proc.autoTranscribe = autoToggle.getToggleState(); };
    velocityToggle.onClick = [this] { proc.options.estimateVelocity = velocityToggle.getToggleState(); };
    instrumentsEditor.setTextToShowWhenEmpty ("Optional: only these instruments, e.g. acoustic_piano, electric_bass, drums", dim);
    instrumentsEditor.onTextChange = [this]
    {
        auto list = StringArray::fromTokens (instrumentsEditor.getText(), ",", "");
        list.trim();
        list.removeEmptyStrings();
        proc.options.instruments = list;
    };
    tokenEditor.setPasswordCharacter ((juce_wchar) 0x2022);
    tokenEditor.setTextToShowWhenEmpty ("Hugging Face token (hf_...)", dim);
    saveTokenButton.setTooltip ("Unlocks the MuScriptor model. Get a token at huggingface.co/settings/tokens "
                                "after accepting the license on huggingface.co/MuScriptor/muscriptor-medium");
    saveTokenButton.onClick = [this]
    {
        if (tokenEditor.getText().trim().isNotEmpty())
        {
            proc.saveHfToken (tokenEditor.getText());
            tokenEditor.clear();
        }
    };
    addAndMakeVisible (tokenEditor);
    addAndMakeVisible (saveTokenButton);

    for (Component* c : { (Component*) &engineBox, (Component*) &modelBox, (Component*) &quantizeSlider,
                          (Component*) &quantizeLabel, (Component*) &alignToggle, (Component*) &autoToggle,
                          (Component*) &velocityToggle, (Component*) &instrumentsEditor })
        addAndMakeVisible (c);

    // --- input
    browseButton.onClick = [this] { chooseFile(); };
    recordButton.onClick = [this]
    {
        if (proc.isRecording()) proc.stopRecording();
        else proc.startRecording();
    };
    armToggle.onClick = [this] { proc.setArmed (armToggle.getToggleState()); };
    armToggle.setTooltip ("Starts recording when you press play in the DAW and transcribes when you stop.");
    transcribeButton.onClick = [this] { proc.transcribe (proc.getLastInput()); };
    transcribeButton.setTooltip ("Run the last file again with the current settings");
    styleLabel (recLabel, 13.0f, dim);
    for (Component* c : { (Component*) &browseButton, (Component*) &recordButton, (Component*) &armToggle,
                          (Component*) &transcribeButton, (Component*) &recLabel })
        addAndMakeVisible (c);

    addAndMakeVisible (progressBar);
    progressBar.setPercentageDisplay (false);
    styleLabel (progressText, 12.0f, dim);
    addAndMakeVisible (progressText);

    // --- results
    for (auto* l : { &keyValue, &bpmValue, &meterValue, &engineValue })
    {
        styleLabel (*l, 15.0f, text, true);
        addAndMakeVisible (l);
    }
    styleLabel (warningText, 12.0f, warn);
    warningText.setJustificationType (Justification::topLeft);
    addAndMakeVisible (warningText);

    previewSourceBox.addItem ("Hear: MIDI", 1);
    previewSourceBox.addItem ("Hear: Original", 2);
    previewSourceBox.addItem ("Hear: Both", 3);
    previewSourceBox.setSelectedId (1, dontSendNotification);
    previewSourceBox.onChange = [this]
    { proc.getPreview().setSource ((PreviewPlayer::Source) (previewSourceBox.getSelectedId() - 1)); };
    playButton.onClick = [this] { proc.getPreview().setPlaying (! proc.getPreview().isPlaying()); };
    openFolderButton.onClick = [this]
    {
        auto dir = proc.getResult().outputDir;
        (dir.isDirectory() ? dir : TrueMIDIProcessor::outputRoot()).startAsProcess();
    };
    for (Component* c : { (Component*) &previewSourceBox, (Component*) &playButton, (Component*) &openFolderButton })
        addAndMakeVisible (c);

    partsViewport.setViewedComponent (&partsHolder, false);
    partsViewport.setScrollBarsShown (true, false);
    addAndMakeVisible (partsViewport);

    syncOptionsToControls();
    proc.addChangeListener (this);
    refreshInfo();
    rebuildParts();
    startTimerHz (15);
}

TrueMIDIEditor::~TrueMIDIEditor()
{
    proc.removeChangeListener (this);
}

void TrueMIDIEditor::syncOptionsToControls()
{
    auto& o = proc.options;
    engineBox.setSelectedId (o.engine == "muscriptor" ? 2 : o.engine == "classic" ? 3 : 1, dontSendNotification);
    modelBox.setSelectedId (o.modelSize == "small" ? 1 : o.modelSize == "large" ? 3 : 2, dontSendNotification);
    quantizeSlider.setValue (o.quantize * 100.0, dontSendNotification);
    alignToggle.setToggleState (o.alignToDaw, dontSendNotification);
    velocityToggle.setToggleState (o.estimateVelocity, dontSendNotification);
    autoToggle.setToggleState (proc.autoTranscribe, dontSendNotification);
    armToggle.setToggleState (proc.isArmed(), dontSendNotification);
    instrumentsEditor.setText (o.instruments.joinIntoString (", "), dontSendNotification);
}

//==============================================================================
void TrueMIDIEditor::paint (Graphics& g)
{
    g.fillAll (bg);

    // status dot
    g.setColour (statusColour);
    g.fillEllipse (statusText.getX() - 14.0f, statusText.getBounds().getCentreY() - 4.0f, 8.0f, 8.0f);

    // drop zone
    auto d = dropArea.toFloat();
    g.setColour (dragOver ? accent.withAlpha (0.15f) : panel);
    g.fillRoundedRectangle (d, 10);
    Path border;
    border.addRoundedRectangle (d.reduced (1), 10);
    PathStrokeType stroke (1.5f);
    const float dashes[] = { 6.0f, 5.0f };
    Path dashed;
    stroke.createDashedStroke (dashed, border, dashes, 2);
    g.setColour (dragOver ? accent : dim.withAlpha (0.6f));
    g.fillPath (dashed);
    g.setColour (text);
    g.setFont (FontOptions (16.0f, Font::bold));
    g.drawText ("Drop audio or MIDI here", d.withTrimmedBottom (d.getHeight() * 0.45f), Justification::centredBottom);
    g.setColour (dim);
    g.setFont (FontOptions (12.0f));
    g.drawText ("WAV, AIFF, MP3, FLAC, M4A, MID  -  or drag a clip from your DAW",
                d.withTrimmedTop (d.getHeight() * 0.58f), Justification::centredTop);

    // info panel
    g.setColour (panel);
    g.fillRoundedRectangle (infoArea.toFloat(), 10);
    g.setColour (dim);
    g.setFont (FontOptions (11.0f));
    auto cols = infoArea.reduced (14, 10);
    const int w = cols.getWidth() / 4;
    for (auto* s : { "KEY", "TEMPO", "TIME SIG", "ENGINE" })
        g.drawText (s, cols.removeFromLeft (w).removeFromTop (14), Justification::left);

    g.setColour (dim);
    g.setFont (FontOptions (12.0f, Font::bold));
    g.drawText ("PARTS  -  drag a row onto a track", partsViewport.getBounds().translated (0, -20).withHeight (18),
                Justification::left);
}

void TrueMIDIEditor::resized()
{
    auto r = getLocalBounds().reduced (16);

    auto header = r.removeFromTop (34);
    title.setBounds (header.removeFromLeft (140));
    stopEngineButton.setBounds (header.removeFromRight (110).reduced (0, 4));
    statusText.setBounds (header.removeFromLeft (420).withTrimmedLeft (20));

    r.removeFromTop (6);
    auto settings = r.removeFromTop (28);
    engineBox.setBounds (settings.removeFromLeft (260));
    settings.removeFromLeft (8);
    modelBox.setBounds (settings.removeFromLeft (170));
    settings.removeFromLeft (12);
    quantizeLabel.setBounds (settings.removeFromLeft (62));
    quantizeSlider.setBounds (settings);

    r.removeFromTop (6);
    auto toggles = r.removeFromTop (24);
    alignToggle.setBounds (toggles.removeFromLeft (190));
    autoToggle.setBounds (toggles.removeFromLeft (240));
    velocityToggle.setBounds (toggles.removeFromLeft (170));
    r.removeFromTop (6);
    auto row = r.removeFromTop (26);
    saveTokenButton.setBounds (row.removeFromRight (110));
    row.removeFromRight (6);
    tokenEditor.setBounds (row.removeFromRight (220));
    row.removeFromRight (10);
    instrumentsEditor.setBounds (row);

    r.removeFromTop (12);
    auto top = r.removeFromTop (150);
    auto left = top.removeFromLeft (top.getWidth() / 2 - 6);
    top.removeFromLeft (12);
    dropArea = left;

    auto controls = top;
    auto row1 = controls.removeFromTop (32);
    recordButton.setBounds (row1.removeFromLeft (120));
    row1.removeFromLeft (8);
    recLabel.setBounds (row1);
    controls.removeFromTop (6);
    armToggle.setBounds (controls.removeFromTop (26));
    controls.removeFromTop (6);
    auto row3 = controls.removeFromTop (30);
    browseButton.setBounds (row3.removeFromLeft (row3.getWidth() / 2 - 4));
    row3.removeFromLeft (8);
    transcribeButton.setBounds (row3);
    controls.removeFromTop (8);
    progressBar.setBounds (controls.removeFromTop (10));
    progressText.setBounds (controls.removeFromTop (22));

    r.removeFromTop (12);
    infoArea = r.removeFromTop (58);
    auto vals = infoArea.reduced (14, 10).withTrimmedTop (16);
    const int w = vals.getWidth() / 4;
    keyValue.setBounds (vals.removeFromLeft (w));
    bpmValue.setBounds (vals.removeFromLeft (w));
    meterValue.setBounds (vals.removeFromLeft (w));
    engineValue.setBounds (vals);

    r.removeFromTop (4);
    warningText.setBounds (r.removeFromTop (warningText.getText().isEmpty() ? 0 : 34));

    auto bottom = r.removeFromBottom (32);
    playButton.setBounds (bottom.removeFromLeft (130));
    bottom.removeFromLeft (8);
    previewSourceBox.setBounds (bottom.removeFromLeft (150));
    openFolderButton.setBounds (bottom.removeFromRight (120));

    r.removeFromBottom (8);
    r.removeFromTop (22);
    partsViewport.setBounds (r);
    partsHolder.setSize (r.getWidth() - (partsViewport.isVerticalScrollBarShown() ? 10 : 0), rows.size() * 52);
    for (int i = 0; i < rows.size(); ++i)
        rows[i]->setBounds (0, i * 52, partsHolder.getWidth(), 50);
}

//==============================================================================
bool TrueMIDIEditor::isSupported (const File& f)
{
    return f.hasFileExtension ("wav;aif;aiff;mp3;flac;ogg;m4a;mid;midi");
}

bool TrueMIDIEditor::isInterestedInFileDrag (const StringArray& files)
{
    for (auto& f : files)
        if (isSupported (File (f)))
            return true;
    return false;
}

void TrueMIDIEditor::fileDragEnter (const StringArray&, int, int) { dragOver = true; repaint(); }
void TrueMIDIEditor::fileDragExit (const StringArray&) { dragOver = false; repaint(); }

void TrueMIDIEditor::filesDropped (const StringArray& files, int, int)
{
    dragOver = false;
    repaint();
    for (auto& f : files)
        if (isSupported (File (f)))
        {
            proc.transcribe (File (f));
            return;
        }
}

void TrueMIDIEditor::chooseFile()
{
    chooser = std::make_unique<FileChooser> ("Choose audio or MIDI", File(), "*.wav;*.aif;*.aiff;*.mp3;*.flac;*.ogg;*.m4a;*.mid;*.midi");
    chooser->launchAsync (FileBrowserComponent::openMode | FileBrowserComponent::canSelectFiles,
                          [this] (const FileChooser& fc)
                          {
                              auto f = fc.getResult();
                              if (f.existsAsFile())
                                  proc.transcribe (f);
                          });
}

//==============================================================================
void TrueMIDIEditor::changeListenerCallback (ChangeBroadcaster*)
{
    refreshInfo();
    rebuildParts();
}

void TrueMIDIEditor::refreshInfo()
{
    auto& r = proc.getResult();
    if (r.ok)
    {
        keyValue.setText (r.key + (r.relativeKey.isNotEmpty() ? "  (" + r.relativeKey + ")" : String()), dontSendNotification);
        String bpm = String (r.bpm, 1) + " BPM";
        if (r.usedDawTempo && r.detectedBpm > 0 && std::abs (r.detectedBpm - r.bpm) > 0.05)
            bpm << "  (heard " << String (r.detectedBpm, 1) << ")";
        bpmValue.setText (bpm, dontSendNotification);
        meterValue.setText (r.beatsPerBar > 0 ? String (r.beatsPerBar) + "/4" : "4/4", dontSendNotification);
        auto eng = r.engineUsed.startsWith ("muscriptor") ? "MuScriptor " + r.engineUsed.fromFirstOccurrenceOf ("-", false, false)
                 : r.engineUsed.startsWith ("demucs") ? String ("Stems + Basic Pitch")
                 : r.engineUsed.startsWith ("midi") ? String ("MIDI file")
                 : String ("Basic Pitch");
        engineValue.setText (eng, dontSendNotification);
        warningText.setText (r.warnings.joinIntoString ("\n"), dontSendNotification);
    }
    else
    {
        for (auto* l : { &keyValue, &bpmValue, &meterValue, &engineValue })
            l->setText ("-", dontSendNotification);
        warningText.setText (r.error, dontSendNotification);
    }
    armToggle.setToggleState (proc.isArmed(), dontSendNotification);
    resized();
}

void TrueMIDIEditor::rebuildParts()
{
    auto& r = proc.getResult();
    if (r.ok && r.parts.size() == shownResultParts && r.outputDir == shownOutputDir)
        return;
    shownResultParts = r.ok ? r.parts.size() : -1;
    shownOutputDir = r.outputDir;

    rows.clear();
    if (r.ok)
    {
        if (r.allParts.existsAsFile() && r.parts.size() > 1)
            rows.add (new PartRow (*this, -1, "All parts", String (r.parts.size()) + " instruments, one track each",
                                   r.allParts, Colours::white, false));
        for (int i = 0; i < r.parts.size(); ++i)
        {
            auto& p = r.parts.getReference (i);
            String detail = String (p.notes) + (p.isDrum ? " hits" : " notes");
            if (! p.isDrum && p.highNote > 0)
                detail << "  -  " << noteName (p.lowNote) << " to " << noteName (p.highNote);
            rows.add (new PartRow (*this, i, p.name, detail, p.midi, partColour (i), true));
        }
    }
    for (auto* row : rows)
        partsHolder.addAndMakeVisible (row);
    resized();
}

void TrueMIDIEditor::timerCallback()
{
    auto snap = proc.getEngineSnapshot();
    using S = EngineClient::Status;
    String status;
    switch (snap.status)
    {
        case S::ready:    statusColour = good;   status = snap.muscriptorInstalled ? "Engine ready" : "Engine ready (classic only)"; break;
        case S::busy:     statusColour = accent; status = "Working..."; break;
        case S::starting: statusColour = warn;   status = "Starting engine..."; break;
        case S::sleeping: statusColour = dim;    status = "Engine asleep - starts when you transcribe"; break;
        case S::offline:  statusColour = rec;    status = "Engine offline - " + snap.message; break;
        default:          statusColour = Colours::grey; status = "Connecting..."; break;
    }
    if (proc.getHostBpm() > 0)
        status << "   |   DAW " << String (proc.getHostBpm(), 1) << " BPM";
    statusText.setText (status, dontSendNotification);

    progressValue = snap.jobRunning ? jmax (0.02, (double) snap.progress) : (proc.getResult().ok ? 1.0 : 0.0);
    progressText.setText (snap.jobRunning ? snap.message
                                          : (proc.getResult().ok ? "Done - " + proc.getResult().input.getFileName()
                                                                 : String ("Drop a file, record, or arm and press play")),
                          dontSendNotification);
    transcribeButton.setEnabled (! snap.jobRunning && proc.getLastInput().existsAsFile());
    stopEngineButton.setEnabled (snap.status == S::ready && ! snap.jobRunning);
    browseButton.setEnabled (! snap.jobRunning);

    const bool recNow = proc.isRecording();
    recordButton.setButtonText (recNow ? "Stop" : "Record");
    recordButton.setColour (TextButton::buttonColourId, recNow ? rec : panelHi);
    if (recNow)
        recLabel.setText ("Recording  " + String (proc.getRecordedSeconds(), 1) + " s", dontSendNotification);
    else if (proc.isArmed())
        recLabel.setText ("Armed - press play in your DAW", dontSendNotification);
    else
        recLabel.setText ("Plays through this track's input", dontSendNotification);

    switch (snap.tokenState)
    {
        case 1:  saveTokenButton.setButtonText ("Saving..."); break;
        case 2:  saveTokenButton.setButtonText ("Token saved"); break;
        case 3:  saveTokenButton.setButtonText ("Try again"); break;
        default: saveTokenButton.setButtonText ("Save token"); break;
    }
    saveTokenButton.setTooltip (snap.tokenMessage.isNotEmpty() ? snap.tokenMessage
                                                               : String ("Unlocks the MuScriptor model"));
    if (snap.tokenState == 3 && ! snap.jobRunning)
        progressText.setText ("Token problem: " + snap.tokenMessage, dontSendNotification);
    else if (snap.tokenState == 2 && ! snap.jobRunning && ! proc.getResult().ok)
        progressText.setText (snap.tokenMessage, dontSendNotification);

    playButton.setButtonText (proc.getPreview().isPlaying() ? "Stop preview" : "Play preview");
    playButton.setEnabled (proc.getResult().ok);
    repaint (statusText.getBounds().withX (0).withWidth (statusText.getRight()));
}
