#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pro Wave desktop app. Pure Rust (egui/eframe) for Windows, Linux and macOS.
// Debug builds abort if the audio callback allocates (see `prowave-engine` output.rs).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod analog_ui;
mod apple_loops;
mod audio_prefs;
mod view_prefs;
mod audio_rec;
mod auto_sampler;
mod automation;
mod bench;
mod bounce;
mod channel_format;
mod clock_follow;
mod clock_in;
mod drag_drop;
mod drop_import;
mod drum_kit;
mod drum_machine_ui;
mod engine_sync;
mod event_list;
mod file_browser;
mod file_commands;
mod fl_tools_ui;
mod flex_edit;
mod freeze;
mod fonts;
mod fx_blocks;
mod fx_look;
mod fx_presets;
mod fx_ui;
mod garageband;
mod graphics;
mod groove;
mod group_editor;
mod groups;
mod hosted_plugins;
mod i18n;
mod import;
mod import_convert;
mod import_report;
mod inspector;
mod ir_files;
mod library;
mod logic_project;
mod marker_track;
mod menus;
mod midi_file;
mod midi_fx;
mod arp_ui;
mod midi_fx_ui;
mod midi_in;
mod midi_learn;
mod midi_out;
mod mixer;
#[cfg(feature = "slint-ui")]
mod slint_fx;
#[cfg(feature = "slint-ui")]
mod slint_ui;
#[cfg(feature = "slint-ui")]
mod kardeaa;
/// The picker lists Traven's analog faces by name; without the Slint feature there is no
/// face module, so the picker falls back to the plain effect names.
#[cfg(not(feature = "slint-ui"))]
mod kardeaa {
    pub(crate) fn picker_faces() -> Vec<(prowave_engine::FxKind, u8, String)> {
        Vec::new()
    }
}
#[cfg(feature = "slint-ui")]
mod egui_host;
mod embed;
mod model;
mod mtc_in;
mod musical_typing;
mod native_menu;
mod new_track_dialog;
mod note_edit;
mod palette;
mod patches;
mod pattern;
mod piano_roll;
mod plugin_manager;
mod plugin_picker;
mod plugin_status;
mod plugin_products;
mod plugins;
mod project_io;
mod project_settings;
mod quick_sampler_ui;
mod recent_files;
mod recorder;
mod recovery;
mod region_edit;
mod region_params;
mod sampler_load;
mod sampler_view;
mod score;
mod score_export;
mod scripter;
mod side_panes;
mod signature_track;
mod smart_tempo;
mod soundfonts;
mod space_designer_ui;
mod stem_import;
mod stack_dialog;
mod start_screen;
mod step_editor;
mod round3_ui;
mod stock_plugin_map;
mod stock_plugin_state;
mod sync_menu;
mod sysex;
mod takes;
mod tempo_track;
mod theme;
mod tooltips;
mod track_dialogs;
mod track_icons;
mod track_tools;
mod tracks_area;
mod transform;
mod transform_ui;
mod transport;
mod truemidi;
mod truemidi_engine;
mod truemidi_split;
mod ui_scale;
#[cfg(test)]
mod ui_test;
mod undo;
mod undo_history;
mod updater;
mod widgets;
mod window_chrome;

use model::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bottom {
    Mixer,
    PianoRoll,
}

/// The audio counters at the last frame the status line looked, so a message is written when
/// something new happens rather than on every frame. It keeps the three failures apart, which
/// sound alike but are not: a callback that ran out of time (CPU), a clip with no audio to play
/// while the disk fell behind (mid-stream gap), and a glitch the device itself reported.
#[derive(Clone, Copy, Default)]
pub struct AudioWatch {
    /// The counters when the current playback started, so the line speaks about this
    /// playback: a number that follows him from an earlier one is the complaint itself.
    base_mid_stream_gaps: u32,
    base_device_xruns: u32,
    /// What this playback has already been told about.
    shown_mid_stream_gaps: u32,
    shown_device_xruns: u32,
    /// Whether the transport was playing at the last frame, to notice the start.
    playing: bool,
    /// When the audio message was written, to clear it after the song has been quiet a while.
    status_at: f64,
}

pub struct UiState {
    pub show_mixer: bool,
    pub show_library: bool,
    pub show_inspector: bool,
    /// List Editors (the Event list on the right).
    pub show_lists: bool,
    pub lists: event_list::ListView,
    /// The MIDI recording in progress.
    pub rec: recorder::Recorder,
    /// The audio recording in progress, and the open audio input.
    pub audio_rec: audio_rec::AudioRecorder,
    /// Capture Recording was asked for.
    pub capture_cmd: bool,
    pub show_quick_help: bool,
    pub show_toolbar: bool,
    /// The Note Pad.
    pub show_notes: bool,
    /// The Loop Browser and All Files.
    pub browser: file_browser::BrowserView,
    /// Files to add to the project, from the browsers.
    pub open_paths: Vec<std::path::PathBuf>,
    /// Help > Check for Updates… was chosen.
    pub update_check: bool,
    /// Window > Minimize / Zoom / Bring All to Front, applied by the update loop.
    pub window_cmd: Option<crate::menus::WindowCmd>,
    /// The tempo being typed in the control bar (None when not editing).
    pub tempo_edit: Option<String>,
    /// The field was opened this frame, so it still needs the keyboard focus.
    pub tempo_edit_fresh: bool,
    /// Help > Check for Updates Automatically.
    pub update_auto: bool,
    pub bottom: Bottom,
    /// Last import error or engine warning, shown in the menu bar.
    pub status: Option<String>,
    pub tracks: tracks_area::TracksView,
    /// The region Edit > Cut / Copy put on the clipboard.
    pub region_clip: region_edit::RegionClip,
    pub mixer: mixer::MixerView,
    /// What Mute and Solo were last frame, so mix groups follow (see `groups.rs`).
    pub group_watch: groups::GroupWatch,
    pub inspector: inspector::InspectorView,
    pub library: library::LibraryView,
    pub piano: piano_roll::PianoView,
    /// The MIDI FX window of the selected track is open.
    pub show_midi_fx: bool,
    /// The Arpeggiator window's MIDI FX slot (track, slot), when it is open.
    pub arp_editor: Option<(usize, usize)>,
    /// The Project Settings window, with the tab it shows.
    pub settings_tab: Option<project_settings::SettingsTab>,
    /// A Track menu window (rename, colour, icon, header), when one is open.
    pub track_dialog: Option<track_dialogs::TrackDialog>,
    /// Track > Rename Selected Tracks…: the one pattern for every selected track.
    pub bulk_rename: Option<track_dialogs::BulkRename>,
    /// Track > Suggest Track Names…: the suggestions being previewed (track index, name), or
    /// None when the window is closed.
    pub smart_rename: Option<Vec<(usize, String)>>,
    /// Window > Plug-in Status: the rack's plug-ins and what the host made of them.
    pub show_plugin_status: bool,
    /// Logic's Create New Track dialog (the + above the track headers).
    pub new_track: new_track_dialog::NewTrackDialog,
    /// Track > Create Track Stack…: the dialog choosing the kind of stack.
    pub stack_dialog: stack_dialog::StackDialog,
    /// An audio file dropped on a software-instrument track: Logic's Optimized or Original
    /// question, while it is open. The track is untouched until it is answered.
    pub quick_sampler_ask: Option<drop_import::QuickSamplerAsk>,
    /// The import question (stretch / sample-rate conversion, Q21) while its dialog is open.
    pub import_ask: Option<drop_import::ImportAsk>,
    /// The stem import screen (Q24) while it is open; the project is untouched until Import.
    pub stem_import: Option<stem_import::StemImport>,
    /// Stem paths chosen in the file browser with "Import Selected" (Q24); the main loop opens
    /// the screen with the project's tempo and playhead.
    pub stem_import_paths: Option<Vec<std::path::PathBuf>>,
    /// The TrueMIDI dock in a window of its own (Q25), for any strip, outside the piano roll.
    pub show_truemidi_window: bool,
    /// The audio output the engine plays on, for Project Settings > Audio.
    pub audio_info: Option<engine_sync::AudioInfo>,
    /// The output device and buffer size the user chose (remembered in `audio.txt`).
    pub audio_prefs: audio_prefs::AudioPrefs,
    /// A new output choice from Project Settings > Audio, carried out by `App` after the window.
    pub audio_request: Option<audio_prefs::AudioPrefs>,
    /// The output devices and the buffer sizes the chosen device takes, read when the Audio
    /// tab is opened.
    pub audio_devices: Vec<prowave_engine::OutputDevice>,
    pub audio_buffer_range: Option<(u32, u32)>,
    /// The Audio tab was shown last frame, so its lists are read once per opening.
    pub audio_tab_open: bool,
    /// Project Settings > MIDI: send MIDI panic on the next frame.
    pub midi_panic: bool,
    /// Event list > SysEx…: the message being typed, while its window is open.
    pub sysex_entry: Option<String>,
    /// The MIDI Transform window.
    pub transform: transform_ui::TransformView,
    /// The editor panel shows the Score instead of the Piano Roll for ordinary MIDI regions.
    pub score_tab: bool,
    pub score: score::ScoreView,
    /// A note the Score just added is sounding: its pitch and when it stops.
    pub score_heard: Option<(u8, f64)>,
    /// Flex Time and Flex Pitch work running in the background.
    pub flex: flex_edit::FlexState,
    /// The audio Groove Track's hits being read.
    pub groove: groove::GrooveState,
    /// File > Import > MIDI File… or Export > Selection as MIDI File…, run after the menus.
    pub midi_cmd: Option<midi_file::MidiCmd>,
    /// File > Export > Score as MusicXML… picked this frame.
    pub export_xml_cmd: bool,
    /// Edit > Undo History… picked this frame: the history window is showing.
    pub show_undo_history: bool,
    /// File > Import > Audio File… picked this frame.
    pub import_audio_cmd: bool,
    /// File > Export > Track as Audio File… picked this frame.
    pub export_track_cmd: bool,
    /// File > Bounce > Regions in Place… (and Record > Bounce In Place) picked this frame.
    pub bounce_region_cmd: bool,
    /// Edit > Bounce and Join picked this frame.
    pub bounce_join_cmd: bool,
    /// File > Bounce picked this frame; run by `App` (which owns the engine).
    pub bounce_cmd: bool,
    /// Freeze or Thaw picked this frame (the Track menu, or a strip's button): the track and
    /// what to do. Run by `App`, which knows the engine's sample rate.
    pub freeze_cmd: Option<(usize, crate::freeze::FreezeCmd)>,
    /// A bounce is running (greys the Bounce entry).
    pub bouncing: bool,
    /// File > Import > Other Projects… picked this frame (a GarageBand bundle).
    pub open_band_cmd: bool,
    /// File > Show in File Manager picked this frame.
    pub reveal_cmd: bool,
    /// The project has a file on disk (greys the File Manager entry until it is saved).
    pub has_path: bool,
    /// The Pattern and Drummer editors, which take the Piano Roll's place for those regions.
    pub steps: step_editor::StepView,
    /// True while the pointer is over the Piano Roll (it owns Delete/Cmd+R then).
    pub piano_focus: bool,
    /// Live notes from the Piano Roll, forwarded to the engine every frame.
    pub audition: Vec<piano_roll::Audition>,
    /// File menu command picked this frame; run by `App` once the panels are drawn.
    pub file_cmd: Option<file_commands::FileCmd>,
    /// A New / Open waiting for the answer to the "save changes?" prompt.
    pub ask_save: Option<file_commands::FileCmd>,
    /// True while the "revert to the last saved version?" prompt is showing.
    pub ask_revert: bool,
    /// The project picked in File > Open Recent, until `App` has opened it.
    pub recent_pick: Option<std::path::PathBuf>,
    /// File > Open Recent. In memory only until `main` loads the saved list.
    pub recent: recent_files::Recent,
    /// DSP load shown by the LCD's CPU meter (1.0 = full budget); peak-held, falls slowly.
    pub cpu_load: f32,
    /// Clicking the CPU meter opens this: per-core usage of the whole machine.
    pub show_cores: bool,
    pub cores: Vec<f32>,
    pub cores_at: f64,
    pub cores_system: sysinfo::System,
    /// Disk streaming load shown by the LCD's HD meter (1.0 = the thread busy all the time).
    pub hd_load: f32,
    /// The audio counters at the last frame, so the status line reports what is *new* and can
    /// say whether the callback ran out of time (CPU) or a clip had no audio (disk).
    pub audio_watch: AudioWatch,
    /// Light (white) menu bar and menus, toggled by the Smart Controls button.
    pub light_menus: bool,
    /// The Project Chooser, while it covers the window (File > New from Template…).
    pub chooser: Option<start_screen::Chooser>,
    /// The user's interface size (1.0 = 100 %), on top of fitting small windows (`ui_scale`).
    pub ui_scale: f32,
    /// Edit > Undo / Redo picked this frame; run by `App` (which keeps the history).
    pub undo_cmd: Option<undo::UndoCmd>,
    /// Whether there is something to undo / redo (greys the Edit entries).
    pub can_undo: bool,
    pub can_redo: bool,
    /// Mix > Edit Groups… window is open.
    pub show_groups: bool,
    /// Musical Typing: the computer keyboard as a MIDI keyboard (Window > Show Musical Typing).
    pub typing: musical_typing::MusicalTyping,
    /// Window > Plugin Manager is open.
    pub show_plugin_manager: bool,
    /// A recovery copy waiting for his answer after an unclean exit (Q30), and nothing while the
    /// last session ended cleanly.
    pub recovery: Option<recovery::Pending>,
    /// The last Logic project import in full, and whether its report window is open. The status
    /// bar shows the counts; the window shows what did not load and why.
    pub last_import: Option<logic_project::Imported>,
    pub show_import_report: bool,
    /// The track whose Drum Machine window is open, the selected pad, the pad being held by the
    /// mouse, and why the last sample could not be used.
    pub show_drum_machine: Option<usize>,
    pub drum_pad: usize,
    pub drum_held: Option<usize>,
    pub drum_error: Option<String>,
    /// The text in the Plugin Manager's search field, and the manufacturer chosen in its list
    /// (`None`: Show All).
    pub plugin_manager_search: String,
    pub plugin_manager_vendor: Option<String>,
}

impl UiState {
    fn new() -> Self {
        Self {
            recovery: None,
            show_mixer: true,
            show_library: true,
            show_inspector: true,
            show_lists: false,
            lists: event_list::ListView::default(),
            rec: recorder::Recorder::default(),
            audio_rec: audio_rec::AudioRecorder::default(),
            capture_cmd: false,
            show_quick_help: false,
            show_toolbar: false,
            show_notes: false,
            browser: file_browser::BrowserView::default(),
            open_paths: Vec::new(),
            update_check: false,
            window_cmd: None,
            tempo_edit: None,
            tempo_edit_fresh: false,
            update_auto: true,
            bottom: Bottom::Mixer,
            status: None,
            tracks: {
                // Logic's two Tool menus: the tools chosen last time.
                let mut tracks = tracks_area::TracksView::default();
                tracks.load_tools();
                // Q11: the timeline zoom and the lanes' height the user left on screen. Read
                // from the settings file, not the in-memory copy, so tests always begin at the
                // defaults (as `load()` does under test).
                let prefs = view_prefs::ViewPrefs::load();
                if let (Some(bar_w), Some(row_h)) = (prefs.zoom_bar_w, prefs.zoom_row_h) {
                    tracks.bar_w = bar_w;
                    tracks.row_h = row_h;
                }
                tracks
            },
            region_clip: Vec::new(),
            mixer: mixer::MixerView {
                inputs: audio_rec::InputChoice::load(),
                ..mixer::MixerView::default()
            },
            group_watch: groups::GroupWatch::default(),
            inspector: inspector::InspectorView::default(),
            library: library::LibraryView::default(),
            piano: piano_roll::PianoView::default(),
            steps: step_editor::StepView::default(),
            show_midi_fx: false,
            arp_editor: None,
            settings_tab: None,
            track_dialog: None,
            bulk_rename: None,
            smart_rename: None,
            show_plugin_status: false,
            new_track: Default::default(),
            stack_dialog: Default::default(),
            quick_sampler_ask: None,
            import_ask: None,
            stem_import: None,
            stem_import_paths: None,
            show_truemidi_window: false,
            audio_info: None,
            audio_prefs: audio_prefs::AudioPrefs::default(),
            audio_request: None,
            audio_devices: Vec::new(),
            audio_buffer_range: None,
            audio_tab_open: false,
            midi_panic: false,
            sysex_entry: None,
            transform: transform_ui::TransformView::default(),
            score_tab: false,
            score: score::ScoreView::default(),
            score_heard: None,
            flex: flex_edit::FlexState::default(),
            groove: groove::GrooveState::default(),
            midi_cmd: None,
            export_xml_cmd: false,
            show_undo_history: false,
            import_audio_cmd: false,
            export_track_cmd: false,
            bounce_region_cmd: false,
            bounce_join_cmd: false,
            bounce_cmd: false,
            freeze_cmd: None,
            bouncing: false,
            open_band_cmd: false,
            reveal_cmd: false,
            has_path: false,
            piano_focus: false,
            audition: Vec::new(),
            file_cmd: None,
            ask_save: None,
            ask_revert: false,
            recent_pick: None,
            recent: recent_files::Recent::default(),
            cpu_load: 0.0,
            show_cores: false,
            cores: Vec::new(),
            cores_at: 0.0,
            cores_system: sysinfo::System::new(),
            hd_load: 0.0,
            audio_watch: AudioWatch::default(),
            light_menus: false,
            chooser: None,
            ui_scale: 1.0,
            undo_cmd: None,
            can_undo: false,
            can_redo: false,
            show_groups: false,
            typing: musical_typing::MusicalTyping::new(),
            show_plugin_manager: false,
            last_import: None,
            show_import_report: false,
            show_drum_machine: None,
            drum_pad: 0,
            drum_held: None,
            drum_error: None,
            plugin_manager_search: String::new(),
            plugin_manager_vendor: None,
        }
    }

    /// Reads the system's output devices and the buffer sizes the chosen one takes.
    pub fn refresh_audio_list(&mut self) {
        self.audio_devices = prowave_engine::output_devices();
        self.audio_buffer_range = prowave_engine::buffer_range(self.audio_prefs.device.as_deref());
    }

    /// After a project is replaced: drop editor state (selections, open regions) that indexes
    /// into the old project, keeping which panels are shown.
    fn reset_views(&mut self) {
        self.status = None;
        // The Tool menus are a preference, not a project setting: they survive a new project.
        let (tool, cmd_tool, save_tools) = (
            self.tracks.tool,
            self.tracks.cmd_tool,
            self.tracks.save_tools,
        );
        self.tracks = tracks_area::TracksView::default();
        self.tracks.tool = tool;
        self.tracks.cmd_tool = cmd_tool;
        self.tracks.save_tools = save_tools;
        // The Mixer panel's dragged height is a window preference, not project state: it
        // survives a new or reopened project.
        let mixer_height = self.mixer.height;
        self.mixer = mixer::MixerView::default();
        self.mixer.height = mixer_height;
        self.group_watch.reset();
        self.inspector = inspector::InspectorView::default();
        self.piano = piano_roll::PianoView::default();
        self.piano_focus = false;
        self.audition.clear();
    }
}

struct App {
    project: Project,
    ui: UiState,
    sync: Option<engine_sync::EngineSync>,
    /// File > Bounce in progress.
    bounce: Option<bounce::Bounce>,
    /// The regions a region bounce will replace when it ends: (track, regions).
    region_bounce: Option<(usize, Vec<usize>)>,
    /// The `.prowave` file the project was opened from or last saved to.
    path: Option<std::path::PathBuf>,
    /// Content at the last open/save, to detect unsaved changes (see `file_commands`).
    saved: prowave_project::ProjectDoc,
    /// Q30: the frame watchdog (a window that stops drawing says so) and the recovery-copy timer.
    watchdog: recovery::Watchdog,
    snapshots: recovery::Snapshots,
    /// macOS: the menus in the system menu bar (elsewhere they are drawn in the window).
    native_menu: Option<native_menu::NativeMenu>,
    /// `--bench <file>`: measuring startup, memory and DSP load, then closing.
    bench: Option<bench::Probe>,
    /// `--bench-song <project>`: playing a real project and measuring the audio callbacks and
    /// the streamed audio, then closing (see `bench::PlayProbe`).
    play_bench: Option<bench::PlayProbe>,
    /// `--layout-shots <folder>`: pictures of the layout at several window sizes, then closing.
    shots: Option<bench::LayoutShots>,
    /// `--screenshot <file>`: one picture of the window, then closing.
    shot: Option<bench::Screenshot>,
    /// The exit code a failed `--screenshot` leaves for `main` (0 while it is fine).
    shot_exit: std::sync::Arc<std::sync::atomic::AtomicI32>,
    /// Edit > Undo / Redo.
    history: undo::History,
    /// Frames since the history last looked for an edit.
    frames_since_record: u32,
    /// The MIDI keyboard (none while benchmarking).
    midi: Option<midi_in::MidiIn>,
    /// Sends the notes of External MIDI tracks to their ports (none while benchmarking).
    midi_out: Option<midi_out::MidiOut>,
    /// Reads MIDI Time Code from the project's port (none while benchmarking).
    mtc_in: Option<mtc_in::MtcIn>,
    /// The input port whose MIDI Clock the song follows, and the follower that reads it.
    clock_in: clock_in::ClockIn,
    clock_follow: clock_follow::ClockFollower,
    /// Makes the transport follow that time code.
    chase: mtc_in::Chase,
    /// Looks for a newer release and installs it (Windows).
    updater: updater::Updater,
    /// The (strip, slot) whose analyzer tap was enabled last frame, so it can be switched off
    /// when the plug-in window closes or moves: a closed window then costs no audio time and
    /// publishes no motion for its display.
    watched_analyzer: Option<(usize, usize)>,
}

impl App {
    /// The window a click on the CPU meter opens: how the machine's cores are being used.
    fn cores_window(&mut self, ctx: &egui::Context) {
        if !self.ui.show_cores {
            return;
        }
        let mut open = true;
        egui::Window::new("CPU cores")
            .open(&mut open)
            .default_pos([80.0, 140.0])
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!("Audio DSP load: {:.0}%", self.ui.cpu_load * 100.0));
                ui.separator();
                if self.ui.cores.is_empty() {
                    ui.label("reading the cores…");
                }
                for (i, load) in self.ui.cores.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.monospace(format!("core {i:>2}"));
                        ui.add(
                            egui::ProgressBar::new((load / 100.0).clamp(0.0, 1.0))
                                .desired_width(150.0)
                                .text(format!("{load:.0}%")),
                        );
                    });
                }
                ui.separator();
                ui.label(format!("{} cores", self.ui.cores.len()));
            });
        if !open {
            self.ui.show_cores = false;
        }
    }

    /// Project Settings > Audio chose another output device or buffer size: the engine restarts
    /// on it. Playback stops and the playhead stays where it was; the MIDI sender and the audio
    /// input are started again on the new engine. Refused while recording or bouncing. If the
    /// new output cannot be opened, the current one keeps playing.
    fn restart_audio(&mut self, prefs: audio_prefs::AudioPrefs) {
        if prefs == self.ui.audio_prefs {
            return;
        }
        if self.bounce.is_some()
            || self.region_bounce.is_some()
            || self.ui.rec.active()
            || self.ui.audio_rec.active()
        {
            self.ui.status = Some(
                i18n::tr("Stop the recording or the bounce before changing the audio output.")
                    .to_string(),
            );
            return;
        }
        prowave_engine::set_processing_threads(prefs.threads.unwrap_or(0));
        let engine = match prowave_engine::Engine::start_on(prefs.device.as_deref(), prefs.buffer) {
            Ok(engine) => engine,
            Err(e) => {
                tracing::warn!("audio output change refused: {e}");
                self.ui.status = Some(i18n::trf(
                    "Cannot use that audio output: {}. The current output keeps playing.",
                    &[&e],
                ));
                return;
            }
        };
        // The new engine starts stopped, so the transport stops here too; the playhead is kept.
        if self.project.playing {
            if let Some(old) = self.sync.as_mut() {
                self.project.position_beats = old.engine.state().position_beats;
            }
            self.project.playing = false;
            self.project.counting_in = false;
        }
        // The MIDI sender goes first: its Drop ends its thread before the old engine is dropped.
        self.midi_out = None;
        let mut sync = engine_sync::EngineSync::new(engine, &self.project);
        self.midi_out = start_midi_out(&mut sync);
        // Dropping the old engine stops its stream.
        let _ = self.sync.replace(sync);
        // The monitoring feed of an open input went to the old engine: the input is opened again.
        self.ui.audio_rec.forget_input();
        self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        self.ui.audio_buffer_range = prowave_engine::buffer_range(prefs.device.as_deref());
        self.ui.audio_prefs = prefs;
        self.ui.audio_prefs.save();
        self.ui.audition.clear();
    }

    /// File > Show in File Manager: opens the folder that holds the project file, with the
    /// project selected where the system supports it.
    fn reveal_project(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Err(e) = file_commands::reveal(&path) {
            self.ui.status = Some(format!("{}: {e}", path.display()));
        }
    }

    /// File > Import > MIDI File… and File > Export > Selection as MIDI File…
    fn run_midi_cmd(&mut self, cmd: midi_file::MidiCmd) {
        let (p, s) = (&mut self.project, &mut self.ui);
        match cmd {
            midi_file::MidiCmd::Import => {
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &["mid", "midi", "smf"])
                    .pick_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::import_path(p, &path) {
                        Ok(n) => i18n::trf("imported {} tracks from {}", &[&n, &path.display()]),
                        Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
                    });
                }
            }
            midi_file::MidiCmd::Export => {
                // The selected region, or all the MIDI of the project.
                let only = s.tracks.selected.filter(|(t, r)| {
                    p.tracks.get(*t).is_some_and(|tr| {
                        tr.kind != model::TrackKind::Audio && *r < tr.regions.len()
                    })
                });
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &["mid"])
                    .set_file_name(format!("{}.mid", p.name))
                    .save_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::export_path(p, only, &path) {
                        Ok(()) => i18n::trf("saved {}", &[&path.display()]),
                        Err(e) => i18n::trf("cannot write {}: {}", &[&path.display(), &e]),
                    });
                }
            }
        }
    }

    /// Files dropped on the window (from the desktop, or the whole gesture of a browser drag
    /// that ended outside the lanes). Where they land decides what they do: one audio file on a
    /// software-instrument track asks Optimized or Original and the track is left alone until
    /// the question is answered; several files are a stem set and become aligned audio tracks
    /// with no dialog (see [`drop_import`]).
    fn drop_files(&mut self, paths: &[std::path::PathBuf], ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        let target = self.ui.tracks.drop_target;
        match drop_import::plan(&self.project, paths, target) {
            drop_import::Plan::Ask { track } => {
                self.ui.quick_sampler_ask =
                    Some(drop_import::QuickSamplerAsk::new(paths[0].clone(), track));
            }
            drop_import::Plan::Import => {
                let rate = self
                    .ui
                    .audio_info
                    .as_ref()
                    .map_or(48_000, |i| i.sample_rate);
                // Q24: several audio files open the stem screen before anything lands; one
                // file keeps the old path.
                if drop_import::open_stem_set(paths, target, rate, &mut self.ui.stem_import) {
                    self.ui.status = Some(i18n::tr("Import Stems").to_string());
                    return;
                }
                if let Some(ask) = drop_import::begin(&self.project, paths, target, rate) {
                    self.ui.import_ask = Some(ask);
                } else {
                    let (status, select) = drop_import::import_with(
                        &mut self.project,
                        paths,
                        target,
                        rate,
                        drop_import::remembered_options(),
                        ctx,
                    );
                    if !select.is_empty() {
                        self.ui.tracks.select_many(&select);
                    }
                    self.ui.status = Some(status);
                }
            }
        }
    }

    fn import(&mut self, path: &std::path::Path, ctx: &egui::Context) {
        if midi_file::is_midi_path(path) {
            self.ui.status = Some(match midi_file::import_path(&mut self.project, path) {
                Ok(n) => i18n::trf("imported {} tracks from {}", &[&n, &path.display()]),
                Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
            });
            return;
        }
        if !import::is_audio_path(path) {
            self.ui.status = Some(i18n::trf("not an audio file: {}", &[&path.display()]));
            return;
        }
        // A sample dropped on a software-instrument track becomes its Quick Sampler: that is the
        // workflow for a drum hit or a one-shot, instead of growing another audio track beside it.
        let ti = self.project.selected_track;
        if let Some(source) = drop_import::quick_sampler_for(&self.project, ti, path) {
            inspector::use_sampler(&mut self.project, ti, source);
            self.history.record(&self.project);
            self.ui.status = Some(format!(
                "{} is now this track's Quick Sampler",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("the sample")
            ));
            return;
        }
        let rate = self
            .ui
            .audio_info
            .as_ref()
            .map_or(48_000, |i| i.sample_rate);
        let paths = [path.to_path_buf()];
        if let Some(ask) = drop_import::begin(&self.project, &paths, None, rate) {
            self.ui.import_ask = Some(ask);
            return;
        }
        let (status, select) = drop_import::import_with(
            &mut self.project,
            &paths,
            None,
            rate,
            drop_import::remembered_options(),
            ctx,
        );
        if !select.is_empty() {
            self.ui.tracks.select_many(&select);
        }
        self.ui.status = Some(status);
    }

    /// File > Export > Score as MusicXML…: asks where to write and exports every track's notes.
    fn export_score(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MusicXML", &["musicxml", "xml"])
            .set_file_name(format!("{}.musicxml", self.project.name))
            .save_file()
        else {
            return;
        };
        self.ui.status = Some(match score_export::export(&self.project, &path) {
            Ok(notes) => i18n::trf("exported {} notes to {}", &[&notes, &path.display()]),
            Err(e) => e,
        });
    }

    /// File > Import > Audio File…: the same import as dropping a file on the window.
    fn import_audio_file(&mut self, ctx: &egui::Context) {
        // Several files at once (Traven: "I can only import one file at a time"): each goes on
        // its own track, and the whole import is one undo step.
        let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                i18n::tr("Audio File…"),
                &[
                    "wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "caf", "ogg", "oga",
                    "m4a", "mp4",
                ],
            )
            .pick_files()
        else {
            return;
        };
        let (mut ok, mut failed) = (0usize, Vec::new());
        for path in &paths {
            match import::import_audio(&mut self.project, path, ctx) {
                Ok(()) => ok += 1,
                Err(e) => failed.push(format!("{}: {e}", path.display())),
            }
        }
        if ok > 0 {
            self.history.record(&self.project);
        }
        self.ui.status = Some(if failed.is_empty() {
            i18n::trf("imported {} tracks from {}", &[&ok, &paths.first().map_or(String::new(), |p| p.display().to_string())])
        } else {
            i18n::trf("cannot import {}: {}", &[&failed.len(), &failed.join("; ")])
        });
    }

    /// Runs Freeze or Thaw for a track: the Track menu's entries and a strip's own button both
    /// come here. The engine's sample rate is the one the render is made at.
    fn run_freeze(&mut self, track: usize, cmd: crate::freeze::FreezeCmd) {
        let sample_rate = self
            .sync
            .as_ref()
            .map_or(48_000, |s| s.engine.sample_rate().max(8_000));
        self.ui.status = Some(crate::freeze::run(
            &mut self.project,
            track,
            cmd,
            sample_rate,
        ));
        self.history.record(&self.project);
    }

    /// File > Bounce > Project or Section…: asks where to write and starts the bounce.
    fn start_bounce(&mut self) {
        let (start, end) = if self.project.cycle {
            (self.project.cycle_start, self.project.cycle_end)
        } else {
            let end = self
                .project
                .tracks
                .iter()
                .flat_map(|t| t.regions.iter())
                .map(|r| self.project.region_end_beats(r))
                .fold(0.0, f64::max);
            (0.0, end)
        };
        if end <= start || self.bounce.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV", &["wav", "WAV"])
            .add_filter("FLAC", &["flac", "FLAC"])
            .set_file_name(format!("{}.wav", self.project.name))
            .save_file()
        else {
            return;
        };
        // A name with no extension is a WAV file.
        let path = if path.extension().is_none() {
            path.with_extension("wav")
        } else {
            path
        };
        let Some(sync) = self.sync.as_mut() else {
            self.ui.status = Some("cannot bounce: there is no audio output".to_string());
            return;
        };
        match bounce::Bounce::start(&mut sync.engine, &mut self.project, start, end, path) {
            Ok(running) => {
                self.bounce = Some(running);
                self.region_bounce = None;
                // Send the seek and Play in this same frame, so the engine starts capturing
                // exactly when playback starts (no silent lead-in in the file). The bounce
                // runs on the old path: no live track, so every hosted plug-in keeps its
                // PLUGIN_BLOCK (the file is exactly what the previous version wrote).
                if let Some(sync) = self.sync.as_mut() {
                    sync.set_live_suspended(true);
                    sync.sync(&mut self.project);
                }
            }
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// File > Import > Other Projects…: the audio files of a GarageBand bundle become tracks
    /// (see `garageband`; the arrangement inside the project is not read yet).
    fn import_band(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::tr("Other Projects…"))
            .pick_folder()
        else {
            return;
        };
        match garageband::import(&mut self.project, &path, ctx) {
            Ok(n) => {
                self.ui.status = Some(i18n::trf(
                    "imported {} tracks from {}",
                    &[&n, &path.display()],
                ));
                // The whole import is one undo step.
                self.history.record(&self.project);
            }
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// File > Export > Track as Audio File…: bounces the selected track alone to a WAV, with its
    /// effects and sends (the other tracks are soloed off while it runs, then put back).
    fn export_track(&mut self) {
        let track = self.project.selected_track;
        let Some(selected) = self.project.tracks.get(track) else {
            return;
        };
        if selected.regions.is_empty() || self.bounce.is_some() {
            return;
        }
        let name = selected.name.clone();
        let end = self
            .project
            .tracks
            .iter()
            .flat_map(|t| t.regions.iter())
            .map(|r| self.project.region_end_beats(r))
            .fold(0.0, f64::max);
        if end <= 0.0 {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV", &["wav", "WAV"])
            .set_file_name(format!("{name}.wav"))
            .save_file()
        else {
            return;
        };
        let Some(sync) = self.sync.as_mut() else {
            self.ui.status = Some("cannot bounce: there is no audio output".to_string());
            return;
        };
        match bounce::Bounce::start_track(
            &mut sync.engine,
            &mut self.project,
            track,
            0.0,
            end,
            path,
        ) {
            Ok(running) => {
                self.bounce = Some(running);
                self.region_bounce = None;
                // Seek and Play in this same frame, so the capture starts with the sound; the
                // bounce runs with no live track (see the project bounce).
                if let Some(sync) = self.sync.as_mut() {
                    sync.set_live_suspended(true);
                    sync.sync(&mut self.project);
                }
            }
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// File > Bounce > Regions in Place… and Record > Bounce In Place: plays the selected MIDI
    /// region's track alone over the region's span, then replaces the region with the audio.
    fn bounce_region_in_place(&mut self) {
        let Some((track, region)) = self.ui.tracks.selected else {
            return;
        };
        self.start_region_bounce(track, vec![region]);
    }

    /// Edit > Bounce and Join: bounces the selected regions of one track into one audio region,
    /// covering the span from the earliest to the latest (the gaps included).
    fn bounce_and_join(&mut self) {
        let Some((track, first)) = self.ui.tracks.selected else {
            return;
        };
        let mut regions: Vec<usize> = std::iter::once(first)
            .chain(
                self.ui
                    .tracks
                    .extra
                    .iter()
                    .filter(|(t, _)| *t == track)
                    .map(|(_, r)| *r),
            )
            .collect();
        regions.sort_unstable();
        regions.dedup();
        self.start_region_bounce(track, regions);
    }

    /// Bounces `regions` of `track` over their span and remembers to put the audio there.
    fn start_region_bounce(&mut self, track: usize, regions: Vec<usize>) {
        if self.bounce.is_some() {
            return;
        }
        let Some((start, end, name)) = join_span(&self.project, track, &regions) else {
            return;
        };
        let dir = project_io::bounces_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.ui.status = Some(format!("{}: {e}", dir.display()));
            return;
        }
        let path = bounce::free_path(&dir, &format!("{} {start:.3}", file_name(&name)));
        let Some(sync) = self.sync.as_mut() else {
            self.ui.status = Some("cannot bounce: there is no audio output".to_string());
            return;
        };
        match bounce::Bounce::start_regions(
            &mut sync.engine,
            &mut self.project,
            track,
            &regions,
            start,
            end,
            path,
        ) {
            Ok(running) => {
                self.bounce = Some(running);
                self.region_bounce = Some((track, regions));
                // Seek and Play in this same frame, so the capture starts with the sound; the
                // bounce runs with no live track (see the project bounce).
                if let Some(sync) = self.sync.as_mut() {
                    sync.set_live_suspended(true);
                    sync.sync(&mut self.project);
                }
            }
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// Puts a finished region bounce where the MIDI regions were: they become one audio region.
    fn place_bounce(
        &mut self,
        track: usize,
        regions: Vec<usize>,
        path: &std::path::Path,
        ctx: &egui::Context,
    ) {
        let Ok(file) = prowave_engine::AudioFile::open(path) else {
            self.ui.status = Some(format!("{}: cannot open the bounced audio", path.display()));
            return;
        };
        let audio = crate::import::audio_region(file, ctx);
        let Some((start_beat, end_beat, name)) = join_span(&self.project, track, &regions) else {
            return;
        };
        let start_bar = self.project.beats_to_bar(start_beat) + 1.0;
        let len_bars =
            (self.project.beats_to_bar(end_beat) - self.project.beats_to_bar(start_beat)).max(1e-9);
        let Some(t) = self.project.tracks.get_mut(track) else {
            return;
        };
        let mut removed: Vec<usize> = regions
            .into_iter()
            .filter(|r| *r < t.regions.len())
            .collect();
        removed.sort_unstable();
        removed.dedup();
        for r in removed.into_iter().rev() {
            t.regions.remove(r);
        }
        t.regions.push(crate::model::Region {
            name: name.clone(),
            start_bar: start_bar as f32,
            len_bars: len_bars as f32,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            audio: Some(audio),
            params: crate::model::RegionParams::default(),
        });
        t.regions
            .sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
        // The engine streams the new audio: rebuild its song.
        self.project.song_rev += 1;
        self.history.record(&self.project);
        self.ui.status = Some(i18n::trf("Bounced {} in place", &[&name]));
    }

    /// Runs a bounce once a frame: gathers the engine's frames and stops at the end beat (or
    /// when the transport stops, which cancels it).
    fn run_bounce(&mut self, ctx: &egui::Context) {
        let Some(running) = self.bounce.as_mut() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = true;
        if running.poll(&self.project) {
            let percent = (running.progress(&self.project) * 100.0).round();
            self.ui.status = Some(i18n::trf("Bouncing {}%", &[&format!("{percent:.0}")]));
            ctx.request_repaint();
            return;
        }
        let reached_end = self.project.playing && self.project.position_beats >= running.end_beat;
        let Some(running) = self.bounce.take() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = false;
        let result = match self.sync.as_mut() {
            Some(sync) => running.finish(&mut sync.engine, &mut self.project, reached_end),
            None => Ok(None),
        };
        let placed = self.region_bounce.take();
        match result {
            Ok(Some(done)) => {
                self.ui.status = Some(i18n::trf("Bounced to {}", &[&done.path.display()]));
                if let Some((track, regions)) = placed {
                    if done.placeable {
                        self.place_bounce(track, regions, &done.path, ctx);
                    } else {
                        // The file is kept, but the regions are not what it was bounced from.
                        self.ui.status = Some(i18n::trf(
                            "Bounced {} but the region changed during the bounce, so it was not replaced",
                            &[&done.path.display()],
                        ));
                    }
                }
            }
            Ok(None) => self.ui.status = Some(i18n::tr("Bounce cancelled").to_string()),
            Err(e) => self.ui.status = Some(e),
        }
    }
}

/// A region name made safe for a file name (the bounce's media).
fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Bounce".to_string()
    } else {
        cleaned.to_string()
    }
}

#[cfg(test)]
mod file_name_tests {
    use super::*;

    #[test]
    fn bounce_file_names_are_safe() {
        assert_eq!(file_name("Drums: verse"), "Drums_ verse");
        assert_eq!(file_name("Kick & Snare"), "Kick _ Snare");
        assert_eq!(file_name("   "), "Bounce");
        assert_eq!(file_name(&"x".repeat(100)).chars().count(), 48);
    }

    #[test]
    fn joining_regions_covers_them_all() {
        use crate::model::{Note, Region, RegionParams, TrackKind};
        let mut project = Project::empty();
        project.tracks[0].kind = TrackKind::Instrument;
        for (bar, len, name) in [(1.0, 2.0, "One"), (4.0, 2.0, "Two")] {
            project.tracks[0].regions.push(Region {
                name: name.to_string(),
                start_bar: bar,
                len_bars: len,
                notes: vec![Note {
                    start: 0.0,
                    len: 1.0,
                    pitch: 60,
                    vel: 100,
                    muted: false,
                }],
                controls: Vec::new(),
                folder: None,
                generated: None,
                audio: None,
                params: RegionParams::default(),
            });
        }
        let (start, end, name) = join_span(&project, 0, &[0, 1]).unwrap_or_else(|| panic!("span"));
        assert_eq!((start, end, name.as_str()), (0.0, 20.0, "One"));

        // A region without notes is not bounced, so the span shrinks to the other one.
        project.tracks[0].regions[1].notes.clear();
        let (start, end, _) = join_span(&project, 0, &[0, 1]).unwrap_or_else(|| panic!("span"));
        assert_eq!((start, end), (0.0, 8.0));
        assert!(join_span(&project, 0, &[1]).is_none());
    }
}

/// The span a region bounce covers: the earliest and latest of `regions` on `track`, in beats,
/// and the name the audio region takes (the earliest region's). Only MIDI regions with notes
/// count; `None` when there is nothing to bounce.
fn join_span(p: &Project, track: usize, regions: &[usize]) -> Option<(f64, f64, String)> {
    let t = p.tracks.get(track)?;
    let mut spans: Vec<(f64, f64, String)> = regions
        .iter()
        .filter_map(|r| t.regions.get(*r))
        .filter(|r| r.audio.is_none() && !r.notes.is_empty())
        .map(|r| {
            (
                p.region_start_beats(r),
                p.region_end_beats(r),
                r.name.clone(),
            )
        })
        .collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let start = spans[0].0;
    let end = spans.iter().map(|s| s.1).fold(start, f64::max);
    (end > start).then(|| (start, end, spans[0].2.clone()))
}

impl App {
    /// Records finished edits for Undo, and runs Undo / Redo. An edit is looked for when a
    /// gesture ends (button let go, key, menu) and every half second (menus in the macOS menu
    /// bar send no input events), never in the middle of a drag.
    fn track_history(&mut self, ctx: &egui::Context) {
        self.frames_since_record += 1;
        let (gesture_ended, dragging) = ctx.input(|i| {
            let ended = i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::Paste(_)
                    )
                });
            (ended, i.pointer.any_down())
        });
        let undo_cmd = self.ui.undo_cmd.take();
        // A recording is one edit: it is recorded when it ends, not on every frame.
        let recording = self.ui.rec.active() || self.ui.audio_rec.active();
        if !dragging
            && !recording
            && (gesture_ended || undo_cmd.is_some() || self.frames_since_record >= 30)
        {
            self.frames_since_record = 0;
            self.history.record(&self.project);
        }
        let changed = match undo_cmd {
            Some(undo::UndoCmd::Undo) => self.history.undo(&mut self.project),
            Some(undo::UndoCmd::Redo) => self.history.redo(&mut self.project),
            Some(undo::UndoCmd::Clear) => {
                self.history.clear(&self.project);
                false
            }
            None => false,
        };
        if changed {
            // Track and region numbers may point elsewhere now.
            self.ui.tracks.clear_selection();
            self.ui.piano.selected.clear();
            ctx.request_repaint();
        }
        self.ui.can_undo = self.history.can_undo();
        self.ui.can_redo = self.history.can_redo();
    }

    /// MIDI Time Code in: the transport follows the port the project chases, if any.
    /// Follow MIDI Clock: the transport starts, continues, stops and jumps as the clock input
    /// says, and the tempo is the clock's. Arrivals are read every frame even when no port is
    /// followed, so the queue does not fill up.
    fn follow_clock(&mut self, ctx: &egui::Context) {
        self.clock_in.sync(self.project.midi_clock_in.as_deref());
        let mut arrivals = Vec::new();
        self.clock_in.poll(&mut arrivals);
        if self.project.midi_clock_in.is_none() {
            return;
        }
        for a in arrivals {
            let Some(event) = self.clock_follow.message(a.at_us, a.data()) else {
                continue;
            };
            clock_follow::apply(&mut self.project, event);
            ctx.request_repaint();
        }
    }

    fn follow_time_code(&mut self, ctx: &egui::Context) {
        let Some(input) = self.mtc_in.as_mut() else {
            return;
        };
        input.sync(self.project.mtc_in.as_deref());
        // The keyboard input does not take the port the time code comes from.
        if let Some(midi) = self.midi.as_mut() {
            midi.avoid(self.project.mtc_in.as_deref());
            midi.prefer(self.project.midi_in_port.as_deref());
        }
        let mut events = Vec::new();
        input.poll(&mut events);
        self.chase
            .update(&mut self.project, &events, std::time::Instant::now());
        if self.chase.is_following() {
            // Look again soon enough to notice when the time code stops.
            ctx.request_repaint_after(mtc_in::STALL / 3);
        }
    }

    /// MIDI keyboard notes: play them on the selected instrument and, while recording, put
    /// them into the new region.
    fn play_and_record_midi(&mut self, ctx: &egui::Context) {
        let mut input = Vec::new();
        if let Some(midi) = self.midi.as_mut() {
            midi.poll(&mut input);
        }
        // The computer keyboard, when Musical Typing is on, makes the same live notes.
        self.ui.typing.read_keys(ctx);
        input.extend(self.ui.typing.take());
        let p = &mut self.project;
        let s = &mut self.ui;
        let track = s.rec.target().map_or(p.selected_track, |(t, _)| t);
        let plays = p
            .tracks
            .get(track)
            .is_some_and(|t| t.kind != model::TrackKind::Audio);
        // Controller messages are MIDI Learn's only: a mapped one moves its effect parameter
        // through the strip's automation (so Touch, Latch and Write record it), and it does
        // nothing else — no note, no recording, no monitoring change.
        for note in &input {
            if let recorder::LiveNote::Control {
                number,
                channel,
                value,
            } = *note
            {
                midi_learn_control(p, track, number, channel, value);
            }
        }
        for note in &input {
            if !plays {
                break;
            }
            s.audition.push(match *note {
                recorder::LiveNote::On { pitch, vel } => piano_roll::Audition::On {
                    pitch,
                    vel,
                    track: track.min(usize::from(u16::MAX)) as u16,
                },
                recorder::LiveNote::Off { pitch } => piano_roll::Audition::Off { pitch },
                // Bend and modulation reach a SoundFont or an external instrument as they are
                // played (and are recorded).
                recorder::LiveNote::Bend { val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number: prowave_engine::PITCH_BEND_CONTROL,
                    value: val,
                },
                recorder::LiveNote::Modulation { val } => piano_roll::Audition::Control {
                    track: track.min(usize::from(u16::MAX)) as u16,
                    number: recorder::MODULATION_WHEEL,
                    value: u16::from(val),
                },
                // The engine has no sustain pedal or pressure for the keys yet: they are only
                // recorded.
                recorder::LiveNote::Sustain { .. } | recorder::LiveNote::Pressure { .. } => {
                    continue
                }
                // MIDI Learn's, handled above: a learned controller makes no sound.
                recorder::LiveNote::Control { .. } => continue,
            });
        }
        // Record on an audio track is the audio recorder's (see `record_audio`).
        let midi = if s.rec.active() || !audio_rec::takes_over(p) {
            recorder::update(&mut s.rec, p, &input)
        } else {
            recorder::Outcome::Nothing
        };
        match midi {
            recorder::Outcome::Started(t, r) => {
                s.tracks.select_only(t, r);
                s.piano.selected.clear();
            }
            recorder::Outcome::Finished(kept) => {
                s.tracks.set_primary(kept);
                s.piano.selected.clear();
            }
            recorder::Outcome::NoTrack => {
                s.status = Some(i18n::tr("Record: there is no instrument track").into());
            }
            recorder::Outcome::Nothing => {}
        }
        if std::mem::take(&mut s.capture_cmd) {
            match recorder::capture(&mut s.rec, p) {
                Some(region) => s.tracks.select_only(region.0, region.1),
                None => s.status = Some(i18n::tr("Capture Recording: nothing was played").into()),
            }
        }
        if s.rec.active() || !input.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Audio inputs: opens the input while a track wants it and records the armed tracks.
    fn record_audio(&mut self, ctx: &egui::Context) {
        let latency_us = self
            .sync
            .as_mut()
            .map_or(0, |sync| sync.engine.state().output_latency_us);
        let s = &mut self.ui;
        match s
            .audio_rec
            .update(&mut s.mixer.inputs, &mut self.project, latency_us, ctx)
        {
            audio_rec::Outcome::Finished(kept, warning) => {
                if kept.is_some() {
                    s.tracks.set_primary(kept);
                }
                if warning.is_some() {
                    s.status = warning;
                }
            }
            audio_rec::Outcome::Failed(message) => s.status = Some(message),
            audio_rec::Outcome::Nothing => {}
        }
        if let Some(feed) = s.audio_rec.take_feed() {
            if let Some(sync) = self.sync.as_mut() {
                // The capture hands this feed out once. If the command queue is momentarily full,
                // keep it for the next frame: dropping it left the input open, the meter moving
                // and monitoring dead.
                if let Some(feed) = sync.engine.send_input(feed) {
                    s.audio_rec.keep_feed(feed);
                }
            }
        }
        if s.audio_rec.active() {
            ctx.request_repaint();
        } else if s.audio_rec.listening() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// The window while the Project Chooser is up: the menu bar and the chooser, with the
    /// File key commands and prompts still working.
    fn chooser_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(ctx, &mut self.project, &mut self.ui);
        }
        if let Some(cmd) = file_commands::pressed(ctx) {
            self.ui.file_cmd = Some(cmd);
        }
        if let Some(sync) = self.sync.as_mut() {
            sync.sync(&mut self.project);
        }
        // Audio files dropped on the chooser go into the open project.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.ui.chooser = None;
            for path in dropped {
                self.import(&path, ctx);
            }
        }
        top_bar(ui, &mut self.project, &mut self.ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| start_screen::show(ui, &mut self.ui));
        if let Some(cmd) = self.ui.file_cmd.take() {
            self.run_file_cmd(cmd, ctx);
        }
        self.show_save_prompt(ctx);
        window_chrome::resize_edges(ctx);
    }
}

/// TEMPORARY diagnostic: runs the real app, arms an audio track with monitoring and recording,
/// records from the microphone and prints what the input does. `PROWAVE_MIC_PROBE=1`.
#[cfg(debug_assertions)]
fn mic_probe(app: &mut App, ctx: &egui::Context) {
    use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

    static PHASE: AtomicU8 = AtomicU8::new(0);
    static T0: AtomicU64 = AtomicU64::new(0);
    static LAST_LOG: AtomicU64 = AtomicU64::new(0);

    let now = ctx.input(|i| i.time);
    let t0 = match T0.load(Ordering::Relaxed) {
        0 => {
            T0.store(now.to_bits().max(1), Ordering::Relaxed);
            now
        }
        bits => f64::from_bits(bits),
    };
    let t = now - t0;
    let phase = PHASE.load(Ordering::Relaxed);
    let last = f64::from_bits(LAST_LOG.load(Ordering::Relaxed).max(1));
    if phase >= 1 && now - last >= 0.5 {
        LAST_LOG.store(now.to_bits().max(1), Ordering::Relaxed);
        let p = &app.project;
        let monitors = p
            .tracks
            .iter()
            .filter(|t| t.kind == model::TrackKind::Audio && t.monitor)
            .count();
        let line = app
            .ui
            .audio_rec
            .input_line(monitors)
            .unwrap_or_else(|| "input closed".into());
        let peaks = match app.sync.as_mut() {
            Some(sync) => sync.track_meters(p.tracks.len()),
            None => Vec::new(),
        };
        let master = app
            .sync
            .as_mut()
            .map(|s| s.master_peaks())
            .unwrap_or((0.0, 0.0));
        let takes: Vec<(usize, usize)> = app.ui.audio_rec.regions().collect();
        eprintln!(
            "PROBE t={t:.2} phase={phase} playing={} rec={} counting={} pos={:.2} | {line} | monitors={monitors} feeds_handed={} takes={takes:?} | engine_peaks={peaks:?} master={master:?}",
            p.playing,
            p.recording,
            p.counting_in,
            p.position_beats,
            app.ui.audio_rec.feeds_handed(),
        );
    }
    match phase {
        0 => {
            let mut p = model::Project::empty();
            let track = p.add_track(model::TrackKind::Audio);
            p.selected_track = track;
            p.tracks[track].name = "Mic".into();
            p.tracks[track].monitor = true;
            p.tracks[track].rec = true;
            p.song_rev = app.project.song_rev.wrapping_add(1);
            app.project = p;
            eprintln!("PROBE: audio track {track} armed with monitor + rec");
            PHASE.store(1, Ordering::Relaxed);
        }
        1 if t >= 2.0 => {
            if std::env::var_os("PROWAVE_MIC_PROBE_RESTART").is_some() {
                let prefs = audio_prefs::AudioPrefs {
                    device: None,
                    buffer: Some(512),
                    threads: None,
                };
                app.restart_audio(prefs);
                eprintln!("PROBE t={t:.2}: audio output restarted");
                PHASE.store(5, Ordering::Relaxed);
            } else {
                app.project.playing = true;
                app.project.recording = true;
                eprintln!("PROBE t={t:.2}: Record on");
                PHASE.store(2, Ordering::Relaxed);
            }
        }
        5 if t >= 6.0 => {
            app.project.playing = true;
            app.project.recording = true;
            eprintln!("PROBE t={t:.2}: Record on (after restart)");
            PHASE.store(2, Ordering::Relaxed);
        }
        2 if t >= 12.0 => {
            app.project.playing = false;
            eprintln!("PROBE t={t:.2}: stop");
            PHASE.store(3, Ordering::Relaxed);
        }
        3 if t >= 13.0 => {
            let files: Vec<(String, u64)> = app
                .project
                .tracks
                .iter()
                .flat_map(|t| t.regions.iter())
                .filter_map(|r| r.audio.as_ref().map(|a| (r.name.clone(), a.file.frames)))
                .collect();
            eprintln!("PROBE final: regions={files:?}");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        _ => {}
    }
    ctx.request_repaint();
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame_ui(ui);
    }

    fn on_exit(&mut self) {
        self.exit();
    }
}

impl App {
    /// The egui app for the Slint front end (`embed`): the same state the window app starts
    /// with, around a project and engine the Slint side owns (swapped in for each frame).
    #[cfg(feature = "slint-ui")]
    fn new_embedded(ctx: &egui::Context, project: Project) -> App {
        hosted_plugins::set_repaint(ctx);
        let mut ui = UiState::new();
        ui.audio_prefs = audio_prefs::AudioPrefs::load();
        ui.mixer.height = mixer::panel_prefs::PanelPrefs::load().height;
        let mut app = App {
            saved: file_commands::content(&project),
            watchdog: recovery::Watchdog::default(),
            snapshots: recovery::Snapshots::default(),
            history: undo::History::new(&project),
            project,
            ui,
            sync: None,
            bounce: None,
            region_bounce: None,
            path: None,
            native_menu: None,
            bench: None,
            play_bench: None,
            shots: None,
            shot: None,
            shot_exit: std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0)),
            frames_since_record: 0,
            midi: Some(midi_in::MidiIn::new()),
            midi_out: None,
            mtc_in: Some(mtc_in::MtcIn::new(ctx.clone())),
            clock_in: clock_in::ClockIn::default(),
            clock_follow: clock_follow::ClockFollower::default(),
            chase: mtc_in::Chase::default(),
            updater: updater::Updater::new(),
            watched_analyzer: None,
        };
        if let Some(notice) = hosted_plugins::recover_load_guard() {
            app.ui.status = Some(notice);
        }
        app.ui.update_auto = updater::auto_enabled();
        app.updater.check_at_startup();
        app.ui.piano.truemidi_engine.start_at_launch();
        #[cfg(target_os = "macos")]
        {
            app.native_menu = Some(native_menu::NativeMenu::install(ctx));
        }
        app
    }

    /// One frame of the whole app (the window's `ui`, and the Slint front end's egui layer).
    fn frame_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        #[cfg(debug_assertions)]
        if std::env::var_os("PROWAVE_MIC_PROBE").is_some() {
            mic_probe(self, &ctx);
        }
        let _frame_time = bench::frame_timer();
        self.ui.has_path = self.path.is_some();
        let dt = ctx.input(|i| i.stable_dt) as f64;
        // The TrueMIDI engine's lifecycle: a start that is still loading keeps going, a failed
        // one is noticed, and a file queued while the engine was down is transcribed when it is
        // ready. Before anything is drawn, so the dock shows this frame's state.
        let now = ctx.input(|i| i.time);
        piano_roll::service_truemidi(&mut self.ui, &ctx, now);
        ui_scale::apply(&ctx, self.ui.ui_scale);
        // The palette can change while running (Settings › Theme): rebuild the widget style
        // the frame it does.
        theme::apply_if_needed(&ctx);
        // `PROWAVE_SHOW_SETTINGS=1` (debug builds only): keep the Settings window open, so the
        // layout pictures can show it. Measuring runs only.
        #[cfg(debug_assertions)]
        if std::env::var_os("PROWAVE_SHOW_SETTINGS").is_some() {
            self.ui.settings_tab = Some(crate::project_settings::SettingsTab::General);
        }
        if let Some(cmd) = self.ui.window_cmd.take() {
            ctx.send_viewport_cmd(match cmd {
                menus::WindowCmd::Minimize => egui::ViewportCommand::Minimized(true),
                menus::WindowCmd::Zoom => egui::ViewportCommand::Maximized(true),
                menus::WindowCmd::BringAllToFront => egui::ViewportCommand::Focus,
            });
        }
        // Start the project's sandboxed plug-ins in the background once it is open, a few at
        // a time, so the rack is ready without a burst of child processes on the first block.
        if !self.project.tracks.is_empty() && crate::hosted_plugins::pending() > 0 {
            let rate = self
                .sync
                .as_ref()
                .map_or(48_000.0, |sync| sync.engine.sample_rate() as f32);
            crate::hosted_plugins::preload(rate);
        }
        tracks_area::poll_normalize(&ctx, &mut self.project, &mut self.ui);
        smart_tempo::poll(&ctx, &mut self.project, &mut self.ui);
        flex_edit::poll(&ctx, &mut self.project, &mut self.ui);
        groove::poll(&ctx, &mut self.project, &mut self.ui);
        if let Some(probe) = self.bench.as_mut() {
            if probe.frame(&ctx) {
                self.bench = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shots) = self.shots.as_mut() {
            if shots.frame(&ctx, self.project.position_beats) {
                self.shots = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shot) = self.shot.as_mut() {
            if let Some(outcome) = shot.frame(&ctx) {
                self.shot = None;
                match outcome {
                    bench::ShotOutcome::Saved => {}
                    bench::ShotOutcome::Failed(message) => {
                        eprintln!("cannot save the picture: {message}");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                    bench::ShotOutcome::TimedOut => {
                        eprintln!("the window did not hand out a picture in time");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.ui.chooser.is_some() {
            self.chooser_ui(ui, &ctx);
            return;
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Space))
            && !piano_roll::pattern_space(&ctx, &mut self.project, &mut self.ui)
        {
            self.project.playing = !self.project.playing;
        }
        // Logic: Return starts the song from the beginning (not while typing).
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.project.position_beats = 0.0;
            self.project.playing = true;
        }
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(&ctx, &mut self.project, &mut self.ui);
        }
        if let Some(cmd) = file_commands::pressed(&ctx) {
            self.ui.file_cmd = Some(cmd);
        }
        menus::handle_keys(&ctx, &mut self.project, &mut self.ui);
        self.cores_window(&ctx);
        // Feed the open effect window's analyzer from the engine tap: the spectrum, level
        // history and gain reduction the design system draws. Cheap when no window is open. A
        // layout picture (`PROWAVE_FX_SHOT_ANALYZER=1`) keeps its deterministic fixture instead
        // of the live tap, so the shot shows a spectrum and spectral curve even when the machine
        // taking the picture has no audio device.
        static LIVE_FIXTURE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let live_fixture =
            *LIVE_FIXTURE.get_or_init(|| std::env::var("PROWAVE_FX_SHOT_ANALYZER").is_ok());
        if !live_fixture {
            // Disable the tap the previous frame enabled when the window closed or moved on:
            // then a closed plug-in window costs nothing on the audio thread (and publishes no
            // motion for a display nobody is drawing).
            if self.watched_analyzer != self.ui.mixer.fx_window {
                if let Some((prev, _)) = self.watched_analyzer {
                    if let Some(sync) = self.sync.as_mut() {
                        let track = if prev == crate::mixer::MASTER_STRIP {
                            u16::MAX
                        } else {
                            prev as u16
                        };
                        if let Some(a) = sync.engine.analyzer(track) {
                            a.set_enabled(false);
                        }
                    }
                }
                self.watched_analyzer = self.ui.mixer.fx_window;
            }
            if let (Some(sync), Some((ti, slot))) = (self.sync.as_mut(), self.ui.mixer.fx_window) {
                let track = if ti == crate::mixer::MASTER_STRIP {
                    u16::MAX
                } else {
                    ti as u16
                };
                if let Some(a) = sync.engine.analyzer(track) {
                    a.set_enabled(true);
                    a.watch_slot(slot);
                    crate::fx_look::analysis::publish(crate::fx_look::analysis::Live::from_engine(
                        a.spectrum(),
                        a.history(),
                        &a.spectral,
                        &a.motion,
                    ));
                }
            }
        }
        let quick_playhead = self
            .ui
            .mixer
            .quick_sampler
            .as_ref()
            .and_then(|w| self.sync.as_mut().and_then(|s| s.sampler_playhead(w.track)));
        crate::quick_sampler_ui::show(
            &ctx,
            &mut self.project,
            &mut self.ui.mixer.quick_sampler,
            quick_playhead,
            &mut self.ui.audition,
        );
        // The Auto Sampler's IN meter is the source track's own meter: read the same per-track
        // engine peaks the mixer draws, before the window runs (the mixer's copy of them is
        // taken later in the frame). No allocation and no second audio path.
        let auto_sampler_source = {
            let track = self.ui.mixer.auto_sampler.as_ref().map(|w| w.track);
            match (track, self.sync.as_mut()) {
                (Some(track), Some(sync)) => sync.track_peaks(track),
                _ => (0.0, 0.0),
            }
        };
        crate::auto_sampler::window(
            &ctx,
            &mut self.project,
            &mut self.ui.mixer.auto_sampler,
            &mut self.ui.audition,
            &mut self.ui.mixer.quick_sampler,
            &mut self.ui.mixer.sampler_view,
            auto_sampler_source,
        );
        crate::sampler_view::show(&ctx, &self.project, &mut self.ui.mixer.sampler_view);
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        // One gesture: several files from the desktop land aligned at one bar, like a browser
        // drag of several files (Q8). A single file keeps its old rules.
        self.drop_files(&dropped, &ctx);
        let panic = std::mem::take(&mut self.ui.midi_panic);
        if let Some(out) = self.midi_out.as_mut() {
            out.sync(&self.project);
            if panic {
                out.panic();
            }
        }
        self.follow_time_code(&ctx);
        self.follow_clock(&ctx);
        // Pattern and Drummer regions follow their length and the bars under them.
        self.project.refresh_generated();
        if let Some(sync) = self.sync.as_mut() {
            sync.set_live_focus(live_focus(&self.project, &self.ui));
            sync.set_live_suspended(self.bounce.is_some());
            sync.sync(&mut self.project);
            automation::tick_with_report(&mut self.project, self.ui.last_import.as_mut());
            groups::propagate(&mut self.project, &mut self.ui.group_watch);
            if sync.needs_retry() {
                ctx.request_repaint();
            }
            if self.ui.show_cores && ctx.input(|i| i.time) - self.ui.cores_at > 0.5 {
                self.ui.cores_at = ctx.input(|i| i.time);
                self.ui.cores_system.refresh_cpu_usage();
                self.ui.cores = self
                    .ui
                    .cores_system
                    .cpus()
                    .iter()
                    .map(|c| c.cpu_usage())
                    .collect();
            }
            let load = sync.take_dsp_load();
            self.ui.cpu_load = load.max(self.ui.cpu_load - dt as f32 * 0.8);
            // The HD meter holds its peak for about a second, like the CPU meter.
            self.ui.hd_load = sync.disk_load().max(self.ui.hd_load - dt as f32 * 0.8);
            // "Glitchy" is three different failures that sound alike. Say which one happened,
            // with a number: the callback ran out of its real-time budget (CPU), a streamed
            // clip had no audio while the disk fell behind (worst of them: it is a gap in the
            // music), or the device itself reported a glitch.
            let mid = sync.mid_stream_gaps();
            let xruns = sync.xruns();
            let now = ctx.input(|i| i.time);
            let playing = self.project.playing;
            let mut watch = self.ui.audio_watch;
            if playing && !watch.playing {
                // A new playback: count from here, not from since the app opened.
                watch.base_mid_stream_gaps = mid;
                watch.base_device_xruns = xruns;
                watch.shown_mid_stream_gaps = 0;
                watch.shown_device_xruns = 0;
                watch.status_at = 0.0;
            }
            watch.playing = playing;
            let this_playback_mid = mid.saturating_sub(watch.base_mid_stream_gaps);
            let this_playback_xruns = xruns.saturating_sub(watch.base_device_xruns);
            let mut trouble = None;
            if this_playback_mid > watch.shown_mid_stream_gaps {
                watch.shown_mid_stream_gaps = this_playback_mid;
                trouble = Some(i18n::trf(
                    "disk too slow: {} audio gaps this play, worst {:.0} ms",
                    &[&this_playback_mid, &sync.worst_gap_ms()],
                ));
            } else if load > 1.0 {
                trouble = Some(i18n::trf(
                    "system overload: the audio callback needed {:.0}% of its time",
                    &[&(load * 100.0)],
                ));
            } else if this_playback_xruns > watch.shown_device_xruns {
                watch.shown_device_xruns = this_playback_xruns;
                trouble = Some(i18n::trf(
                    "the audio device glitched: {} xruns this play",
                    &[&this_playback_xruns],
                ));
            }
            if let Some(message) = trouble {
                self.ui.status = Some(message);
                watch.status_at = now;
            } else if watch.status_at > 0.0
                && now - watch.status_at > 4.0
                && self.ui.cpu_load < 1.0
            {
                // The trouble stopped; do not leave the message up as if it were still going.
                self.ui.status = None;
                watch.status_at = 0.0;
            }
            self.ui.audio_watch = watch;
        } else if self.project.playing {
            // No audio device: fall back to a UI-driven clock.
            let map = self.project.tempo_map();
            self.project.position_beats = map.advance(self.project.position_beats, dt);
        }
        // `--bench-song`: playing a real project and measuring the callbacks and the streaming.
        // After the sync above, so the play command has gone to the engine this frame.
        if let Some(probe) = self.play_bench.as_mut() {
            if probe.frame(&ctx, &mut self.project, self.sync.as_mut()) {
                self.play_bench = None;
                self.project.playing = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.project.playing {
            ctx.request_repaint();
        }
        let master_peaks = self.sync.as_mut().map(|s| s.master_peaks());
        let mut meters = match self.sync.as_mut() {
            Some(sync) => mixer::Meters {
                tracks: sync.track_meters(self.project.tracks.len()),
                track_rms: sync.track_rms(self.project.tracks.len()),
                reduction: sync.gain_reduction(self.project.tracks.len()),
                fx_input: sync.fx_inputs(self.project.tracks.len()),
                master_reduction: sync.master_fx_meters().0,
                master_fx_input: sync.master_fx_meters().1,
                master: sync.master_peaks(),
            },
            None => mixer::Meters::default(),
        };
        self.ui
            .audio_rec
            .show_levels(&self.project, &mut meters.tracks);
        // Q30, before anything is drawn: a frame that began long after the last one ended means
        // the window had stopped drawing, and the app says so instead of quietly resuming.
        if let Some(notice) = self.watchdog.tick(std::time::Instant::now()) {
            self.ui.status = Some(notice);
        }
        // The recovery copy follows the edit: on its timer, and at once when the arrangement
        // changed (not on every keystroke), and only when there is something unsaved.
        if let Some(path) = self.path.clone() {
            let dirty = file_commands::content(&self.project) != self.saved;
            if self
                .snapshots
                .due(std::time::Instant::now(), self.project.song_rev, dirty)
            {
                recovery::snapshot(&self.project, &path);
            }
        }
        // The prompt after an unclean exit: he chooses, and neither choice touches the saved
        // project (the recovered copy opens as an untitled project).
        if let Some(choice) = recovery::show(&ctx, self.ui.recovery.as_ref()) {
            if let Some(pending) = self.ui.recovery.take() {
                match choice {
                    recovery::Choice::Reopen => self.open_recovered(&pending, &ctx),
                    recovery::Choice::Discard => recovery::discard(&pending.saved),
                }
            }
        }
        let p = &mut self.project;
        let s = &mut self.ui;

        if let Some(lay) = embed::layout() {
            // The Slint front end draws the restyled screens itself (main window, tracks,
            // mixer, Library, Inspector); this pass draws only what keeps its egui form:
            // the menu bar where menus live in the window, the editors in the dock's place,
            // the side panes, and (below) every window, dialog and menu.
            embed::panels(ui, p, s, &meters, &lay);
        } else {
            top_bar(ui, p, s);
            // Handoff §1: the control bar is 54 px tall, in the palette's `bar` colour.
            egui::Panel::top("control")
                .exact_size(54.0)
                .frame(egui::Frame::new().fill(crate::palette::palette().bar))
                .show(ui, |ui| transport::control_bar(ui, p, s, master_peaks));
            if s.show_library {
                // Handoff §1: the Library is 232 px wide.
                egui::Panel::left("library")
                    .exact_size(232.0)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| library::show(ui, p, s));
            }
            if s.show_inspector {
                egui::Panel::left("inspector")
                    .exact_size(inspector::WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| inspector::show(ui, p, s, &meters));
            }
            if s.show_toolbar {
                egui::Panel::top("toolbar")
                    .exact_size(side_panes::TOOLBAR_HEIGHT)
                    .show(ui, |ui| side_panes::toolbar(ui, p, s));
            }
            if s.browser.open.is_some() {
                // The pane's divider (Q13): its width is the user's, clamped so the Tracks area
                // keeps its minimum, and written when the pointer lets go.
                let room = ui.available_width();
                s.browser.room = room;
                s.browser.width = file_browser::fitted_width(s.browser.width, room);
                egui::Panel::right("browser")
                    .exact_size(s.browser.width)
                    .show(ui, |ui| file_browser::show(ui, s));
                if s.browser.width_dirty && !ctx.input(|i| i.pointer.any_down()) {
                    s.browser.width_dirty = false;
                    view_prefs::set_browser_width(s.browser.width);
                }
            }
            if s.show_notes {
                egui::Panel::right("notes")
                    .exact_size(side_panes::NOTES_WIDTH)
                    .show(ui, |ui| side_panes::note_pad(ui, p));
            }
            if s.show_lists {
                egui::Panel::right("lists")
                    .exact_size(event_list::WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| event_list::show(ui, p, s));
            }
            if s.show_mixer || s.bottom == Bottom::PianoRoll {
                // The Mixer is a resizable bottom panel (Traven: shorter or taller, up to the whole
                // view): its top edge is the drag handle in `mixer::show`, and `MixerView::height`
                // is the height the user dragged it to (persisted in `mixer.txt`). With no height
                // set it takes about half of the space under the control bar (500 points at most),
                // so the Tracks area keeps room on short screens, but never less than a whole
                // channel strip tall: a shorter panel cut every strip's fader off at the bottom
                // (issue #36). The Tracks area under the panel reflows through the layout, and the
                // panel follows the window, so it is never outside its range when the window
                // shrinks. The Piano Roll keeps its own resizable panel.
                let room = ui.available_height();
                let usual = (room * 0.48).clamp(160.0, 500.0);
                s.mixer.room = room;
                // Layout pictures of the Mixer at a chosen height: `PROWAVE_MIXER_HEIGHT`
                // (`min`, `mid`, `max` or points) sets the height for a `--layout-shots` run.
                #[cfg(not(test))]
                {
                    if let Ok(spec) = std::env::var("PROWAVE_MIXER_HEIGHT") {
                        let min = mixer::min_panel_height(p, &s.mixer);
                        let height = match spec.trim().to_ascii_lowercase().as_str() {
                            "min" | "short" => Some(min),
                            "max" | "full" => Some(room),
                            "mid" | "half" => Some(((min + room) / 2.0).clamp(min, room)),
                            other => other.trim().parse::<f32>().ok().map(|h| h.clamp(min, room)),
                        };
                        if let Some(height) = height {
                            s.mixer.height = Some(height);
                        }
                    }
                }
                // Q14: the footer's face follows the preference (the symbol by default). Read here,
                // once per frame, so the settings window's toggle takes effect at once; the tests
                // set the field directly.
                s.mixer.format_symbols = view_prefs::format_as_symbols();
                let panel = egui::Panel::bottom("bottom").frame(egui::Frame::new());
                let panel = if s.bottom == Bottom::Mixer {
                    panel
                        .resizable(false)
                        .exact_size(mixer::panel_height(room, p, &s.mixer))
                } else {
                    panel.resizable(true).default_size(usual)
                };
                panel.show(ui, |ui| match s.bottom {
                    Bottom::Mixer => mixer::show(ui, p, s, &meters),
                    Bottom::PianoRoll => piano_roll::show(ui, p, s),
                });
                // The Mixer's drag handle changed the panel's height: write the user's choice as
                // soon as the pointer lets go, so the next session opens the same layout.
                if s.mixer.height_dirty && !ctx.input(|i| i.pointer.any_down()) {
                    s.mixer.height_dirty = false;
                    mixer::panel_prefs::PanelPrefs {
                        height: s.mixer.height,
                    }
                    .save();
                }
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(ui, |ui| tracks_area::show(ui, p, s, &meters));
        }
        fx_ui::show(&ctx, p, s, &meters);
        // The effect windows have just written their knob moves into the project, after this
        // frame's engine sync: push them now, so a sweep is heard in the frame it is made
        // instead of a frame later (see `EngineSync::sync_effects`).
        if let Some(sync) = self.sync.as_mut() {
            sync.sync_effects(p);
            if sync.needs_retry() {
                ctx.request_repaint();
            }
        }
        plugin_manager::show(&ctx, p, s);
        import_report::show(&ctx, s);
        hosted_plugins::idle();
        // A plug-in's own process ended: name it once, app-wide. A crash is never silent again —
        // Traven's session was killed by a plug-in he never saw (Q19).
        for name in hosted_plugins::take_crashed() {
            s.status = Some(i18n::trf("Plug-in {} stopped working", &[&name]));
        }
        // A plug-in moved In-process because its window needs it: said once, by name (Q30).
        for notice in hosted_plugins::take_notices() {
            s.status = Some(notice);
        }
        automation::show(&ctx, p, s);
        undo_history::show(&ctx, p, s, &mut self.history);

        side_panes::quick_help(&ctx, &mut self.ui);
        for path in std::mem::take(&mut self.ui.open_paths) {
            self.import(&path, &ctx);
        }
        self.record_audio(&ctx);
        self.run_bounce(&ctx);
        self.play_and_record_midi(&ctx);
        if std::mem::take(&mut self.ui.update_check) {
            self.updater.start_check(true);
        }
        let unsaved = || file_commands::content(&self.project) != self.saved;
        if self.updater.show(&ctx, &unsaved) == updater::Action::Quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Forward live notes (piano keys, note auditioning) to the engine.
        // Notes on tracks past the engine's limit are silent, like the rest of those tracks.
        // A rejected event stays queued (with everything after it, to keep On/Off order)
        // and is retried next frame, so a Note Off is never lost.
        if let Some(sync) = self.sync.as_mut() {
            let mut sent = 0;
            for ev in &self.ui.audition {
                let cmd = match *ev {
                    piano_roll::Audition::On { track, .. }
                        if usize::from(track) >= prowave_engine::MAX_TRACKS =>
                    {
                        None
                    }
                    piano_roll::Audition::On { pitch, vel, track } => {
                        Some(prowave_engine::Command::NoteOn { pitch, vel, track })
                    }
                    piano_roll::Audition::Off { pitch } => {
                        Some(prowave_engine::Command::NoteOff { pitch })
                    }
                    piano_roll::Audition::Control { track, .. }
                        if usize::from(track) >= prowave_engine::MAX_TRACKS =>
                    {
                        None
                    }
                    piano_roll::Audition::Control {
                        track,
                        number,
                        value,
                    } => Some(prowave_engine::Command::LiveControl {
                        track,
                        number,
                        value,
                    }),
                };
                if cmd.is_some_and(|cmd| !sync.engine.send(cmd)) {
                    break;
                }
                sent += 1;
            }
            self.ui.audition.drain(..sent);
            if !self.ui.audition.is_empty() {
                ctx.request_repaint();
            }
        } else {
            self.ui.audition.clear();
        }
        if let Some(cmd) = self.ui.file_cmd.take() {
            self.run_file_cmd(cmd, &ctx);
        }
        if let Some(cmd) = self.ui.midi_cmd.take() {
            self.run_midi_cmd(cmd);
        }
        if std::mem::take(&mut self.ui.export_xml_cmd) {
            self.export_score();
        }
        if std::mem::take(&mut self.ui.import_audio_cmd) {
            self.import_audio_file(&ctx);
        }
        if let Some((track, cmd)) = self
            .ui
            .freeze_cmd
            .take()
            .or_else(|| self.ui.mixer.freeze_cmd.take())
        {
            self.run_freeze(track, cmd);
        }
        if std::mem::take(&mut self.ui.bounce_cmd) {
            self.start_bounce();
        }
        if std::mem::take(&mut self.ui.export_track_cmd) {
            self.export_track();
        }
        if std::mem::take(&mut self.ui.bounce_region_cmd) {
            self.bounce_region_in_place();
        }
        if std::mem::take(&mut self.ui.bounce_join_cmd) {
            self.bounce_and_join();
        }
        if std::mem::take(&mut self.ui.open_band_cmd) {
            self.import_band(&ctx);
        }
        if std::mem::take(&mut self.ui.reveal_cmd) {
            self.reveal_project();
        }
        // The Audio tab shows the running output, its buffer size included, so it is read each frame.
        if self.ui.settings_tab == Some(project_settings::SettingsTab::Audio) {
            self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        }
        project_settings::show(&ctx, &mut self.project, &mut self.ui);
        if let Some(prefs) = self.ui.audio_request.take() {
            self.restart_audio(prefs);
        }
        track_dialogs::show(&ctx, &mut self.project, &mut self.ui);
        plugin_status::show(&ctx, &mut self.ui);
        new_track_dialog::show(&ctx, &mut self.project, &mut self.ui);
        stack_dialog::show(&ctx, &mut self.project, &mut self.ui);
        // The Optimized / Original question for a sample dropped on an instrument track.
        if drop_import::show(&ctx, &mut self.project, &mut self.ui) {
            self.history.record(&self.project);
        }
        // The import question (stretch / sample-rate conversion, Q21).
        if drop_import::show_import_ask(&ctx, &mut self.project, &mut self.ui) {
            self.history.record(&self.project);
        }
        // Q24: the stem screen, opened by a multi-file drop or by "Import Selected" in the
        // browser. The whole set lands as one undo step.
        if let Some(paths) = self.ui.stem_import_paths.take() {
            let rate = self
                .ui
                .audio_info
                .as_ref()
                .map_or(48_000, |i| i.sample_rate);
            if !drop_import::open_stem_set(&paths, None, rate, &mut self.ui.stem_import) {
                self.ui.open_paths.extend(paths);
            }
        }
        if stem_import::show(&ctx, &mut self.project, &mut self.ui) {
            self.history.record(&self.project);
        }
        // TrueMIDI outside the piano roll (Q25): a dock any strip can open and use.
        piano_roll::truemidi_window(&ctx, &mut self.project, &mut self.ui);
        midi_fx_ui::show(&ctx, &mut self.project, &mut self.ui);
        arp_ui::show(&ctx, &mut self.project, &mut self.ui);
        transform_ui::show(&ctx, &mut self.project, &mut self.ui);
        smart_tempo::show(&ctx, &mut self.project, &mut self.ui);
        group_editor::show(&ctx, &mut self.project, &mut self.ui);
        let typed = self
            .project
            .tracks
            .get(self.project.selected_track)
            .map(|t| t.name.clone());
        musical_typing::show(&ctx, &mut self.ui.typing, typed.as_deref());
        drum_machine_ui::show(&ctx, &mut self.project, &mut self.ui);
        self.show_save_prompt(&ctx);
        self.show_revert_prompt(&ctx);
        self.track_history(&ctx);
        window_chrome::resize_edges(&ctx);
    }

    /// Called once on shutdown: the TrueMIDI engine this run started stops with the app, so
    /// quitting does not leave a Python server running in the background.
    fn exit(&mut self) {
        self.ui.piano.truemidi_engine.shutdown();
    }
}

/// A controller message for MIDI Learn: when a mapping (or a pending Learn) covers
/// `(number, channel)` on `track`, the effect parameter it names moves through the strip's
/// automation exactly as a knob does, so Touch, Latch and Write record it. Returns the target
/// that moved, if any.
fn midi_learn_control(
    p: &mut Project,
    track: usize,
    number: u8,
    channel: u8,
    value: u8,
) -> Option<prowave_engine::AutoTarget> {
    if track >= p.tracks.len() {
        return None;
    }
    let (slot, param, norm) = crate::midi_learn::apply(track, number, channel, value)?;
    let target = prowave_engine::AutoTarget::Fx { slot, param };
    let v = crate::automation::natural(&p.tracks[track], target, norm);
    p.tracks[track].auto.shown = target;
    crate::automation::moved(&mut p.tracks[track], target, v);
    Some(target)
}

/// The in-window menu bar; on macOS, where the menus are in the system menu bar, only a line
/// for errors and warnings while there is one.
fn top_bar(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState) {
    let frame = egui::Frame::side_top_panel(ui.style()).fill(menus::bar_fill(s.light_menus));
    // The open input gets a line of its own, and only while it is useful: see
    // `AudioRecorder::input_status_line`. The normal status is left exactly as it was otherwise.
    let input = input_status_line(p, s);
    if menus::IN_WINDOW {
        // Handoff §1: the menu bar is 26 px tall.
        let bar = egui::Panel::top("menu")
            .exact_size(26.0)
            .frame(frame)
            .show(ui, |ui| menus::menu_bar(ui, p, s));
        if window_chrome::CUSTOM {
            let fg = menus::bar_text(s.light_menus);
            window_chrome::bar_controls(ui, bar.response.rect, bar.inner + 8.0, fg);
        }
        if let Some(line) = input {
            input_status_panel(ui, &line, s.light_menus);
        }
    } else if menus::has_status(p, s) || input.is_some() {
        egui::Panel::top("status").frame(frame).show(ui, |ui| {
            ui.horizontal(|ui| {
                menus::status_line(ui, p, s);
                if let Some(line) = &input {
                    ui.colored_label(status_warn_color(s.light_menus), line);
                }
            });
        });
    }
}

/// The warning colour `menus::status_line` uses, for the input diagnostic's line.
fn status_warn_color(light_menus: bool) -> egui::Color32 {
    if light_menus {
        egui::Color32::from_rgb(0xb0, 0x5a, 0x00)
    } else {
        egui::Color32::from_rgb(0xff, 0xb0, 0x40)
    }
}

/// The one input diagnostic the status bar shows: the input is open, an audio track monitors it,
/// and the device delivers no frames (see [`audio_rec::input_status`]). `None` otherwise.
fn input_status_line(p: &Project, s: &UiState) -> Option<String> {
    s.audio_rec.input_status_line(monitored_tracks(p))
}

/// The audio tracks whose I button is on; the engine monitors at most [`prowave_engine::MAX_MONITORS`]
/// of them, the same list `engine_sync::monitors_of` sends.
fn monitored_tracks(p: &Project) -> usize {
    p.tracks
        .iter()
        .filter(|t| t.kind == model::TrackKind::Audio && t.monitor)
        .take(prowave_engine::MAX_MONITORS)
        .count()
}

/// The input diagnostic's own status line, under the menu bar where the menus are in the window.
fn input_status_panel(ui: &mut egui::Ui, line: &str, light_menus: bool) {
    let frame = egui::Frame::side_top_panel(ui.style()).fill(menus::bar_fill(light_menus));
    egui::Panel::top("input_status")
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(status_warn_color(light_menus), line);
            });
        });
}

/// Opens the output the saved choice asks for. A saved device that is gone, or will not start,
/// gives the system's default output instead; the flag tells the caller that happened.
fn open_output(
    prefs: &audio_prefs::AudioPrefs,
) -> Result<(prowave_engine::Engine, bool), prowave_engine::EngineError> {
    prowave_engine::set_processing_threads(prefs.threads.unwrap_or(0));
    match prowave_engine::Engine::start_on(prefs.device.as_deref(), prefs.buffer) {
        Ok(engine) => Ok((engine, false)),
        Err(e) if prefs.device.is_some() => {
            tracing::warn!("saved audio output failed ({e}); using the system default");
            prowave_engine::Engine::start_on(None, prefs.buffer).map(|engine| (engine, true))
        }
        Err(e) => Err(e),
    }
}

/// The MIDI sender for one engine: it plays the engine's note, time code and clock queues out
/// on the project's ports.
fn start_midi_out(sync: &mut engine_sync::EngineSync) -> Option<midi_out::MidiOut> {
    sync.take_midi_out()
        .zip(sync.take_mtc_out())
        .zip(sync.take_clock_out())
        .map(|((notes, mtc), clock)| {
            midi_out::MidiOut::start(midi_out::Queues { notes, mtc, clock })
        })
}

/// Log to stderr; `RUST_LOG` overrides the default (warnings, plus info from ProWave; the
/// Vulkan loader's harmless layer-manifest warnings from `wgpu_hal` are hidden).
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,wgpu_hal=error,prowave=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// The Pro Wave logo, 256×256 with transparency (generated from dist/icons/prowave-1024.png).
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

/// The Flex and Smart Tempo layout pictures (`PROWAVE_SHOT_SCENE=flex…`): a drum loop on an
/// audio track, made in the temporary folder, with Flex markers, a Flex Pitch MIDI track and
/// a Groove Track; `flexeditor` opens the Smart Tempo Editor on it, `flexmenu` the loop's
/// right-click menu and `flexgroove` a track's.
fn shot_flex_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    let dir = std::env::temp_dir().join("prowave-shots");
    let _ = std::fs::create_dir_all(&dir);
    let wav = dir.join("Drum Loop.wav");
    // Two bars of a 96 BPM beat: kick, snare and hats, a little late here and there.
    let rate = 44_100usize;
    let beat = 60.0 / 96.0;
    let frames = (beat * 8.0 * 2.0 * rate as f64) as usize;
    let mut v = vec![0f32; frames];
    let mut seed = 7u32;
    for k in 0..32 {
        let t = k as f64 * beat / 2.0 + if k % 4 == 3 { 0.025 } else { 0.0 };
        let at = (t * rate as f64) as usize;
        let (len, level, low) = match k % 4 {
            0 => (9000, 0.9, true),
            2 => (6000, 0.8, false),
            _ => (2500, 0.07, false),
        };
        for i in 0..len {
            if at + i >= frames {
                break;
            }
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let decay = (-(i as f32) / (len as f32 / 5.0)).exp();
            let body = if low {
                (i as f32 * 60.0 * std::f32::consts::TAU / rate as f32).sin()
            } else {
                noise
            };
            v[at + i] += body * level * decay;
        }
    }
    let stereo: Vec<f32> = v.iter().flat_map(|s| [*s, *s]).collect();
    if prowave_engine::write_wav(&wav, &stereo, rate as u32).is_err() {
        return;
    }
    let pr = &mut app.project;
    pr.position_beats = 0.0;
    if import::import_audio(pr, &wav, ctx).is_err() {
        return;
    }
    let t = pr.tracks.len() - 1;
    pr.tracks[t].regions[0].start_bar = 3.0;
    // Move the audio track near the top, where the pictures see it.
    let track = pr.tracks.remove(t);
    pr.tracks.insert(5, track);
    let t = 5;
    flex_edit::set_mode(pr, t, 0, prowave_engine::FlexMode::Rhythmic);
    if let Some(f) = pr.tracks[t].regions[0]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.markers = flex_edit::markers_from(
            (1..32).map(|k| (k as f64 * beat / 2.0, k as f64 * beat / 2.0 * 0.98)),
        );
    }
    groove::set_groove_track(pr, Some(t));
    pr.tracks[0].params.follow_groove = true;
    pr.selected_track = t;
    app.ui.tracks.select_only(t, 0);
    match kind {
        "editor" => smart_tempo::open_editor(&app.project, &mut app.ui, t, 0),
        "menu" => app.ui.tracks.shot_menu = Some((t, Some(0))),
        "groove" => app.ui.tracks.shot_menu = Some((0, None)),
        _ => {}
    }
}

/// The Pointer and Smart Tool pictures (`PROWAVE_SHOT_SCENE=tools…` and `smart-…`): a real drum
/// loop as an audio region on the first track, with a fade in and out, the view zoomed in far
/// enough that the click zones' handles are legible.
fn shot_pointer_scene(app: &mut App, ctx: &egui::Context) {
    shot_flex_scene(app, ctx, "");
    let pr = &mut app.project;
    if pr.tracks.len() > 5 {
        let track = pr.tracks.remove(5);
        pr.tracks.insert(0, track);
    }
    if let Some(reg) = pr.tracks.first_mut().and_then(|t| t.regions.first_mut()) {
        reg.params.fade_in = 1.0;
        reg.params.fade_out = 0.75;
        // Flex markers every half beat would sit under the pictured pointer; the picture is
        // of the Pointer's own click zones.
        if let Some(flex) = reg.audio.as_mut().and_then(|a| a.flex.as_mut()) {
            flex.markers.clear();
        }
    }
    pr.selected_track = 0;
    app.ui.tracks.select_only(0, 0);
    // Zoomed in enough that the handles are legible.
    app.ui.tracks.bar_w = 200.0;
    app.ui.tracks.row_h = 60.0;
    app.ui.tracks.scroll_x = 8.0 * (200.0 / pr.bar_len(0) as f32) - 60.0;
    app.ui.tracks.scroll_y = 0.0;
}

/// The trim pictures (`PROWAVE_SHOT_SCENE=trim…`): one two-second file drawn four ways, with a
/// waveform that ramps from silence to full so time-scale mistakes are obvious — the whole
/// region, an end trim (the file's first second, ending at half height), a start trim (the
/// file's second second, starting at half height) and an Option+trim time stretch with the
/// Flex indicator on its dragged edge (`trim-option`). The end trim's right edge and the start
/// trim's left edge are the same moment of the recording: their peaks must line up.
fn shot_trim_scene(app: &mut App, kind: &str) {
    use crate::model::{AudioRegion, Region, RegionParams, Track, TrackKind};
    use prowave_engine::AudioFile;
    use std::sync::{Arc, OnceLock};
    let mut p = Project::empty();
    p.tracks.clear();
    p.tempo = 120.0;
    // Two seconds at 44.1 kHz: one bar at 120 BPM. Its waveform is a ramp, so the height at a
    // column says which moment of the file it is.
    let file = AudioFile {
        path: "ramp.wav".into(),
        sample_rate: 44_100,
        frames: 88_200,
        channels: 2,
    };
    let peaks: Arc<OnceLock<Vec<(f32, f32)>>> = Arc::new(OnceLock::new());
    let _ = peaks.set(
        (0..256)
            .map(|i| {
                let t = i as f32 / 255.0;
                (-t, t)
            })
            .collect(),
    );
    let audio = |peaks: &Arc<OnceLock<Vec<(f32, f32)>>>| AudioRegion {
        peaks: peaks.clone(),
        ..AudioRegion::whole(file.clone(), peaks.clone())
    };
    let region = |name: &str, start_bar: f32, len_bars: f32, audio: AudioRegion| Region {
        name: name.into(),
        start_bar,
        len_bars,
        notes: Vec::new(),
        controls: Vec::new(),
        folder: None,
        audio: Some(audio),
        params: RegionParams::default(),
        generated: None,
    };
    let mut track = Track::new("Audio 1", TrackKind::Audio);
    track.regions.push(region("Whole", 1.0, 1.0, audio(&peaks)));
    // The end trimmed in to half a bar: the first second of the file plays, ending at half
    // height; the old drawing stretched the whole file across it and ended at full height.
    track
        .regions
        .push(region("End trim", 2.5, 0.5, audio(&peaks)));
    // The start trimmed in by half a bar: the second second of the file plays, starting at half
    // height exactly where the end trim stopped.
    let mut trimmed = audio(&peaks);
    trimmed.content_offset = 44_100;
    track.regions.push(region("Start trim", 4.0, 0.5, trimmed));
    p.tracks.push(track);
    p.selected_track = 0;
    app.project = p;
    app.ui.tracks.select_only(0, 0);
    app.ui.tracks.bar_w = 130.0;
    app.ui.tracks.row_h = 80.0;
    app.ui.tracks.scroll_x = 0.0;
    app.ui.tracks.scroll_y = 0.0;
    if kind == "option" {
        // The Option+trim stretch: Flex on the end-trimmed region, the Flex markers drawn and
        // the time-stretch indicator on the dragged end edge.
        if let Some(reg) = app.project.tracks[0].regions.get_mut(1) {
            if let Some(a) = reg.audio.as_mut() {
                let original = a.file.clone();
                let mut flex = crate::flex_edit::FlexEdit::new(
                    original.clone(),
                    prowave_engine::FlexMode::Rhythmic,
                );
                flex.markers = vec![prowave_engine::WarpPoint {
                    src: 1.998,
                    dst: 0.998,
                }];
                a.flex = Some(flex);
            }
        }
        app.ui.tracks.shot_hover = Some((0, 1, 0.995, 0.5));
        app.ui.tracks.shot_stretch = true;
    }
}

/// The Mixer layout pictures (`PROWAVE_SHOT_SCENE=mix…`): the demo project playing, with two
/// Aux strips (a reverb and a delay), sends to them, effects on the strips, a compressor
/// working, and automation in its different modes. `mixfx` also opens the compressor's window,
/// `mixeq` the Channel EQ's (with a dynamic band), `mixeqempty`/`mixeqone` the fresh and the
/// one-band EQ window, `mixspace` the Space Designer's and `mixauto` the Automation editor;
/// `mixplugin` puts a hosted plug-in on a strip and opens its window, `mixplugins` opens the
/// Plugin Manager.
fn shot_mixer_scene(app: &mut App, ctx: &egui::Context, kind: &str) {
    use model::{AutoMode, AutoTarget, Insert, SendSlot, TrackKind};
    use prowave_engine::FxKind;
    let p = &mut app.project;
    let aux = |p: &mut model::Project, name: &str, kind: FxKind, mix: usize| {
        let i = p.add_track(TrackKind::Aux);
        p.tracks[i].name = name.into();
        let mut fx = Insert::new(kind);
        fx.params[mix] = 1.0;
        p.tracks[i].inserts = vec![fx];
        p.tracks[i].volume_db = -4.0;
    };
    aux(p, "Hall Reverb", FxKind::Reverb, 3);
    aux(p, "Echo", FxKind::Delay, 4);
    let at =
        |p: &model::Project, name: &str| p.tracks.iter().position(|t| t.name == name).unwrap_or(0);
    let piano = at(p, "Classic Electric Piano");
    let grand = at(p, "Steinway Grand Piano");
    let pad = at(p, "Analog Pad");
    let drums = at(p, "Drummer");
    let bass = at(p, "Electric Bass");
    let vocal = at(p, "Lead Vocal");
    for (t, a, b) in [
        (piano, 0.45, 0.30),
        (grand, 0.35, 0.0),
        (pad, 0.60, 0.25),
        (bass, 0.20, 0.0),
        (vocal, 0.58, 0.42),
    ] {
        let mut v = vec![SendSlot {
            bus: Some(1),
            level: a,
            pre: t == pad,
        }];
        if b > 0.0 {
            v.push(SendSlot {
                bus: Some(2),
                level: b,
                pre: false,
            });
        }
        p.tracks[t].sends = v;
    }
    // The twelve-band EQ: a low shelf, two bells and a high shelf, the mockup's shape.
    use prowave_engine::eq::{self as eq_engine, field as eq_field};
    let mut eq = Insert::new(FxKind::ChannelEq);
    let mut set_band = |insert: &mut Insert,
                        band: usize,
                        kind: eq_engine::BandKind,
                        hz: f32,
                        gain: f32,
                        q: f32| {
        let at = |field: usize| eq_engine::index(band, field);
        insert.params[at(eq_field::ON)] = 1.0;
        insert.params[at(eq_field::TYPE)] = kind as usize as f32;
        insert.params[at(eq_field::FREQ)] = hz;
        insert.params[at(eq_field::GAIN)] = gain;
        insert.params[at(eq_field::Q)] = q;
    };
    set_band(&mut eq, 0, eq_engine::BandKind::LowShelf, 120.0, 4.0, 0.7);
    set_band(&mut eq, 1, eq_engine::BandKind::Bell, 600.0, -3.5, 1.4);
    set_band(
        &mut eq,
        2,
        eq_engine::BandKind::HighShelf,
        8_000.0,
        5.0,
        0.7,
    );
    // Band 2 is dynamic (the Pro-Q gesture's result): -8 dB of compression at its Auto
    // threshold, so the `mixeq` picture shows the range it can move through.
    eq.params[eq_engine::index(1, eq_field::DYN_RANGE)] = -8.0;
    eq.params[eq_engine::index(1, eq_field::DYN_THRESHOLD)] = eq_engine::AUTO_THRESHOLD;
    p.tracks[piano].inserts = vec![Insert::new(FxKind::Delay), eq];
    let mut eq2 = Insert::new(FxKind::ChannelEq);
    set_band(&mut eq2, 0, eq_engine::BandKind::LowShelf, 100.0, -2.0, 0.7);
    set_band(&mut eq2, 1, eq_engine::BandKind::Bell, 2_500.0, 5.0, 0.9);
    set_band(
        &mut eq2,
        2,
        eq_engine::BandKind::HighShelf,
        10_000.0,
        1.0,
        0.7,
    );
    let mut comp = Insert::new(FxKind::Compressor);
    comp.params[0] = -34.0;
    comp.params[1] = 6.0;
    p.tracks[grand].inserts = vec![eq2, comp];
    let mut multi = Insert::new(FxKind::MultiEq);
    set_band(&mut multi, 0, eq_engine::BandKind::LowShelf, 70.0, 3.0, 0.7);
    set_band(&mut multi, 1, eq_engine::BandKind::Bell, 200.0, -4.0, 1.2);
    set_band(&mut multi, 2, eq_engine::BandKind::Bell, 700.0, 2.5, 1.5);
    set_band(&mut multi, 3, eq_engine::BandKind::Bell, 2_200.0, -3.0, 2.0);
    set_band(&mut multi, 4, eq_engine::BandKind::Bell, 5_500.0, 5.0, 1.0);
    set_band(
        &mut multi,
        5,
        eq_engine::BandKind::HighShelf,
        11_000.0,
        -2.0,
        0.7,
    );
    p.tracks[pad].inserts = vec![Insert::new(FxKind::Chorus), multi];
    // A noise gate and a limiter on the vocal, and a group of the two pianos.
    let mut gate = Insert::new(FxKind::Gate);
    gate.params[0] = -38.0;
    let mut limiter = Insert::new(FxKind::Limiter);
    limiter.params[0] = 9.0;
    limiter.params[1] = -3.0;
    p.tracks[vocal].inserts = vec![gate, limiter];
    if let Some(g) = p.add_group("Keys") {
        p.assign_group(piano, Some(g));
        p.assign_group(grand, Some(g));
    }
    for (t, mode) in [
        (piano, AutoMode::Read),
        (grand, AutoMode::Read),
        (pad, AutoMode::Touch),
        (drums, AutoMode::Latch),
        (bass, AutoMode::Off),
    ] {
        p.tracks[t].auto.mode = mode;
    }
    for (beat, db) in [
        (0.0, -9.0),
        (16.0, -3.2),
        (32.0, -9.0),
        (48.0, -1.0),
        (64.0, -12.0),
    ] {
        p.tracks[piano].auto.set_point(AutoTarget::Volume, beat, db);
    }
    for (beat, pan) in [(0.0, -0.6), (24.0, 0.6), (48.0, -0.2)] {
        p.tracks[piano].auto.set_point(AutoTarget::Pan, beat, pan);
    }
    p.tracks[grand]
        .auto
        .set_point(AutoTarget::Volume, 0.0, -4.0);
    // The Tape Delay's feedback follows a lane with bent stretches.
    let feedback = AutoTarget::Fx { slot: 0, param: 1 };
    for (beat, v) in [(0.0, 0.2), (16.0, 0.8), (40.0, 0.35), (60.0, 0.9)] {
        p.tracks[piano].auto.set_point(feedback, beat, v);
    }
    p.tracks[piano].auto.fx[0].points[0].curve = 0.7;
    p.tracks[piano].auto.fx[0].points[1].curve = -0.6;
    p.tracks[piano].auto.shown = feedback;
    let (piano_t, grand_t) = (piano, grand);
    p.selected_track = grand_t;
    p.position_beats = 16.0;
    p.playing = true;
    // The silence pictures (`PROWAVE_SHOT_SILENT=1`): the transport stopped, so the dynamics
    // windows can be photographed reading 0 dB of gain reduction and a flat trace.
    if std::env::var("PROWAVE_SHOT_SILENT").is_ok() {
        p.playing = false;
    }
    app.ui.show_mixer = true;
    app.ui.bottom = Bottom::Mixer;
    match kind {
        // Q24: the stem import screen with a folder of named stems, for its picture.
        "stems" => {
            let dir = std::env::temp_dir().join("prowave-shot-stems");
            let _ = std::fs::create_dir_all(&dir);
            let rate = 48_000u32;
            let names = ["Kick", "Snare", "Hats", "Bass", "Vocal", "Keys", "Guitar", "FX"];
            let mut paths = Vec::new();
            for name in names {
                let frames = (1.6 * rate as f32) as usize;
                let mut v = vec![0.0f32; frames * 2];
                let mut seed = 0x9e37_79b9u32;
                for i in 0..frames {
                    let t = i as f32 / rate as f32;
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let noise = ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.3;
                    let s = match name {
                        "Kick" => (std::f32::consts::TAU * 55.0 * t).sin() * (-9.0 * t).exp(),
                        "Snare" => noise * (1.0 - (t * 14.0).fract()).powi(2),
                        "Hats" => noise * if (t * 8.0).fract() < 0.12 { 0.8 } else { 0.0 },
                        "Bass" => (std::f32::consts::TAU * 82.0 * t).sin() * 0.4,
                        "Vocal" => {
                            (std::f32::consts::TAU * (220.0 + 6.0 * (t * 5.0).sin()) * t).sin()
                                * 0.35
                        }
                        "Keys" => {
                            ((std::f32::consts::TAU * 261.6 * t).sin()
                                + (std::f32::consts::TAU * 329.6 * t).sin()
                                + (std::f32::consts::TAU * 392.0 * t).sin())
                                * 0.18
                        }
                        "Guitar" => {
                            (std::f32::consts::TAU * 196.0 * t).sin() * (-2.0 * t).exp() * 0.45
                        }
                        _ => noise * (0.2 + t * 0.3),
                    };
                    v[i * 2] = s;
                    v[i * 2 + 1] = s;
                }
                let path = dir.join(format!("{name}.wav"));
                let _ = prowave_engine::write_wav(&path, &v, rate);
                paths.push(path);
            }
            app.ui.stem_import = Some(crate::stem_import::StemImport::new(paths, None, rate));
        }
        "fx" => app.ui.mixer.fx_window = Some((grand_t, 1)),
        "eq" => {
            app.ui.mixer.fx_window = Some((piano_t, 1));
            // Select the dynamic band so its band panel shows the -8 dB range.
            crate::fx_ui::shot_select(ctx, piano_t, 1, Some(1), 12.0);
        }
        // The Pro-Q starting point (a fresh EQ shows no bands), one band, and the band panel
        // of a dynamic band (`mixeq` above).
        "eqempty" => {
            app.project.tracks[bass].inserts = vec![Insert::new(FxKind::ChannelEq)];
            app.ui.mixer.fx_window = Some((bass, 0));
            crate::fx_ui::shot_select(ctx, bass, 0, None, 12.0);
        }
        "eqone" => {
            let mut one = Insert::new(FxKind::ChannelEq);
            set_band(&mut one, 0, eq_engine::BandKind::Bell, 250.0, -4.0, 1.2);
            app.project.tracks[bass].inserts = vec![one];
            app.ui.mixer.fx_window = Some((bass, 0));
            crate::fx_ui::shot_select(ctx, bass, 0, Some(0), 12.0);
        }
        // Spectral dynamics (Pro-Q 4's spectral mode, engine ticket E1): a 1 kHz bell with a
        // -12 dB range, its dynamics panel open so the spectral toggle and the processing
        // resolution show, and the analyzer's published per-bin curve shaded on the display
        // (run with PROWAVE_FX_SHOT_ANALYZER=1; the fixture's resonance falls inside the band).
        "eqspectral" => {
            let mut one = Insert::new(FxKind::ChannelEq);
            set_band(&mut one, 0, eq_engine::BandKind::Bell, 1_000.0, 5.0, 2.0);
            one.params[eq_engine::index(0, eq_engine::field::DYN_RANGE)] = -12.0;
            one.params[eq_engine::index(0, eq_engine::field::DYN_THRESHOLD)] = -30.0;
            one.params[eq_engine::SPECTRAL_MODE] = 1.0;
            one.params[eq_engine::SPECTRAL_RESOLUTION] = 1.0;
            app.project.tracks[bass].inserts = vec![one];
            app.ui.mixer.fx_window = Some((bass, 0));
            crate::fx_ui::shot_select(ctx, bass, 0, Some(0), 12.0);
            crate::fx_ui::shot_open_dynamics(ctx, bass, 0);
        }
        "multi" => app.ui.mixer.fx_window = Some((pad, 1)),
        // The multi-band compressor's Pro-MB display: three bands apart, the middle one
        // selected so the band panel below shows its controls. Run it with
        // PROWAVE_FX_SHOT_ANALYZER=1 for the spectrum and the per-band GR bars.
        "multicomp" => {
            let mut mc = Insert::new(FxKind::MultiComp);
            mc.params[0] = -24.0;
            mc.params[1] = 3.0;
            mc.params[2] = 2.0;
            mc.params[3] = 220.0;
            mc.params[4] = -18.0;
            mc.params[5] = 4.0;
            mc.params[6] = 1.0;
            mc.params[7] = 3_500.0;
            mc.params[8] = -12.0;
            mc.params[9] = 2.0;
            mc.params[10] = 3.0;
            mc.params[11] = 15.0;
            mc.params[12] = 180.0;
            if let Some(auto) = FxKind::MultiComp.auto_gain_param() {
                mc.params[auto] = 1.0;
            }
            app.project.tracks[pad].inserts = vec![Insert::new(FxKind::Chorus), mc];
            app.ui.mixer.fx_window = Some((pad, 1));
            crate::fx_ui::shot_select(ctx, pad, 1, Some(1), 12.0);
        }
        // Auto Gain on a compressor: the switch lit and the make-up read-out (the analyzer
        // fixture supplies the number in a layout picture).
        "autogain" => {
            let mut comp = Insert::new(FxKind::Compressor);
            comp.params[0] = -30.0;
            comp.params[1] = 4.0;
            if let Some(auto) = FxKind::Compressor.auto_gain_param() {
                comp.params[auto] = 1.0;
            }
            app.project.tracks[grand].inserts = vec![comp];
            app.ui.mixer.fx_window = Some((grand, 0));
        }
        // Auto Gain on the EQs, the gate and the limiter: the switch lit and the make-up
        // read-out, the EQ's in the bottom bar (it has no knob rack), the others in the panel.
        "autogain-eq" => {
            let mut eq = Insert::new(FxKind::ChannelEq);
            set_band(&mut eq, 0, eq_engine::BandKind::Bell, 250.0, -4.0, 1.2);
            set_band(
                &mut eq,
                1,
                eq_engine::BandKind::HighShelf,
                6_000.0,
                3.0,
                0.7,
            );
            if let Some(auto) = FxKind::ChannelEq.auto_gain_param() {
                eq.params[auto] = 1.0;
            }
            app.project.tracks[bass].inserts = vec![eq];
            app.ui.mixer.fx_window = Some((bass, 0));
            crate::fx_ui::shot_select(ctx, bass, 0, Some(0), 12.0);
        }
        "autogain-gate" => {
            let mut gate = Insert::new(FxKind::Gate);
            gate.params[0] = -40.0;
            gate.params[1] = -50.0;
            if let Some(auto) = FxKind::Gate.auto_gain_param() {
                gate.params[auto] = 1.0;
            }
            app.project.tracks[bass].inserts = vec![gate];
            app.ui.mixer.fx_window = Some((bass, 0));
        }
        "autogain-limiter" => {
            let mut lim = Insert::new(FxKind::Limiter);
            lim.params[0] = 6.0;
            lim.params[1] = -1.0;
            if let Some(auto) = FxKind::Limiter.auto_gain_param() {
                lim.params[auto] = 1.0;
            }
            app.project.tracks[bass].inserts = vec![lim];
            app.ui.mixer.fx_window = Some((bass, 0));
        }
        "limiter" => app.ui.mixer.fx_window = Some((vocal, 1)),
        "master" => {
            // The Mastering Glue preset on the Stereo Out strip.
            let mut glue = Insert::new(FxKind::Reverb);
            glue.params = space_designer_ui::mastering_preset(0);
            app.project.master_inserts = vec![glue];
            app.ui.mixer.fx_window = Some((mixer::MASTER_STRIP, 0));
        }
        "space" => {
            app.project.tracks[bass].inserts = vec![Insert::new(FxKind::Reverb)];
            app.ui.mixer.fx_window = Some((bass, 0));
        }
        // A hosted plug-in's window: the first Audio Unit the system lists (macOS has its
        // own), since no plug-in file is certain to be installed.
        "plugin" => {
            if let Some(info) = prowave_plugin_host::scan_audio_units().first() {
                let hosted = Insert::new_hosted(hosted_plugins::add(info, None));
                app.project.tracks[bass].inserts = vec![hosted];
                app.ui.mixer.fx_window = Some((bass, 0));
            }
        }
        "plugins" => app.ui.show_plugin_manager = true,
        // `mixfx:<name>`: any stock effect (FxKind::name, e.g. "Channel EQ") on the bass
        // track, its window open; for screenshots of effect windows (see
        // claude/STOCK-PLUGINS-HANDOFF.md, "Checking your work").
        k if k.starts_with("fx:") || k.starts_with("fxdetails:") => {
            let details = k.starts_with("fxdetails:");
            let name = if details { &k[10..] } else { &k[3..] };
            if details {
                crate::round3_ui::show_details_page(ctx);
            }
            if let Some(kind) = FxKind::ALL.iter().copied().find(|f| f.name() == name) {
                let mut fx = Insert::new(kind);
                if kind == FxKind::ChannelEq {
                    fx.params[..5].copy_from_slice(&[4.0, -3.5, 600.0, 1.4, 5.0]);
                }
                // The Tape Delay picture is of the moving echo field: a ping-pong echo with
                // enough feedback that several nodes and their ripples are in the shot.
                if kind == FxKind::Delay {
                    fx.params[1] = 0.52; // Feedback
                    fx.params[3] = 1.0; // Ping-Pong: echoes alternate L / R
                    fx.params[4] = 0.4; // Mix
                }
                // `PROWAVE_FX_SHOT_SYNC=1`: the Chorus, the Phaser or Space Designer with its
                // tempo sync on, for the P1 sync pictures.
                if std::env::var("PROWAVE_FX_SHOT_SYNC").is_ok() {
                    match kind {
                        FxKind::Chorus => {
                            fx.params[prowave_engine::CHORUS_SYNC] = 1.0;
                            fx.params[prowave_engine::CHORUS_DIVISION] = 2.0;
                        }
                        FxKind::Phaser => {
                            fx.params[prowave_engine::PHASER_SYNC] = 1.0;
                            fx.params[prowave_engine::PHASER_DIVISION] = 2.0;
                        }
                        FxKind::Reverb => {
                            fx.params[prowave_engine::sd::PREDELAY_SYNC] = 1.0;
                            fx.params[prowave_engine::sd::PREDELAY_DIVISION] = 2.0;
                        }
                        _ => {}
                    }
                }
                // The analog set's pictures: each faceplate at a setting that shows its dials
                // where the board draws them, and its meter at a reading (the meter's shot
                // fixture, `PROWAVE_FX_SHOT_METER`, supplies the number when no audio device
                // runs on this machine).
                {
                    use prowave_engine::analog::idx;
                    match kind {
                        FxKind::Fet76 => {
                            // The kit's own reference composite settings: INPUT 0.62 of its
                            // range, OUTPUT 0.72, ATTACK 0.35, RELEASE 0.5, and the ALL ratio
                            // button lit, so a picture shows the faceplate exactly as the kit
                            // designed it (the comparison against reference_composite.png).
                            fx.params[idx::fet::INPUT] = 7.2;
                            fx.params[idx::fet::OUTPUT] = 30.4;
                            fx.params[idx::fet::ATTACK] = 2.1;
                            fx.params[idx::fet::RELEASE] = 3.0;
                            fx.params[idx::fet::RATIO] = 4.0;
                        }
                        FxKind::Opto2a => {
                            fx.params[idx::opto::PEAK_REDUCTION] = 65.0;
                            fx.params[idx::opto::GAIN] = 62.0;
                        }
                        FxKind::BusVca => {
                            fx.params[idx::bus::THRESHOLD] = -8.0;
                            fx.params[idx::bus::RATIO] = 1.0;
                            fx.params[idx::bus::ATTACK] = 4.0;
                            fx.params[idx::bus::RELEASE] = 4.0;
                            fx.params[idx::bus::MAKEUP] = 3.0;
                            fx.params[idx::bus::SC_HPF] = 1.0;
                        }
                        FxKind::ClassicVca => {
                            fx.params[idx::dbx::THRESHOLD] = -22.0;
                            fx.params[idx::dbx::COMPRESSION] = 4.0;
                            fx.params[idx::dbx::OUTPUT] = 4.0;
                            fx.params[idx::dbx::OVEREASY] = 1.0;
                            fx.params[idx::dbx::STEREO] = 1.0;
                        }
                        FxKind::ConsoleEq => {
                            fx.params[idx::console::INPUT] = 2.0;
                            fx.params[idx::console::LOW_FREQ] = 2.0;
                            fx.params[idx::console::LOW_GAIN] = 1.5;
                            fx.params[idx::console::MID_FREQ] = 3.0;
                            fx.params[idx::console::MID_GAIN] = 2.5;
                            fx.params[idx::console::HIGH_GAIN] = 2.0;
                            fx.params[idx::console::HIGH_PASS] = 2.0;
                        }
                        FxKind::GraphicEq => {
                            for (band, db) in [6.0, 5.0, 3.0, 1.0, 0.0, -1.0, 0.0, 2.0, 4.0, 5.0]
                                .into_iter()
                                .enumerate()
                            {
                                fx.params[band] = db;
                            }
                        }
                        FxKind::ColourVerb => {
                            // The board's Large Hall · Velvet settings, so the picture is the
                            // design's own display and read-outs.
                            use prowave_engine::verb::colour_idx as i;
                            fx.params[i::ROOM] = 2.0; // Concert Hall
                            fx.params[i::ATTACK] = 30.0;
                            fx.params[i::SIZE] = 70.0;
                            fx.params[i::DENSITY] = 65.0;
                            fx.params[i::DISTANCE] = 40.0;
                            fx.params[i::PREDELAY] = 24.0;
                            fx.params[i::DECAY] = 2.4;
                            fx.params[i::DRY] = 100.0;
                            fx.params[i::WET] = 28.0;
                            fx.params[i::WIDTH] = 100.0;
                            fx.params[i::EARLY_LATE] = 50.0;
                            fx.params[i::MONO_MAKER] = 1.0;
                            fx.params[i::MONO_FREQ] = 120.0;
                            fx.params[i::QUALITY] = 2.0;
                            fx.params[i::MOD_RATE] = 0.6;
                            fx.params[i::MOD_DEPTH] = 18.0;
                            let eq = [0.0, 2.0, -2.5, 1.5, -3.0, 0.0];
                            for (band, gain) in eq.into_iter().enumerate() {
                                fx.params[i::EQ + band] = gain;
                            }
                        }
                        FxKind::SilkVerb => {
                            // The board's Smooth Plate settings.
                            use prowave_engine::verb::silk_idx as i;
                            fx.params[i::PREDELAY] = 20.0;
                            fx.params[i::REFLECTIVITY] = 70.0;
                            fx.params[i::SIZE] = 60.0;
                            fx.params[i::DENSITY_TIME] = 80.0;
                            fx.params[i::LOW_CUT] = 80.0;
                            fx.params[i::HIGH_CUT] = 9000.0;
                            fx.params[i::MODULATION] = 1.0;
                            fx.params[i::MOD_RATE] = 0.5;
                            fx.params[i::MOD_PHASE] = 90.0;
                            fx.params[i::MOD_INTENSITY] = 30.0;
                            fx.params[i::DRY] = 100.0;
                            fx.params[i::WET] = 24.0;
                        }
                        FxKind::Flanger => {
                            // The board's Jet Sweep settings.
                            use prowave_engine::flanger::idx as i;
                            fx.params[i::SYNC] = 0.0;
                            fx.params[i::RATE] = 0.42;
                            fx.params[i::INTENSITY] = 62.0;
                            fx.params[i::FEEDBACK] = 55.0;
                            fx.params[i::MIX] = 50.0;
                            fx.params[i::SHAPE] = 0.0;
                            fx.params[i::DELAY] = 1.4;
                            fx.params[i::STEREO] = 90.0;
                            fx.params[i::LOW_CUT] = 20.0;
                            fx.params[i::THRU_ZERO] = 0.0;
                            fx.params[i::DIVISION] = 4.0;
                        }
                        FxKind::PultEq => {
                            // The Pultec faceplate's dials (see `pult_eq::idx`).
                            fx.params[0] = 1.0; // Mode: Stereo
                            fx.params[3] = 6.0; // Low Boost
                            fx.params[4] = 3.0; // Low Atten
                            fx.params[5] = 5.0; // High Boost
                            fx.params[6] = 4.0; // High Freq (10 kHz)
                            fx.params[7] = 6.0; // Bandwidth
                            fx.params[8] = 2.0; // High Atten
                            fx.params[9] = 1.0; // Atten Freq (10 kHz)
                        }
                        _ => {}
                    }
                }
                app.project.tracks[bass].inserts = vec![fx];
                app.ui.mixer.fx_window = Some((bass, 0));
            }
        }
        // `motion-delay` / `motion-chorus` / `motion-phaser`: one note on the bass through
        // that effect at a fixed position, so the motion pictures show the display animating
        // with real audio at two different moments (the demo song's rhythmic bass restarts the
        // Tape Delay's now line too often to photograph the sweep).
        "motion-delay" | "motion-chorus" | "motion-phaser" => {
            let kind = match kind {
                "motion-delay" => FxKind::Delay,
                "motion-chorus" => FxKind::Chorus,
                _ => FxKind::Phaser,
            };
            let mut fx = Insert::new(kind);
            if kind == FxKind::Delay {
                fx.params[1] = 0.6; // Feedback
                fx.params[3] = 1.0; // Ping-Pong: echoes alternate L / R
                fx.params[4] = 0.45; // Mix
            }
            app.project.tracks[bass].inserts = vec![fx];
            if let Some(region) = app.project.tracks[bass].regions.first_mut() {
                // One note a moment after the transport starts, so the plug-in window's tap is
                // already enabled when its attack arrives (the echo field's now line starts
                // there), held for a minute so the picture can be taken at any frame.
                region.notes = vec![model::Note {
                    start: 16.0,
                    len: 128.0,
                    pitch: 40,
                    vel: 110,
                    muted: false,
                }];
            }
            app.project.position_beats = 15.5;
            app.project.playing = true;
            app.ui.mixer.fx_window = Some((bass, 0));
        }
        "auto" => {
            app.ui.mixer.auto_editor.track = Some(piano_t);
            app.ui.mixer.auto_editor.span = 72.0;
        }
        // The analyzers over a voice, for the `spectrum-fill` pictures: a synthesized sung vowel
        // on the Lead Vocal strip (written to the temp folder; no user file is ever opened)
        // through a flat Channel EQ (`vocal`) or a Multi-Band Compressor (`vocalmulti`), the
        // transport playing, so the spectrum in the picture is the engine's real tap.
        // `PROWAVE_SHOT_FRAMES` chooses the moment: inside the 2.5 s note for the "loud"
        // picture, seconds after it for the "after a gap" one.
        "vocal" | "vocalmulti" => {
            shot_vocal_track(p, ctx, vocal);
            let multi = kind == "vocalmulti";
            if multi {
                // The engine's three bands: threshold / ratio / output, then the two
                // crossovers, then the shared attack and release.
                let mut mc = Insert::new(FxKind::MultiComp);
                mc.params[0] = -30.0;
                mc.params[1] = 3.0;
                mc.params[2] = 1.5;
                mc.params[4] = -24.0;
                mc.params[5] = 4.0;
                mc.params[6] = 2.0;
                mc.params[8] = -18.0;
                mc.params[9] = 2.0;
                mc.params[10] = 1.0;
                mc.params[3] = 300.0;
                mc.params[7] = 3_500.0;
                mc.params[11] = 15.0;
                mc.params[12] = 180.0;
                p.tracks[vocal].inserts = vec![mc];
            } else {
                // A flat EQ with no band selected, so the analyzer is the thing in the picture.
                p.tracks[vocal].inserts = vec![Insert::new(FxKind::ChannelEq)];
            }
            p.position_beats = 0.0;
            p.playing = true;
            app.ui.mixer.fx_window = Some((vocal, 0));
            crate::fx_ui::shot_select(ctx, vocal, 0, multi.then_some(1), 12.0);
        }
        // `pickermenu`, `pickermenuend` and `pickersearch`: an insert slot's plug-in menu open
        // on the stand-in catalog, so the picture shows what the list does with more plug-ins
        // than fit. `pickermenuend` scrolls the list to its end (the tail a wheel or the arrow
        // keys reach) and `pickersearch` has a search typed and the menu still open, Traven's
        // second bug. See `hosted_plugins::install_shot_catalog`.
        "pickermenu" | "pickermenuend" | "pickersearch" => {
            hosted_plugins::install_shot_catalog();
            app.project.tracks[piano].inserts.clear();
            app.ui.mixer.scroll_x = 0.0;
            app.ui.mixer.shot_menu = Some((piano, 0));
            if kind == "pickersearch" {
                app.ui.mixer.picker_search = "a".to_string();
            }
            if kind == "pickermenuend" {
                crate::plugin_picker::SHOT_SCROLL_TO_END
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        _ => {}
    }
}

/// Puts the synthesized voice on `track` for the `spectrum-fill` pictures: an audio region
/// streamed from the temp folder, so the analyzer pictures analyze real engine output.
fn shot_vocal_track(p: &mut model::Project, ctx: &egui::Context, track: usize) {
    let Some(path) = shot_vocal_audio() else {
        return;
    };
    let Ok(file) = prowave_engine::AudioFile::open(&path) else {
        return;
    };
    let secs = file.duration_secs() as f32;
    // 120 bpm: a bar is 2 s, so the region lasts the file.
    let bars = (secs * p.tempo / 240.0).max(0.25);
    p.tracks[track].regions = vec![model::Region {
        name: "Vocal Take".into(),
        start_bar: 1.0,
        len_bars: bars,
        notes: Vec::new(),
        controls: Vec::new(),
        folder: None,
        generated: None,
        audio: Some(crate::import::audio_region(file, ctx)),
        params: model::RegionParams::default(),
    }];
    p.tracks[track].kind = model::TrackKind::Audio;
    p.song_rev += 1;
}

/// The voice the `spectrum-fill` pictures analyze: a synthesized sung vowel, so no recording of
/// Traven's is ever opened. A 110 Hz voice on the formants of an "ah" (700 / 1220 / 2600 Hz)
/// with 5 Hz vibrato, a 30 ms attack, 2.5 s long, then silence — the note a real take would hold
/// and the gap after it. Written to the temp folder (a few hundred kB) and streamed by the
/// engine like any audio region.
fn shot_vocal_audio() -> Option<std::path::PathBuf> {
    use std::f32::consts::TAU;
    let dir = std::env::temp_dir().join("prowave-shots");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("Spectrum Fill Vocal.wav");
    const RATE: f32 = 48_000.0;
    const NOTE_S: f32 = 2.5;
    const FILE_S: f32 = 8.0;
    // One harmonic series: the glottal -12 dB/octave slope shaped by the formants. The
    // amplitudes are fixed per harmonic (the vibrato is only 1.2 %), which keeps the synth cheap
    // in a debug build.
    let mut harmonics: Vec<(f32, f32)> = Vec::new();
    for k in 1..=90u32 {
        let f = 110.0 * k as f32;
        if f > 9_000.0 {
            break;
        }
        let mut a = 1.0 / k as f32;
        for (fc, gain, bw) in [
            (700.0f32, 1.0f32, 90.0f32),
            (1_220.0, 0.8, 110.0),
            (2_600.0, 0.5, 140.0),
        ] {
            let width = (f / fc - 1.0) * fc / bw;
            let octaves = (f / fc).ln() * 2.5;
            a *= 1.0 + gain / (1.0 + 2.0 * width * width + octaves * octaves);
        }
        a *= (-f / 6_000.0).exp();
        harmonics.push((f, a));
    }
    let note_frames = (NOTE_S * RATE) as usize;
    let mut mono = Vec::with_capacity(note_frames);
    let mut phases = vec![0.0f32; harmonics.len()];
    for i in 0..note_frames {
        let t = i as f32 / RATE;
        let vibrato = 1.0 + 0.012 * (TAU * 5.0 * t).sin();
        let mut s = 0.0f32;
        for ((f, a), phase) in harmonics.iter().zip(phases.iter_mut()) {
            *phase += TAU * f * vibrato / RATE;
            s += a * phase.sin();
        }
        // A natural attack and a short release at the end of the note.
        let env = (t / 0.03).min(1.0) * ((NOTE_S - t) / 0.04).clamp(0.0, 1.0);
        mono.push(s * env);
    }
    let peak = mono.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-9);
    // A healthy take in a mix: -12 dBFS peak.
    let gain = 10f32.powf(-12.0 / 20.0) / peak;
    let file_frames = (FILE_S * RATE) as usize;
    let mut stereo = Vec::with_capacity(file_frames * 2);
    for i in 0..file_frames {
        let s = mono.get(i).copied().unwrap_or(0.0) * gain;
        stereo.push(s);
        stereo.push(s);
    }
    prowave_engine::write_wav(&path, &stereo, RATE as u32).ok()?;
    Some(path)
}

/// The window's class (Wayland: its app id). Wayland desktops find the icon and the menu entry
/// by the `.desktop` file's name, which is `prowave-studio` for the packages and the Flatpak's
/// own id inside a Flatpak, so the class is the same; X11 desktops use `StartupWMClass`.
fn window_app_id() -> String {
    std::env::var("FLATPAK_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "prowave-studio".to_string())
}

/// What `--help` prints.
fn print_help() {
    println!(
        "Pro Wave {} — a music production app in Rust (egui + cpal)",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage: prowave [options] [project.prowave] [audio files...]");
    println!();
    println!("  --play                    start playing on launch");
    println!("  --piano                   open the Piano Roll on launch");
    println!("  -h, --help                print this help and exit");
    println!("  -V, --version             print the version and exit");
    println!("  --bench <file>            measure startup, memory and DSP load, then exit");
    println!("  --bench-song <project>    with --bench: play that project and measure the audio");
    println!("                            callbacks (mean/worst/over budget) and the streaming, then exit");
    println!(
        "  --layout-shots <folder>   save pictures of the layout at four window sizes, then exit"
    );
    println!("  --screenshot <file.png>   save one picture of the window, then exit");
    println!("  --scan-ladspa <file>      list the plug-ins in a LADSPA library, then exit (the");
    println!("                            Plugin Manager reads each library in a child process)");
    println!();
    println!("A .prowave path opens that project; other paths are imported as audio files.");
}

fn main() -> eframe::Result {
    // The Plugin Manager reads each plug-in library in a copy of this program, so a plug-in
    // that crashes or hangs does not take the app with it: print what is in it and go.
    {
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        if let [_, flag, path] = args.as_slice() {
            if flag == "--scan-ladspa" {
                std::process::exit(plugins::scan_main(std::path::Path::new(path)));
            }
        }
    }
    bench::mark_start();
    // Started by an update that is waiting for the program to close: put the update in place.
    if updater::run_helper_if_requested() {
        return Ok(());
    }
    let all_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // A plug-in's own process is this program started with `--plugin-host` (see `plugins`): it
    // serves the plug-in and never comes back here.
    prowave_plugin_host::serve_if_requested(&all_args);
    // The child process that lists one plug-in file's plug-ins (see `plugins`).
    if hosted_plugins::run_scan_if_requested(&all_args) {
        return Ok(());
    }
    // `--version` and `--help` answer without opening a window.
    let flag = |name: &str| {
        let name = std::ffi::OsStr::new(name);
        all_args.iter().any(|a| a.as_os_str() == name)
    };
    if flag("--version") || flag("-V") {
        println!("Pro Wave {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if flag("--help") || flag("-h") {
        print_help();
        return Ok(());
    }
    let bench_out = bench::requested(&all_args);
    let bench_song = bench::song_requested(&all_args);
    let shots_dir = bench::shots_requested(&all_args);
    let shot_out = bench::screenshot_requested(&all_args);
    // A `--screenshot` without a file is an error before the window opens: the session it
    // would otherwise start is not a measuring run and may change the user's settings.
    if shot_out.is_none() && all_args.iter().any(|a| a == bench::SCREENSHOT_ARG) {
        eprintln!("--screenshot needs a file name, for example: prowave --screenshot shot.png");
        std::process::exit(2);
    }
    let shot_exit = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
    if bench_out.is_none() && shots_dir.is_none() && shot_out.is_none() {
        updater::clean_up_after_update();
    }
    // Measuring runs leave the user's settings (recent projects, size) alone.
    let measuring = bench_out.is_some() || shots_dir.is_some() || shot_out.is_some();
    // `--bench-song` measures a real song: it plays the project it names, so the report file
    // comes from `--bench` and the project from here.
    if bench_song.is_some() && bench_out.is_none() {
        eprintln!("--bench-song needs a report file too: prowave --bench out.txt --bench-song song.logicx");
        std::process::exit(2);
    }
    // Release builds: on a crash, write a report to the temp folder instead of a raw panic.
    human_panic::setup_panic!(human_panic::Metadata::new(
        "Pro Wave",
        env!("CARGO_PKG_VERSION")
    ));
    init_logging();
    i18n::init();
    // The Slint front end. `--slint [project]` still asks for it explicitly; in a build made
    // with `--features slint-ui` it is also what a plain launch opens — double-clicking the app
    // or `open` on a project — so the packaged app is the new interface without a flag.
    // `--egui` brings the old window back for a comparison, and the measuring runs
    // (`--screenshot`, `--bench`, `--layout-shots`) and the plug-in host stay where they are.
    #[cfg(feature = "slint-ui")]
    {
        let flag = |name: &str| all_args.iter().any(|a| a == name);
        let slint_asked = flag("--slint");
        let plain_launch = !measuring
            && !flag("--egui")
            && all_args.iter().skip(1).all(|a| {
                let s = a.to_string_lossy();
                // A document opened from Finder may carry the launch's `-psn…` argument.
                !(s.starts_with("--") || (s.starts_with('-') && !s.starts_with("-psn")))
            });
        if slint_asked || plain_launch {
            let arg = |k: usize| {
                all_args
                    .get(k)
                    .filter(|a| !a.to_string_lossy().starts_with("--"))
                    .map(std::path::PathBuf::from)
            };
            // The project after `--slint`, or the first plain argument on a normal launch.
            let path = if slint_asked {
                all_args
                    .iter()
                    .position(|a| a == "--slint")
                    .and_then(|at| arg(at + 1))
            } else {
                all_args
                    .iter()
                    .skip(1)
                    .map(|a| a.to_string_lossy().into_owned())
                    .find(|s| !s.starts_with('-'))
                    .map(std::path::PathBuf::from)
            };
            // `--slint-shot <png>`: draw one frame, save it, quit (Team QA's picture check).
            let shot = all_args
                .iter()
                .position(|a| a == "--slint-shot")
                .and_then(|k| arg(k + 1));
            std::process::exit(slint_ui::run(path, shot));
        }
    }
    project_io::remove_stale_media(std::time::Duration::from_secs(7 * 24 * 3600));
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1600.0, 980.0])
        // Smaller than this the panels have no room left, even scaled down.
        .with_min_inner_size([800.0, 520.0])
        // Fill the screen, as Logic does; on a small screen 1600 x 980 would not fit.
        .with_maximized(true)
        // Just the app name, on every system: no project name or view in the title bar.
        .with_title("Pro Wave")
        // Window class: lets Linux desktops match the window to its .desktop entry and icon.
        .with_app_id(window_app_id())
        // Windows and Linux: no title bar from the system; the menu bar row has the window
        // buttons (see window_chrome.rs).
        .with_decorations(!window_chrome::CUSTOM);
    // Title bar / taskbar icon. A broken icon must not stop the app from starting.
    // macOS takes the Dock icon from the app bundle (prowave.icns, on the macOS icon tile);
    // setting one here would swap it for the bare logo once the app is running. An empty
    // icon tells eframe to leave the Dock icon alone instead of using its default egui logo.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_icon(egui::IconData::default());
    } else {
        match eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
            Ok(icon) => viewport = viewport.with_icon(icon),
            Err(e) => tracing::warn!("app icon could not be decoded: {e}"),
        }
    }
    // `--screenshot`: a picture without stealing the focus, so whoever asked for it keeps
    // working in their own window while the app draws.
    if shot_out.is_some() {
        viewport = viewport.with_active(false);
    }
    let wgpu_options = graphics::config();
    let started_backends = graphics::started_backends(&wgpu_options);
    let opts = eframe::NativeOptions {
        viewport,
        wgpu_options,
        // macOS activates a newly launched app and puts it in front; the picture must not
        // pull the user away from what they are doing.
        #[cfg(target_os = "macos")]
        event_loop_builder: shot_out.as_ref().map(|_| {
            Box::new(
                |builder: &mut winit::event_loop::EventLoopBuilder<eframe::UserEvent>| {
                    use winit::platform::macos::EventLoopBuilderExtMacOS as _;
                    builder.with_activate_ignoring_other_apps(false);
                },
            ) as eframe::EventLoopBuilderHook
        }),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Pro Wave",
        opts,
        Box::new(|cc| {
            fonts::install(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            // Cmd/Ctrl + = / - / 0 resize the interface through `ui_scale` instead, which
            // also keeps the fit for small windows.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            // The plug-ins of the last run are listed at once, and the scan for new, changed and
            // removed ones runs in the background, as Logic does at every start.
            hosted_plugins::set_repaint(&cc.egui_ctx);
            hosted_plugins::scan(false);
            // Every start begins clean; the picture runs need something to show.
            let project = if shots_dir.is_some() || shot_out.is_some() {
                Project::demo()
            } else {
                Project::empty()
            };
            let mut audio_error = None;
            let mut midi_out = None;
            let prefs = audio_prefs::AudioPrefs::load();
            let mixer_prefs = mixer::panel_prefs::PanelPrefs::load();
            let sync = match open_output(&prefs) {
                Ok((e, fell_back)) => {
                    if fell_back {
                        audio_error = Some(
                            i18n::tr(
                                "The saved output device is not available; using the system default",
                            )
                            .to_string(),
                        );
                    }
                    let mut sync = engine_sync::EngineSync::new(e, &project);
                    if !measuring {
                        midi_out = start_midi_out(&mut sync);
                    }
                    Some(sync)
                }
                Err(err) => {
                    tracing::warn!("audio disabled: {err}");
                    audio_error =
                        Some(i18n::trf("No sound: {}. Check your audio device.", &[&err]));
                    None
                }
            };
            let mut ui = UiState::new();
            ui.audio_prefs = prefs;
            // The Mixer panel's height is a window preference, not part of the project: it is
            // the height the user dragged the panel to last session (none: automatic).
            ui.mixer.height = mixer_prefs.height;
            let mut app = App {
                saved: file_commands::content(&project),
                watchdog: recovery::Watchdog::default(),
                snapshots: recovery::Snapshots::default(),
                history: undo::History::new(&project),
                project,
                ui,
                sync,
                bounce: None,
                region_bounce: None,
                path: None,
                native_menu: None,
                bench: if bench_song.is_some() {
                    None
                } else {
                    bench_out.clone().map(bench::Probe::new)
                },
                play_bench: bench_song
                    .as_ref()
                    .map(|_| bench::PlayProbe::new(bench_out.clone().unwrap_or_default())),
                shots: shots_dir.clone().map(bench::LayoutShots::new),
                shot: shot_out.clone().map(bench::Screenshot::new),
                shot_exit: shot_exit.clone(),
                frames_since_record: 0,
                midi: (!measuring).then(midi_in::MidiIn::new),
                midi_out,
                mtc_in: (!measuring).then(|| mtc_in::MtcIn::new(cc.egui_ctx.clone())),
                clock_in: clock_in::ClockIn::default(),
                clock_follow: clock_follow::ClockFollower::default(),
                chase: mtc_in::Chase::default(),
                updater: updater::Updater::new(),
                watched_analyzer: None,
            };
            // A run that died while an in-process plug-in was being made left its name in the
            // load guard: that plug-in goes back on the sandbox before anything plays.
            if let Some(notice) = hosted_plugins::recover_load_guard() {
                app.ui.status = Some(notice);
            }
            if !measuring {
                app.ui.update_auto = updater::auto_enabled();
                app.updater.check_at_startup();
                // TrueMIDI: if the user has started the engine before and the preference is on
                // (the default), open Pro Wave with it already starting. A measuring or picture
                // run never touches it.
                app.ui.piano.truemidi_engine.start_at_launch();
            }
            #[cfg(target_os = "macos")]
            {
                app.native_menu = Some(native_menu::NativeMenu::install(&cc.egui_ctx));
            }
            app.ui.status = audio_error;
            if let Some(n) = measuring
                .then(|| {
                    std::env::var("PROWAVE_BENCH_TRACKS")
                        .ok()?
                        .parse::<usize>()
                        .ok()
                })
                .flatten()
            {
                app.project = bench::many_tracks(n.clamp(1, 1000));
                app.saved = file_commands::content(&app.project);
                app.history.reset(&app.project);
            }
            if app.shots.is_some() {
                // The pictures also show the Tempo track, with a few tempo changes.
                app.ui.tracks.show_tempo = true;
                app.ui.tracks.show_markers = true;
                app.ui.tracks.show_signatures = true;
                app.project.set_signature_from(5, (3, 4));
                app.project.set_signature_from(9, (6, 8));
                // A VCA and an External MIDI track near the front, to see their strips.
                {
                    use model::{Track, TrackKind};
                    let pr = &mut app.project;
                    pr.tracks.insert(1, Track::new("VCA 1", TrackKind::Vca));
                    pr.vca_inserted(1);
                    let mut ext = Track::new("External MIDI 1", TrackKind::ExternalMidi);
                    ext.midi_port = Some("USB MIDI Interface".into());
                    ext.midi_channel = 3;
                    pr.tracks.insert(2, ext);
                    pr.vca_inserted(2);
                    pr.assign_vca(0, Some(1));
                    pr.assign_vca(3, Some(1));
                    pr.tracks[1].volume_db = -4.0;
                }
                if let Some(r) = app
                    .project
                    .tracks
                    .get_mut(4)
                    .and_then(|t| t.regions.get_mut(0))
                {
                    r.params.fade_in = 4.0;
                    r.params.fade_out = 8.0;
                }
                for (bar, name) in [(0.0, "Intro"), (4.0, "Verse"), (12.0, "Chorus")] {
                    let i = app.project.add_marker(app.project.bar_to_beats(bar));
                    app.project.markers[i].name = name.into();
                }
                app.project.add_tempo_change(32.0, 132.0);
                app.project.add_tempo_change(48.0, 104.0);
                // A tempo curve from the first change to the second.
                app.project.set_tempo_ramp(1, true);
                // `PROWAVE_SHOT_SCENE=pattern` or `drummer` opens that editor on a new region
                // of the Drummer track.
                let scene = std::env::var("PROWAVE_SHOT_SCENE").unwrap_or_default();
                // `settings`: the Settings window's General page, for its picture.
                if scene == "settings" {
                    app.ui.settings_tab = Some(crate::project_settings::SettingsTab::General);
                }
                // `midi-out`: the External MIDI track selected, with a program and a bank set.
                if scene == "midi-out" {
                    if let Some(ti) = app
                        .project
                        .tracks
                        .iter()
                        .position(|t| t.kind == crate::model::TrackKind::ExternalMidi)
                    {
                        app.project.selected_track = ti;
                        app.project.tracks[ti].midi_program = Some(40);
                        app.project.tracks[ti].midi_bank = Some(2);
                        app.ui.inspector.track_open = true;
                    }
                }
                // `quicksampler`: the Quick Sampler window on a rendered pad (see
                // quick_sampler_ui). The file is made here, in the temp folder, so the picture
                // never depends on one of the user's own samples.
                if scene.ends_with("quicksampler") {
                    let dir = std::env::temp_dir().join("prowave-shots");
                    let _ = std::fs::create_dir_all(&dir);
                    let wav = dir.join("Juno Pad C3.wav");
                    let rate = 44_100u32;
                    let secs = 2.84f64;
                    let frames = (secs * f64::from(rate)) as usize;
                    let mut v = Vec::with_capacity(frames * 2);
                    let mut seed = 0x1234_5678u32;
                    for i in 0..frames {
                        let t = i as f32 / rate as f32;
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let noise = ((seed >> 8) as f32 / 16_777_215.0 - 0.5) * 0.02;
                        let env = (t * 8.0).min(1.0) * (-t * 0.9).exp() * 0.6;
                        let body = (std::f32::consts::TAU * 261.63 * t).sin()
                            + 0.45 * (std::f32::consts::TAU * 523.25 * t).sin()
                            + 0.22 * (std::f32::consts::TAU * 784.88 * t).sin();
                        let l = env * body + noise;
                        let r = env * body * 0.94 + noise;
                        v.push(l);
                        v.push(r);
                    }
                    if prowave_engine::write_wav(&wav, &v, rate).is_ok() {
                        let ti = app.project.add_track(crate::model::TrackKind::Instrument);
                        app.project.selected_track = ti;
                        app.project.tracks[ti].name = "Juno Pad".to_string();
                        let mut sampler = crate::model::SamplerUse::new(
                            crate::sampler_load::SamplerSource::Audio {
                                path: wav,
                                root: 60,
                                looped: false,
                            },
                        );
                        sampler.quick = crate::model::QuickSampler {
                            start: 0.06,
                            end: 0.86,
                            mode: crate::model::QuickMode::Loop,
                            loop_start: 0.34,
                            loop_end: 0.78,
                            filter_on: true,
                            cutoff_hz: 4_200.0,
                            resonance: 0.18,
                            filter_env: 0.32,
                            gain_db: -1.5,
                            vel_sensitivity: 0.6,
                            attack: 0.012,
                            decay: 0.38,
                            sustain: 0.5,
                            release: 1.2,
                            xfade_ms: 40.0,
                            fade_out_ms: 20.0,
                            snap_zero: true,
                            ..crate::model::QuickSampler::default()
                        };
                        app.project.tracks[ti].sampler = Some(sampler);
                        app.ui.mixer.quick_sampler =
                            crate::quick_sampler_ui::open_for(&app.project, ti);
                    }
                }
                // `sampler-viewer`: the read-only Sampler zone viewer on a small SFZ made
                // here, in the temp folder, so the picture never depends on the user's files.
                #[cfg(not(test))]
                if scene == "sampler-viewer" {
                    if let Some(ti) = crate::sampler_view::shot_instrument(&mut app.project) {
                        app.project.selected_track = ti;
                        app.ui.mixer.sampler_view = crate::sampler_view::open_for(&app.project, ti);
                    }
                }
                // `autosampler` / `autosampler-result`: the Auto Sampler window on the design
                // system, with a plan grid and a run or a result filled in (see auto_sampler).
                if scene.starts_with("autosampler") {
                    let ti = app.project.add_track(crate::model::TrackKind::Instrument);
                    app.project.selected_track = ti;
                    app.project.tracks[ti].name = "Juno Pad".to_string();
                    app.project.tracks[ti].instrument = Some("Sampler");
                    let kind = if scene.ends_with("partial") {
                        "partial"
                    } else if scene.ends_with("result") {
                        "result"
                    } else {
                        "run"
                    };
                    app.ui.mixer.auto_sampler =
                        Some(crate::auto_sampler::Window::picture(kind, ti));
                }
                // `select-all`: every region selected (Edit > Select All), in shorter track
                // rows so the picture shows all six of them without scrolling.
                if scene == "select-all" {
                    app.ui.tracks.select_all(&app.project);
                    app.ui.tracks.row_h = 36.0;
                    // The mixer takes half the window; the picture is of the Tracks area.
                    app.ui.show_mixer = false;
                }
                // `marquee`: a rubber band frozen over the first bars and four tracks, with the
                // regions it touches selected — the empty-space selection, as a picture.
                if scene == "marquee" {
                    // Rows 1 and 2 are the VCA and External MIDI tracks, which hold no regions:
                    // the band crosses them and selects the four regions it touches.
                    app.ui.tracks.select_many(&[(0, 0), (3, 0), (4, 0), (5, 0)]);
                    app.ui.tracks.shot_band = Some(((0, 0.0), (5, 28.0)));
                    app.ui.tracks.row_h = 36.0;
                    // The mixer takes half the window; the picture is of the Tracks area.
                    app.ui.show_mixer = false;
                }
                // `hotkeys`: Select All with Quick Help open, for the picture of where the
                // selection gestures are documented.
                if scene == "hotkeys" {
                    app.ui.tracks.select_all(&app.project);
                    app.ui.show_quick_help = true;
                }
                // `tracks-extras`: the Master strip, two hidden header parts and a chosen icon.
                if scene == "tracks-extras" {
                    app.project.show_master_track = true;
                    app.project.header_hidden = vec![
                        crate::model::HeaderPart::Pan,
                        crate::model::HeaderPart::Volume,
                    ];
                    app.project.tracks[0].icon = Some(crate::track_icons::IconKind::Guitar);
                }
                // `settings-metronome` and the like open Project Settings on that tab.
                app.ui.settings_tab = match scene.as_str() {
                    "settings-general" => Some(project_settings::SettingsTab::General),
                    "settings-sync" => Some(project_settings::SettingsTab::Synchronization),
                    "settings-metronome" => Some(project_settings::SettingsTab::Metronome),
                    "settings-recording" => Some(project_settings::SettingsTab::Recording),
                    "settings-tuning" => Some(project_settings::SettingsTab::Tuning),
                    "settings-audio" => Some(project_settings::SettingsTab::Audio),
                    "settings-midi" => Some(project_settings::SettingsTab::Midi),
                    _ => None,
                };
                if scene == "score" || scene == "midifx" || scene == "arp" {
                    app.ui.tracks.select_only(0, 0);
                    app.project.selected_track = 0;
                    app.ui.bottom = Bottom::PianoRoll;
                    app.ui.score_tab = true;
                    app.ui.show_midi_fx = scene == "midifx" || scene == "arp";
                    let mut arp = midi_fx::ArpSettings {
                        rate: pattern::StepRate::Sixteenth,
                        pattern: midi_fx::ArpPattern::UpDown,
                        octaves: 2,
                        swing: 12,
                        latch: true,
                        note_length: 80,
                        velocity_base: 64,
                        ..midi_fx::ArpSettings::default()
                    };
                    // The board's example grid: accents and a couple of ties.
                    let accents = [100u8, 70, 85, 60, 110, 70, 90, 55, 100, 75, 85, 60, 118, 70, 92, 50];
                    for (i, a) in accents.into_iter().enumerate() {
                        if let Some(step) = arp.steps.get_mut(i) {
                            step.velocity = a;
                            step.on = ![3, 9, 14].contains(&i);
                            step.tie = i == 4 || i == 12;
                            step.pitch = [0i8, 2, 1, 0, 3, 1, 2, 0, 4, 2, 1, 0, 5, 3, 1, 0][i];
                        }
                    }
                    app.project.tracks[0].midi_fx = vec![
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Arpeggiator(Box::new(arp)),
                            on: true,
                        },
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Scale {
                                root: 0,
                                minor: true,
                            },
                            on: true,
                        },
                    ];
                    if scene == "arp" {
                        app.ui.arp_editor = Some((0, 0));
                        app.ui.show_midi_fx = false;
                        app.ui.score_tab = false;
                    }
                }
                if let Some(kind) = scene.strip_prefix("flex") {
                    shot_flex_scene(&mut app, &cc.egui_ctx, kind);
                }
                if let Some(kind) = scene.strip_prefix("trim") {
                    shot_trim_scene(&mut app, kind.trim_start_matches('-'));
                }
                if let Some(kind) = scene.strip_prefix("mix") {
                    shot_mixer_scene(&mut app, &cc.egui_ctx, kind);
                }
                // `tools`: an audio region hovered by the Pointer, with the Smart Tool's fade
                // handles, trim brackets and move light drawn; `tools-menu`: the Left-click Tool
                // menu open, all 14 tools selectable.
                if scene == "tools" || scene == "tools-menu" || scene == "tools-menu-r" {
                    shot_pointer_scene(&mut app, &cc.egui_ctx);
                    match scene.as_str() {
                        "tools" => app.ui.tracks.shot_hover = Some((0, 0, 0.5, 0.2)),
                        "tools-menu" => app.ui.tracks.shot_tools_menu = true,
                        _ => app.ui.tracks.shot_menu_command = true,
                    }
                }
                // `smart-<zone>`: the Smart Tool's seven hover zones, one picture each on the
                // same audio region (a few pixels inside its 16 px edges, the gain band its top
                // 30 % and the slice band its bottom 25 %). `smart-slice` shows the snapped line.
                if let Some(zone) = scene.strip_prefix("smart-") {
                    shot_pointer_scene(&mut app, &cc.egui_ctx);
                    if zone == "gain" {
                        // A region gain, so the band's knob and dB label are visible.
                        if let Some(reg) = app
                            .project
                            .tracks
                            .first_mut()
                            .and_then(|t| t.regions.first_mut())
                        {
                            reg.params.gain_db = -6.0;
                        }
                    }
                    let (fx, fy) = match zone {
                        "trim-start" => (0.008, 0.55),
                        "trim-end" => (0.992, 0.55),
                        "fade-in" => (0.008, 0.06),
                        "fade-out" => (0.992, 0.06),
                        "gain" => (0.5, 0.10),
                        "slice" => (0.55, 0.90),
                        _ => (0.5, 0.55),
                    };
                    app.ui.tracks.shot_hover = Some((0, 0, fx, fy));
                }
                if scene == "pattern" || scene == "drummer" {
                    let pr = &mut app.project;
                    if let Some(t) = pr
                        .tracks
                        .iter()
                        .position(|t| t.kind == model::TrackKind::Drummer)
                    {
                        if let Some(ri) = pr.add_generated_region(t, scene == "drummer", 40.0) {
                            pr.selected_track = t;
                            app.ui.tracks.select_only(t, ri);
                            app.ui.bottom = Bottom::PianoRoll;
                        }
                    }
                }
                // `pianoroll` / `pianoroll-zoom` / `pianoroll-dock*`: the piano roll on the demo
                // project's electric piano, with the legibility test bed (a velocity spread, a
                // muted note and a selection); `pianoroll-zoom` draws taller rows so the notes
                // show their names; `pianoroll-dock` opens the TrueMIDI dock with a finished job.
                // The other `pianoroll-dock-*` scenes photograph the engine's states without a
                // real engine: `-off` (down), `-starting` (the spinner), `-failed` (a real
                // failure message), `-queued` (a file waiting for a down engine), `-parts`
                // (scrolled to the parts).
                if scene == "pianoroll"
                    || scene == "pianoroll-zoom"
                    || scene.starts_with("pianoroll-dock")
                {
                    if let Some(notes) = app
                        .project
                        .tracks
                        .get_mut(0)
                        .and_then(|t| t.regions.get_mut(0))
                        .map(|r| &mut r.notes)
                    {
                        for (i, n) in notes.iter_mut().enumerate() {
                            n.vel = [28u8, 52, 74, 96, 112, 127][i % 6];
                            n.muted = i % 13 == 4;
                        }
                    }
                    app.project.selected_track = 0;
                    app.ui.tracks.select_only(0, 0);
                    app.ui.bottom = Bottom::PianoRoll;
                    app.ui.piano.selected = vec![2, 3, 5];
                    // Show that selection on the first frame (opening a region would clear it).
                    app.ui.piano.keep_selection_for_shot();
                    if scene == "pianoroll-zoom" {
                        // Taller rows and a closer zoom: the note names and the selection rings.
                        let notes = app
                            .project
                            .tracks
                            .get(0)
                            .and_then(|t| t.regions.get(0))
                            .map(|r| r.notes.clone())
                            .unwrap_or_default();
                        app.ui.piano.zoom_for_shot(&notes);
                    }
                    if scene.starts_with("pianoroll-dock") {
                        app.ui.piano.show_truemidi = true;
                        if scene == "pianoroll-dock-parts" {
                            // Scrolled to the parts: the dock is taller than a small window.
                            app.ui.piano.truemidi_scroll = 240.0;
                        }
                        if scene == "pianoroll-dock-queued" {
                            // A file chosen while the engine is down: the dock says it is
                            // queued instead of refusing the file.
                            app.ui.piano.truemidi_pending = Some(std::path::PathBuf::from(
                                "/tmp/prowave-shots/Lead vocal.wav",
                            ));
                        }
                        // The engine's state, placed by hand: the shot never talks to a real
                        // engine (and never starts one).
                        use crate::truemidi_engine::{Failure, Lifecycle, State};
                        app.ui.piano.truemidi_engine = match scene.as_str() {
                            "pianoroll-dock-off" | "pianoroll-dock-queued" => {
                                Lifecycle::frozen(State::Down { why: None })
                            }
                            "pianoroll-dock-starting" => {
                                Lifecycle::frozen(State::Starting { since: -12.0 })
                            }
                            "pianoroll-dock-failed" => Lifecycle::frozen(State::Down {
                                why: Some(Failure::Script {
                                    status: "status 1".into(),
                                    detail: "ModuleNotFoundError: No module named 'fastapi'".into(),
                                }),
                            }),
                            _ => Lifecycle::frozen(State::Up(crate::truemidi::Health {
                                version: "0.1.6".into(),
                                muscriptor: true,
                                classic: true,
                                busy: false,
                            })),
                        };
                        let part = |name: &str, drum: bool, notes: usize, lo: u8, hi: u8| {
                            crate::truemidi::Part {
                                name: name.into(),
                                program: 0,
                                is_drum: drum,
                                notes,
                                midi: format!("/tmp/prowave-shots/{name}.mid"),
                                range: Some((lo, hi)),
                            }
                        };
                        // Only the ready scenes have a finished job: the others show the dock
                        // idle, starting, failed or holding a queued file.
                        let ready =
                            matches!(scene.as_str(), "pianoroll-dock" | "pianoroll-dock-parts");
                        app.ui.piano.truemidi_job = ready.then(|| crate::truemidi::Tracking {
                            id: "shot".into(),
                            input: std::path::PathBuf::from("/tmp/prowave-shots/take.wav"),
                            progress: Some(crate::truemidi::Progress::Done(
                                crate::truemidi::JobResult {
                                    output_dir: "/tmp/prowave-shots".into(),
                                    bpm: 140.0,
                                    key: "F minor".into(),
                                    parts: vec![
                                        part("All parts", false, 82, 41, 79),
                                        part("Lead vocal → melody", false, 42, 60, 79),
                                        part("Bass", false, 11, 29, 36),
                                        part("Drums", true, 29, 36, 51),
                                    ],
                                    all_parts_midi: "/tmp/prowave-shots/all.mid".into(),
                                },
                            )),
                            checked: 1.0e18,
                        });
                    }
                }
                app.saved = file_commands::content(&app.project);
                app.history.reset(&app.project);
            }
            // `--screenshot` takes one picture of the app; `PROWAVE_SHOT_SCENE=drop` freezes a
            // drag over the Tracks area in it, for the picture of the ghost, the lit track and
            // the insertion line. The browser shows a folder made up in the temp folder, never
            // one of the user's, and a shot run loads none of his settings.
            if app.shot.is_some() && std::env::var("PROWAVE_SHOT_SCENE").as_deref() == Ok("drop")
            {
                let dir = std::env::temp_dir().join("prowave-shots").join("browser");
                let _ = std::fs::create_dir_all(&dir);
                let rate = 48_000u32;
                let frames = (4.0 * f64::from(rate)) as usize;
                let mut v = Vec::with_capacity(frames * 2);
                for i in 0..frames {
                    let t = i as f32 / rate as f32;
                    let env = (t * 40.0).min(1.0) * (-(t % 0.5) * 6.0).exp() * 0.5;
                    let s = env * (std::f32::consts::TAU * 82.41 * t).sin();
                    v.push(s);
                    v.push(s * 0.96);
                }
                let wav = dir.join("Bass Loop 4.wav");
                let written = prowave_engine::write_wav(&wav, &v, rate).is_ok();
                for name in ["Kick 01.wav", "Snare 02.wav", "Vox Take 3.wav"] {
                    let _ = std::fs::write(dir.join(name), b"");
                }
                app.ui
                    .browser
                    .open_at(crate::file_browser::Tab::Files, dir);
                if written {
                    let track = app
                        .project
                        .tracks
                        .iter()
                        .position(|t| t.kind == crate::model::TrackKind::Audio)
                        .unwrap_or(0);
                    app.ui.tracks.shot_drag = Some((track, 5, vec![wav]));
                }
                app.ui.show_mixer = false;
            }
            // `--screenshot` picture of a multi-file drag (`PROWAVE_SHOT_SCENE=drops`): three
            // stems frozen over the lanes, the ghost counting them (Q8).
            if app.shot.is_some()
                && std::env::var("PROWAVE_SHOT_SCENE").as_deref() == Ok("drops")
            {
                let dir = std::env::temp_dir().join("prowave-shots").join("stems");
                let _ = std::fs::create_dir_all(&dir);
                let rate = 48_000u32;
                let mut paths = Vec::new();
                for (name, secs) in [("Kick.wav", 1.0f64), ("Snare.wav", 0.6), ("Bass.wav", 2.4)]
                {
                    let frames = (secs * f64::from(rate)) as usize;
                    let mut v = Vec::with_capacity(frames * 2);
                    for i in 0..frames {
                        let t = i as f32 / rate as f32;
                        let env = (t * 40.0).min(1.0) * (-(t % 0.4) * 8.0).exp() * 0.5;
                        let s = env * (std::f32::consts::TAU * 82.41 * t).sin();
                        v.push(s);
                        v.push(s * 0.95);
                    }
                    let path = dir.join(name);
                    if prowave_engine::write_wav(&path, &v, rate).is_ok() {
                        paths.push(path);
                    }
                }
                app.ui
                    .browser
                    .open_at(crate::file_browser::Tab::Files, dir);
                app.ui.browser.select_paths(&paths);
                if paths.len() == 3 {
                    let track = app
                        .project
                        .tracks
                        .iter()
                        .position(|t| t.kind == crate::model::TrackKind::Audio)
                        .unwrap_or(0);
                    app.ui.tracks.shot_drag = Some((track, 5, paths));
                }
                app.ui.show_mixer = false;
            }
            // `--screenshot` picture of the mixer's signal-flow order
            // (`PROWAVE_SHOT_SCENE=mixflow`): track 1 runs into Bus 3, tracks 2 and 3 send to
            // it, and the Bus 3 strip sits to the right of the tracks, selected.
            if app.shot.is_some()
                && std::env::var("PROWAVE_SHOT_SCENE").as_deref() == Ok("mixflow")
            {
                use crate::model::{SendSlot, TrackKind};
                let aux = app.project.add_track(TrackKind::Aux);
                app.project.tracks[aux].aux_bus = 3;
                app.project.tracks[aux].name = "Bus 3".into();
                app.project.tracks[aux].color = egui::Color32::from_rgb(0x2a, 0xa8, 0xa8);
                if app.project.tracks.len() > 2 {
                    app.project.tracks[0].output = 3;
                    app.project.tracks[1].sends = vec![SendSlot {
                        bus: Some(3),
                        level: 0.55,
                        pre: false,
                    }];
                    app.project.tracks[2].sends = vec![SendSlot {
                        bus: Some(3),
                        level: 0.35,
                        pre: true,
                    }];
                }
                app.project.selected_track = aux;
                app.ui.mixer.mode = crate::mixer::MixerMode::Tracks;
                app.ui.mixer.scroll_x = 0.0;
                app.ui.show_mixer = true;
                app.ui.bottom = Bottom::Mixer;
            }
            // `--screenshot` picture of the channel format (`PROWAVE_SHOT_SCENE=formats`): the
            // first strip's footer says Mono and the second's Stereo, so the button is visible
            // and the state is readable (Q6).
            if app.shot.is_some()
                && std::env::var("PROWAVE_SHOT_SCENE").as_deref() == Ok("formats")
            {
                use crate::channel_format::ChannelFormat;
                if let Some(track) = app.project.tracks.get_mut(0) {
                    track.format = Some(ChannelFormat::Mono);
                }
                if let Some(track) = app.project.tracks.get_mut(1) {
                    track.format = Some(ChannelFormat::Stereo);
                }
                app.project.selected_track = 0;
                app.ui.mixer.mode = crate::mixer::MixerMode::Tracks;
                app.ui.show_mixer = true;
                app.ui.bottom = Bottom::Mixer;
            }
            // `--screenshot` picture of the Plugin Manager
            // (`PROWAVE_SHOT_SCENE=pluginmanager`): the window as the app opens it, with the
            // LADSPA section's strip at its foot — the size at which the section used to fall
            // outside the window (QC, build 45) — and the section open, so the picture shows
            // what is in it.
            if app.shot.is_some()
                && std::env::var("PROWAVE_SHOT_SCENE").as_deref() == Ok("pluginmanager")
            {
                app.ui.show_plugin_manager = true;
                app.ui.show_mixer = false;
                crate::plugin_manager::SHOT_OPEN_LADSPA
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if !measuring {
                app.ui.recent = recent_files::Recent::load();
                app.ui.browser.favourites = file_browser::FolderFavourites::load();
                app.ui.ui_scale = ui_scale::load();
            }
            // `prowave song.prowave` opens a project; `prowave song.wav drums.aiff` imports each
            // file as an audio track (into the opened project, if any).
            // `--play` starts the transport on launch; `--piano` opens the Piano Roll.
            // A benchmark run takes no other arguments.
            // A benchmark or layout run takes no other arguments. A `--screenshot` run does:
            // naming a project is how a picture of a real project is taken, so the file
            // arguments are read there too, with the flag and its path left out.
            // A benchmark run takes no other arguments, except `--bench-song`, which names the
            // project to play: the flag goes, its project stays, and opens like any file
            // argument below.
            let scripted = shots_dir.is_some() || (bench_out.is_some() && bench_song.is_none());
            let args: Vec<std::ffi::OsString> = if scripted {
                Vec::new()
            } else {
                std::env::args_os()
                    .skip(1)
                    .filter(|a| {
                        a != bench::SCREENSHOT_ARG
                            && a != bench::SONG_ARG
                            && shot_out.as_deref() != Some(std::path::Path::new(a))
                    })
                    .collect()
            };
            // A Logic project on the command line opens like one of ours: the bundle reader
            // recognises it (`.logicx`, or a folder holding one), so `prowave song.logicx`
            // goes through the same `open` the File menu uses instead of being refused as an
            // audio file.
            let is_project = |a: &std::ffi::OsString| {
                let p = std::path::Path::new(a);
                p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(prowave_project::EXTENSION))
                    || file_commands::is_logic_project(p)
            };
            if let Some(file) = args.iter().find(|a| is_project(a)) {
                app.open(std::path::Path::new(file), &cc.egui_ctx);
            }
            for arg in args.iter().filter(|a| !is_project(a)) {
                if arg == "--play" {
                    app.project.playing = true;
                } else if arg == "--piano" {
                    app.ui.bottom = Bottom::PianoRoll;
                } else {
                    app.import(std::path::Path::new(arg), &cc.egui_ctx);
                }
            }
            Ok(Box::new(app))
        }),
    );
    // The app (and with it the engine's open media files) is gone by now.
    project_io::remove_session_media();
    // OpenGL can't draw to this window: the app never started, so try the system's own API.
    let step = std::env::var(graphics::STEP_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if let Some(how) = result.as_ref().err().and_then(|e| {
        graphics::next_relaunch(
            step,
            started_backends,
            e,
            wayland,
            cfg!(target_os = "linux"),
        )
    }) {
        tracing::warn!("the window could not be drawn; relaunching ({how:?})");
        match graphics::relaunch(&how) {
            Ok(code) => std::process::exit(code),
            Err(e) => tracing::error!("could not relaunch: {e}"),
        }
    }
    if let (Some(out), Err(e)) = (&bench_out, &result) {
        bench::report_without_window(out, &e.to_string());
        return Ok(());
    }
    // A `--screenshot` that failed to save or timed out is an error for the script that ran it.
    let shot_code = shot_exit.load(std::sync::atomic::Ordering::Acquire);
    if shot_code != 0 {
        std::process::exit(shot_code);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_icon_decodes_as_a_square_rgba_image() {
        let icon = eframe::icon_data::from_png_bytes(super::APP_ICON_PNG).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }

    /// The input diagnostic only counts audio tracks whose I button is on, capped like the engine's
    /// monitor list, so it speaks about the same monitors the engine was given.
    #[test]
    fn the_input_diagnostic_counts_monitored_audio_tracks() {
        use super::monitored_tracks;
        use crate::model::{Project, Track, TrackKind};
        let mut p = Project::empty();
        p.tracks = vec![
            Track::new("A", TrackKind::Audio),
            Track::new("V", TrackKind::Audio),
            Track::new("I", TrackKind::Instrument),
        ];
        p.tracks[1].monitor = true;
        p.tracks[2].monitor = true;
        assert_eq!(monitored_tracks(&p), 1, "audio tracks only");
        p.tracks[0].monitor = true;
        assert_eq!(monitored_tracks(&p), 2);
        // The engine monitors at most MAX_MONITORS tracks (see engine_sync::monitors_of).
        p.tracks = (0..prowave_engine::MAX_MONITORS + 4)
            .map(|_| {
                let mut t = Track::new("M", TrackKind::Audio);
                t.monitor = true;
                t
            })
            .collect();
        assert_eq!(monitored_tracks(&p), prowave_engine::MAX_MONITORS);
    }

    /// The MIDI path's controller handling: a learned controller drives its effect parameter
    /// through the same automation entry point a knob uses, so Touch, Latch and Write see it.
    #[test]
    fn a_learned_controller_moves_its_parameter_through_the_strip_automation() {
        use super::midi_learn_control;
        use crate::model::{AutoMode, Insert, Project};

        let _guard = crate::midi_learn::test_lock();
        crate::midi_learn::clear_all();

        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(prowave_engine::FxKind::Compressor)];
        p.tracks[0].auto.mode = AutoMode::Touch;
        let param = 2usize;
        let info = p.tracks[0].inserts[0].kind.params()[param];
        let target = prowave_engine::AutoTarget::Fx { slot: 0, param: 2 };
        let value = |p: &Project| p.tracks[0].inserts[0].params[param];

        // A Learn in progress takes the first controller message and moves the parameter.
        crate::midi_learn::begin_learn(0, 0, 2);
        assert_eq!(midi_learn_control(&mut p, 0, 74, 3, 0), Some(target));
        assert!(!crate::midi_learn::pending(), "the Learn took the message");
        assert_eq!(value(&p), info.from_norm(0.0), "the parameter moved");
        assert_eq!(p.tracks[0].auto.shown, target, "the editor follows it");
        assert_eq!(
            p.tracks[0].auto.held,
            Some(target),
            "Touch holds it, so the lane is written"
        );

        // The learned controller keeps moving it, on its channel only.
        assert_eq!(midi_learn_control(&mut p, 0, 74, 3, 127), Some(target));
        assert_eq!(value(&p), info.from_norm(1.0));
        assert_eq!(
            midi_learn_control(&mut p, 0, 74, 2, 127),
            None,
            "another channel"
        );
        assert_eq!(
            midi_learn_control(&mut p, 0, 75, 3, 127),
            None,
            "another controller"
        );
        assert_eq!(
            value(&p),
            info.from_norm(1.0),
            "unmapped messages do nothing"
        );
        // A track that does not exist cannot be learned or moved.
        assert_eq!(midi_learn_control(&mut p, 9, 74, 3, 127), None);

        crate::midi_learn::clear_all();
    }
}

#[cfg(test)]
mod quick_sampler_tests {
    use crate::drop_import::quick_sampler_for as probe;
    use crate::model::{Project, TrackKind};

    #[test]
    fn a_sample_dropped_on_an_instrument_track_becomes_its_quick_sampler() {
        let mut p = Project::empty();
        let inst = p.add_track(TrackKind::Instrument);
        let drum = p.add_track(TrackKind::Drummer);
        let audio = p.add_track(TrackKind::Audio);
        let path = std::path::Path::new("/tmp/kick.wav");
        let source = probe(&p, inst, path).expect("an instrument track takes it");
        assert!(matches!(
            source,
            crate::sampler_load::SamplerSource::Audio {
                root: 60,
                looped: false,
                ..
            }
        ));
        let source = probe(&p, drum, path).expect("a drummer track takes it");
        assert!(matches!(
            source,
            crate::sampler_load::SamplerSource::Audio { root: 36, .. }
        ));
        assert!(
            probe(&p, audio, path).is_none(),
            "an audio track gets a region"
        );
    }
}

/// The track whose hosted plug-in editor window is open. The engine keeps it live (its hosted
/// plug-ins run at the device callback size), so the window follows the sound without the
/// plug-in block's added latency. `None` when no hosted editor is on screen.
fn live_focus(p: &Project, s: &UiState) -> Option<usize> {
    let plugin = s.mixer.plugin_editor?.plugin();
    p.tracks
        .iter()
        .position(|t| t.inserts.iter().any(|i| i.hosted == plugin))
}
