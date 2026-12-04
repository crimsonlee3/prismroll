//! `prowave --slint [project]`: the round-3 test front end, drawn by Slint (`ui/slint/main.slint`).
//!
//! It is a second window over the **same** app: the egui window's project model
//! ([`crate::model::Project`]), its file loading (Logic import and `.prowave` files) and its
//! engine bridge ([`crate::engine_sync::EngineSync`]), so it plays the same sound. Only the
//! drawing differs. A 60 Hz timer does what the egui frame loop does each frame: push the
//! project to the engine, pull the playhead and the meters back, and redraw.
//!
//! What it covers so far: transport, the tracks with their regions, and the mixer — console
//! faders, the pan scope, inserts as pictures that get thinner as more are added, the GR + L/R
//! meters with the VOL · GR · PK · RMS read-outs, and Mute all / Solo all / Bypass all /
//! Disable all. Horizon and Classic looks. Everything else stays in the egui window for now.

use crate::engine_sync::EngineSync;
use crate::model::{AutoTarget, Project, TrackKind};
use slint::{Color, ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();

struct State {
    project: Project,
    sync: Option<EngineSync>,
    ctx: egui::Context,
    /// Peak hold per strip (linear), cleared on play.
    holds: Vec<f32>,
    /// What Mute all / Solo all / Bypass all / Disable all put back when pressed again.
    mute_all: Option<Vec<bool>>,
    solo_all: Option<Vec<(bool, bool)>>,
    bypass_all: Option<Vec<Vec<bool>>>,
    disable_all: Option<Vec<Vec<bool>>>,
    look: i32,
    /// Open plug-in windows: (track, or `None` for the Stereo Out; insert slot; the window).
    fx_windows: Vec<(Option<usize>, usize, FxWindow)>,
    /// Other windows kept alive while open (Settings, Import Report).
    reports: Vec<ImportReportWindow>,
    settings: Option<SettingsWindow>,
    name: String,
}

/// The insert a strip index (`-1` = Stereo Out) and slot name.
fn insert_mut(p: &mut Project, strip: i32, slot: usize) -> Option<&mut crate::model::Insert> {
    if strip < 0 {
        p.master_inserts.get_mut(slot)
    } else {
        p.tracks.get_mut(strip as usize)?.inserts.get_mut(slot)
    }
}

/// The parameter rows of a stock plug-in's generic window.
fn param_rows(fx: &crate::model::Insert) -> Vec<ParamRow> {
    fx.kind
        .params()
        .iter()
        .enumerate()
        .filter(|(_, info)| !info.name.is_empty())
        .map(|(k, info)| {
            let v = fx.params[k];
            // ParamInfo has no "switch" flag, so a unitless 0..1 value reads as a percentage
            // (a switch shows 0 % / 100 %). Team D: give switches and choices their own labels.
            let text = if info.unit.is_empty() && info.min == 0.0 && info.max == 1.0 {
                format!("{:.0} %", v * 100.0)
            } else if v.abs() >= 100.0 {
                format!("{v:.0} {}", info.unit)
            } else {
                format!("{v:.2} {}", info.unit)
            };
            ParamRow { name: info.name.into(), norm: info.to_norm(v), text: text.trim().into() }
        })
        .collect()
}

fn colour(c: egui::Color32) -> Color {
    Color::from_rgb_u8(c.r(), c.g(), c.b())
}

fn kind_glyph(k: TrackKind) -> &'static str {
    match k {
        TrackKind::Instrument => "♪",
        TrackKind::Audio => "∿",
        TrackKind::Drummer => "◉",
        TrackKind::Aux | TrackKind::Bus => "⇄",
        TrackKind::Vca => "V",
        TrackKind::Folder => "▤",
        _ => "•",
    }
}

/// Which mini faceplate an insert gets: 0 EQ, 1 dynamics, 2 space, 3 modulation, 4 other.
fn plug_kind(name: &str) -> i32 {
    let n = name.to_lowercase();
    if n.contains("eq") || n.contains("filter") || n.contains("pro-q") {
        0
    } else if ["comp", "limit", "gate", "ess", "1176", "la-2", "pro-l", "pro-c", "dyn", "leveler"]
        .iter()
        .any(|k| n.contains(k))
    {
        1
    } else if ["verb", "space", "delay", "echo", "room", "hall"].iter().any(|k| n.contains(k)) {
        2
    } else if ["chorus", "phaser", "flanger", "trem", "mod"].iter().any(|k| n.contains(k)) {
        3
    } else {
        4
    }
}

fn lin_to_db(x: f32) -> f32 {
    if x <= 1e-6 {
        -120.0
    } else {
        20.0 * x.log10()
    }
}

/// What a Logic import reported: (headline, sections), for the Import Report window.
type Report = Option<(String, Vec<(String, Vec<String>)>)>;

thread_local! {
    static LAST_REPORT: RefCell<Report> = const { RefCell::new(None) };
}

fn load(path: Option<PathBuf>, ctx: &egui::Context) -> (Project, String, String) {
    LAST_REPORT.with(|r| *r.borrow_mut() = None);
    let Some(path) = path else {
        return (Project::demo(), "Demo project".into(), String::new());
    };
    let name = path
        .file_stem()
        .map_or_else(|| "Project".into(), |s| s.to_string_lossy().to_string());
    if crate::file_commands::is_logic_project(&path) {
        let mut p = Project::empty();
        return match crate::logic_project::import(&mut p, &path, ctx) {
            Ok(done) => {
                crate::channel_format::derive_missing_formats(&mut p);
                LAST_REPORT.with(|r| *r.borrow_mut() = Some((done.headline(), done.sections())));
                (p, name, format!("imported {}", done.headline()))
            }
            Err(e) => (Project::demo(), "Demo project".into(), format!("cannot open {}: {e}", path.display())),
        };
    }
    match crate::project_io::open_project(&path, ctx) {
        Ok((p, warnings)) => {
            let status = if warnings.is_empty() {
                String::new()
            } else {
                format!("missing media: {}", warnings.join(", "))
            };
            (p, name, status)
        }
        Err(e) => (Project::demo(), "Demo project".into(), format!("cannot open {}: {e}", path.display())),
    }
}

/// 0 imported, 1 partial, 2 failed — from the section title the importer gives (it orders them
/// "did not come across", "came across differently", "came across whole"). Team F: give the
/// importer a status per line instead of guessing from words.
fn report_level(text: &str) -> i32 {
    let t = text.to_lowercase();
    if ["not ", "missing", "could not", "failed", "unmatched", "no ", "unplaced"].iter().any(|k| t.contains(k)) {
        2
    } else if ["differ", "approx", "instead", "changed", "converted", "partial", "as "].iter().any(|k| t.contains(k)) {
        1
    } else {
        0
    }
}

fn open_import_report(name: &str, keep: &mut Vec<ImportReportWindow>, look: i32) {
    let Some((headline, sections)) = LAST_REPORT.with(|r| r.borrow().clone()) else { return };
    let Ok(w) = ImportReportWindow::new() else { return };
    apply_look_report(&w, look);
    let (mut counts, mut rows) = ([0i32; 3], Vec::new());
    for (title, lines) in sections {
        let level = report_level(&title);
        counts[level as usize] += lines.len() as i32;
        rows.push(ReportSection {
            title: title.into(),
            level,
            lines: ModelRc::new(VecModel::from(
                lines.into_iter().map(|l| ReportLine { text: l.into(), level }).collect::<Vec<_>>(),
            )),
        });
    }
    w.set_project(name.into());
    w.set_headline(headline.into());
    w.set_ok_count(counts[0]);
    w.set_part_count(counts[1]);
    w.set_fail_count(counts[2]);
    w.set_sections(ModelRc::new(VecModel::from(rows)));
    let _ = w.show();
    keep.push(w);
}

/// The tracks list for the arrangement. Rebuilt when the project's shape changes.
fn tracks_model(p: &Project, selected: usize) -> ModelRc<TrackData> {
    let rows: Vec<TrackData> = p
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| TrackData {
            name: t.name.as_str().into(),
            colour: colour(t.color),
            kind: kind_glyph(t.kind).into(),
            mute: t.mute,
            solo: t.solo,
            rec: t.rec,
            selected: i == selected,
            regions: ModelRc::new(VecModel::from(
                t.regions
                    .iter()
                    .map(|r| RegionData {
                        start: r.start_bar,
                        len: r.len_bars,
                        name: r.name.as_str().into(),
                    })
                    .collect::<Vec<_>>(),
            )),
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

fn plugs_of(inserts: &[crate::model::Insert], hosted_name: impl Fn(u32) -> Option<String>) -> Vec<PlugData> {
    inserts
        .iter()
        .map(|fx| {
            let third = fx.hosted != 0;
            let name = if third {
                hosted_name(fx.hosted).unwrap_or_else(|| fx.name().to_string())
            } else {
                fx.name().to_string()
            };
            PlugData {
                kind: plug_kind(&name),
                name: name.into(),
                third,
                off: fx.bypass,
                disabled: fx.disabled,
            }
        })
        .collect()
}

/// Inserts share 128 px: full pictures up to three, thinner after (the "fit to strip" mode).
fn plug_height(n: usize) -> f32 {
    let budget = 128.0 - 14.0 - 3.0;
    ((budget - 3.0 * n as f32) / n.max(1) as f32).clamp(12.0, 30.0)
}

struct Levels {
    peaks: Vec<(f32, f32)>,
    rms: Vec<(f32, f32)>,
    gr: Vec<f32>,
    master: (f32, f32),
}

fn strip_row(
    index: i32,
    name: &str,
    col: Color,
    mono: bool,
    master: bool,
    plugs: Vec<PlugData>,
    vol_db: f32,
    pan: f32,
    mute: bool,
    solo: bool,
    peak: (f32, f32),
    rms: (f32, f32),
    gr: f32,
    hold: f32,
) -> StripData {
    let frac = |x: f32| crate::mixer::db_to_frac(lin_to_db(x).max(-60.0));
    let n = plugs.len();
    let total = peak.0 + peak.1;
    let pan_i = (pan * 64.0).round() as i32;
    StripData {
        index,
        name: name.into(),
        colour: col,
        mono,
        master,
        plugs: ModelRc::new(VecModel::from(plugs)),
        plug_h: plug_height(n),
        fader: crate::mixer::db_to_frac(vol_db),
        pan,
        mute,
        solo,
        l: frac(if mono { peak.0.max(peak.1) } else { peak.0 }),
        r: frac(peak.1),
        grv: (gr / 20.0).clamp(0.0, 1.0),
        balance: if total > 1e-4 { (peak.1 - peak.0) / total } else { 0.0 } + pan * 0.6,
        energy: frac(peak.0.max(peak.1)),
        vol_text: format!("{vol_db:.1}").into(),
        gr_text: if gr > 0.05 { format!("-{gr:.1}") } else { "0.0".into() }.into(),
        pk_text: if hold > 1e-5 { format!("{:.1}", lin_to_db(hold)) } else { String::new() }.into(),
        rms_text: if rms.0.max(rms.1) > 1e-5 {
            format!("{:.1}", lin_to_db(rms.0.max(rms.1)))
        } else {
            String::new()
        }
        .into(),
        pan_text: if pan_i == 0 {
            "C".into()
        } else if pan_i < 0 {
            format!("L{}", -pan_i).into()
        } else {
            format!("R{pan_i}").into()
        },
    }
}

fn strips_model(s: &mut State, lv: &Levels) -> Vec<StripData> {
    let p = &s.project;
    if s.holds.len() != p.tracks.len() + 1 {
        s.holds = vec![0.0; p.tracks.len() + 1];
    }
    let hosted_name = |id: u32| Some(crate::hosted_plugins::name(id).to_string()).filter(|n| !n.is_empty());
    let mut rows = Vec::new();
    for (i, t) in p.tracks.iter().enumerate() {
        if matches!(t.kind, TrackKind::Folder) {
            continue;
        }
        let peak = lv.peaks.get(i).copied().unwrap_or((0.0, 0.0));
        s.holds[i] = s.holds[i].max(peak.0.max(peak.1));
        rows.push(strip_row(
            i as i32,
            &t.name,
            colour(t.color),
            t.channel_format() == Some(crate::channel_format::ChannelFormat::Mono),
            false,
            plugs_of(&t.inserts, hosted_name),
            t.volume_db,
            t.pan,
            t.mute,
            t.solo,
            peak,
            lv.rms.get(i).copied().unwrap_or((0.0, 0.0)),
            lv.gr.get(i).copied().unwrap_or(0.0),
            s.holds[i],
        ));
    }
    let m = p.tracks.len();
    s.holds[m] = s.holds[m].max(lv.master.0.max(lv.master.1));
    rows.push(strip_row(
        -1,
        "Stereo Out",
        Color::from_rgb_u8(0x8f, 0x7b, 0xff),
        false,
        true,
        plugs_of(&p.master_inserts, hosted_name),
        lin_to_db(p.master_vol).max(-60.0),
        0.0,
        false,
        false,
        lv.master,
        (0.0, 0.0),
        0.0,
        s.holds[m],
    ));
    rows
}

macro_rules! apply_look_to {
    ($ui:expr, $look:expr) => {{
    let look: i32 = $look;
    let th = $ui.global::<Theme>();
    let c = |x: u32| Color::from_argb_encoded(0xff00_0000 | x);
    if look == 1 {
        // Classic: the grey, flat look Pro Wave had before the design rounds.
        th.set_ground(c(0x2b2b2b));
        th.set_panel(c(0x3a3a3c));
        th.set_panel2(c(0x3e3e3e));
        th.set_raised(c(0x474747));
        th.set_control(c(0x5a5a5c));
        th.set_control_hi(c(0x6a6a6c));
        th.set_line(Color::from_argb_u8(255, 0x22, 0x22, 0x22));
        th.set_line_strong(Color::from_argb_u8(255, 0x55, 0x55, 0x55));
        th.set_text(c(0xdcdcdc));
        th.set_muted(c(0x969696));
        th.set_faint(c(0x7a7a7a));
        th.set_accent(c(0x2f6fd8));
        th.set_accent_ink(c(0xdcdcdc));
        th.set_radius(4.0);
        th.set_gutter(4.0);
    } else {
        th.set_ground(c(0x07080b));
        th.set_panel(c(0x0f1116));
        th.set_panel2(c(0x12151b));
        th.set_raised(c(0x161920));
        th.set_control(c(0x1d2129));
        th.set_control_hi(c(0x262b35));
        th.set_line(Color::from_argb_u8(0x14, 255, 255, 255));
        th.set_line_strong(Color::from_argb_u8(0x24, 255, 255, 255));
        th.set_text(c(0xe9ecf2));
        th.set_muted(c(0x8b93a5));
        th.set_faint(c(0x5a6172));
        th.set_accent(c(0x6ea8ff));
        th.set_accent_ink(c(0x06101f));
        th.set_radius(14.0);
        th.set_gutter(10.0);
    }
    }};
}

// Every Slint window has its own copy of the Theme global, so each one is set.
fn apply_look_main(w: &MainWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_settings(w: &SettingsWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_fx(w: &FxWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_report(w: &ImportReportWindow, look: i32) {
    apply_look_to!(w, look)
}

fn position_text(p: &Project) -> String {
    let (num, _den) = p.sig;
    let beats_per_bar = num.max(1) as f64;
    let b = p.position_beats.max(0.0);
    let bar = (b / beats_per_bar).floor() as i64 + 1;
    let beat = (b % beats_per_bar).floor() as i64 + 1;
    let sixteenth = ((b.fract()) * 4.0).floor() as i64 + 1;
    let ticks = (((b * 4.0).fract()) * 240.0).floor() as i64 + 1;
    format!("{bar} . {beat} . {sixteenth} . {ticks:03}")
}

pub fn run(path: Option<PathBuf>) -> i32 {
    crate::hosted_plugins::scan(false);
    let ctx = egui::Context::default();
    let (project, name, mut status) = load(path, &ctx);
    let prefs = crate::audio_prefs::AudioPrefs::load();
    let sync = match crate::open_output(&prefs) {
        Ok((engine, _)) => Some(EngineSync::new(engine, &project)),
        Err(e) => {
            status = format!("No sound: {e}. The window still works.");
            None
        }
    };
    let ui = match MainWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            eprintln!("the Slint window could not open: {e}");
            return 1;
        }
    };
    let state = Rc::new(RefCell::new(State {
        project,
        sync,
        ctx,
        holds: Vec::new(),
        mute_all: None,
        solo_all: None,
        bypass_all: None,
        disable_all: None,
        look: 0,
        fx_windows: Vec::new(),
        reports: Vec::new(),
        settings: None,
        name: name.clone(),
    }));
    apply_look_main(&ui, 0);
    ui.set_project_name(name.into());
    ui.set_status(status.into());
    ui.set_has_import_report(LAST_REPORT.with(|r| r.borrow().is_some()));
    {
        let mut s = state.borrow_mut();
        let s = &mut *s;
        let name = s.name.clone();
        open_import_report(&name, &mut s.reports, s.look);
    }
    {
        let st = state.clone();
        ui.on_open_import_report(move || {
            let mut s = st.borrow_mut();
            let s = &mut *s;
            let name = s.name.clone();
            open_import_report(&name, &mut s.reports, s.look);
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_open_settings(move || {
            let mut s = st.borrow_mut();
            if s.settings.is_none() {
                let Ok(w) = SettingsWindow::new() else { return };
                // The Slint windows share one Theme global per window; copy the look.
                let look = s.look;
                let weak2 = weak.clone();
                let st2 = st.clone();
                let ww = w.as_weak();
                w.on_set_look(move |l| {
                    if let Ok(mut s) = st2.try_borrow_mut() {
                        s.look = l;
                    }
                    if let Some(ui) = weak2.upgrade() {
                        apply_look_main(&ui, l);
                        ui.set_look(l);
                    }
                    if let Some(w) = ww.upgrade() {
                        apply_look_settings(&w, l);
                        w.set_look(l);
                    }
                });
                apply_look_settings(&w, look);
                w.set_look(look);
                s.settings = Some(w);
            }
            if let Some(w) = &s.settings {
                let _ = w.show();
            }
        });
    }
    {
        let s = state.borrow();
        ui.set_tracks(tracks_model(&s.project, 0));
    }

    // ---- transport
    {
        let st = state.clone();
        ui.on_play(move || {
            let mut s = st.borrow_mut();
            s.project.playing = true;
            s.holds.iter_mut().for_each(|h| *h = 0.0);
        });
        let st = state.clone();
        ui.on_stop(move || {
            let mut s = st.borrow_mut();
            if !s.project.playing {
                s.project.position_beats = 0.0;
            }
            s.project.playing = false;
        });
        let st = state.clone();
        ui.on_rewind(move || st.borrow_mut().project.position_beats = 0.0);
        let st = state.clone();
        ui.on_toggle_cycle(move || {
            let mut s = st.borrow_mut();
            s.project.cycle = !s.project.cycle;
        });
    }
    // ---- look
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_set_look(move |look| {
            st.borrow_mut().look = look;
            if let Some(ui) = weak.upgrade() {
                apply_look_main(&ui, look);
                ui.set_look(look);
            }
        });
    }
    // ---- strip controls (index -1 is the Stereo Out)
    {
        let st = state.clone();
        ui.on_fader_moved(move |i, frac| {
            let mut s = st.borrow_mut();
            let db = crate::mixer::frac_to_db(frac).clamp(-60.0, 6.0);
            if i < 0 {
                s.project.master_vol = 10f32.powf(db / 20.0).min(2.0);
            } else if let Some(t) = s.project.tracks.get_mut(i as usize) {
                crate::automation::moved(t, AutoTarget::Volume, db);
            }
        });
        let st = state.clone();
        ui.on_fader_released(move |i| {
            let mut s = st.borrow_mut();
            let (beat, playing) = (s.project.position_beats, s.project.playing);
            if let Some(t) = (i >= 0).then(|| s.project.tracks.get_mut(i as usize)).flatten() {
                crate::automation::released(t, AutoTarget::Volume, beat, playing);
            }
        });
        let st = state.clone();
        ui.on_pan_moved(move |i, v| {
            let mut s = st.borrow_mut();
            if let Some(t) = (i >= 0).then(|| s.project.tracks.get_mut(i as usize)).flatten() {
                crate::automation::moved(t, AutoTarget::Pan, v);
            }
        });
        let st = state.clone();
        ui.on_pan_released(move |i| {
            let mut s = st.borrow_mut();
            let (beat, playing) = (s.project.position_beats, s.project.playing);
            if let Some(t) = (i >= 0).then(|| s.project.tracks.get_mut(i as usize)).flatten() {
                crate::automation::released(t, AutoTarget::Pan, beat, playing);
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_toggle_mute(move |i| {
            let mut s = st.borrow_mut();
            if let Some(t) = s.project.tracks.get_mut(i.max(0) as usize).filter(|_| i >= 0) {
                t.mute = !t.mute;
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_tracks(tracks_model(&s.project, ui.get_selected().max(0) as usize));
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_toggle_solo(move |i| {
            let mut s = st.borrow_mut();
            if let Some(t) = s.project.tracks.get_mut(i.max(0) as usize).filter(|_| i >= 0) {
                t.solo = !t.solo;
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_tracks(tracks_model(&s.project, ui.get_selected().max(0) as usize));
            }
        });
    }
    // ---- the four "all" switches: pressed again, each puts back what was there before
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_mute_all(move || {
            let mut s = st.borrow_mut();
            match s.mute_all.take() {
                Some(before) => {
                    for (t, m) in s.project.tracks.iter_mut().zip(before) {
                        t.mute = m;
                    }
                }
                None => {
                    // Solo all and Mute all exclude each other.
                    if let Some(before) = s.solo_all.take() {
                        for (t, (so, m)) in s.project.tracks.iter_mut().zip(before) {
                            t.solo = so;
                            t.mute = m;
                        }
                    }
                    s.mute_all = Some(s.project.tracks.iter().map(|t| t.mute).collect());
                    s.project.tracks.iter_mut().for_each(|t| t.mute = true);
                }
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_tracks(tracks_model(&s.project, ui.get_selected().max(0) as usize));
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_solo_all(move || {
            let mut s = st.borrow_mut();
            match s.solo_all.take() {
                Some(before) => {
                    for (t, (so, m)) in s.project.tracks.iter_mut().zip(before) {
                        t.solo = so;
                        t.mute = m;
                    }
                }
                None => {
                    if let Some(before) = s.mute_all.take() {
                        for (t, m) in s.project.tracks.iter_mut().zip(before) {
                            t.mute = m;
                        }
                    }
                    s.solo_all = Some(s.project.tracks.iter().map(|t| (t.solo, t.mute)).collect());
                    s.project.tracks.iter_mut().for_each(|t| {
                        t.solo = true;
                        t.mute = false;
                    });
                }
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_tracks(tracks_model(&s.project, ui.get_selected().max(0) as usize));
            }
        });
        let st = state.clone();
        ui.on_bypass_all(move || {
            let mut s = st.borrow_mut();
            let s = &mut *s;
            match s.bypass_all.take() {
                Some(before) => {
                    let chains = s.project.tracks.iter_mut().map(|t| &mut t.inserts).chain([&mut s.project.master_inserts]);
                    for (chain, was) in chains.zip(before) {
                        for (fx, b) in chain.iter_mut().zip(was) {
                            fx.bypass = b;
                        }
                    }
                }
                None => {
                    let mut before = Vec::new();
                    let chains = s.project.tracks.iter_mut().map(|t| &mut t.inserts).chain([&mut s.project.master_inserts]);
                    for chain in chains {
                        before.push(chain.iter().map(|fx| fx.bypass).collect());
                        chain.iter_mut().for_each(|fx| fx.bypass = true);
                    }
                    s.bypass_all = Some(before);
                }
            }
        });
        let st = state.clone();
        ui.on_disable_all(move || {
            let mut s = st.borrow_mut();
            let s = &mut *s;
            match s.disable_all.take() {
                Some(before) => {
                    let chains = s.project.tracks.iter_mut().map(|t| &mut t.inserts).chain([&mut s.project.master_inserts]);
                    for (chain, was) in chains.zip(before) {
                        for (fx, d) in chain.iter_mut().zip(was) {
                            fx.disabled = d;
                        }
                    }
                }
                None => {
                    let mut before = Vec::new();
                    let chains = s.project.tracks.iter_mut().map(|t| &mut t.inserts).chain([&mut s.project.master_inserts]);
                    for chain in chains {
                        before.push(chain.iter().map(|fx| fx.disabled).collect());
                        chain.iter_mut().for_each(|fx| fx.disabled = true);
                    }
                    s.disable_all = Some(before);
                }
            }
        });
    }
    // ---- open a project
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_open_file(move || {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Projects", &["prowave", "logicx"])
                .pick_file()
                .or_else(|| rfd::FileDialog::new().pick_folder())
            else {
                return;
            };
            let mut s = st.borrow_mut();
            let (p, name, status) = load(Some(path), &s.ctx);
            s.project = p;
            s.holds.clear();
            s.mute_all = None;
            s.solo_all = None;
            s.bypass_all = None;
            s.disable_all = None;
            s.name = name.clone();
            let (name2, look) = (name.clone(), s.look);
            open_import_report(&name2, &mut s.reports, look);
            if let Some(ui) = weak.upgrade() {
                ui.set_has_import_report(LAST_REPORT.with(|r| r.borrow().is_some()));
                ui.set_project_name(name.into());
                ui.set_status(status.into());
                ui.set_selected(0);
                ui.set_tracks(tracks_model(&s.project, 0));
            }
        });
    }

    // ---- plug-in windows: a third-party plug-in opens its own editor; a stock one opens the
    // generic parameter window (Team D replaces it with each plug-in's round-3 face)
    {
        let st = state.clone();
        ui.on_open_plug(move |strip, slot| {
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            let slot = slot.max(0) as usize;
            let track = (strip >= 0).then_some(strip as usize);
            let track_name = match track {
                Some(i) => s.project.tracks.get(i).map_or(String::new(), |t| t.name.clone()),
                None => "Stereo Out".into(),
            };
            let Some(fx) = insert_mut(&mut s.project, strip, slot) else { return };
            if fx.hosted != 0 {
                let title = format!("{} · {track_name}", crate::hosted_plugins::name(fx.hosted));
                crate::hosted_plugins::open_editor(fx.hosted, &title, fx.bypass);
                return;
            }
            if let Some((_, _, w)) = s.fx_windows.iter().find(|(t, k, _)| *t == track && *k == slot) {
                let _ = w.show();
                return;
            }
            let Ok(w) = FxWindow::new() else { return };
            apply_look_fx(&w, s.look);
            w.set_fx_name(fx.name().into());
            w.set_track_name(track_name.into());
            w.set_bypass(fx.bypass);
            w.set_params(ModelRc::new(VecModel::from(param_rows(fx))));
            let st2 = st.clone();
            w.on_set_param(move |row, norm| {
                if let Ok(mut s) = st2.try_borrow_mut() {
                    if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                        // The row is the n-th named parameter; map it back to its index.
                        let infos = fx.kind.params();
                        if let Some((k, info)) = infos
                            .iter()
                            .enumerate()
                            .filter(|(_, i)| !i.name.is_empty())
                            .nth(row.max(0) as usize)
                        {
                            fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                }
            });
            let st3 = st.clone();
            w.on_toggle_bypass(move || {
                if let Ok(mut s) = st3.try_borrow_mut() {
                    if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                        fx.bypass = !fx.bypass;
                    }
                }
            });
            let _ = w.show();
            s.fx_windows.push((track, slot, w));
        });
    }

    // ---- the frame loop: push to the engine, pull the playhead and the meters back
    let strips = Rc::new(VecModel::<StripData>::default());
    ui.set_strips(ModelRc::from(strips.clone()));
    let timer = Timer::default();
    {
        let st = state.clone();
        let weak = ui.as_weak();
        let mut last = std::time::Instant::now();
        let mut last_selected = 0;
        timer.start(TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
            let Some(ui) = weak.upgrade() else { return };
            let now = std::time::Instant::now();
            let dt = now.duration_since(last).as_secs_f64();
            last = now;
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            let n = s.project.tracks.len();
            let lv = match s.sync.as_mut() {
                Some(sync) => {
                    sync.sync(&mut s.project);
                    // Effect settings go to the engine at once, as the egui window does.
                    sync.sync_effects(&s.project);
                    Levels {
                        peaks: sync.track_meters(n),
                        rms: sync.track_rms(n),
                        gr: sync.gain_reduction(n),
                        master: sync.master_peaks(),
                    }
                }
                None => {
                    if s.project.playing {
                        let map = s.project.tempo_map();
                        s.project.position_beats = map.advance(s.project.position_beats, dt);
                    }
                    Levels { peaks: vec![], rms: vec![], gr: vec![], master: (0.0, 0.0) }
                }
            };
            // GR from third-party compressors read from their meter parameter is added by the
            // egui mixer; here the engine's stock GR is shown until that is shared.
            // Open plug-in windows follow the project (automation, bypass from the mixer).
            let mut i = 0;
            while i < s.fx_windows.len() {
                let (track, slot) = (s.fx_windows[i].0, s.fx_windows[i].1);
                let strip = track.map_or(-1, |t| t as i32);
                let rows = insert_mut(&mut s.project, strip, slot).map(|fx| (fx.bypass, param_rows(fx)));
                match rows {
                    Some((bypass, rows)) if s.fx_windows[i].2.window().is_visible() => {
                        let w = &s.fx_windows[i].2;
                        w.set_bypass(bypass);
                        let model = w.get_params();
                        for (k, r) in rows.into_iter().enumerate() {
                            if k < model.row_count() {
                                model.set_row_data(k, r);
                            }
                        }
                        i += 1;
                    }
                    // Closed, or its insert is gone: forget the window.
                    _ => {
                        s.fx_windows.remove(i);
                    }
                }
            }
            let rows = strips_model(s, &lv);
            if strips.row_count() != rows.len() {
                strips.set_vec(rows);
            } else {
                for (k, row) in rows.into_iter().enumerate() {
                    strips.set_row_data(k, row);
                }
            }
            let (num, den) = s.project.sig;
            let beats_per_bar = num.max(1) as f64;
            ui.set_playhead((s.project.position_beats / beats_per_bar + 1.0) as f32);
            ui.set_position(position_text(&s.project).into());
            ui.set_tempo(format!("{:.2}", s.project.tempo).into());
            ui.set_signature(format!("{num}/{den}").into());
            ui.set_playing(s.project.playing);
            ui.set_cycle(s.project.cycle);
            ui.set_mute_all_on(s.mute_all.is_some());
            ui.set_solo_all_on(s.solo_all.is_some());
            ui.set_bypass_all_on(s.bypass_all.is_some());
            ui.set_disable_all_on(s.disable_all.is_some());
            let end = s
                .project
                .tracks
                .iter()
                .flat_map(|t| t.regions.iter().map(|r| r.start_bar + r.len_bars))
                .fold(16.0f32, f32::max);
            ui.set_bars((end.ceil() as i32 + 4).max(16));
            let sel = ui.get_selected().max(0) as usize;
            if sel != last_selected {
                last_selected = sel;
                ui.set_tracks(tracks_model(&s.project, sel));
            }
        });
    }
    match ui.run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("the Slint window stopped: {e}");
            1
        }
    }
}
