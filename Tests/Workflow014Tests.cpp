#include "PluginProcessor.h"
#include "PluginEditor.h"
#include <algorithm>
#include <cmath>
#include <iostream>
#include <stdexcept>

static void check(bool v, const char* m) { if (!v) throw std::runtime_error(m); }
namespace prism {
struct EditorTestAccess {
    static void refresh(PrismEditor& e) { e.timerCallback(); }
    static juce::Point<float> point(PrismEditor& e, const Note& n) { return {58.0f + static_cast<float>((n.start - e.viewBeat) * e.zoomX) + 10.0f, 22.0f + (e.topPitch - n.pitch) * static_cast<float>(e.rowHeight) + e.rowHeight / 2.0f}; }
    static double pixelsPerBeat(const PrismEditor& e) { return e.zoomX; }
    static double visibleBeats(const PrismEditor& e) { return (e.getWidth() - 58.0) / e.zoomX; }
    static void bars(PrismEditor& e, int n) { e.setHorizontalZoomBars(n); }
    static void select(PrismEditor& e, Id id) { e.selected.clear(); e.selected.insert(id); }
    static void clear(PrismEditor& e) { e.selected.clear(); }
    static std::size_t selected(const PrismEditor& e) { return e.selected.size(); }
    static void profile(PrismEditor& e, bool logic) { e.setShortcutProfile(logic ? PrismEditor::ShortcutProfile::logic : PrismEditor::ShortcutProfile::flStudio); }
    static void defaults(PrismEditor& e) { e.commandManager.getKeyMappings()->clearAllKeyPresses(); e.addDefaultMappings(); }
    static void finishAndShowRack(PrismEditor& e) { e.finishEmbeddedDialog(0); e.rackShown = true; e.resized(); }
};
}
static std::vector<prism::Note> notes(prism::PrismProcessor& p) { const auto d = p.getDocument(); return prism::sequence(d, d.channels[0].id)->notes; }
static void fixture(prism::PrismProcessor& p) {
    p.edit([](prism::Document& d) { auto* s = prism::sequence(d, d.channels[0].id); s->notes.clear(); for (int i = 0; i < 3; ++i) { prism::Note n; n.id = d.nextId++; n.start = i + 1.0; n.length = 0.5; n.pitch = 60 + i * 3; n.velocity = 0.8f; s->notes.push_back(n); } });
}
static juce::Component* canvas(juce::Component& e) { for (int i = 0; i < e.getNumChildComponents(); ++i) if (e.getChildComponent(i)->getHeight() > 300) return e.getChildComponent(i); return nullptr; }
static juce::MouseEvent mouse(juce::Component& c, juce::Point<float> pt, juce::Point<float> down, int mods, bool dragged = false) { auto t = juce::Time::getCurrentTime(); return {juce::Desktop::getInstance().getMainMouseSource(), pt, juce::ModifierKeys(mods), 1, 0, 0, 0, 0, &c, &c, t, down, t, 1, dragged}; }
struct Fixture {
    Fixture() { fixture(p); owner.reset(p.createEditorIfNeeded()); e = dynamic_cast<prism::PrismEditor*>(owner.get()); check(e, "Native editor missing"); }
    ~Fixture() { p.editorBeingDeleted(owner.get()); owner.reset(); }
    prism::PrismProcessor p; std::unique_ptr<juce::AudioProcessorEditor> owner; prism::PrismEditor* e = nullptr;
};
static void testBarFitAndTranspose() {
    Fixture f; auto& e = *f.e;
    check(std::abs(prism::EditorTestAccess::visibleBeats(e) - 16.0) < 1e-5, "First-open grid does not fit four complete bars");
    for (int bars : {2, 1, 8, 16, 4}) { prism::EditorTestAccess::bars(e, bars); check(std::abs(prism::EditorTestAccess::visibleBeats(e) - bars * 4.0) < 1e-5, "Discrete horizontal fit does not fill the requested bars"); }
    e.setSize(1400, 780); check(std::abs(prism::EditorTestAccess::visibleBeats(e) - 16.0) < 1e-5, "Resize lost the four-bar fit");
    auto before = notes(f.p); prism::EditorTestAccess::select(e, before[1].id); prism::EditorTestAccess::profile(e, false); prism::EditorTestAccess::defaults(e);
    check(e.keyPressed(juce::KeyPress(juce::KeyPress::upKey, juce::ModifierKeys::shiftModifier, 0)), "FL semitone shortcut escaped"); auto moved = notes(f.p);
    check(moved[1].pitch == before[1].pitch + 1 && moved[0].pitch == before[0].pitch && moved[2].pitch == before[2].pitch, "Semitone moved unselected notes or wrong interval"); f.p.undo(); prism::EditorTestAccess::refresh(e);
    for (int mod : {juce::ModifierKeys::ctrlModifier, juce::ModifierKeys::commandModifier}) {
        check(e.keyPressed(juce::KeyPress(juce::KeyPress::upKey, mod, 0)), "FL octave shortcut escaped"); check(notes(f.p)[1].pitch == before[1].pitch + 12, "FL octave interval wrong"); f.p.undo(); prism::EditorTestAccess::refresh(e);
    }
    prism::EditorTestAccess::profile(e, true); prism::EditorTestAccess::defaults(e);
    check(e.keyPressed(juce::KeyPress(juce::KeyPress::downKey, juce::ModifierKeys::altModifier, 0)), "Logic semitone shortcut escaped"); check(notes(f.p)[1].pitch == before[1].pitch - 1, "Logic semitone interval wrong"); f.p.undo(); prism::EditorTestAccess::refresh(e);
    check(e.keyPressed(juce::KeyPress(juce::KeyPress::downKey, juce::ModifierKeys::altModifier | juce::ModifierKeys::shiftModifier, 0)), "Logic octave shortcut escaped"); check(notes(f.p)[1].pitch == before[1].pitch - 12, "Logic octave interval wrong"); f.p.undo(); prism::EditorTestAccess::refresh(e);
    prism::EditorTestAccess::profile(e, false); prism::EditorTestAccess::clear(e);
    check(e.perform(juce::ApplicationCommandTarget::InvocationInfo(prism::PrismEditor::transposeSemitoneDownCommand)), "Transpose-all command unavailable"); auto all = notes(f.p); for (std::size_t i = 0; i < all.size(); ++i) check(all[i].pitch == before[i].pitch - 1, "No-selection transpose did not apply to active score");
}
static void testFourMarqueeDirectionsAndVelocityPaint() {
    Fixture f; auto& e = *f.e; auto* c = canvas(e); check(c, "Piano-roll canvas missing"); const auto original = notes(f.p);
    float minX = 10000, minY = 10000, maxX = 0, maxY = 0;
    for (const auto& n : original) { const auto p = prism::EditorTestAccess::point(e, n); minX = std::min(minX, p.x - 12); minY = std::min(minY, p.y - 12); maxX = std::max(maxX, p.x + 35); maxY = std::max(maxY, p.y + 12); }
    const std::array<juce::Point<float>,4> corners{{{minX,minY},{maxX,minY},{minX,maxY},{maxX,maxY}}};
    for (int i = 0; i < 4; ++i) { const auto a = corners[static_cast<std::size_t>(i)], b = corners[static_cast<std::size_t>(3-i)]; prism::EditorTestAccess::clear(e); const int mods = juce::ModifierKeys::leftButtonModifier | juce::ModifierKeys::ctrlModifier; c->mouseDown(mouse(*c,a,a,mods)); c->mouseDrag(mouse(*c,b,a,mods,true)); c->mouseUp(mouse(*c,b,a,0,true)); check(prism::EditorTestAccess::selected(e) == original.size(), "Marquee failed for a reverse drag direction"); }
    prism::EditorTestAccess::clear(e); const float left = prism::EditorTestAccess::point(e, original.front()).x - 25; const float right = prism::EditorTestAccess::point(e, original.back()).x + 12;
    const juce::Point<float> a(left, static_cast<float>(c->getHeight()-76)), b(right, static_cast<float>(c->getHeight()-18)); const int mods = juce::ModifierKeys::leftButtonModifier;
    c->mouseDown(mouse(*c,a,a,mods)); c->mouseDrag(mouse(*c,b,a,mods,true)); c->mouseUp(mouse(*c,b,a,0,true)); const auto painted = notes(f.p);
    check(painted[0].velocity > painted[1].velocity && painted[1].velocity > painted[2].velocity, "Fast velocity sweep missed stems or did not interpolate pointer height"); check(painted[2].velocity < 0.4f, "Velocity sweep did not lower the final note");
    f.p.undo(); const auto undone = notes(f.p); for (std::size_t i = 0; i < undone.size(); ++i) check(std::abs(undone[i].velocity - original[i].velocity) < 1e-6f, "Velocity sweep was not one undo transaction");
}
static juce::File wavFixture(const juce::File& folder, const char* name, float gain) {
    const auto file = folder.getChildFile(name); file.deleteFile(); juce::WavAudioFormat format; auto stream = file.createOutputStream(); check(stream != nullptr,"WAV fixture stream failed");
    std::unique_ptr<juce::AudioFormatWriter> writer(format.createWriterFor(stream.release(),48000,2,24,{},0)); check(writer != nullptr,"WAV fixture writer failed"); juce::AudioBuffer<float> b(2,512); for(int i=0;i<512;++i) b.setSample(0,i,gain),b.setSample(1,i,gain); check(writer->writeFromAudioSampleBuffer(b,0,512),"WAV fixture write failed"); writer.reset(); return file;
}
static void testSampleDropAndMusicalControls(const juce::File& folder) {
    Fixture f; auto& e = *f.e; const auto first = wavFixture(folder,"drop-kick.wav",0.1f), second = wavFixture(folder,"drop-clap.wav",0.2f);
    auto* target = dynamic_cast<juce::FileDragAndDropTarget*>(&e); check(target != nullptr,"Native editor has no external-file target"); juce::StringArray paths{first.getFullPathName()}; check(target->isInterestedInFileDrag(paths),"WAV file drop was rejected"); target->filesDropped(paths,125,35); auto d = f.p.getDocument(); check(d.channels.size()==2 && d.channels.back().sample && d.channels.back().sample->sourcePath==first.getFullPathName().toStdString(),"Add-area WAV drop did not create a playable sample row");
    paths.clear(); paths.add(second.getFullPathName()); target->filesDropped(paths,90,70); d=f.p.getDocument(); check(d.channels.size()==2 && d.channels[0].sample && d.channels[0].sample->sourcePath==second.getFullPathName().toStdString(),"Existing-row WAV drop did not replace its sample");
    auto command = [&](const char* name) { juce::Array<juce::CommandID> ids; e.getAllCommands(ids); for(auto id:ids){juce::ApplicationCommandInfo info(id);e.getCommandInfo(id,info);if(info.shortName==name){check(e.perform(juce::ApplicationCommandTarget::InvocationInfo(id)),"Tool command failed");return;}} throw std::runtime_error("Tool action missing"); };
    command("Chopper"); juce::AlertWindow* alert=nullptr; for(int i=0;i<e.getNumChildComponents();++i) if(auto* a=dynamic_cast<juce::AlertWindow*>(e.getChildComponent(i))) alert=a; check(alert!=nullptr,"Contained chopper dialog missing");
    int musicalSliders=0; const auto walk = [&](auto&& self,juce::Component& component)->void{if(auto* s=dynamic_cast<juce::Slider*>(&component)){const auto text=s->getTextFromValue(s->getValue());if(text.contains("1/")||text.contains("beat"))++musicalSliders;} for(int i=0;i<component.getNumChildComponents();++i)self(self,*component.getChildComponent(i));}; walk(walk,*alert); check(musicalSliders>0,"Chopper still lacks a musical-rate slider"); alert->exitModalState(0);
#if JUCE_MODAL_LOOPS_PERMITTED
    juce::MessageManager::getInstance()->runDispatchLoopUntil(25);
#endif
    prism::EditorTestAccess::finishAndShowRack(e);
    const auto image=e.createComponentSnapshot(e.getLocalBounds(),true); const auto imageFile=folder.getChildFile("Rack-014-Preview.png");imageFile.deleteFile();auto out=imageFile.createOutputStream();juce::PNGImageFormat png;check(out&&png.writeImageToStream(image,*out),"Native updated Rack preview failed");
}
int main(int argc,char**argv) {try{juce::ScopedJuceInitialiser_GUI gui; const juce::File folder(argc>1?argv[1]:"/tmp/PrismRoll-workflow-014");folder.createDirectory();testBarFitAndTranspose();testFourMarqueeDirectionsAndVelocityPaint();testSampleDropAndMusicalControls(folder);std::cout<<"Workflow014Tests: full-bar fits, FL/Logic transposition, four-way marquee, velocity sweep, external WAV drops and musical controls passed\n";return 0;}catch(const std::exception&e){std::cerr<<"Workflow014Tests FAILED: "<<e.what()<<'\n';return 1;}}
