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
use slint::{Color, SharedString, ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();

/// Once a second, what the audio callbacks did, in the run log (`claude-logs/slint-run.txt`
/// when launched by the build script): a warning for every second with an overload, a device
/// xrun or a streaming gap, and a summary every ten seconds while playing. So a pop Traven
/// hears in the new UI is a line with its cause (CPU, device, disk) instead of a guess.
#[derive(Default)]
struct HealthLog {
    last: Option<std::time::Instant>,
    seconds: u32,
    xruns: u32,
    starve: u32,
    gaps: u32,
    busy: u64,
    budget: u64,
    worst_ns: u64,
    over: u32,
    callbacks: u64,
}

/// Dev builds only: the health lines also go to Traven's workspace log folder when it exists, so
/// a session opened from the Dock or Finder (no run log) still leaves the numbers. Remove before
/// a release build.
fn health_file_line(line: &str) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let dir = std::path::Path::new(&home).join("Documents/deepseek-harness/default-workspace/claude-logs");
    if !dir.is_dir() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("audio-health.log")) {
        use std::io::Write;
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{t} {line}");
    }
}

impl HealthLog {
    fn tick(&mut self, sync: &EngineSync, playing: bool) {
        let now = std::time::Instant::now();
        let Some(last) = self.last else {
            self.last = Some(now);
            self.xruns = sync.xruns();
            self.starve = sync.starve_callbacks();
            self.gaps = sync.mid_stream_gaps();
            let _ = sync.take_callback_stats();
            return;
        };
        if now.duration_since(last).as_secs_f32() < 1.0 {
            return;
        }
        self.last = Some(now);
        let st = sync.take_callback_stats();
        let (xruns, starve, gaps) = (sync.xruns(), sync.starve_callbacks(), sync.mid_stream_gaps());
        let (dx, ds, dg) = (
            xruns.saturating_sub(self.xruns),
            starve.saturating_sub(self.starve),
            gaps.saturating_sub(self.gaps),
        );
        (self.xruns, self.starve, self.gaps) = (xruns, starve, gaps);
        let budget_ms = if st.callbacks > 0 { st.budget_nanos as f64 / st.callbacks as f64 / 1e6 } else { 0.0 };
        if st.over_budget > 0 || dx > 0 || ds > 0 || dg > 0 {
            let line = format!(
                "audio: over budget {} of {} callbacks, worst {:.2} ms of {:.2} ms, device xruns {dx}, starved {ds}, disk gaps {dg}, load {:.1}%",
                st.over_budget, st.callbacks, st.max_nanos as f64 / 1e6, budget_ms,
                if st.budget_nanos > 0 { st.busy_nanos as f64 / st.budget_nanos as f64 * 100.0 } else { 0.0 }
            );
            tracing::warn!("{line}");
            health_file_line(&line);
        }
        self.busy += st.busy_nanos;
        self.budget += st.budget_nanos;
        self.worst_ns = self.worst_ns.max(st.max_nanos);
        self.over += st.over_budget;
        self.callbacks += st.callbacks;
        if playing {
            self.seconds += 1;
        }
        if self.seconds >= 10 {
            let load = if self.budget > 0 { self.busy as f64 / self.budget as f64 } else { 0.0 };
            let line = format!(
                "audio: 10 s playing: load {:.1}%, worst callback {:.2} ms of {:.2} ms, over budget {} of {}, buffer {:?}",
                load * 100.0,
                self.worst_ns as f64 / 1e6,
                budget_ms,
                self.over,
                self.callbacks,
                sync.buffer_asked()
            );
            tracing::info!("{line}");
            health_file_line(&line);
            (self.seconds, self.busy, self.budget, self.worst_ns, self.over, self.callbacks) = (0, 0, 0, 0, 0, 0);
        }
    }
}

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
    /// The instruments Disable all turned off (each track's `instrument_off` before), so a
    /// second press puts them back.
    disable_all_inst: Option<Vec<bool>>,
    look: i32,
    /// Open plug-in windows: (track, or `None` for the Stereo Out; insert slot; the window).
    fx_windows: Vec<(Option<usize>, usize, FxWindow)>,
    /// Other windows kept alive while open (Settings, Import Report).
    reports: Vec<ImportReportWindow>,
    settings: Option<SettingsWindow>,
    name: String,
    /// Settings > Audio (Team F): the devices and buffer sizes to cycle through, the choice in
    /// use, and the last restart error (shown in the page and in the status line).
    devices: Vec<prowave_engine::OutputDevice>,
    buffers: Vec<u32>,
    /// The output's sample rate, for the EQ curve and the effect windows.
    sample_rate: f32,
    /// Open Channel EQ faces (Team D): the strip, the slot, the window and its selection.
    eq_windows: Vec<EqOpen>,
    /// Open FET 76 faces (Team D).
    fet_windows: Vec<FetOpen>,
    /// Open Opto 2A faces (Team D).
    opto_windows: Vec<OptoOpen>,
    /// Open Console EQ faces (Team D).
    console_windows: Vec<ConsoleOpen>,
    /// Open Tube EQ faces (Team D).
    tube_windows: Vec<TubeOpen>,
    /// Open Compressor faces (Team D).
    comp_windows: Vec<CompOpen>,
    /// The insert whose menu is open (strip, slot), if any.
    insert_menu: Option<(i32, usize)>,
    /// The insert picker window, the strip it will insert into, and its rows.
    picker: Option<InsertPickerWindow>,
    picker_strip: Option<i32>,
    picker_items: Vec<PickerItem>,
    /// The mix-groups editor window.
    groups_window: Option<GroupsWindow>,
    /// The output/send picker and which strip and choice it is for.
    route_picker: Option<RoutePickerWindow>,
    route_target: Option<(i32, RouteKind)>,
    /// Open shared plate faces (Team D) for the stock effects without a bespoke face.
    plate_windows: Vec<PlateOpen>,
    /// Open Kardeaa analog faces, and the face each insert last wore (alternates).
    k_windows: Vec<KOpen>,
    /// A face the embedded egui side asked to open (see `run_overlay`): opened after the
    /// tick's state borrow is released, through `on_open_plug`.
    pending_face: Option<(i32, usize)>,
    k_faces: std::collections::HashMap<(i32, usize), String>,
    /// The audio-health log: when the last line went out, and the engine's running totals then.
    health: HealthLog,
    /// Where the project came from (Save writes here; Save As asks), and its undo history.
    path: Option<PathBuf>,
    history: crate::undo::History,
    /// The region being dragged: (track, region, its start bar when the drag began), and
    /// whether the arrangement model needs rebuilding for the redraw.
    region_drag: Option<(usize, usize, f32, f32)>,
    /// The selected region, for the keyboard commands.
    sel_track: i32,
    sel_region: i32,
    wave_poll: u32,
    /// The bounce in progress, if any.
    bounce: Option<crate::bounce::Bounce>,
    /// File > Open Recent.
    recent: crate::recent_files::Recent,
    /// The fade being dragged: (track, region, side 0 in / 1 out, value when the drag began).
    fade_drag: Option<(usize, usize, i32, f32)>,
    /// How many tracks up/down the dragged region has been taken.
    region_drag_tracks: i32,
    /// The selected note in the piano roll and the note being dragged:
    /// (track, region, index, start, len, pitch) at the drag's start.
    note_sel: i32,
    note_drag: Option<(usize, usize, usize, f32, f32, i32)>,
    tracks_dirty: bool,
    audio_prefs: crate::audio_prefs::AudioPrefs,
    audio_error: Option<String>,
    /// The egui app's own view state, for the windows that run the original egui code
    /// (`egui_host`): analog faceplates, the other stock effects, the plug-in picker.
    egui_ui: Option<Box<crate::UiState>>,
    egui_wins: Vec<EguiWin>,
    egui_next_id: u64,
    /// The egui app itself (embed.rs), drawing into the transparent layer over the window.
    app: Option<Box<crate::App>>,
    /// `--bench <file>` / `--bench-song <project>`: the probes live in the embedded egui app,
    /// but the Slint overlay never wired them (only the egui path in `main` did), so the
    /// shipped app's benchmarks silently did nothing. Parsed once in the tick, attached to
    /// the embedded app when it is created.
    bench_wired: bool,
    bench_out: Option<String>,
    bench_song: bool,
    /// The play probe was attached (once): a second attachment would measure the project
    /// again, overwrite the report, and race the quit the first one triggered.
    bench_started: bool,
    /// The project the import finished opening (set by `open_project_file`): the play probe
    /// attaches only then, or it would measure the demo project the overlay was created with.
    opened_name: Option<String>,
    overlay: Option<crate::egui_host::EguiHost>,
    /// The GPU painter's frame (set up by Slint's rendering notifier); none: the CPU picture.
    gl: Rc<RefCell<GlOverlay>>,
    overlay_wait: u32,
    last_selected: i32,
    /// The loading panel stays up until the project's plug-ins have started, or this time.
    loading_until: Option<std::time::Instant>,
    overlay_rects: Vec<egui::Rect>,
    overlay_popup_open: bool,
    /// The Slint dock (tab, shown) last frame, to tell which side moved it.
    last_dock: (i32, bool),
    /// The insert-slot menu opened from a Slint strip, drawn by egui at the click.
    slot_popup: Option<SlotPopup>,
    strip_widget: Option<StripWidget>,
    /// Where the last strip click was (window points), for the menus it opens.
    click_pos: (f32, f32),
}

/// An egui strip slot (Setting, Input/Instrument, Output, Group, Automation) drawn over the
/// Slint one and clicked for the user, so its own menu opens exactly as it did.
struct StripWidget {
    strip: usize,
    which: i32,
    rect: egui::Rect,
    frames: u32,
    opened: bool,
}

struct SlotPopup {
    strip: i32,
    slot: Option<usize>,
    at: egui::Pos2,
    search: String,
    frames: u32,
}

/// What an egui-hosted window shows.
enum EguiKind {
    /// The original effect window of insert `slot` on strip `strip` (-1 Stereo Out).
    Fx { strip: i32, slot: usize },
    /// The original insert-slot menu for strip `strip`: on a used slot (`slot`) No Plug-in /
    /// Open / Bypass / Move / Replace With / Remove; on the empty slot the plug-in picker
    /// (categories and manufacturers, then their plug-ins), as the egui mixer had it.
    Picker { strip: i32, slot: Option<usize>, search: String },
}

struct EguiWin {
    id: u64,
    kind: EguiKind,
    window: EguiWindow,
    host: crate::egui_host::EguiHost,
    sized: bool,
    close: bool,
}

/// One open Channel EQ face and what the user is doing in it.
struct EqOpen {
    strip: i32,
    slot: usize,
    window: ChannelEqWindow,
    ui: Rc<RefCell<EqUi>>,
}

/// One open shared plate face.
/// One open Kardeaa face (crate::kardeaa).
struct KOpen {
    strip: i32,
    slot: usize,
    face: String,
    unit: serde_json::Value,
    ctls: Vec<crate::kardeaa::Ctl>,
    st: Rc<RefCell<crate::kardeaa::FaceState>>,
    imgs: Rc<std::collections::HashMap<String, slint::Image>>,
    window: KardeaaWindow,
}

/// The value a face control has: its own, or its group's (radio buttons).
fn k_value(st: &crate::kardeaa::FaceState, c: &crate::kardeaa::Ctl) -> f32 {
    let key = c.group.as_deref().unwrap_or(&c.id);
    st.values.get(key).copied().unwrap_or(c.def)
}

/// A face control's new value goes to the engine (when the engine has that control).
/// The Auto Gain parameter index on the four analog compressors, or None for units that
/// have no Auto Gain stage (the header bar's AUTO button hides then).
fn auto_gain_param(kind: prowave_engine::FxKind) -> Option<usize> {
    use prowave_engine::FxKind;
    Some(match kind {
        FxKind::Fet76 => prowave_engine::analog::idx::fet::AUTO_GAIN,
        FxKind::Opto2a => prowave_engine::analog::idx::opto::AUTO_GAIN,
        FxKind::BusVca => prowave_engine::analog::idx::bus::AUTO_GAIN,
        FxKind::ClassicVca => prowave_engine::analog::idx::dbx::AUTO_GAIN,
        _ => return None,
    })
}

fn k_push(project: &mut Project, strip: i32, slot: usize, face: &str, key: &str, v: f32) {
    let Some(fx) = insert_mut(project, strip, slot) else { return };
    if crate::kardeaa::bypass_switch(face) == Some(key) {
        fx.bypass = v < 0.5;
    }
    if let Some(l) = crate::kardeaa::link(face, key) {
        fx.params[l.param] = (l.to_engine)(v);
    }
}

fn k_controls_model(k: &KOpen, gr: f32) -> Vec<KCtl> {
    // The animated angle: continuous knobs glide with a ~30 ms lag, notched controls spring to
    // their notch (the same numbers as tools/faceplate-kit/engine.html, ported so the faces
    // feel the same as the standalone pages).
    const DT: f32 = 1.0 / 60.0;
    let mut st = k.st.borrow_mut();
    let power = ["power", "in", "inSw"].iter().all(|id| st.values.get(*id).map_or(true, |v| *v > 0.5));
    k.ctls
        .iter()
        .map(|c| {
            let img = |n: &str| k.imgs.get(n).cloned().unwrap_or_default();
            match c.kind.as_str() {
                "knob" | "step" => {
                    let target = crate::kardeaa::angle(c, k_value(&st, c));
                    let id = c.id.clone();
                    let mut shown = *st.shown.get(&id).unwrap_or(&target);
                    let shown = if c.kind == "step" {
                        let want = target + *st.tension.get(&id).unwrap_or(&0.0);
                        let mut vel = *st.vel.get(&id).unwrap_or(&0.0);
                        for _ in 0..4 {
                            let h = DT / 4.0;
                            vel += (1900.0 * (want - shown) - 2.0 * 43.6 * 0.62 * vel) * h;
                            shown += vel * h;
                        }
                        if (want - shown).abs() < 0.005 && vel.abs() < 0.05 {
                            shown = want;
                            vel = 0.0;
                        }
                        st.vel.insert(id.clone(), vel);
                        shown
                    } else {
                        let shown = shown + (target - shown) * (1.0 - (-DT / 0.03).exp());
                        if (target - shown).abs() < 0.005 {
                            target
                        } else {
                            shown
                        }
                    };
                    st.shown.insert(id, shown);
                    let (cx, cy, rest) = crate::kardeaa::frame(shown);
                    KCtl { kind: 0, x: c.x, y: c.y, w: c.d, h: c.d, img: img(&format!("strip_{}", c.sprite)), img2: Default::default(), on: false, cx, cy, rest }
                }
                kind => {
                    let on = match kind {
                        "led" => match c.id.as_str() {
                            id if id.starts_with("below") => power && gr < 0.5,
                            id if id.starts_with("above") => power && gr >= 0.5,
                            _ => power,
                        },
                        _ if c.group.is_some() => (k_value(&st, c) - c.v).abs() < 1e-3,
                        _ => k_value(&st, c) > 0.5,
                    };
                    KCtl { kind: if kind == "led" { 2 } else { 1 }, x: c.x, y: c.y, w: c.d, h: c.d, img: img(&c.off), img2: img(&c.on), on, cx: 0, cy: 0, rest: 0.0 }
                }
            }
        })
        .collect()
}

fn k_needles_model(k: &KOpen, gr: f32, level_vu: f32) -> Vec<KNeedle> {
    let st = k.st.borrow();
    let mut out = Vec::new();
    for m in k.unit["meters"].as_array().into_iter().flatten() {
        let source = match &m["source"] {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Object(o) => {
                let ctl = o.get("ctl").and_then(|v| v.as_str()).unwrap_or("");
                let i = st.values.get(ctl).copied().unwrap_or(0.0) as usize;
                o.get("map").and_then(|m| m.get(i)).and_then(|v| v.as_str()).unwrap_or("gr").to_string()
            }
            _ => "gr".into(),
        };
        let f = |key: &str| m[key].as_f64().unwrap_or(0.0) as f32;
        let w = m["win"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect::<Vec<_>>()).unwrap_or_default();
        if w.len() < 4 { continue; }
        let needle = m["needle"].as_str().unwrap_or("needle_black");
        let (npx, npy, nlen) = if needle == "needle_white" { (520.0, 831.0, 731.0) } else { (519.5, 840.0, 741.0) };
        let sc = f("len") / nlen;
        let round = m["round"].as_bool() == Some(true);
        out.push(KNeedle {
            x: w[0], y: w[1], w: w[2] - w[0], h: w[3] - w[1],
            radius: if round { (w[2] - w[0]) / 2.0 } else { f("radius").max(2.0) },
            nx: f("px") - w[0] - npx * sc, ny: f("py") - w[1] - npy * sc,
            nsize: 1040.0 * sc, ox: npx * sc, oy: npy * sc,
            angle: crate::kardeaa::needle_angle(m, &source, gr, level_vu),
            img: k.imgs.get(needle).cloned().unwrap_or_default(),
        });
    }
    out
}

/// The Kardeaa face a plug-in window for (strip, slot) should be: the stock analog units with a
/// face, and only when the insert is not a hosted plug-in (a hosted editor is its own window).
fn kardeaa_face(project: &Project, strip: i32, slot: usize) -> Option<&'static str> {
    let fx = insert_ref(project, strip, slot)?;
    if fx.hosted != 0 {
        return None;
    }
    crate::kardeaa::default_face(fx.kind)
}

fn open_kardeaa(st: &Rc<RefCell<State>>, s: &mut State, strip: i32, slot: usize, face: &str, track_name: &str) -> Option<KOpen> {
    let unit = crate::kardeaa::unit(face)?;
    let ctls = crate::kardeaa::controls(&unit);
    let w = KardeaaWindow::new().ok()?;
    let mut imgs = std::collections::HashMap::new();
    let mut want: Vec<String> = Vec::new();
    for c in &ctls {
        if !c.sprite.is_empty() { want.push(format!("strip_{}", c.sprite)); }
        if !c.on.is_empty() { want.push(c.on.clone()); want.push(c.off.clone()); }
    }
    for m in unit["meters"].as_array().into_iter().flatten() {
        want.push(m["needle"].as_str().unwrap_or("needle_black").to_string());
    }
    for n in want {
        if !imgs.contains_key(&n) {
            if let Some(i) = crate::kardeaa::image(&n) { imgs.insert(n, i); }
        }
    }
    let plate = crate::kardeaa::image(&format!("{face}_plate"))?;
    let size = plate.size();
    w.set_plate(plate);
    if let Some(i) = crate::kardeaa::image(&format!("{face}_print")) { w.set_print(i); }
    if let Some(i) = crate::kardeaa::image(&format!("{face}_glass")) { w.set_glass(i); }
    w.set_pw(size.width as f32);
    w.set_ph(size.height as f32);
    let title = unit["title"].as_str().unwrap_or("Kardeaa").replace("Kardeaa ", "");
    w.set_name(format!("{title} · {track_name}").into());
    // The face starts from the insert's engine settings.
    let mut fs = crate::kardeaa::FaceState::default();
    for c in &ctls {
        let key = c.group.clone().unwrap_or_else(|| c.id.clone());
        if c.group.is_some() {
            if c.def > 0.5 { fs.values.insert(key, c.v); }
        } else {
            fs.values.insert(key, c.def);
        }
    }
    if let Some(fx) = insert_ref(&s.project, strip, slot) {
        let keys: Vec<String> = fs.values.keys().cloned().collect();
        for key in keys {
            if let Some(l) = crate::kardeaa::link(face, &key) {
                fs.values.insert(key.clone(), (l.to_face)(fx.params[l.param]));
            }
            if crate::kardeaa::bypass_switch(face) == Some(key.as_str()) {
                fs.values.insert(key, if fx.bypass { 0.0 } else { 1.0 });
            }
        }
    }
    let k = KOpen { strip, slot, face: face.to_string(), unit, ctls, st: Rc::new(RefCell::new(fs)), imgs: Rc::new(imgs), window: w };
    // Interaction: press records where a drag starts; a release without a drag clicks.
    let (fst, ctls_rc, face_s) = (k.st.clone(), Rc::new(k.ctls.clone()), k.face.clone());
    {
        let (fst, ctls_rc) = (fst.clone(), ctls_rc.clone());
        k.window.on_press(move |i| {
            let Some(c) = ctls_rc.get(i.max(0) as usize) else { return };
            let mut f = fst.borrow_mut();
            f.drag_start = k_value(&f, c);
            f.moved = false;
        });
    }
    {
        let (fst, ctls_rc, st2, face) = (fst.clone(), ctls_rc.clone(), st.clone(), face_s.clone());
        k.window.on_drag(move |i, dy, _shift| {
            let Some(c) = ctls_rc.get(i.max(0) as usize) else { return };
            if c.kind != "knob" && c.kind != "step" { return; }
            let v = {
                let mut f = fst.borrow_mut();
                if dy.abs() > 3.0 { f.moved = true; }
                if !f.moved { return; }
                let v = if c.kind == "step" {
                    let raw = f.drag_start + dy / 85.0; // heavier again: one notch per 85 px
                    let n = raw.round();
                    let v = n.clamp(0.0, (c.positions.len().max(1) - 1) as f32);
                    f.tension.insert(c.id.clone(), ((raw - n) * 5.0).clamp(-2.5, 2.5));
                    v
                } else {
                    (f.drag_start + dy * 0.18 * (c.max - c.min) / 100.0).clamp(c.min, c.max) // firmer, more analog resistance per pixel
                };
                f.values.insert(c.id.clone(), v);
                v
            };
            if let Ok(mut s) = st2.try_borrow_mut() { k_push(&mut s.project, strip, slot, &face, &c.id, v); }
        });
    }
    {
        let (fst, ctls_rc, st2, face) = (fst.clone(), ctls_rc.clone(), st.clone(), face_s.clone());
        k.window.on_release(move |i| {
            let Some(c) = ctls_rc.get(i.max(0) as usize) else { return };
            let (key, v) = {
                let mut f = fst.borrow_mut();
                f.tension.insert(c.id.clone(), 0.0);
                if f.moved { return; }
                let key = c.group.clone().unwrap_or_else(|| c.id.clone());
                let v = match c.kind.as_str() {
                    "step" => ((k_value(&f, c) as usize + 1) % c.positions.len().max(1)) as f32,
                    "knob" => return,
                    _ if c.group.is_some() => c.v,
                    _ => if k_value(&f, c) > 0.5 { 0.0 } else { 1.0 },
                };
                f.values.insert(key.clone(), v);
                (key, v)
            };
            if let Ok(mut s) = st2.try_borrow_mut() { k_push(&mut s.project, strip, slot, &face, &key, v); }
        });
    }
    {
        let (fst, ctls_rc, st2, face) = (fst, ctls_rc, st.clone(), face_s);
        k.window.on_reset(move |i| {
            let Some(c) = ctls_rc.get(i.max(0) as usize) else { return };
            if c.kind != "knob" && c.kind != "step" { return; }
            fst.borrow_mut().values.insert(c.id.clone(), c.def);
            if let Ok(mut s) = st2.try_borrow_mut() { k_push(&mut s.project, strip, slot, &face, &c.id, c.def); }
        });
    }
    // The header bar's initial state and its wired controls (minimal mode).
    if let Some(fx) = insert_ref(&s.project, strip, slot) {
        k.window.set_power_on(!fx.bypass);
        k.window.set_auto_gain_on(auto_gain_param(fx.kind).map_or(false, |i| fx.params[i] >= 0.5));
    }
    {
        let st2 = st.clone();
        k.window.on_toggle_power(move || {
            if let Ok(mut s) = st2.try_borrow_mut() {
                if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                    fx.bypass = !fx.bypass;
                    s.tracks_dirty = true;
                }
            }
        });
    }
    {
        let st2 = st.clone();
        k.window.on_toggle_auto_gain(move || {
            if let Ok(mut s) = st2.try_borrow_mut() {
                if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                    if let Some(i) = auto_gain_param(fx.kind) {
                        fx.params[i] = if fx.params[i] >= 0.5 { 0.0 } else { 1.0 };
                        s.tracks_dirty = true;
                    }
                }
            }
        });
    }
    {
        let st2 = st.clone();
        k.window.on_undo_clicked(move || {
            if let Ok(mut g) = st2.try_borrow_mut() {
                let s = &mut *g;
                s.history.undo(&mut s.project);
                s.tracks_dirty = true;
            }
        });
    }
    {
        let st2 = st.clone();
        k.window.on_redo_clicked(move || {
            if let Ok(mut g) = st2.try_borrow_mut() {
                let s = &mut *g;
                s.history.redo(&mut s.project);
                s.tracks_dirty = true;
            }
        });
    }
    k.window.set_ctls(ModelRc::new(VecModel::from(k_controls_model(&k, 0.0))));
    k.window.set_needles(ModelRc::new(VecModel::from(k_needles_model(&k, 0.0, -20.0))));
    Some(k)
}

struct PlateOpen {
    strip: i32,
    slot: usize,
    window: PlateWindow,
}

/// One open Tube EQ face.
struct TubeOpen {
    strip: i32,
    slot: usize,
    window: TubeEqWindow,
}

/// One open Console EQ face.
struct ConsoleOpen {
    strip: i32,
    slot: usize,
    window: ConsoleEqWindow,
}

/// One open Opto 2A face.
struct OptoOpen {
    strip: i32,
    slot: usize,
    window: Opto2aWindow,
}

/// One open FET 76 face.
struct FetOpen {
    strip: i32,
    slot: usize,
    window: Fet76Window,
}

/// One open Compressor face.
struct CompOpen {
    strip: i32,
    slot: usize,
    window: CompressorWindow,
    /// The last gain-reduction values, newest last (0..=1 of 60 dB).
    trace: Vec<f32>,
    /// The last input and output peaks (linear, 0..=1), newest last, for the level display.
    levels: Vec<(f32, f32)>,
}

/// The part of a Channel EQ face that is not in the project: the selected band and the
/// graph's dB range.
struct EqUi {
    selected: usize,
    range: f32,
}

/// The Compressor's parameters, as the face indexes them.
const COMP_KNOBS: [usize; 6] = [0, 1, 2, 3, 4, 7];

/// A value from a compressor `ParamInfo` as the face shows it.
fn comp_text(fx: &crate::model::Insert, index: usize) -> String {
    let info = fx.kind.params()[index];
    let v = fx.params[index];
    if info.unit.is_empty() {
        format!("{v:.0}")
    } else if v.abs() >= 100.0 {
        format!("{v:.0} {}", info.unit)
    } else {
        format!("{v:.2} {}", info.unit)
    }
}

/// The Tube EQ parameters the face's eight knobs show, in face order.
const TUBE_KNOBS: [usize; 8] = [1, 3, 4, 5, 7, 8, 10, 11];

/// A frequency selector's label from a table of Hz values.
fn freq_label(values: &[f32], index: f32) -> String {
    let i = (index.round() as usize).min(values.len().saturating_sub(1));
    let hz = values.get(i).copied().unwrap_or(0.0);
    if hz >= 1000.0 {
        format!("{:.1} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// Draws a Tube EQ face from its insert (0 Mode, 1 Input, 2 Low Freq, 3 Low Boost, 4 Low Atten,
/// 5 High Boost, 6 High Freq, 7 Bandwidth, 8 High Atten, 9 Atten Freq, 10 Drive, 11 Output).
fn refresh_tube(w: &TubeEqWindow, fx: &crate::model::Insert) {
    let infos = fx.kind.params();
    let mut names = Vec::with_capacity(TUBE_KNOBS.len());
    let mut values = Vec::with_capacity(TUBE_KNOBS.len());
    let mut needles = Vec::with_capacity(TUBE_KNOBS.len());
    let mut norms = Vec::with_capacity(TUBE_KNOBS.len());
    for &k in &TUBE_KNOBS {
        let info = infos[k];
        let v = fx.params[k];
        names.push(slint::SharedString::from(info.name));
        values.push(slint::SharedString::from(if info.unit.is_empty() {
            format!("{v:.0}")
        } else {
            format!("{v:.1} {}", info.unit)
        }));
        let norm = info.to_norm(v);
        needles.push(slint::SharedString::from(crate::slint_fx::needle(norm)));
        norms.push(norm);
    }
    w.set_names(ModelRc::new(VecModel::from(names)));
    w.set_values(ModelRc::new(VecModel::from(values)));
    w.set_needle_paths(ModelRc::new(VecModel::from(needles)));
    w.set_norms(ModelRc::new(VecModel::from(norms)));
    let mode = (fx.params[0].round() as usize).min(prowave_engine::pult_eq::MODES.len() - 1);
    w.set_mode(prowave_engine::pult_eq::MODES[mode].into());
    w.set_low_freq(freq_label(&prowave_engine::pult_eq::LOW_FREQS, fx.params[2]).into());
    w.set_high_freq(freq_label(&prowave_engine::pult_eq::HIGH_FREQS, fx.params[6]).into());
    w.set_atten_freq(freq_label(&prowave_engine::pult_eq::ATTEN_FREQS, fx.params[9]).into());
    w.set_bypass(fx.bypass);
}

/// Redraws one Tube EQ face after a callback changed the project.
fn repaint_tube(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<TubeEqWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_tube(&w, fx);
            }
        }
    }
}

/// The Console EQ parameters the face's seven knobs show, in face order.
const CONSOLE_KNOBS: [usize; 7] = [0, 1, 2, 3, 4, 5, 9];

/// Draws a Console EQ face from its insert (0 Input, 1 Low Freq, 2 Low Gain, 3 Mid Freq,
/// 4 Mid Gain, 5 High Gain, 6 High Pass, 7 EQ In, 8 Phase, 9 Output).
fn refresh_console(w: &ConsoleEqWindow, fx: &crate::model::Insert) {
    let infos = fx.kind.params();
    let mut names = Vec::with_capacity(CONSOLE_KNOBS.len());
    let mut values = Vec::with_capacity(CONSOLE_KNOBS.len());
    let mut needles = Vec::with_capacity(CONSOLE_KNOBS.len());
    let mut norms = Vec::with_capacity(CONSOLE_KNOBS.len());
    for &k in &CONSOLE_KNOBS {
        let info = infos[k];
        let v = fx.params[k];
        names.push(slint::SharedString::from(info.name));
        values.push(slint::SharedString::from(if info.unit.is_empty() {
            format!("{v:.0}")
        } else {
            format!("{v:.1} {}", info.unit)
        }));
        let norm = info.to_norm(v);
        needles.push(slint::SharedString::from(crate::slint_fx::needle(norm)));
        norms.push(norm);
    }
    w.set_names(ModelRc::new(VecModel::from(names)));
    w.set_values(ModelRc::new(VecModel::from(values)));
    w.set_needle_paths(ModelRc::new(VecModel::from(needles)));
    w.set_norms(ModelRc::new(VecModel::from(norms)));
    w.set_eq_in(fx.params[7] > 0.5);
    w.set_phase(fx.params[8] > 0.5);
    w.set_high_pass(fx.params[6].round() as i32);
    w.set_bypass(fx.bypass);
}

/// Redraws one Console EQ face after a callback changed the project.
fn repaint_console(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<ConsoleEqWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_console(&w, fx);
            }
        }
    }
}

/// The Opto 2A face's three knobs and its COMP/LIMIT switch, from the insert's parameters
/// (0 Peak Reduction, 1 Gain, 2 Mode, 3 Input).
fn refresh_opto(w: &Opto2aWindow, fx: &crate::model::Insert) {
    let infos = fx.kind.params();
    let mut names = Vec::with_capacity(3);
    let mut values = Vec::with_capacity(3);
    let mut needles = Vec::with_capacity(3);
    let mut norms = Vec::with_capacity(3);
    for &k in &[0usize, 1, 3] {
        let info = infos[k];
        let v = fx.params[k];
        names.push(slint::SharedString::from(info.name));
        values.push(slint::SharedString::from(if info.unit.is_empty() {
            format!("{v:.0}")
        } else {
            format!("{v:.1} {}", info.unit)
        }));
        let norm = info.to_norm(v);
        needles.push(slint::SharedString::from(crate::slint_fx::needle(norm)));
        norms.push(norm);
    }
    w.set_names(ModelRc::new(VecModel::from(names)));
    w.set_values(ModelRc::new(VecModel::from(values)));
    w.set_needle_paths(ModelRc::new(VecModel::from(needles)));
    w.set_norms(ModelRc::new(VecModel::from(norms)));
    w.set_limiting(fx.params[2] > 0.5);
    w.set_bypass(fx.bypass);
}

/// Redraws one Opto 2A face after a callback changed the project.
fn repaint_opto(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<Opto2aWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_opto(&w, fx);
            }
        }
    }
}

/// Draws a FET 76 face from its insert: names, values, needle paths and stepped flags from the
/// engine's own parameter descriptions.
fn refresh_fet(w: &Fet76Window, fx: &crate::model::Insert) {
    let infos = fx.kind.params();
    let n = infos.len().min(5);
    let mut names = Vec::with_capacity(n);
    let mut values = Vec::with_capacity(n);
    let mut needles = Vec::with_capacity(n);
    let mut stepped = Vec::with_capacity(n);
    let mut norms = Vec::with_capacity(n);
    for k in 0..n {
        let info = infos[k];
        let v = fx.params[k];
        names.push(slint::SharedString::from(info.name));
        values.push(slint::SharedString::from(if info.unit.is_empty() {
            format!("{v:.0}")
        } else {
            format!("{v:.1} {}", info.unit)
        }));
        let norm = info.to_norm(v);
        needles.push(slint::SharedString::from(crate::slint_fx::needle(norm)));
        stepped.push(info.unit.is_empty());
        norms.push(norm);
    }
    w.set_names(ModelRc::new(VecModel::from(names)));
    w.set_values(ModelRc::new(VecModel::from(values)));
    w.set_needle_paths(ModelRc::new(VecModel::from(needles)));
    w.set_stepped(ModelRc::new(VecModel::from(stepped)));
    w.set_norms(ModelRc::new(VecModel::from(norms)));
    w.set_bypass(fx.bypass);
}

/// Redraws one FET 76 face after a callback changed the project.
fn repaint_fet(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<Fet76Window>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_fet(&w, fx);
            }
        }
    }
}

/// Draws a Compressor face from its insert.
fn refresh_comp(w: &CompressorWindow, fx: &crate::model::Insert) {
    let info = fx.kind.params();
    let norm = |index: usize| info[index].to_norm(fx.params[index]);
    w.set_threshold_norm(norm(0) as f32);
    w.set_ratio_norm(norm(1) as f32);
    w.set_attack_norm(norm(2) as f32);
    w.set_release_norm(norm(3) as f32);
    w.set_makeup_norm(norm(4) as f32);
    w.set_input_norm(norm(7) as f32);
    w.set_threshold_text(comp_text(fx, 0).into());
    w.set_ratio_text(comp_text(fx, 1).into());
    w.set_attack_text(comp_text(fx, 2).into());
    w.set_release_text(comp_text(fx, 3).into());
    w.set_makeup_text(comp_text(fx, 4).into());
    w.set_input_text(comp_text(fx, 7).into());
    let os = fx.params[5].round().clamp(0.0, 4.0) as usize;
    w.set_oversampling_text(
        prowave_engine::OVERSAMPLING_NAMES
            .get(os)
            .copied()
            .unwrap_or("Off")
            .into(),
    );
    w.set_auto_gain(fx.params[6] > 0.5);
    let needles: Vec<slint::SharedString> = COMP_KNOBS
        .iter()
        .map(|k| slint::SharedString::from(crate::slint_fx::needle(norm(*k))))
        .collect();
    w.set_knob_needle(ModelRc::new(VecModel::from(needles)));
    // The threshold sits where it does on the dB scale: -60 dB at the bottom, 0 at the top.
    let th = fx.params[0].clamp(-60.0, 0.0);
    w.set_threshold_y(((-th) / 60.0) as f32);
    w.set_bypass(fx.bypass);
}

/// Redraws one compressor face after a callback changed the project.
fn repaint_comp(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<CompressorWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_comp(&w, fx);
            }
        }
    }
}

/// The insert's parameters that have a name, in the order its face draws them.
fn named_params(fx: &crate::model::Insert) -> Vec<usize> {
    fx.kind
        .params()
        .iter()
        .enumerate()
        .filter(|(_, info)| !info.name.is_empty())
        .map(|(k, _)| k)
        .collect()
}

/// One parameter as the shared face shows it.
fn param_text(fx: &crate::model::Insert, index: usize) -> String {
    let info = fx.kind.params()[index];
    let v = fx.params[index];
    if info.unit.is_empty() {
        format!("{v:.0}")
    } else if v.abs() >= 100.0 {
        format!("{v:.0} {}", info.unit)
    } else {
        format!("{v:.2} {}", info.unit)
    }
}

/// Which subtitle a stock unit's plate carries.
fn plate_subtitle(kind: prowave_engine::FxKind) -> &'static str {
    use prowave_engine::FxKind;
    match kind {
        FxKind::BusVca => "Bus compressor",
        FxKind::ClassicVca => "VCA compressor",
        FxKind::ConsoleEq => "Console equaliser",
        FxKind::PultEq => "Tube equaliser",
        FxKind::GraphicEq => "Graphic equaliser",
        FxKind::Reverb => "Convolution reverb",
        FxKind::Delay => "Tape delay",
        FxKind::MultiComp => "Multi-band compressor",
        FxKind::DeEsser => "De-esser",
        FxKind::Limiter => "Limiter",
        FxKind::Gate => "Noise gate",
        _ => "Audio effect",
    }
}

/// Draws the shared plate face from the insert's parameters: one knob per named parameter, in
/// the engine's order, with its value text and needle; spare places are inert.
fn refresh_plate(w: &PlateWindow, fx: &crate::model::Insert) {
    let indices = named_params(fx);
    let mut knobs: Vec<PlateKnob> = indices
        .iter()
        .map(|&k| {
            let info = fx.kind.params()[k];
            let norm = info.to_norm(fx.params[k]);
            PlateKnob {
                name: slint::SharedString::from(info.name),
                value: slint::SharedString::from(param_text(fx, k)),
                norm,
                needle: slint::SharedString::from(crate::slint_fx::needle(norm)),
                on: true,
            }
        })
        .collect();
    while knobs.len() % 6 != 0 {
        knobs.push(PlateKnob {
            name: "".into(),
            value: "".into(),
            norm: 0.0,
            needle: "".into(),
            on: false,
        });
    }
    w.set_name(fx.kind.name().into());
    w.set_subtitle(plate_subtitle(fx.kind).into());
    w.set_rows(knobs.len() as i32 / 6);
    w.set_knobs(ModelRc::new(VecModel::from(knobs)));
    w.set_bypass(fx.bypass);
}

/// Redraws one plate face after a callback changed the project.
fn repaint_plate(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ww: &slint::Weak<PlateWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_plate(&w, fx);
            }
        }
    }
}

/// The insert a strip index (`-1` = Stereo Out) and slot name; read-only twin of/// The insert a strip index (`-1` = Stereo Out) and slot name; read-only twin of
/// [`insert_mut`].
fn insert_ref(p: &Project, strip: i32, slot: usize) -> Option<&crate::model::Insert> {
    if strip < 0 {
        p.master_inserts.get(slot)
    } else {
        p.tracks.get(strip as usize)?.inserts.get(slot)
    }
}

/// Draws the face from the insert's parameters: curve, nodes, read-out and panel values.
fn refresh_eq(w: &ChannelEqWindow, fx: &crate::model::Insert, ui: &EqUi, sr: f32) {
    use crate::slint_fx;
    let vh = w.get_graph_vh().max(1.0);
    w.set_curve(slint_fx::curve_in(&fx.params, ui.range, sr, vh).into());
    let (x, y, on) = slint_fx::nodes(&fx.params, ui.range);
    w.set_node_x(ModelRc::new(VecModel::from(x)));
    w.set_node_y(ModelRc::new(VecModel::from(y)));
    w.set_node_on(ModelRc::new(VecModel::from(on)));
    w.set_node_label(ModelRc::new(VecModel::from(
        slint_fx::labels()
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    )));
    let (grid_x, grid_label) = slint_fx::grid();
    w.set_grid_x(ModelRc::new(VecModel::from(grid_x)));
    w.set_grid_label(ModelRc::new(VecModel::from(
        grid_label
            .into_iter()
            .map(slint::SharedString::from)
            .collect::<Vec<_>>(),
    )));
    let band = ui.selected.min(crate::slint_fx::BANDS - 1);
    let base = prowave_engine::eq::index(band, prowave_engine::eq::field::FREQ);
    let gain_base = prowave_engine::eq::index(band, prowave_engine::eq::field::GAIN);
    let q_base = prowave_engine::eq::index(band, prowave_engine::eq::field::Q);
    w.set_band_info(slint_fx::band_info(&fx.params, band).into());
    w.set_freq_text(slint_fx::freq_text(fx.params[base]).into());
    w.set_gain_text(slint_fx::gain_text(fx.params[gain_base]).into());
    w.set_q_text(slint_fx::q_text(fx.params[q_base]).into());
    w.set_freq_norm(slint_fx::field_norm(prowave_engine::eq::field::FREQ, fx.params[base]));
    w.set_gain_norm(slint_fx::field_norm(prowave_engine::eq::field::GAIN, fx.params[gain_base]));
    w.set_q_norm(slint_fx::field_norm(prowave_engine::eq::field::Q, fx.params[q_base]));
    w.set_selected(band as i32);
    w.set_range(ui.range as i32);
    w.set_bypass(fx.bypass);
    // Round-3 band panel, dynamics and bottom bar.
    use prowave_engine::eq::{field, index};
    let info = fx.kind.params();
    let at = |f: usize| index(band, f);
    let kind = fx.params[at(field::TYPE)];
    w.set_shape_text(slint_fx::shape_label(kind).into());
    w.set_slope_used(slint_fx::uses_slope(kind));
    w.set_slope_text(format!("{:.0} dB/oct", fx.params[at(field::SLOPE)]).into());
    w.set_band_on(fx.params[at(field::ON)] > 0.5);
    let dr = fx.params[at(field::DYN_RANGE)];
    w.set_dyn_active(dr.abs() > 0.01);
    w.set_dyn_range_norm(info[at(field::DYN_RANGE)].to_norm(dr));
    w.set_dyn_range_text(format!("{dr:+.1} dB").into());
    let thr = fx.params[at(field::DYN_THRESHOLD)];
    w.set_dyn_thr_norm(info[at(field::DYN_THRESHOLD)].to_norm(thr));
    w.set_dyn_thr_text(if prowave_engine::eq::is_auto_threshold(thr) { "Auto".into() } else { format!("{thr:.1} dB").into() });
    let att = fx.params[at(field::DYN_ATTACK)];
    w.set_dyn_att_norm(info[at(field::DYN_ATTACK)].to_norm(att));
    w.set_dyn_att_text(format!("{att:.0} ms").into());
    let rel = fx.params[at(field::DYN_RELEASE)];
    w.set_dyn_rel_norm(info[at(field::DYN_RELEASE)].to_norm(rel));
    w.set_dyn_rel_text(format!("{rel:.0} ms").into());
    let out = fx.params[prowave_engine::eq::OUTPUT];
    w.set_output_norm(info[prowave_engine::eq::OUTPUT].to_norm(out));
    w.set_output_text(format!("{out:+.1} dB").into());
    w.set_auto_gain(fx.params[prowave_engine::eq::AUTO_GAIN] > 0.5);
    w.set_linear_phase(fx.params[prowave_engine::eq::LINEAR_PHASE] > 0.5);
    w.set_used_text(slint_fx::used_text(&fx.params).into());
    w.set_band_curve(if slint_fx::band_active(&fx.params, band) {
        slint_fx::band_curve(&fx.params, band, ui.range, sr, vh).into()
    } else {
        "".into()
    });
}

/// Redraws one face after a callback changed the project (or the selection).
fn repaint_eq(
    st: &Rc<RefCell<State>>,
    strip: i32,
    slot: usize,
    ui: &Rc<RefCell<EqUi>>,
    ww: &slint::Weak<ChannelEqWindow>,
) {
    if let Some(w) = ww.upgrade() {
        if let Ok(s) = st.try_borrow() {
            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                refresh_eq(&w, fx, &ui.borrow(), s.sample_rate);
            }
        }
    }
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
/// The Kardeaa face an insert wears, as the number of its mini faceplate in the Black Mode
/// pack (`ui/slint/img/blackmode/mini_faceplates/NN_*_mini.png`, 1..=19), or 0 for an insert
/// with no Kardeaa face (it is drawn as a text plate).
///
/// A stock effect with no Kardeaa face wears its own Pro Wave mini (the pack's
/// `mini_stock/NN_*_mini.png`, NN = its place in `FxKind::ALL`): 100 + NN.
fn plug_face(fx: &crate::model::Insert) -> i32 {
    if fx.hosted != 0 || fx.plugin.is_some() {
        return 0;
    }
    if fx.face > 0 {
        return i32::from(fx.face);
    }
    if let Some(k) = crate::kardeaa::default_face(fx.kind).and_then(|f| f.parse::<i32>().ok()) {
        return k;
    }
    prowave_engine::FxKind::ALL
        .iter()
        .position(|k| *k == fx.kind)
        .map_or(0, |n| 100 + n as i32)
}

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
    // A plain launch opens an empty project, not the demo (Traven, 2026-12-13: "it just needs
    // to load as an open, regular, empty project"). `PROWAVE_DEMO=1` still opens the demo, for
    // the layout pictures.
    let Some(path) = path else {
        if std::env::var_os("PROWAVE_DEMO").is_some() {
            return (Project::demo(), "Demo project".into(), String::new());
        }
        return (Project::empty(), "Untitled".into(), String::new());
    };
    let name = path
        .file_stem()
        .map_or_else(|| "Project".into(), |s| s.to_string_lossy().to_string());
    if crate::file_commands::is_logic_project(&path) {
        let mut p = Project::empty();
        return match crate::logic_project::import(&mut p, &path, ctx) {
            Ok(done) => {
                crate::channel_format::derive_missing_formats(&mut p);
                {
                    // The Slint report leads with what came across (green), then the sections.
                    let mut sections = vec![(crate::i18n::tr("Came across").to_string(), done.came_across())];
                    sections.extend(done.sections());
                    LAST_REPORT.with(|r| *r.borrow_mut() = Some((done.headline(), sections)));
                }
                // A benchmark run has no report window: log the same lines so an import
                // problem is visible in claude-logs instead of only in the UI.
                let mut lines: Vec<String> = Vec::new();
                lines.extend(done.came_across().iter().cloned());
                for (_, group) in done.sections() {
                    lines.extend(group);
                }
                tracing::info!("import report: {}", lines.join(" | "));
                (p, name, format!("imported {}", done.headline()))
            }
            Err(e) => (Project::empty(), "Untitled".into(), format!("cannot open {}: {e}", path.display())),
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
        Err(e) => (Project::empty(), "Untitled".into(), format!("cannot open {}: {e}", path.display())),
    }
}

/// 0 imported, 1 partial, 2 failed — from the section title the importer gives (it orders them
/// "did not come across", "came across differently", "came across whole"). Team F: give the
/// importer a status per line instead of guessing from words.
thread_local! {
    /// A report row's "Show track" asks the main window to select a track by name; the UI
    /// timer picks it up (the report window has no handle on the project).
    static REPORT_SHOW_TRACK: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// One report line split the way the R3 report shows it: a title, the track it is on (when the
/// line starts with one), the reason, and the action its button offers.
fn report_row(section: &str, line: &str, level: i32, id: i32) -> (ReportLine, Option<String>) {
    // "Track: what happened (why)" or "Track → result" or a plain sentence.
    let (track, rest) = match line.split_once(": ") {
        Some((t, r)) if !t.contains('→') && t.len() <= 80 => (t.trim().to_string(), r.trim().to_string()),
        _ => (String::new(), line.trim().to_string()),
    };
    let (title, track, reason) = if rest.contains('\u{2192}') && track.is_empty() {
        // "Name → Quick Sampler (file.wav)": the track is the part before the arrow.
        let (name, result) = rest.split_once('\u{2192}').unwrap_or((&rest, ""));
        (result.trim().to_string(), name.trim().to_string(), String::new())
    } else if let Some((head, tail)) = rest.split_once(" (") {
        (head.trim().to_string(), track, tail.trim_end_matches(')').trim().to_string())
    } else if let Some((head, tail)) = rest.split_once(", ") {
        (head.trim().to_string(), track, tail.trim().to_string())
    } else {
        (rest, track, String::new())
    };
    let title = if title.is_empty() { section.to_string() } else { title };
    let lower = line.to_lowercase();
    let action = if level == 0 || track.is_empty() {
        ""
    } else if lower.contains("not installed") {
        "Replace with…"
    } else {
        "Show track"
    };
    let target = (!action.is_empty()).then(|| track.clone());
    (
        ReportLine {
            title: title.into(),
            track: track.into(),
            reason: reason.into(),
            level,
            action: action.into(),
            id,
        },
        target,
    )
}

fn open_import_report(name: &str, keep: &mut Vec<ImportReportWindow>, look: i32) {
    let Some((headline, sections)) = LAST_REPORT.with(|r| r.borrow().clone()) else { return };
    let Ok(w) = ImportReportWindow::new() else { return };
    apply_look_report(&w, look);
    let (mut counts, mut rows) = ([0i32; 3], Vec::new());
    let mut targets: Vec<Option<String>> = Vec::new();
    let mut text = format!("{name}\n{headline}");
    for (title, lines) in sections {
        // Each line coloured by its own outcome, the failures first, then the partial ones,
        // then what came across; the section's square takes its worst line's colour.
        let mut marked: Vec<(i32, String)> =
            lines.into_iter().map(|l| (crate::import_report::line_level(&title, &l), l)).collect();
        marked.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
        let level = marked.first().map_or(0, |(level, _)| *level);
        let mut sec = [0i32; 3];
        text.push_str(&format!("\n\n{title}"));
        let mut lines = Vec::new();
        for (l, line) in &marked {
            counts[*l as usize] += 1;
            sec[*l as usize] += 1;
            text.push_str(&format!("\n  [{}] {line}", ["ok", "partial", "failed"][*l as usize]));
            let (row, target) = report_row(&title, line, *l, targets.len() as i32);
            targets.push(target);
            lines.push(row);
        }
        rows.push(ReportSection {
            title: title.into(),
            level,
            lines: ModelRc::new(VecModel::from(lines)),
            ok: sec[0],
            part: sec[1],
            fail: sec[2],
        });
    }
    // The sections with something that did not come across lead.
    rows.sort_by_key(|r| std::cmp::Reverse(r.level));
    w.set_project(name.into());
    w.set_headline(headline.into());
    w.set_ok_count(counts[0]);
    w.set_part_count(counts[1]);
    w.set_fail_count(counts[2]);
    w.set_sections(ModelRc::new(VecModel::from(rows)));
    // Problems first when there are any (Review problems is the button for the rest).
    w.set_filter(if counts[1] + counts[2] > 0 { 1 } else { 0 });
    w.set_only_when_needed(crate::view_prefs::report_only_when_needed());
    w.on_act(move |id| {
        if let Some(Some(track)) = targets.get(id as usize) {
            REPORT_SHOW_TRACK.with(|r| *r.borrow_mut() = Some(track.clone()));
        }
    });
    let ww = w.as_weak();
    w.on_copy_text(move || {
        // macOS's own clipboard tool: no clipboard crate is linked here.
        if let Ok(mut child) = std::process::Command::new("/usr/bin/pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(stdin) = child.stdin.as_mut() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
        let _ = ww;
    });
    let ww = w.as_weak();
    w.on_close_report(move || {
        if let Some(w) = ww.upgrade() {
            let _ = w.hide();
        }
    });
    w.on_set_only_when_needed(|on| crate::view_prefs::set_report_only_when_needed(on));
    // A clean import opens no window when the user asked for that.
    if counts[1] + counts[2] == 0 && crate::view_prefs::report_only_when_needed() {
        return;
    }
    let _ = w.show();
    keep.push(w);
}

/// Logic projects arrive with their audio regions' peak overviews empty (the drag-and-drop
/// importer fills them, the Logic reader does not); start the same background computation for
/// every region that has a file, so the arrangement can draw a waveform.
fn fill_missing_peaks(p: &Project) {
    for t in &p.tracks {
        for r in &t.regions {
            let Some(audio) = r.audio.as_ref() else {
                continue;
            };
            if audio.peaks.get().is_some() {
                continue;
            }
            let peaks = audio.peaks.clone();
            let file = audio.file.clone();
            std::thread::spawn(move || {
                if let Ok(v) = file.peaks(crate::import::PEAK_BINS) {
                    let _ = peaks.set(v);
                }
            });
        }
    }
}

/// An audio region's waveform as amplitudes (0..1) across its played part, from the file's
/// peak overview. Empty until the background overview thread has filled it; the arrangement
/// draws one bar per amplitude, mirrored around the region's middle.
fn region_wave(r: &crate::model::Region) -> Vec<f32> {
    let Some(audio) = r.audio.as_ref() else {
        return Vec::new();
    };
    let Some(peaks) = audio.peaks.get() else {
        return Vec::new();
    };
    let part = r.audio_peaks_part(peaks);
    if part.is_empty() {
        return Vec::new();
    }
    let n = 120.min(part.len());
    (0..n)
        .map(|k| {
            let i = (k * part.len() / n).min(part.len() - 1);
            let (lo, hi) = part[i];
            lo.abs().max(hi.abs()).clamp(0.0, 1.0)
        })
        .collect()
}

/// A SMPTE start as hh:mm:ss:ff.
fn smpte_start_label(start: [u8; 4]) -> String {
    format!("{:02}:{:02}:{:02}:{:02}", start[0], start[1], start[2], start[3])
}

/// Settings > General: the open project's facts.
fn fill_general(settings: &SettingsWindow, s: &State) {
    let p = &s.project;
    let path = s
        .path
        .as_ref()
        .map_or_else(|| "not saved yet".to_string(), |p| p.display().to_string());
    settings.set_info_project(p.name.clone().into());
    settings.set_info_path(path.into());
    settings.set_info_tempo(format!("{:.2}", p.tempo).into());
    settings.set_info_sig(format!("{}/{}", p.sig.0, p.sig.1).into());
    settings.set_info_tracks(format!("{}", p.tracks.len()).into());
    settings.set_info_rate(format!("{} Hz", s.sample_rate).into());
    let ports = crate::mtc_in::ports();
    settings.set_midi_port_count(ports.len() as i32);
    settings.set_metronome(p.metronome);
    settings.set_click_level(format!("{:.1} dB", p.click_volume_db).into());
    settings.set_tuning(format!("{:.1} Hz", p.tuning_hz).into());
    settings.set_count_in(p.count_in);
    settings.set_count_in_bars(p.count_in_bars as i32);
    settings.set_sync_rate(crate::sync_menu::rate_label(p.smpte_rate).into());
    settings.set_sync_start(smpte_start_label(p.smpte_start).into());
    settings.set_clock_in(
        p.midi_clock_in
            .clone()
            .unwrap_or_else(|| "Off".to_string())
            .into(),
    );
    settings.set_clock_out(
        p.midi_clock_out
            .clone()
            .unwrap_or_else(|| "Off".to_string())
            .into(),
    );
    settings.set_midi_choice(
        p.midi_in_port
            .clone()
            .unwrap_or_else(|| "Automatic".to_string())
            .into(),
    );
}

/// A note name for a pitch number (middle C is C4).
fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[(pitch % 12) as usize], pitch as i32 / 12 - 1)
}

/// The pitches a region uses, highest first (its step-sequencer lanes).
fn step_pitches(p: &Project, sel_track: i32, sel_region: i32) -> Vec<u8> {
    let mut pitches: Vec<u8> = p
        .tracks
        .get(sel_track.max(0) as usize)
        .and_then(|t| t.regions.get(sel_region.max(0) as usize))
        .map(|r| r.notes.iter().map(|n| n.pitch).collect())
        .unwrap_or_default();
    pitches.sort_unstable();
    pitches.dedup();
    pitches.reverse();
    pitches.truncate(16);
    pitches
}

/// The step sequencer's lanes: one row per pitch the region uses, a column per sixteenth,
/// lit where a note starts near that step.
fn step_rows(p: &Project, sel_track: i32, sel_region: i32) -> (Vec<StepRow>, i32, String) {
    let pitches = step_pitches(p, sel_track, sel_region);
    let region = p
        .tracks
        .get(sel_track.max(0) as usize)
        .and_then(|t| t.regions.get(sel_region.max(0) as usize));
    let (beats, name) = region.map_or((4.0, "-".to_string()), |r| {
        (
            (r.len_bars * p.sig.0.max(1) as f32).max(1.0),
            r.name.clone(),
        )
    });
    let steps = ((beats * 4.0).ceil() as i32).clamp(16, 64);
    // A Drum Machine track names its lanes by the kit's pads (keys 36..=51), the way Logic's
    // step editor does; anything else keeps the note name.
    let kit = p.tracks.get(sel_track.max(0) as usize).and_then(|t| t.drums.clone());
    let pad_name = |pitch: u8| {
        kit.as_ref()
            .and_then(|kit| {
                (pitch as usize)
                    .checked_sub(36)
                    .filter(|i| *i < prowave_engine::drum_machine::PADS)
                    .map(|i| kit.pads[i].settings.kind.name())
            })
            .map_or_else(|| note_name(pitch), str::to_string)
    };
    let rows = pitches
        .iter()
        .map(|&pitch| {
            let on = (0..steps)
                .map(|c| {
                    let at = c as f32 * 0.25;
                    region.is_some_and(|r| {
                        r.notes
                            .iter()
                            .any(|n| n.pitch == pitch && (n.start - at).abs() < 0.125)
                    })
                })
                .collect::<Vec<bool>>();
            StepRow {
                name: slint::SharedString::from(pad_name(pitch)),
                on: ModelRc::new(VecModel::from(on)),
            }
        })
        .collect();
    (rows, steps, name)
}

/// A beat inside the selected region (the region's start plus `offset` beats).
fn selected_region_beat(p: &Project, sel_track: i32, sel_region: i32, offset: f32) -> Option<f64> {
    let region = p
        .tracks
        .get(sel_track.max(0) as usize)?
        .regions
        .get(sel_region.max(0) as usize)?;
    let beats = p.sig.0.max(1) as f64;
    Some((region.start_bar as f64 - 1.0) * beats + offset.max(0.0) as f64)
}

/// The piano roll's content for the selected region: its notes, how many beats it spans, and
/// the pitch range to draw (the notes' range with a little air; middle C's octave when empty).
fn piano_model(
    p: &Project,
    sel_track: i32,
    sel_region: i32,
    note_sel: i32,
) -> (Vec<PianoNote>, f32, i32, i32, String) {
    let region = (sel_track >= 0)
        .then(|| p.tracks.get(sel_track as usize))
        .flatten()
        .and_then(|t| (sel_region >= 0).then(|| t.regions.get(sel_region as usize)).flatten());
    let Some(region) = region else {
        return (Vec::new(), 8.0, 48, 72, "-".to_string());
    };
    let beats = (region.len_bars * p.sig.0.max(1) as f32).max(1.0);
    let notes: Vec<PianoNote> = region
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| PianoNote {
            start: n.start.max(0.0),
            len: n.len.max(0.05),
            pitch: n.pitch as i32,
            vel: n.vel as i32,
            sel: i as i32 == note_sel,
        })
        .collect();
    let (mut low, mut high) = (48, 72);
    if let (Some(min), Some(max)) = (
        notes.iter().map(|n| n.pitch).min(),
        notes.iter().map(|n| n.pitch).max(),
    ) {
        low = (min - 2).clamp(0, 127);
        high = (max + 2).clamp(low + 4, 127);
    }
    (notes, beats, low, high, region.name.clone())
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
                        wave: ModelRc::new(VecModel::from(region_wave(r))),
                        fade_in: r.params.fade_in,
                        fade_out: r.params.fade_out,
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
                face: plug_face(fx),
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
    width: Vec<f32>,
    gr: Vec<f32>,
    master: (f32, f32),
    /// The Stereo Out effects' gain reduction in dB (its strip's GR meter and the faces on it).
    master_gr: f32,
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
    menu_slot: i32,
    out_name: String,
    sends: Vec<SendView>,
    group_name: String,
    auto_mode: i32,
    auto_text: String,
) -> StripData {
    let frac = |x: f32| crate::mixer::db_to_frac(lin_to_db(x).max(-60.0));
    let n = plugs.len();
    let total = peak.0 + peak.1;
    let pan_i = (pan * 64.0).round() as i32;
    StripData {
        index,
        menu_slot,
        comp_name: Default::default(),
        eq_path: Default::default(),
        input_name: Default::default(),
        input_kind: 0,
        width: 0.0,
        kind_text: Default::default(),
        auto_listen: false,
        full_name: name.into(),
        can_freeze: false,
        frozen: false,
        stereo: !mono,
        out_name: out_name.into(),
        sends: ModelRc::new(VecModel::from(sends)),
        group_name: group_name.into(),
        auto_mode,
        auto_text: auto_text.into(),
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

/// The one-letter automation mode the strip's pill shows.
fn auto_short(mode: crate::model::AutoMode) -> &'static str {
    use crate::model::AutoMode;
    match mode {
        AutoMode::Off => "—",
        AutoMode::Read => "R",
        AutoMode::Touch => "T",
        AutoMode::Latch => "L",
        AutoMode::Write => "W",
    }
}

/// A strip's output and sends, as the mixer shows them: "Stereo Out" or "Bus n", and one row
/// per filled send slot with its level (0..=1) and its dB read-out.
fn track_sends(t: &crate::model::Track) -> (String, Vec<SendView>) {
    let name = |bus: u16| {
        if bus == 0 {
            "Stereo Out".to_string()
        } else {
            format!("Bus {bus}")
        }
    };
    let sends = t
        .sends
        .iter()
        .filter_map(|send| {
            send.bus.map(|bus| {
                let db = if send.level <= 1e-4 {
                    f32::NEG_INFINITY
                } else {
                    20.0 * send.level.log10()
                };
                SendView {
                    name: slint::SharedString::from(name(bus)),
                    level: send.level.clamp(0.0, 1.0),
                    pre: send.pre,
                    text: slint::SharedString::from(if db.is_finite() {
                        format!("{db:.1}")
                    } else {
                        "-inf".to_string()
                    }),
                }
            })
        })
        .collect();
    (name(t.output), sends)
}

/// Which insert slot has its menu open on `strip` (-1: none).
fn menu_for(s: &State, strip: i32) -> i32 {
    match s.insert_menu {
        Some((open_strip, slot)) if open_strip == strip => slot as i32,
        _ => -1,
    }
}

/// Keep `old`'s model when `new` has as many rows, writing only the rows that changed into it:
/// a new model for a `for` makes Slint rebuild every plate and knob in it, which cut a send
/// knob's drag off after its first step (Traven: send knobs only moved with the wheel).
fn reuse_rows<T: Clone + PartialEq + 'static>(old: &ModelRc<T>, new: &mut ModelRc<T>) {
    if old.row_count() != new.row_count() {
        return;
    }
    for i in 0..new.row_count() {
        if let Some(r) = new.row_data(i) {
            if old.row_data(i).as_ref() != Some(&r) {
                old.set_row_data(i, r);
            }
        }
    }
    *new = old.clone();
}

/// The row to write for a strip, or None when nothing on it changed. Its inserts and sends
/// keep their models (changed rows are written into them), so the strip's plates and knobs are
/// not rebuilt.
fn strip_update(old: Option<&StripData>, mut new: StripData) -> Option<StripData> {
    let Some(old) = old else { return Some(new) };
    reuse_rows(&old.plugs, &mut new.plugs);
    reuse_rows(&old.sends, &mut new.sends);
    (*old != new).then_some(new)
}

/// A strip index as a track index: the master (negative) matches no track.
fn ti(i: i32) -> usize {
    if i < 0 { usize::MAX } else { i as usize }
}

/// Every bus something plays into (an output or a send) gets an Aux strip that listens to it,
/// as Logic makes one: without it the bus is not in the mixer (Traven: "I don't see Bus 6").
/// Returns true when it added one.
fn ensure_aux_strips(p: &mut Project) -> bool {
    let mut used: Vec<u16> = Vec::new();
    for t in &p.tracks {
        if t.output > 0 { used.push(t.output); }
        for sd in &t.sends { if let Some(b) = sd.bus { used.push(b); } }
    }
    used.sort_unstable();
    used.dedup();
    let heard: Vec<u16> = (0..p.tracks.len()).map(|i| p.aux_bus_of(i)).filter(|b| *b > 0).collect();
    let sel = p.selected_track;
    let mut added = false;
    for b in used {
        if b as usize > prowave_engine::MAX_BUSES || heard.contains(&b) { continue; }
        let i = p.add_track(TrackKind::Aux);
        p.tracks[i].aux_bus = b;
        p.tracks[i].name = format!("Bus {b}");
        added = true;
    }
    if added { p.selected_track = sel; }
    added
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
        let listening = s.app.as_ref().is_some_and(|a| crate::mixer::auto_listening(&a.ui.mixer, i));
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
            // Team C: the stock effects' reduction plus what the hosted plug-ins report, as the
            // egui mixer adds them.
            lv.gr.get(i).copied().unwrap_or(0.0)
                + crate::mixer::hosted_reduction(p, i).unwrap_or(0.0).max(0.0),
            s.holds[i],
            menu_for(s, i as i32),
            track_sends(t).0,
            track_sends(t).1,
            t.group
                .and_then(|g| s.project.groups.get(g))
                .map_or("—".to_string(), |g| g.name.clone()),
            crate::model::AutoMode::ALL
                .iter()
                .position(|m| *m == t.auto.mode)
                .unwrap_or(1) as i32,
            auto_short(t.auto.mode).to_string(),
        ));
        if let Some(row) = rows.last_mut() {
            row.auto_listen = listening;
        }
        // The egui strip's EQ and Compressor slots: the EQ thumbnail is the strip's Channel
        // EQ curve; the Compressor slot names the compressor the strip has (any model).
        if let Some(row) = rows.last_mut() {
            row.eq_path = t
                .inserts
                .iter()
                .find(|fx| crate::slint_fx::is_channel_eq(fx))
                .map(|fx| crate::slint_fx::curve_in(&fx.params, 12.0, s.sample_rate, 250.0))
                .unwrap_or_default()
                .into();
            let (input_name, input_kind) = match t.kind {
                TrackKind::Instrument => (
                    match t.plugin_instrument {
                        Some(n) => crate::hosted_plugins::name(n).to_string(),
                        None => t.instrument.unwrap_or("").to_string(),
                    },
                    1,
                ),
                TrackKind::Drummer => (t.instrument.unwrap_or("").to_string(), 1),
                TrackKind::Audio => (crate::audio_rec::input_label(t.input), 2),
                _ => (String::new(), 0),
            };
            row.input_name = input_name.into();
            // What the strip is, on its name plate; an Aux (bus return) strip gets the bus colour
            // so buses read at a glance.
            row.kind_text = match t.kind {
                TrackKind::Aux => format!("BUS {}", p.aux_bus_of(i)),
                TrackKind::Instrument => "INST".to_string(),
                TrackKind::Drummer => "DRUM".to_string(),
                TrackKind::Audio => "AUDIO".to_string(),
                _ => String::new(),
            }
            .into();
            if t.kind == TrackKind::Aux {
                row.colour = Color::from_rgb_u8(0x2e, 0xc4, 0xb6);
            }
            row.width = lv.width.get(i).copied().unwrap_or(0.0);
            row.input_kind = input_kind;
            row.can_freeze = matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer);
            row.frozen = crate::freeze::strip_state(p, i).frozen;
            row.comp_name = t
                .inserts
                .iter()
                .find(|fx| crate::model::is_compressor(fx.kind))
                .map(|fx| fx.name().to_string())
                .unwrap_or_default()
                .into();
        }
    }
    let m = p.tracks.len();
    s.holds[m] = s.holds[m].max(lv.master.0.max(lv.master.1));
    rows.push(strip_row(
        -1,
        "Stereo Out",
        Color::from_rgb_u8(0x8f, 0x7b, 0xff),
        p.master_format() == crate::channel_format::ChannelFormat::Mono,
        true,
        plugs_of(&p.master_inserts, hosted_name),
        lin_to_db(p.master_vol).max(-60.0),
        0.0,
        false,
        false,
        lv.master,
        (0.0, 0.0),
        // The Stereo Out's reduction was never passed on: its GR meter, and every face on
        // its inserts, sat at 0 (Traven, 2026-12-12: the KA-76 needle on Stereo Out).
        lv.master_gr,
        s.holds[m],
        menu_for(s, -1),
        "Stereo Out".to_string(),
        Vec::new(),
        "—".to_string(),
        0,
        "—".to_string(),
    ));
    // The Stereo Out's scope: the whole mix's image, from every sounding track's measured pan
    // and width (the engine measures width per track, not on the master yet - see the QC
    // checklist's wiring list): from the leftmost to the rightmost edge of the louder tracks.
    let loud = rows.iter().filter(|r| !r.master).map(|r| r.energy).fold(0.0f32, f32::max);
    if loud > 0.01 {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for r in rows.iter().filter(|r| !r.master && r.energy > loud * 0.35) {
            let w = r.width.clamp(0.0, 1.6);
            let half = (w / (2.0 - w).max(0.05)).sqrt().atan().to_degrees() * 1.25;
            let dir = (r.pan * 80.0).clamp(-80.0, 80.0);
            lo = lo.min(dir - half);
            hi = hi.max(dir + half);
        }
        if let Some(master) = rows.iter_mut().find(|r| r.master) {
            if lo <= hi {
                let half = ((hi - lo) / 2.0).min(88.0);
                let t = (half / 1.25).to_radians().tan();
                master.width = (2.0 * t * t / (1.0 + t * t)).clamp(0.0, 1.6);
                master.pan = ((hi + lo) / 2.0 / 80.0).clamp(-1.0, 1.0);
            }
        }
    }
    rows
}

/// The Slint look ids follow `palette.rs`'s `PaletteId::ALL` order: Horizon, Dark, Light,
/// Black, Pro Wave Classic. The egui window and the Slint one share the same choice (and the
/// same `appearance.txt` line), so switching here switches the whole app.
fn look_id(look: i32) -> crate::palette::PaletteId {
    crate::palette::PaletteId::ALL[(look.max(0) as usize).min(LOOK_COUNT - 1)]
}

/// The index of `id` in the look list.
fn look_index(id: crate::palette::PaletteId) -> i32 {
    crate::palette::PaletteId::ALL
        .iter()
        .position(|p| *p == id)
        .unwrap_or(0) as i32
}

/// The number of looks the Slint window offers (all of `palette.rs`).
const LOOK_COUNT: usize = 5;

fn look_colour(c: egui::Color32) -> Color {
    Color::from_argb_u8(c.a(), c.r(), c.g(), c.b())
}

fn look_names() -> ModelRc<slint::SharedString> {
    ModelRc::new(VecModel::from(
        crate::palette::PaletteId::ALL
            .iter()
            .map(|p| slint::SharedString::from(p.name()))
            .collect::<Vec<_>>(),
    ))
}

/// Ink for a look card: light text on a dark ground, dark text on a light one.
fn look_ink() -> ModelRc<Color> {
    let mut out = Vec::new();
    for id in crate::palette::PaletteId::ALL {
        let a = crate::palette::palette_for(id).app;
        let lum = (0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32) / 255.0;
        out.push(if lum > 0.55 {
            Color::from_rgb_u8(0x0b, 0x10, 0x18)
        } else {
            Color::from_rgb_u8(0xee, 0xf2, 0xf8)
        });
    }
    ModelRc::new(VecModel::from(out))
}

fn look_swatches() -> (ModelRc<Color>, ModelRc<Color>, ModelRc<Color>) {
    let mut ground = Vec::new();
    let mut panel = Vec::new();
    let mut accent = Vec::new();
    for id in crate::palette::PaletteId::ALL {
        let p = crate::palette::palette_for(id);
        ground.push(look_colour(p.app));
        panel.push(look_colour(p.panel));
        accent.push(look_colour(p.accent));
    }
    (
        ModelRc::new(VecModel::from(ground)),
        ModelRc::new(VecModel::from(panel)),
        ModelRc::new(VecModel::from(accent)),
    )
}

macro_rules! apply_look_to {
    ($ui:expr, $look:expr) => {{
    let look: i32 = $look;
    let id = look_id(look);
    let p = crate::palette::palette_for(id);
    let th = $ui.global::<Theme>();
    th.set_ground(look_colour(p.app));
    th.set_panel(look_colour(p.panel));
    th.set_panel2(look_colour(p.bar));
    th.set_raised(look_colour(p.raise_));
    th.set_control(look_colour(p.ctrl));
    th.set_control_hi(look_colour(p.ctrl_hi));
    th.set_line(look_colour(p.hair));
    th.set_line_strong(look_colour(p.hair2));
    th.set_text(look_colour(p.text));
    th.set_muted(look_colour(p.label));
    th.set_faint(look_colour(p.dim));
    th.set_accent(look_colour(p.accent));
    // Ink on an accent fill: dark on a light accent (Horizon), white on a dark one (Light's
    // deeper blue and the rest).
    let a = p.accent;
    let lum = (0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32) / 255.0;
    th.set_accent_ink(if lum > 0.55 {
        Color::from_rgb_u8(0x06, 0x10, 0x1f)
    } else {
        Color::from_rgb_u8(0xff, 0xff, 0xff)
    });
    // Horizon floats (14 px), Classic is square (4 px), the older palettes sit between.
    let (radius, gutter) = match id {
        crate::palette::PaletteId::Horizon => (14.0, 10.0),
        crate::palette::PaletteId::Classic => (4.0, 4.0),
        // Black Mode: flat panels with small corners, close together (the pack's boards).
        crate::palette::PaletteId::Black => (6.0, 6.0),
        _ => (12.0, 10.0),
    };
    th.set_radius(radius);
    th.set_gutter(gutter);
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
fn apply_look_eq(w: &ChannelEqWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_tube(w: &TubeEqWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_console(w: &ConsoleEqWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_opto(w: &Opto2aWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_fet(w: &Fet76Window, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_comp(w: &CompressorWindow, look: i32) {
    apply_look_to!(w, look)
}
/// Draws the groups editor from the project's mix groups.
fn fill_groups(w: &GroupsWindow, p: &Project) {
    let rows: Vec<GroupRow> = p
        .groups
        .iter()
        .map(|g| GroupRow {
            name: slint::SharedString::from(g.name.clone()),
            volume: g.volume,
            pan: g.pan,
            mute: g.mute,
            solo: g.solo,
        })
        .collect();
    w.set_groups(ModelRc::new(VecModel::from(rows)));
}

fn apply_look_groups(w: &GroupsWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_picker(w: &InsertPickerWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_plate(w: &PlateWindow, look: i32) {
    apply_look_to!(w, look)
}
fn apply_look_route(w: &RoutePickerWindow, look: i32) {
    apply_look_to!(w, look)
}

/// Every open face gets the new look too (each Slint window has its own Theme copy).
fn apply_look_faces(s: &State, look: i32) {
    for e in &s.eq_windows {
        apply_look_eq(&e.window, look);
    }
    for t in &s.tube_windows {
        apply_look_tube(&t.window, look);
    }
    for c in &s.console_windows {
        apply_look_console(&c.window, look);
    }
    for o in &s.opto_windows {
        apply_look_opto(&o.window, look);
    }
    for f in &s.fet_windows {
        apply_look_fet(&f.window, look);
    }
    for c in &s.comp_windows {
        apply_look_comp(&c.window, look);
    }
    for p in &s.plate_windows {
        apply_look_plate(&p.window, look);
    }
    if let Some(p) = &s.picker {
        apply_look_picker(p, look);
    }
    if let Some(r) = &s.route_picker {
        apply_look_route(r, look);
    }
    if let Some(g) = &s.groups_window {
        apply_look_groups(g, look);
    }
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

/// The bars the arrangement draws: the last region plus a few, at least the demo's twenty.
fn bars_for(p: &Project) -> i32 {
    let last = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| r.start_bar + r.len_bars)
        .fold(0.0f32, f32::max);
    ((last.ceil() as i32) + 4).max(20)
}

/// Puts the recent projects in the menu, newest first.
fn fill_recent(ui: &MainWindow, s: &State) {
    let names: Vec<slint::SharedString> = s
        .recent
        .paths()
        .iter()
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()))
        .map(slint::SharedString::from)
        .collect();
    ui.set_recent_names(ModelRc::new(VecModel::from(names)));
}

/// Opens a project by path in this window: loads it, resets the editor state and the engine,
/// and fills the window. The same state `run` starts from.
/// Opens a project behind the loading panel: the panel paints first ("Opening …"), then the
/// file is read on the next turn of the event loop; the plug-ins' progress follows in the
/// panel until every one has started (the UI timer, `loading_until`). Before this the window
/// froze on the spinning wheel with no word of what it was doing.
fn begin_open(st: &Rc<RefCell<State>>, ui: &MainWindow, path: PathBuf) {
    let name = path
        .file_stem()
        .map_or_else(|| "project".into(), |s| s.to_string_lossy().to_string());
    ui.set_loading_title(format!("Opening \u{201c}{name}\u{201d}").into());
    ui.set_loading_detail("Reading the project…".into());
    ui.set_loading_frac(-1.0);
    ui.set_loading_on(true);
    let st = st.clone();
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
        if let Some(ui) = weak.upgrade() {
            open_project_file(&st, &ui, path);
            if let Ok(mut s) = st.try_borrow_mut() {
                s.loading_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(90));
            }
        }
    });
}

fn open_project_file(st: &Rc<RefCell<State>>, ui: &MainWindow, path: PathBuf) {
    let ctx = {
        let s = st.borrow();
        s.ctx.clone()
    };
    let (project, name, status) = load(Some(path.clone()), &ctx);
    let mut s = st.borrow_mut();
    s.opened_name = Some(name.clone());
    // Close the faces of the old project.
    for (_, _, w) in s.fx_windows.drain(..) {
        let _ = w.hide();
    }
    for e in s.eq_windows.drain(..) {
        let _ = e.window.hide();
    }
    for c in s.comp_windows.drain(..) {
        let _ = c.window.hide();
    }
    for f in s.fet_windows.drain(..) {
        let _ = f.window.hide();
    }
    for o in s.opto_windows.drain(..) {
        let _ = o.window.hide();
    }
    for c in s.console_windows.drain(..) {
        let _ = c.window.hide();
    }
    for t in s.tube_windows.drain(..) {
        let _ = t.window.hide();
    }
    for p in s.plate_windows.drain(..) {
        let _ = p.window.hide();
    }
    s.project = project;
    s.project.playing = false;
    s.name = name.clone();
    s.path = Some(path.clone());
    s.history = crate::undo::History::new(&s.project);
    s.sel_track = -1;
    s.sel_region = -1;
    s.note_sel = -1;
    s.holds.iter_mut().for_each(|h| *h = 0.0);
    s.tracks_dirty = true;
    s.recent.add(&path);
    // A new project starts its own engine song.
    let prefs = s.audio_prefs.clone();
    match crate::open_output(&prefs) {
        Ok((engine, _)) => {
            s.sync = Some(EngineSync::new(engine, &s.project));
            s.sample_rate = s
                .sync
                .as_mut()
                .map_or(48_000.0, |sync| sync.audio_info().sample_rate as f32);
            s.audio_error = None;
        }
        Err(e) => {
            s.sync = None;
            s.audio_error = Some(e.to_string());
        }
    }
    ui.set_project_name(name.into());
    ui.set_status(status.into());
    ui.set_bars(bars_for(&s.project));
    ui.set_beats_per_bar(s.project.sig.0.max(1) as i32);
    fill_recent(ui, &s);
    if let Some(settings) = &s.settings {
        fill_general(settings, &s);
    }
}

/// Save the project to its file, or ask where (Save As, or a project that has no file yet).
/// Returns the status line to show, or `None` when the dialog was cancelled.
fn save_project(s: &mut State, save_as: bool) -> Option<String> {
    let path = if save_as || s.path.is_none() {
        let name = format!("{}.{}", s.project.name, prowave_project::EXTENSION);
        match rfd::FileDialog::new()
            .add_filter("Pro Wave Project", &[prowave_project::EXTENSION])
            .set_file_name(name)
            .save_file()
        {
            Some(path) => path,
            None => return None,
        }
    } else {
        s.path.clone()?
    };
    match crate::project_io::save_project(&s.project, &path) {
        Ok(saved) => {
            if let Some(stem) = saved.file_stem().and_then(|stem| stem.to_str()) {
                s.project.name = stem.to_string();
            }
            s.path = Some(saved.clone());
            s.recent.add(&saved);
            Some(format!("saved {}", saved.display()))
        }
        Err(e) => Some(format!("cannot save {}: {e}", path.display())),
    }
}

/// One row of the insert picker: a stock effect, or a hosted plug-in from the scan's catalogue.
#[derive(Clone)]
enum PickerItem {
    Stock(prowave_engine::FxKind),
    Hosted(crate::hosted_plugins::PluginInfo),
}

/// What the route picker is choosing for a strip.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RouteKind {
    Output,
    Send,
}

/// How many buses the project can route to: the highest one in use, at least four.
fn bus_ceiling(p: &Project) -> u16 {
    let mut top = 4u16;
    for t in &p.tracks {
        top = top.max(t.output).max(t.aux_bus);
        for send in &t.sends {
            if let Some(bus) = send.bus {
                top = top.max(bus);
            }
        }
    }
    top.min(16)
}

/// The destinations on offer: the output list has Stereo Out first; the send list leaves out
/// the buses the strip already sends to.
fn route_items(p: &Project, strip: i32, kind: RouteKind) -> Vec<String> {
    let top = bus_ceiling(p);
    match kind {
        RouteKind::Output => {
            let mut items = vec!["Stereo Out".to_string()];
            items.extend((1..=top).map(|bus| format!("Bus {bus}")));
            items
        }
        RouteKind::Send => {
            let used: Vec<u16> = p
                .tracks
                .get(strip.max(0) as usize)
                .map(|t| t.sends.iter().filter_map(|s| s.bus).collect())
                .unwrap_or_default();
            (1..=top)
                .filter(|bus| !used.contains(bus))
                .map(|bus| format!("Bus {bus}"))
                .collect()
        }
    }
}

/// The stock effects the picker offers: the engine's own effects, not the hosted plug-in slot.
fn stock_kinds() -> Vec<prowave_engine::FxKind> {
    prowave_engine::FxKind::ALL
        .iter()
        .copied()
        .filter(|k| *k != prowave_engine::FxKind::Plugin)
        .collect()
}

/// An action from an insert's menu (Team C): 0 bypass, 1 disable, 2 remove, 3 move left,
/// 4 move right. The project's insert list is what the engine syncs each tick, so this is the
/// same change the egui mixer's menu makes.
fn apply_insert_action(p: &mut Project, strip: i32, slot: usize, action: i32) {
    let inserts = if strip < 0 {
        &mut p.master_inserts
    } else {
        match p.tracks.get_mut(strip as usize) {
            Some(t) => &mut t.inserts,
            None => return,
        }
    };
    match action {
        0 => {
            if let Some(fx) = inserts.get_mut(slot) {
                fx.bypass = !fx.bypass;
            }
        }
        1 => {
            if let Some(fx) = inserts.get_mut(slot) {
                fx.disabled = !fx.disabled;
            }
        }
        2 => {
            if slot < inserts.len() {
                inserts.remove(slot);
            }
        }
        3 => {
            if slot > 0 && slot < inserts.len() {
                inserts.swap(slot, slot - 1);
            }
        }
        4 => {
            if slot + 1 < inserts.len() {
                inserts.swap(slot, slot + 1);
            }
        }
        _ => {}
    }
}

/// What Settings > Audio shows: the device and buffer in use, the rate and latency from the
/// running engine, and the last error from a restart.
fn fill_audio_props(w: &SettingsWindow, s: &mut State) {
    let info = s.sync.as_mut().map(|sync| sync.audio_info());
    let device_name = s
        .audio_prefs
        .device
        .as_deref()
        .and_then(|id| s.devices.iter().find(|d| d.id == id))
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "System Default".to_string());
    let buffer = info
        .as_ref()
        .and_then(|i| i.buffer_frames)
        .or(s.audio_prefs.buffer)
        .map_or_else(|| "Default".to_string(), |n| n.to_string());
    let rate = info
        .as_ref()
        .map_or_else(|| "—".to_string(), |i| format!("{} Hz", i.sample_rate));
    let latency = info
        .as_ref()
        .and_then(|i| i.output_latency_us)
        .map_or_else(|| "—".to_string(), |us| format!("{:.1} ms", us as f64 / 1000.0));
    w.set_audio_device(device_name.into());
    w.set_audio_buffer(buffer.into());
    w.set_audio_rate(rate.into());
    w.set_audio_latency(latency.into());
    let threads = match s.audio_prefs.threads {
        Some(n) if n > 0 => format!("{n}"),
        _ => format!("Automatic ({})", prowave_engine::strip_threads()),
    };
    w.set_audio_threads(threads.into());
    w.set_audio_cores(core_summary().into());
    w.set_audio_error(s.audio_error.clone().unwrap_or_default().into());
}

/// The machine's cores as Settings > Audio describes them: on Apple silicon, the performance
/// and efficiency cores (`hw.perflevel0/1.physicalcpu`), otherwise the logical core count.
fn core_summary() -> String {
    let total = std::thread::available_parallelism().map_or(1, |n| n.get());
    #[cfg(target_os = "macos")]
    {
        let read = |key: &str| -> Option<usize> {
            let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", key]).output().ok()?;
            String::from_utf8(out.stdout).ok()?.trim().parse().ok()
        };
        if let (Some(p), Some(e)) = (read("hw.perflevel0.physicalcpu"), read("hw.perflevel1.physicalcpu")) {
            return format!("This Mac: {total} cores ({p} performance + {e} efficiency).");
        }
    }
    format!("This computer: {total} cores.")
}

/// Reopens the output on `prefs` (Settings > Audio), keeping the project. The old engine is
/// dropped after the new one opens, so a refused device leaves the current one playing.
fn restart_audio(s: &mut State, prefs: &crate::audio_prefs::AudioPrefs) {
    match crate::open_output(prefs) {
        Ok((engine, _)) => {
            s.project.playing = false;
            s.holds.iter_mut().for_each(|h| *h = 0.0);
            s.sync = Some(EngineSync::new(engine, &s.project));
            s.sample_rate = s
                .sync
                .as_mut()
                .map_or(48_000.0, |sync| sync.audio_info().sample_rate as f32);
            s.audio_prefs = prefs.clone();
            prefs.save();
            s.devices = prowave_engine::output_devices();
            s.buffers = prowave_engine::buffer_choices(prowave_engine::buffer_range(
                prefs.device.as_deref(),
            ));
            s.audio_error = None;
        }
        Err(e) => {
            s.audio_error = Some(format!(
                "Cannot use that audio output: {e}. The current output keeps playing."
            ));
        }
    }
}

/// Opens the output/send picker for `strip` on `kind` (Team C). The window is made once and
/// filled each time it opens; choosing applies the route, records an undo step and closes it.
fn open_route(
    st: &Rc<RefCell<State>>,
    weak: &slint::Weak<MainWindow>,
    strip: i32,
    kind: RouteKind,
) {
    let mut s = st.borrow_mut();
    let name = if strip < 0 {
        "Stereo Out".to_string()
    } else {
        s.project
            .tracks
            .get(strip as usize)
            .map_or(String::new(), |t| t.name.clone())
    };
    let items: Vec<slint::SharedString> = route_items(&s.project, strip, kind)
        .into_iter()
        .map(slint::SharedString::from)
        .collect();
    let heading = if kind == RouteKind::Output {
        "Output"
    } else {
        "Send to"
    };
    if s.route_picker.is_none() {
        let Ok(w) = RoutePickerWindow::new() else { return };
        apply_look_route(&w, s.look);
        let st2 = st.clone();
        let ww = w.as_weak();
        w.on_choose(move |index| {
            if let Ok(mut guard) = st2.try_borrow_mut() {
                let s = &mut *guard;
                let Some((strip, kind)) = s.route_target else {
                    return;
                };
                let list = route_items(&s.project, strip, kind);
                let Some(label) = list.get(index.max(0) as usize) else {
                    return;
                };
                let bus: u16 = if label == "Stereo Out" {
                    0
                } else {
                    label.trim_start_matches("Bus ").parse().unwrap_or(0)
                };
                if let Some(t) = s.project.tracks.get_mut(ti(strip)) {
                    match kind {
                        RouteKind::Output => t.output = bus,
                        RouteKind::Send => {
                            if bus > 0 && t.sends.len() < crate::model::MAX_SENDS {
                                t.sends.push(crate::model::SendSlot {
                                    bus: Some(bus),
                                    level: 0.5,
                                    pre: false,
                                });
                            }
                        }
                    }
                }
                s.history.record(&s.project);
                if let Some(w) = ww.upgrade() {
                    let _ = w.hide();
                }
                s.route_picker = None;
                s.route_target = None;
            }
        });
        s.route_picker = Some(w);
    }
    s.route_target = Some((strip, kind));
    if let Some(w) = &s.route_picker {
        w.set_heading(heading.into());
        w.set_strip_name(name.into());
        w.set_items(ModelRc::new(VecModel::from(items)));
        let _ = w.show();
    }
}

/// Saves one window's picture for the QA runs (Teams check a screen against the boards).
fn save_window_png(window: &slint::Window, out: &std::path::Path) {
    match window.take_snapshot() {
        Ok(buf) => {
            let pixels: Vec<u8> = buf
                .as_slice()
                .iter()
                .flat_map(|p| [p.r, p.g, p.b, p.a])
                .collect();
            if let Err(e) = image::save_buffer(
                out,
                &pixels,
                buf.width(),
                buf.height(),
                image::ColorType::Rgba8,
            ) {
                eprintln!("snapshot not saved: {e}");
            }
        }
        Err(e) => eprintln!("snapshot failed: {e}"),
    }
}

/// The start-up log of the Slint window (`~/Library/Logs/ProWave/slint-start.log` on macOS,
/// `$HOME/.cache/prowave/slint-start.log` elsewhere): which renderer opened, and any error or
/// panic before the window is up, so a launch that closes at once leaves its reason behind.
fn start_log(line: &str) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let dir = if cfg!(target_os = "macos") {
        std::path::Path::new(&home).join("Library/Logs/ProWave")
    } else {
        std::path::Path::new(&home).join(".cache/prowave")
    };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("slint-start.log")) {
        use std::io::Write;
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{t} {line}");
    }
}

/// Picks the renderer. While the egui layer still draws part of the main window (egui_glow in
/// the renderer's OpenGL context), FemtoVG is the default: Skia keeps its own cached OpenGL
/// state, and egui drawing into the same context between Skia's frames corrupts the next frame
/// or stops the window ("flush failed"). That is what closed the 2026-12-13 Black Mode test
/// build on Traven's Mac. Skia is still built in: `PROWAVE_RENDERER=skia` picks it, and it
/// becomes the default once the arrange and the editors are Slint and no egui is drawn.
thread_local! {
    /// The main window's OS handle once it is up: every window opened after it (plug-in
    /// faces, dialogs) is made its child, so on the Mac it floats over Pro Wave, moves with it,
    /// stays in its full-screen space and never hides behind it (Traven: faces opened as
    /// separate windows he had to drag into the DAW).
    static PARENT: std::cell::Cell<Option<slint::winit_030::winit::raw_window_handle::RawWindowHandle>> =
        const { std::cell::Cell::new(None) };
    /// The main window's place and size (physical pixels) and scale, for placing faces over it.
    static DROP_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// (being dragged over the window, dropped) files from the system.
    static FILE_DRAG: RefCell<(Vec<PathBuf>, Vec<PathBuf>)> = const { RefCell::new((Vec::new(), Vec::new())) };
    static MAIN_GEOM: std::cell::Cell<(i32, i32, u32, u32, f32)> = const { std::cell::Cell::new((0, 0, 1440, 900, 1.0)) };
}

fn child_hook(
    a: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
    match PARENT.with(|p| p.get()) {
        // SAFETY: the main window lives until the app quits, and every child closes with it.
        Some(h) => unsafe { a.with_parent_window(Some(h)) },
        None => a,
    }
}

/// Remember the main window's handle (once) and where it is (every frame).
fn note_main(ui: &MainWindow) {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::raw_window_handle::HasWindowHandle;
    let w = ui.window();
    if PARENT.with(|p| p.get()).is_none() && std::env::var_os("PROWAVE_NO_CHILD_WINDOWS").is_none() {
        if let Some(Some(h)) = w.with_winit_window(|ww| ww.window_handle().ok().map(|h| h.as_raw())) {
            PARENT.with(|p| p.set(Some(h)));
        }
    }
    // Files dragged in from Finder / Explorer: winit reports them on the window; they go to
    // the egui layer (the Tracks area places them where they are dropped).
    if !DROP_HOOK.with(|d| d.replace(true)) {
        w.on_winit_window_event(|_, ev| {
            use slint::winit_030::winit::event::WindowEvent as E;
            match ev {
                E::HoveredFile(p) => FILE_DRAG.with(|f| f.borrow_mut().0.push(p.clone())),
                E::HoveredFileCancelled => FILE_DRAG.with(|f| f.borrow_mut().0.clear()),
                E::DroppedFile(p) => FILE_DRAG.with(|f| {
                    let mut f = f.borrow_mut();
                    f.0.clear();
                    f.1.push(p.clone());
                }),
                _ => {}
            }
            slint::winit_030::EventResult::Propagate
        });
    }
    let (pos, size) = (w.position(), w.size());
    MAIN_GEOM.with(|g| g.set((pos.x, pos.y, size.width, size.height, w.scale_factor())));
}

/// Size a face window and put it over the middle of the main window. `pw` x `ph` is the
/// picture's own size: the face opens at one picture pixel per screen pixel (sharp), smaller
/// only when that would not fit in three quarters of the main window.
fn place_face(win: &slint::Window, pw: f32, ph: f32) -> (f32, f32) {
    let (mx, my, mw, mh, sf) = MAIN_GEOM.with(|g| g.get());
    let sf = sf.max(1.0);
    let (lw, lh) = (mw as f32 / sf, mh as f32 / sf);
    let s = (1.0 / sf).min(lw * 0.75 / pw).min(lh * 0.75 / ph);
    let (w, h) = ((pw * s).round(), (ph * s).round());
    win.set_size(slint::LogicalSize::new(w, h));
    // A child on the Mac is placed in screen points; elsewhere inside its parent.
    let (ox, oy) = if cfg!(target_os = "macos") { (mx as f32 / sf, my as f32 / sf) } else { (0.0, 0.0) };
    win.set_position(slint::LogicalPosition::new(ox + (lw - w) / 2.0, oy + ((lh - h) / 2.0).max(60.0)));
    (w, h)
}

fn select_renderer() {
    let tries: [(&str, fn() -> Result<(), slint::PlatformError>); 2] = [
        ("femtovg", || {
            slint::BackendSelector::new()
                .renderer_name("femtovg".into())
                .with_winit_window_attributes_hook(child_hook)
                .select()
        }),
        ("skia", || {
            slint::BackendSelector::new()
                .renderer_name("skia".into())
                .with_winit_window_attributes_hook(child_hook)
                .select()
        }),
    ];
    for (name, pick) in tries {
        match pick() {
            Ok(()) => {
                start_log(&format!("renderer: {name}"));
                return;
            }
            Err(e) => start_log(&format!("renderer {name} unavailable: {e}")),
        }
    }
}

pub fn run(path: Option<PathBuf>, shot: Option<PathBuf>) -> i32 {
    {
        // Panics before or during start-up go to the start log too (human-panic keeps its own).
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            start_log(&format!("panic: {info}"));
            prev(info);
        }));
    }
    start_log(&format!("start, version {}", env!("CARGO_PKG_VERSION")));
    select_renderer();
    crate::hosted_plugins::scan(false);
    let ctx = egui::Context::default();
    let open_path = path.clone();
    let (project, name, mut status) = load(path, &ctx);
    // A picture run (Team QA) needs no sound card: it only holds the window still for one
    // snapshot, so it never opens the output and never makes noise.
    let prefs = crate::audio_prefs::AudioPrefs::load();
    let mut sync = if shot.is_some() {
        None
    } else {
        match crate::open_output(&prefs) {
            Ok((engine, _)) => Some(EngineSync::new(engine, &project)),
            Err(e) => {
                status = format!("No sound: {e}. The window still works.");
                None
            }
        }
    };
    fill_missing_peaks(&project);
    let sample_rate = sync
        .as_mut()
        .map_or(48_000.0, |s| s.audio_info().sample_rate as f32);
    let history = crate::undo::History::new(&project);
    let ui = match MainWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            eprintln!("the Slint window could not open: {e}");
            start_log(&format!("the Slint window could not open: {e}"));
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
        disable_all_inst: None,
        look: look_index(crate::palette::current()),
        fx_windows: Vec::new(),
        reports: Vec::new(),
        settings: None,
        name: name.clone(),
        sample_rate,
        eq_windows: Vec::new(),
        fet_windows: Vec::new(),
        opto_windows: Vec::new(),
        console_windows: Vec::new(),
        tube_windows: Vec::new(),
        comp_windows: Vec::new(),
        insert_menu: None,
        picker: None,
        picker_strip: None,
        picker_items: Vec::new(),
        egui_ui: None,
        egui_wins: Vec::new(),
        egui_next_id: 1,
        app: None,
        bench_wired: false,
        bench_out: None,
        bench_song: false,
        bench_started: false,
        opened_name: None,
        overlay: None,
        gl: Rc::new(RefCell::new(GlOverlay::default())),
        overlay_wait: 0,
        last_selected: -1,
        loading_until: None,
        overlay_rects: Vec::new(),
        overlay_popup_open: false,
        last_dock: (-1, false),
        slot_popup: None,
        strip_widget: None,
        click_pos: (200.0, 200.0),
        groups_window: None,
        route_picker: None,
        route_target: None,
        plate_windows: Vec::new(),
        k_windows: Vec::new(),
        pending_face: None,
        k_faces: std::collections::HashMap::new(),
        health: HealthLog::default(),
        path: open_path,
        history,
        region_drag: None,
        sel_track: -1,
        sel_region: -1,
        wave_poll: 0,
        bounce: None,
        recent: crate::recent_files::Recent::load(),
        fade_drag: None,
        region_drag_tracks: 0,
        note_sel: -1,
        note_drag: None,
        tracks_dirty: false,
        devices: prowave_engine::output_devices(),
        buffers: prowave_engine::buffer_choices(prowave_engine::buffer_range(
            prefs.device.as_deref(),
        )),
        audio_prefs: prefs.clone(),
        audio_error: None,
    }));
    let look = state.borrow().look;
    apply_look_main(&ui, look);
    ui.set_look_names(look_names());
    ui.set_look(look);
    ui.set_project_name(name.into());
    ui.set_status(status.into());
    ui.set_bars(bars_for(&state.borrow().project));
    ui.set_beats_per_bar(state.borrow().project.sig.0.max(1) as i32);
    fill_recent(&ui, &state.borrow());
    {
        let mut s = state.borrow_mut();
        if let Some(path) = s.path.clone() {
            s.recent.add(&path);
            let names: Vec<slint::SharedString> = s
                .recent
                .paths()
                .iter()
                .filter_map(|p| p.file_stem().and_then(|s| s.to_str()))
                .map(slint::SharedString::from)
                .collect();
            ui.set_recent_names(ModelRc::new(VecModel::from(names)));
        }
    }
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
            // The egui app's own Settings (every page, as before).
            if let Some(app) = s.app.as_mut() {
                app.ui.settings_tab = Some(crate::project_settings::SettingsTab::General);
                return;
            }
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
                    if let Ok(s) = st2.try_borrow() {
                        apply_look_faces(&s, l);
                    }
                    // The same choice as the egui window's Settings > Appearance, saved.
                    crate::palette::set(look_id(l));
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
                let (ground, panel, accent) = look_swatches();
                w.set_look_names(look_names());
                w.set_look_ground(ground);
                w.set_look_panel(panel);
                w.set_look_accent(accent);
                w.set_look_ink(look_ink());
                fill_audio_props(&w, &mut s);
                // Settings > Audio: click a value to step through the choices; each one
                // reopens the output (the engine restarts, as the egui Settings does).
                // Settings > Synchronization: frame rate, start time and the MIDI clocks.
                let st_sync = st.clone();
                let ww_sync = w.as_weak();
                w.on_cycle_rate(move || {
                    let mut s = st_sync.borrow_mut();
                    use prowave_engine::SmpteRate;
                    let all = SmpteRate::ALL;
                    let cur = all
                        .iter()
                        .position(|r| *r == s.project.smpte_rate)
                        .unwrap_or(0);
                    let next = all[(cur + 1) % all.len()];
                    s.project.smpte_rate = next;
                    s.project.smpte_start =
                        crate::project_io::valid_smpte_start(s.project.smpte_start, next);
                    if let Some(w) = ww_sync.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_start = st.clone();
                let ww_start = w.as_weak();
                w.on_cycle_start(move || {
                    let mut s = st_start.borrow_mut();
                    const STARTS: [[u8; 4]; 3] = [[0, 0, 0, 0], [0, 59, 55, 0], [1, 0, 0, 0]];
                    let cur = STARTS
                        .iter()
                        .position(|c| *c == s.project.smpte_start)
                        .unwrap_or(0);
                    let next = STARTS[(cur + 1) % STARTS.len()];
                    s.project.smpte_start =
                        crate::project_io::valid_smpte_start(next, s.project.smpte_rate);
                    if let Some(w) = ww_start.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_cin = st.clone();
                let ww_cin = w.as_weak();
                w.on_cycle_clock_in(move || {
                    let mut s = st_cin.borrow_mut();
                    let mut choices: Vec<Option<String>> = vec![None];
                    choices.extend(crate::clock_in::ports().into_iter().map(Some));
                    let cur = choices
                        .iter()
                        .position(|c| *c == s.project.midi_clock_in)
                        .unwrap_or(0);
                    let next = (cur + 1) % choices.len();
                    s.project.midi_clock_in = choices[next].clone();
                    if let Some(w) = ww_cin.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_cout = st.clone();
                let ww_cout = w.as_weak();
                w.on_cycle_clock_out(move || {
                    let mut s = st_cout.borrow_mut();
                    let mut choices: Vec<Option<String>> = vec![None];
                    choices.extend(crate::midi_out::ports().into_iter().map(Some));
                    let cur = choices
                        .iter()
                        .position(|c| *c == s.project.midi_clock_out)
                        .unwrap_or(0);
                    let next = (cur + 1) % choices.len();
                    s.project.midi_clock_out = choices[next].clone();
                    if let Some(w) = ww_cout.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                // Settings > Metronome / Tuning / Recording: the project's own fields.
                let st_met = st.clone();
                let ww_met = w.as_weak();
                w.on_toggle_metronome(move || {
                    let mut s = st_met.borrow_mut();
                    s.project.metronome = !s.project.metronome;
                    if let Some(w) = ww_met.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_click = st.clone();
                let ww_click = w.as_weak();
                w.on_click_step(move |dir| {
                    let mut s = st_click.borrow_mut();
                    s.project.click_volume_db = (s.project.click_volume_db + dir as f32)
                        .clamp(crate::model::MIN_CLICK_DB, 0.0);
                    if let Some(w) = ww_click.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_tune = st.clone();
                let ww_tune = w.as_weak();
                w.on_tuning_step(move |dir| {
                    let mut s = st_tune.borrow_mut();
                    s.project.tuning_hz = (s.project.tuning_hz + dir as f32 * 0.5).clamp(
                        crate::model::MIN_TUNING_HZ,
                        crate::model::MAX_TUNING_HZ,
                    );
                    if let Some(w) = ww_tune.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_reset = st.clone();
                let ww_reset = w.as_weak();
                w.on_tuning_reset(move || {
                    let mut s = st_reset.borrow_mut();
                    s.project.tuning_hz = 440.0;
                    if let Some(w) = ww_reset.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_ci = st.clone();
                let ww_ci = w.as_weak();
                w.on_toggle_count_in(move || {
                    let mut s = st_ci.borrow_mut();
                    s.project.count_in = !s.project.count_in;
                    if let Some(w) = ww_ci.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let st_cib = st.clone();
                let ww_cib = w.as_weak();
                w.on_count_in_step(move || {
                    let mut s = st_cib.borrow_mut();
                    let max = crate::model::MAX_COUNT_IN_BARS;
                    s.project.count_in_bars = if s.project.count_in_bars >= max {
                        1
                    } else {
                        s.project.count_in_bars + 1
                    };
                    if let Some(w) = ww_cib.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                // Settings > MIDI: click the input to step through Automatic and the ports.
                let ww_midi = w.as_weak();
                let st_midi = st.clone();
                w.on_cycle_midi(move || {
                    let mut s = st_midi.borrow_mut();
                    let mut choices: Vec<Option<String>> = vec![None];
                    choices.extend(crate::mtc_in::ports().into_iter().map(Some));
                    let current = choices
                        .iter()
                        .position(|c| *c == s.project.midi_in_port)
                        .unwrap_or(0);
                    let next = (current + 1) % choices.len();
                    s.project.midi_in_port = choices[next].clone();
                    if let Some(w) = ww_midi.upgrade() {
                        fill_general(&w, &s);
                    }
                });
                let ww_dev = w.as_weak();
                let st_dev = st.clone();
                w.on_cycle_device(move || {
                    let mut s = st_dev.borrow_mut();
                    let prefs = s.audio_prefs.clone();
                    let mut ids: Vec<Option<String>> = vec![None];
                    ids.extend(s.devices.iter().map(|d| Some(d.id.clone())));
                    let cur = ids.iter().position(|id| *id == prefs.device).unwrap_or(0);
                    let next = ids[(cur + 1) % ids.len()].clone();
                    let range = prowave_engine::buffer_range(next.as_deref());
                    let new_prefs = prefs.with_device(next, range);
                    restart_audio(&mut s, &new_prefs);
                    if let Some(w) = ww_dev.upgrade() {
                        fill_audio_props(&w, &mut s);
                    }
                });
                let ww_buf = w.as_weak();
                let st_buf = st.clone();
                w.on_cycle_buffer(move || {
                    let mut s = st_buf.borrow_mut();
                    let prefs = s.audio_prefs.clone();
                    let mut choices: Vec<Option<u32>> = vec![None];
                    choices.extend(s.buffers.iter().copied().map(Some));
                    let cur = choices.iter().position(|b| *b == prefs.buffer).unwrap_or(0);
                    let next = choices[(cur + 1) % choices.len()];
                    let new_prefs = prefs.with_buffer(next);
                    restart_audio(&mut s, &new_prefs);
                    if let Some(w) = ww_buf.upgrade() {
                        fill_audio_props(&w, &mut s);
                    }
                });
                let ww_thr = w.as_weak();
                let st_thr = st.clone();
                w.on_cycle_threads(move || {
                    let mut s = st_thr.borrow_mut();
                    let prefs = s.audio_prefs.clone();
                    // Automatic, then 1 up to one per core (within the engine's limit).
                    let most = std::thread::available_parallelism()
                        .map_or(1, |n| n.get())
                        .clamp(1, prowave_engine::MAX_PROCESSING_THREADS);
                    let mut choices: Vec<Option<usize>> = vec![None];
                    choices.extend((1..=most).map(Some));
                    let cur = choices.iter().position(|c| *c == prefs.threads.filter(|n| *n > 0)).unwrap_or(0);
                    let next = choices[(cur + 1) % choices.len()];
                    let new_prefs = prefs.with_threads(next);
                    restart_audio(&mut s, &new_prefs);
                    if let Some(w) = ww_thr.upgrade() {
                        fill_audio_props(&w, &mut s);
                    }
                });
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
            // With the cycle on, play starts at the cycle's left edge (Traven: "start from the
            // beginning of that loop").
            if s.project.cycle && !s.project.playing && s.project.cycle_end > s.project.cycle_start {
                s.project.position_beats = s.project.cycle_start;
            }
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
        let st = state.clone();
        ui.on_toggle_metronome(move || {
            let mut s = st.borrow_mut();
            s.project.metronome = !s.project.metronome;
        });
    }

    // ---- library (Claude): the egui Library's categories and patches; loading a patch renames
    // the selected track and gives it the category's inserts, Revert puts the track back.
    {
        let lib = Rc::new(RefCell::new(crate::library::LibraryView::default()));
        let names: Vec<SharedString> = crate::library::CATEGORIES
            .iter()
            .map(|c| SharedString::from(c.name))
            .collect();
        ui.set_lib_categories(ModelRc::from(Rc::new(VecModel::from(names))));
        let weak = ui.as_weak();
        let l = lib.clone();
        ui.on_lib_pick_category(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut v = l.borrow_mut();
            let pick = if v.category == Some(i as usize) { None } else { Some(i as usize) };
            v.category = pick;
            let patches: Vec<SharedString> = pick
                .and_then(|c| crate::library::CATEGORIES.get(c))
                .map(|c| c.patches.iter().map(|p| SharedString::from(*p)).collect())
                .unwrap_or_default();
            ui.set_lib_patches(ModelRc::from(Rc::new(VecModel::from(patches))));
            ui.set_lib_cat(pick.map_or(-1, |c| c as i32));
            let loaded = match (v.loaded, pick) {
                (Some((c, p)), Some(k)) if c == k => p as i32,
                _ => -1,
            };
            ui.set_lib_loaded(loaded);
        });
        let st = state.clone();
        let weak = ui.as_weak();
        let l = lib.clone();
        ui.on_lib_load(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut v = l.borrow_mut();
            let Some(cat) = v.category else { return };
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                crate::library::load_patch(&mut s.project, &mut v, cat, i as usize);
                s.tracks_dirty = true;
                s.history.record(&s.project);
            }
            ui.set_lib_loaded(v.loaded.map_or(-1, |(_, p)| p as i32));
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_lib_revert(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                crate::library::revert(&mut s.project, &mut lib.borrow_mut());
                s.tracks_dirty = true;
                s.history.record(&s.project);
            }
            ui.set_lib_loaded(-1);
        });
    }
    // ---- look
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_set_look(move |look| {
            st.borrow_mut().look = look;
            if let Ok(s) = st.try_borrow() {
                apply_look_faces(&s, look);
            }
            crate::palette::set(look_id(look));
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
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            let (beat, playing) = (s.project.position_beats, s.project.playing);
            if let Some(t) = (i >= 0).then(|| s.project.tracks.get_mut(i as usize)).flatten() {
                crate::automation::released(t, AutoTarget::Volume, beat, playing);
            }
            s.history.record(&s.project);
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
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            let (beat, playing) = (s.project.position_beats, s.project.playing);
            if let Some(t) = (i >= 0).then(|| s.project.tracks.get_mut(i as usize)).flatten() {
                crate::automation::released(t, AutoTarget::Pan, beat, playing);
            }
            s.history.record(&s.project);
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
                            if fx.hosted != 0 && !d {
                                crate::hosted_plugins::enable(fx.hosted);
                            }
                        }
                    }
                    if let Some(inst) = s.disable_all_inst.take() {
                        for (t, off) in s.project.tracks.iter_mut().zip(inst) {
                            t.instrument_off = off;
                        }
                    }
                }
                None => {
                    // Everything that costs CPU stops: the effects are unloaded (the hosted ones
                    // give their memory back) and the instruments are turned off too.
                    let mut before = Vec::new();
                    let chains = s.project.tracks.iter_mut().map(|t| &mut t.inserts).chain([&mut s.project.master_inserts]);
                    for chain in chains {
                        before.push(chain.iter().map(|fx| fx.disabled).collect());
                        for fx in chain.iter_mut() {
                            if !fx.disabled && fx.hosted != 0 {
                                crate::hosted_plugins::disable(fx.hosted);
                            }
                            fx.disabled = true;
                        }
                    }
                    s.disable_all = Some(before);
                    s.disable_all_inst = Some(s.project.tracks.iter().map(|t| t.instrument_off).collect());
                    for t in s.project.tracks.iter_mut() {
                        t.instrument_off = true;
                    }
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
            if let Some(ui) = weak.upgrade() {
                begin_open(&st, &ui, path);
            }
        });
    }

    // ---- plug-in windows: a third-party plug-in opens its own editor; a stock one opens the
    // generic parameter window (Team D replaces it with each plug-in's round-3 face)
    {
        let st = state.clone();
        let main_weak = ui.as_weak();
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
            // The Kardeaa analog faces (Traven's faceplates) for the units that have one.
            if let Some(def) = crate::kardeaa::default_face(fx.kind) {
                // The KA-EQP-1AM has no EQ-off position (its IN switch is the bypass): an insert
                // left in Mode Off from the old window would leave every EQ knob dead.
                if fx.kind == prowave_engine::FxKind::PultEq && fx.params[prowave_engine::pult_eq::idx::MODE] < 0.5 {
                    fx.params[prowave_engine::pult_eq::idx::MODE] = 1.0;
                }
                if let Some(k) = s.k_windows.iter().find(|k| k.strip == strip && k.slot == slot) {
                    let _ = k.window.show();
                    return;
                }
                let face = s
                    .k_faces
                    .get(&(strip, slot))
                    .cloned()
                    .or_else(|| (fx.face > 0).then(|| format!("{:02}", fx.face)))
                    .filter(|f| *f == def || crate::kardeaa::alternates(fx.kind).contains(&f.as_str()))
                    .unwrap_or_else(|| def.to_string());
                if let Some(k) = open_kardeaa(&st, s, strip, slot, &face, &track_name) {
                    place_face(k.window.window(), k.window.get_pw(), k.window.get_ph());
                    let _ = k.window.show();
                    s.k_windows.push(k);
                }
                return;
            }
            // Every effect opens its egui window, the one Pro Wave had before the facelift
            // (Traven: the stock plug-ins, Channel EQ and Compressor included, keep the look
            // that was built for them).
            if s.app.is_some() {
                let _ = &track_name;
                if let Some(app) = s.app.as_mut() {
                    let ti = if strip < 0 { crate::mixer::MASTER_STRIP } else { strip as usize };
                    app.ui.mixer.fx_window = Some((ti, slot));
                }
                return;
            }
            if crate::slint_fx::is_channel_eq(fx) {
                if let Some(e) = s.eq_windows.iter().find(|e| e.strip == strip && e.slot == slot) {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = ChannelEqWindow::new() else { return };
                apply_look_eq(&w, s.look);
                w.set_track_name(track_name.into());
                let ui = Rc::new(RefCell::new(EqUi {
                    selected: 0,
                    range: 12.0,
                }));
                // Select a node.
                let ww = w.as_weak();
                let st_sel = st.clone();
                let ui_sel = ui.clone();
                w.on_select_band(move |band| {
                    if band.abs() >= 1000 {
                        // The panel's ‹ › arrows: the previous / next band that is drawn.
                        if let Ok(s) = st_sel.try_borrow() {
                            if let Some(fx) = insert_ref(&s.project, strip, slot) {
                                let n = crate::slint_fx::BANDS;
                                let cur = ui_sel.borrow().selected;
                                let step = if band > 0 { 1 } else { n - 1 };
                                let next = (1..=n)
                                    .map(|k| (cur + k * step) % n)
                                    .find(|&b| crate::slint_fx::band_active(&fx.params, b));
                                if let Some(b) = next {
                                    ui_sel.borrow_mut().selected = b;
                                }
                            }
                        }
                    } else {
                        ui_sel.borrow_mut().selected =
                            (band.max(0) as usize).min(crate::slint_fx::BANDS - 1);
                    }
                    repaint_eq(&st_sel, strip, slot, &ui_sel, &ww);
                });
                // Drag a node: frequency on the log axis, gain up the y axis.
                let ww = w.as_weak();
                let st_nm = st.clone();
                let ui_nm = ui.clone();
                w.on_node_moved(move |band, x, y| {
                    if let Ok(mut s) = st_nm.try_borrow_mut() {
                        let range = ui_nm.borrow().range;
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let b = (band.max(0) as usize).min(crate::slint_fx::BANDS - 1);
                            let at = |f: usize| prowave_engine::eq::index(b, f);
                            fx.params[at(prowave_engine::eq::field::FREQ)] =
                                crate::slint_fx::x_freq(x);
                            fx.params[at(prowave_engine::eq::field::GAIN)] =
                                (y - 0.5) * 2.0 * range;
                            fx.params[at(prowave_engine::eq::field::ON)] = 1.0;
                            ui_nm.borrow_mut().selected = b;
                        }
                    }
                    repaint_eq(&st_nm, strip, slot, &ui_nm, &ww);
                });
                // The FREQ / GAIN / Q sliders under the graph drive the selected band.
                let ww = w.as_weak();
                let st_bv = st.clone();
                let ui_bv = ui.clone();
                w.on_band_value(move |kind, norm| {
                    if let Ok(mut s) = st_bv.try_borrow_mut() {
                        let band = ui_bv.borrow().selected.min(crate::slint_fx::BANDS - 1);
                        let field = match kind {
                            0 => prowave_engine::eq::field::FREQ,
                            1 => prowave_engine::eq::field::GAIN,
                            _ => prowave_engine::eq::field::Q,
                        };
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[prowave_engine::eq::index(band, field)] =
                                crate::slint_fx::field_value(field, norm);
                            fx.params[prowave_engine::eq::index(band, prowave_engine::eq::field::ON)] =
                                1.0;
                        }
                    }
                    repaint_eq(&st_bv, strip, slot, &ui_bv, &ww);
                });
                // Click the graph: select a node under the pointer, else take the first free
                // band there (a band gains, as the board's add-a-band does).
                let ww = w.as_weak();
                let st_gp = st.clone();
                let ui_gp = ui.clone();
                w.on_graph_pressed(move |x, y| {
                    if let Ok(mut s) = st_gp.try_borrow_mut() {
                        let range = ui_gp.borrow().range;
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let (xs, ys, ons) = crate::slint_fx::nodes(&fx.params, range);
                            // `ons` marks the bands that are drawn; a free band is any other.
                            let hit = (0..crate::slint_fx::BANDS).find(|&b| {
                                ons[b] > 0.5
                                    && (xs[b] - x).abs() < 0.045
                                    && (ys[b] - y).abs() < 0.09
                            });
                            let b = hit
                                .unwrap_or_else(|| {
                                    (0..crate::slint_fx::BANDS)
                                        .find(|&k| ons[k] <= 0.5)
                                        .unwrap_or(0)
                                })
                                .min(crate::slint_fx::BANDS - 1);
                            if hit.is_none() {
                                let at = |f: usize| prowave_engine::eq::index(b, f);
                                fx.params[at(prowave_engine::eq::field::ON)] = 1.0;
                                // A new band is a bell with a musical Q; a click on the 0 dB line
                                // still places it, nudged so it is drawn.
                                fx.params[at(prowave_engine::eq::field::TYPE)] = 0.0;
                                fx.params[at(prowave_engine::eq::field::Q)] = 1.0;
                                fx.params[at(prowave_engine::eq::field::DYN_RANGE)] = 0.0;
                                fx.params[at(prowave_engine::eq::field::FREQ)] =
                                    crate::slint_fx::x_freq(x);
                                let g = (y - 0.5) * 2.0 * range;
                                fx.params[at(prowave_engine::eq::field::GAIN)] =
                                    if g.abs() < 0.1 { 0.1_f32.copysign(if g == 0.0 { 1.0 } else { g }) } else { g };
                            }
                            ui_gp.borrow_mut().selected = b;
                        }
                    }
                    repaint_eq(&st_gp, strip, slot, &ui_gp, &ww);
                });
                let ww = w.as_weak();
                let st_tb = st.clone();
                let ui_tb = ui.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_tb.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_eq(&st_tb, strip, slot, &ui_tb, &ww);
                });
                let ww = w.as_weak();
                let st_rg = st.clone();
                let ui_rg = ui.clone();
                w.on_set_range(move |range| {
                    ui_rg.borrow_mut().range = if range == 30 { 30.0 } else { 12.0 };
                    repaint_eq(&st_rg, strip, slot, &ui_rg, &ww);
                });
                // Round-3 band panel: shape, slope, band on, delete, dynamics, Q by wheel.
                macro_rules! eq_edit {
                    ($cb:ident, |$fx:ident, $band:ident $(, $arg:ident : $ty:ty)*| $body:block) => {{
                        let ww = w.as_weak();
                        let st_e = st.clone();
                        let ui_e = ui.clone();
                        w.$cb(move |$($arg),*| {
                            if let Ok(mut s) = st_e.try_borrow_mut() {
                                let $band = ui_e.borrow().selected.min(crate::slint_fx::BANDS - 1);
                                if let Some($fx) = insert_mut(&mut s.project, strip, slot) {
                                    $body
                                }
                            }
                            repaint_eq(&st_e, strip, slot, &ui_e, &ww);
                        });
                    }};
                }
                use prowave_engine::eq::{field as eqf, index as eqi};
                eq_edit!(on_cycle_shape, |fx, band, dir: i32| {
                    let k = eqi(band, eqf::TYPE);
                    let n = 9.0;
                    fx.params[k] = (fx.params[k].round() + if dir < 0 { n - 1.0 } else { 1.0 }) % n;
                });
                eq_edit!(on_cycle_slope, |fx, band| {
                    let k = eqi(band, eqf::SLOPE);
                    let steps = [6.0f32, 12.0, 18.0, 24.0, 48.0];
                    let cur = fx.params[k];
                    let at = steps.iter().position(|s| (s - cur).abs() < 0.5).unwrap_or(1);
                    fx.params[k] = steps[(at + 1) % steps.len()];
                });
                eq_edit!(on_toggle_band_on, |fx, band| {
                    let k = eqi(band, eqf::ON);
                    fx.params[k] = if fx.params[k] > 0.5 { 0.0 } else { 1.0 };
                });
                eq_edit!(on_delete_band, |fx, band| {
                    // Back to a free band: flat bell, no dynamics (hidden from the graph).
                    fx.params[eqi(band, eqf::TYPE)] = 0.0;
                    fx.params[eqi(band, eqf::GAIN)] = 0.0;
                    fx.params[eqi(band, eqf::DYN_RANGE)] = 0.0;
                });
                eq_edit!(on_dyn_value, |fx, band, which: i32, norm: f32| {
                    let f = match which {
                        0 => eqf::DYN_RANGE,
                        1 => eqf::DYN_THRESHOLD,
                        2 => eqf::DYN_ATTACK,
                        _ => eqf::DYN_RELEASE,
                    };
                    let k = eqi(band, f);
                    fx.params[k] = fx.kind.params()[k].from_norm(norm.clamp(0.0, 1.0));
                });
                eq_edit!(on_wheel_q, |fx, band, b: i32, step: f32| {
                    let _ = band;
                    let b = (b.max(0) as usize).min(crate::slint_fx::BANDS - 1);
                    let k = eqi(b, eqf::Q);
                    fx.params[k] = (fx.params[k] * if step > 0.0 { 1.08 } else { 1.0 / 1.08 }).clamp(0.1, 40.0);
                });
                eq_edit!(on_set_output, |fx, band, norm: f32| {
                    let _ = band;
                    let k = prowave_engine::eq::OUTPUT;
                    fx.params[k] = fx.kind.params()[k].from_norm(norm.clamp(0.0, 1.0));
                });
                eq_edit!(on_toggle_auto_gain, |fx, band| {
                    let _ = band;
                    let k = prowave_engine::eq::AUTO_GAIN;
                    fx.params[k] = if fx.params[k] > 0.5 { 0.0 } else { 1.0 };
                });
                eq_edit!(on_set_phase, |fx, band, linear: bool| {
                    let _ = band;
                    fx.params[prowave_engine::eq::LINEAR_PHASE] = if linear { 1.0 } else { 0.0 };
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_eq(&w, fx, &ui.borrow(), s.sample_rate);
                }
                let _ = w.show();
                s.eq_windows.push(EqOpen {
                    strip,
                    slot,
                    window: w,
                    ui,
                });
                return;
            }
            if fx.kind == prowave_engine::FxKind::Compressor {
                if let Some(e) = s.comp_windows.iter().find(|e| e.strip == strip && e.slot == slot) {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = CompressorWindow::new() else { return };
                apply_look_comp(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let k = COMP_KNOBS
                                .get(index.max(0) as usize)
                                .copied()
                                .unwrap_or(0);
                            let info = fx.kind.params()[k];
                            fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                    repaint_comp(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_os = st.clone();
                w.on_cycle_oversampling(move || {
                    if let Ok(mut s) = st_os.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[5] = (fx.params[5].round() + 1.0) % 5.0;
                        }
                    }
                    repaint_comp(&st_os, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_ag = st.clone();
                w.on_toggle_autogain(move || {
                    if let Ok(mut s) = st_ag.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[6] = if fx.params[6] > 0.5 { 0.0 } else { 1.0 };
                        }
                    }
                    repaint_comp(&st_ag, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_comp(&st_by, strip, slot, &ww);
                });
                // Character: switch the merged compressor to another circuit in the same slot
                // (`Insert::switch_compressor` keeps the matching settings), then open that
                // circuit's own face in place of this one.
                let ww = w.as_weak();
                let st_md = st.clone();
                let mw = main_weak.clone();
                w.on_set_model(move |i| {
                    let to = crate::model::COMPRESSOR_VARIANTS
                        .get(i.max(0) as usize)
                        .copied()
                        .unwrap_or(prowave_engine::FxKind::Compressor);
                    let switched = st_md
                        .try_borrow_mut()
                        .ok()
                        .and_then(|mut s| insert_mut(&mut s.project, strip, slot).map(|fx| fx.switch_compressor(to)))
                        .unwrap_or(false);
                    if switched {
                        if let Some(w) = ww.upgrade() {
                            let _ = w.hide();
                        }
                        let mw = mw.clone();
                        slint::Timer::single_shot(std::time::Duration::from_millis(0), move || {
                            if let Some(m) = mw.upgrade() {
                                m.invoke_open_plug(strip, slot as i32);
                            }
                        });
                    }
                });
                w.set_model(0);
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_comp(&w, fx);
                }
                let _ = w.show();
                s.comp_windows.push(CompOpen {
                    strip,
                    slot,
                    window: w,
                    trace: Vec::new(),
                    levels: Vec::new(),
                });
                return;
            }
            if fx.kind == prowave_engine::FxKind::Fet76 {
                if let Some(e) = s.fet_windows.iter().find(|e| e.strip == strip && e.slot == slot) {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = Fet76Window::new() else { return };
                apply_look_fet(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let k = (index.max(0) as usize).min(4);
                            let info = fx.kind.params()[k];
                            fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                    repaint_fet(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_fet(&st_by, strip, slot, &ww);
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_fet(&w, fx);
                }
                let _ = w.show();
                s.fet_windows.push(FetOpen { strip, slot, window: w });
                return;
            }
            if fx.kind == prowave_engine::FxKind::PultEq {
                if let Some(e) = s.tube_windows.iter().find(|e| e.strip == strip && e.slot == slot) {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = TubeEqWindow::new() else { return };
                apply_look_tube(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let k = TUBE_KNOBS.get(index.max(0) as usize).copied().unwrap_or(0);
                            let info = fx.kind.params()[k];
                            fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                    repaint_tube(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_mode = st.clone();
                w.on_cycle_mode(move || {
                    if let Ok(mut s) = st_mode.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let n = prowave_engine::pult_eq::MODES.len() as f32;
                            fx.params[0] = (fx.params[0].round() + 1.0) % n;
                        }
                    }
                    repaint_tube(&st_mode, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_lf = st.clone();
                w.on_cycle_low_freq(move || {
                    if let Ok(mut s) = st_lf.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let n = prowave_engine::pult_eq::LOW_FREQS.len() as f32;
                            fx.params[2] = (fx.params[2].round() + 1.0) % n;
                        }
                    }
                    repaint_tube(&st_lf, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_hf = st.clone();
                w.on_cycle_high_freq(move || {
                    if let Ok(mut s) = st_hf.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let n = prowave_engine::pult_eq::HIGH_FREQS.len() as f32;
                            fx.params[6] = (fx.params[6].round() + 1.0) % n;
                        }
                    }
                    repaint_tube(&st_hf, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_af = st.clone();
                w.on_cycle_atten_freq(move || {
                    if let Ok(mut s) = st_af.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let n = prowave_engine::pult_eq::ATTEN_FREQS.len() as f32;
                            fx.params[9] = (fx.params[9].round() + 1.0) % n;
                        }
                    }
                    repaint_tube(&st_af, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_tube(&st_by, strip, slot, &ww);
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_tube(&w, fx);
                }
                let _ = w.show();
                s.tube_windows.push(TubeOpen { strip, slot, window: w });
                return;
            }
            if fx.kind == prowave_engine::FxKind::ConsoleEq {
                if let Some(e) = s
                    .console_windows
                    .iter()
                    .find(|e| e.strip == strip && e.slot == slot)
                {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = ConsoleEqWindow::new() else { return };
                apply_look_console(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let k = CONSOLE_KNOBS
                                .get(index.max(0) as usize)
                                .copied()
                                .unwrap_or(0);
                            let info = fx.kind.params()[k];
                            fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                    repaint_console(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_eq = st.clone();
                w.on_toggle_eq_in(move || {
                    if let Ok(mut s) = st_eq.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[7] = if fx.params[7] > 0.5 { 0.0 } else { 1.0 };
                        }
                    }
                    repaint_console(&st_eq, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_ph = st.clone();
                w.on_toggle_phase(move || {
                    if let Ok(mut s) = st_ph.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[8] = if fx.params[8] > 0.5 { 0.0 } else { 1.0 };
                        }
                    }
                    repaint_console(&st_ph, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_hp = st.clone();
                w.on_cycle_high_pass(move || {
                    if let Ok(mut s) = st_hp.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let max = fx.kind.params()[6].max;
                            fx.params[6] = (fx.params[6].round() + 1.0) % (max + 1.0);
                        }
                    }
                    repaint_console(&st_hp, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_console(&st_by, strip, slot, &ww);
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_console(&w, fx);
                }
                let _ = w.show();
                s.console_windows.push(ConsoleOpen { strip, slot, window: w });
                return;
            }
            if fx.kind == prowave_engine::FxKind::Opto2a {
                if let Some(e) = s.opto_windows.iter().find(|e| e.strip == strip && e.slot == slot) {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = Opto2aWindow::new() else { return };
                apply_look_opto(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let param = [0usize, 1, 3]
                                .get(index.max(0) as usize)
                                .copied()
                                .unwrap_or(0);
                            let info = fx.kind.params()[param];
                            fx.params[param] = info.from_norm(norm.clamp(0.0, 1.0));
                        }
                    }
                    repaint_opto(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_mode = st.clone();
                w.on_toggle_mode(move || {
                    if let Ok(mut s) = st_mode.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.params[2] = if fx.params[2] > 0.5 { 0.0 } else { 1.0 };
                        }
                    }
                    repaint_opto(&st_mode, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_opto(&st_by, strip, slot, &ww);
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_opto(&w, fx);
                }
                let _ = w.show();
                s.opto_windows.push(OptoOpen { strip, slot, window: w });
                return;
            }
            // Every other stock effect: the shared plate face, one knob per engine parameter.
            {
                if let Some(e) = s
                    .plate_windows
                    .iter()
                    .find(|e| e.strip == strip && e.slot == slot)
                {
                    let _ = e.window.show();
                    return;
                }
                let Ok(w) = PlateWindow::new() else { return };
                apply_look_plate(&w, s.look);
                w.set_track_name(track_name.into());
                let ww = w.as_weak();
                let st_k = st.clone();
                w.on_set_knob(move |index, norm| {
                    if let Ok(mut s) = st_k.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            let indices = named_params(fx);
                            if let Some(&k) = indices.get(index.max(0) as usize) {
                                let info = fx.kind.params()[k];
                                fx.params[k] = info.from_norm(norm.clamp(0.0, 1.0));
                            }
                        }
                    }
                    repaint_plate(&st_k, strip, slot, &ww);
                });
                let ww = w.as_weak();
                let st_by = st.clone();
                w.on_toggle_bypass(move || {
                    if let Ok(mut s) = st_by.try_borrow_mut() {
                        if let Some(fx) = insert_mut(&mut s.project, strip, slot) {
                            fx.bypass = !fx.bypass;
                        }
                    }
                    repaint_plate(&st_by, strip, slot, &ww);
                });
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_plate(&w, fx);
                }
                let _ = w.show();
                s.plate_windows.push(PlateOpen {
                    strip,
                    slot,
                    window: w,
                });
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

    // ---- Save and Undo (Team A): Command/Ctrl S, Shift S, Z
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_save(move || {
            let mut s = st.borrow_mut();
            if let Some(msg) = save_project(&mut s, false) {
                if let Some(ui) = weak.upgrade() {
                    ui.set_status(msg.into());
                    let name = s.project.name.clone();
                    ui.set_project_name(name.into());
                }
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_save_as(move || {
            let mut s = st.borrow_mut();
            if let Some(msg) = save_project(&mut s, true) {
                if let Some(ui) = weak.upgrade() {
                    ui.set_status(msg.into());
                    let name = s.project.name.clone();
                    ui.set_project_name(name.into());
                }
            }
        });
        let st = state.clone();
        ui.on_undo(move || {
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            s.history.undo(&mut s.project);
            s.tracks_dirty = true;
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_open_recent(move |index| {
            let path = {
                let s = st.borrow();
                s.recent.paths().get(index.max(0) as usize).cloned()
            };
            if let (Some(path), Some(ui)) = (path, weak.upgrade()) {
                begin_open(&st, &ui, path);
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_bounce(move || {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if s.bounce.is_some() {
                    return;
                }
                // The section: the cycle, or the whole project to the last region's end.
                let (start, end) = if s.project.cycle {
                    (s.project.cycle_start, s.project.cycle_end)
                } else {
                    let end = s
                        .project
                        .tracks
                        .iter()
                        .flat_map(|t| t.regions.iter())
                        .map(|r| s.project.region_end_beats(r))
                        .fold(0.0, f64::max);
                    (0.0, end)
                };
                if end <= start {
                    return;
                }
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("WAV", &["wav", "WAV"])
                    .add_filter("FLAC", &["flac", "FLAC"])
                    .set_file_name(format!("{}.wav", s.project.name))
                    .save_file()
                else {
                    return;
                };
                let path = if path.extension().is_none() {
                    path.with_extension("wav")
                } else {
                    path
                };
                let Some(sync) = s.sync.as_mut() else {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_status("cannot bounce: there is no audio output".into());
                    }
                    return;
                };
                match crate::bounce::Bounce::start(&mut sync.engine, &mut s.project, start, end, path)
                {
                    Ok(running) => {
                        s.bounce = Some(running);
                        if let Some(sync) = s.sync.as_mut() {
                            sync.set_live_suspended(true);
                            sync.sync(&mut s.project);
                        }
                        if let Some(ui) = weak.upgrade() {
                            ui.set_status("bouncing...".into());
                        }
                    }
                    Err(e) => {
                        if let Some(ui) = weak.upgrade() {
                            ui.set_status(e.into());
                        }
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_redo(move || {
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            s.history.redo(&mut s.project);
            s.tracks_dirty = true;
        });
    }
    // ---- Hide (Logic's H): a hidden track plays but takes no room in the Tracks area
    {
        let st = state.clone();
        ui.on_hide_track(move || {
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            let i = s.project.selected_track;
            if let Some(t) = s.project.tracks.get_mut(i) {
                t.hidden = !t.hidden;
            }
            s.tracks_dirty = true;
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_toggle_show_hidden(move || {
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            s.project.show_hidden = !s.project.show_hidden;
            s.tracks_dirty = true;
            if let Some(w) = weak.upgrade() {
                w.set_showing_hidden(s.project.show_hidden);
            }
        });
    }

    // ---- sends (Team C): the strip's send rows
    {
        let st = state.clone();
        ui.on_send_moved(move |strip, slot, level| {
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(t) = s.project.tracks.get_mut(ti(strip)) {
                    if let Some(send) = t.sends.get_mut(slot.max(0) as usize) {
                        send.level = level.clamp(0.0, 1.0);
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_send_pre(move |strip, slot| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if let Some(t) = s.project.tracks.get_mut(ti(strip)) {
                    if let Some(send) = t.sends.get_mut(slot.max(0) as usize) {
                        send.pre = !send.pre;
                    }
                }
                s.history.record(&s.project);
            }
        });
        let st = state.clone();
        ui.on_send_remove(move |strip, slot| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let removed = s
                    .project
                    .tracks
                    .get_mut(strip.max(0) as usize)
                    .is_some_and(|t| {
                        let i = slot.max(0) as usize;
                        i < t.sends.len() && {
                            t.sends.remove(i);
                            true
                        }
                    });
                if removed {
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
        let st = state.clone();
        ui.on_send_reorder(move |strip, slot, dir| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let moved = s
                    .project
                    .tracks
                    .get_mut(strip.max(0) as usize)
                    .is_some_and(|t| {
                        let k = slot.max(0) as usize;
                        let to = (k as i32 + dir).max(0) as usize;
                        let ok = k < t.sends.len() && to < t.sends.len() && k != to;
                        if ok {
                            t.sends.swap(k, to);
                        }
                        ok
                    });
                if moved {
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
        let st = state.clone();
        ui.on_send_released(move |_strip, _slot| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                s.history.record(&s.project);
            }
        });
    }

    // ---- automation mode (Team C): the strip's pill cycles Off/Read/Touch/Latch/Write
    {
        let st = state.clone();
        ui.on_auto_mode(move |strip| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if let Some(t) = s.project.tracks.get_mut(ti(strip)) {
                    use crate::model::AutoMode;
                    let index = AutoMode::ALL
                        .iter()
                        .position(|m| *m == t.auto.mode)
                        .unwrap_or(1);
                    t.auto.mode = AutoMode::ALL[(index + 1) % AutoMode::ALL.len()];
                }
                s.history.record(&s.project);
            }
        });
    }

    // ---- output and send pickers (Team C)
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_pick_output(move |strip| open_route(&st, &weak, strip, RouteKind::Output));
        let st = state.clone();
        let weak = ui.as_weak();
        {
            let st = state.clone();
            let weak = ui.as_weak();
            // A send's bus pill: its menu picks the bus or removes the send (Traven: "how do I
            // change the bus?").
            ui.on_send_pick(move |strip, slot| {
                let at = weak.upgrade().map_or((200.0, 200.0), |u| (u.get_click_x(), u.get_click_y()));
                if let Ok(mut s) = st.try_borrow_mut() {
                    if strip >= 0 {
                        s.strip_widget = Some(StripWidget { strip: strip as usize, which: 100 + slot, rect: egui::Rect::from_min_size(egui::pos2(at.0, at.1), egui::vec2(96.0, 16.0)), frames: 0, opened: false });
                    }
                }
            });
        }
        ui.on_add_send(move |strip| { let _ = RouteKind::Send; let at = weak.upgrade().map_or((200.0, 200.0), |u| (u.get_click_x(), u.get_click_y())); if let Ok(mut s) = st.try_borrow_mut() { if strip >= 0 { s.strip_widget = Some(StripWidget { strip: strip as usize, which: 5, rect: egui::Rect::from_min_size(egui::pos2(at.0, at.1), egui::vec2(96.0, 16.0)), frames: 0, opened: false }); } } });
    }

    // ---- arrangement: pick a region and drag it (Team B, first slice)
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_select_region(move |track, region| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                if let Some(region) = s.project.tracks.get(t).and_then(|tr| tr.regions.get(r)) {
                    s.region_drag = Some((t, r, region.start_bar, region.len_bars));
                }
                s.sel_track = t as i32;
                s.sel_region = r as i32;
                s.region_drag_tracks = 0;
                s.tracks_dirty = true;
                if let Some(ui) = weak.upgrade() {
                    ui.set_selected(t as i32);
                    ui.set_sel_track(t as i32);
                    ui.set_sel_region(r as i32);
                }
            }
        });
        let st = state.clone();
        ui.on_region_moved(move |track, region, delta, tracks| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                if let Some((drag_t, drag_r, origin, _len)) = s.region_drag {
                    if drag_t == t && drag_r == r {
                        if let Some(region) = s
                            .project
                            .tracks
                            .get_mut(t)
                            .and_then(|tr| tr.regions.get_mut(r))
                        {
                            // Quarter-bar snap: the bar itself is the coarse grid.
                            let start = (origin + delta).max(1.0);
                            region.start_bar = (start * 4.0).round() / 4.0;
                            s.tracks_dirty = true;
                        }
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_region_released(move |_track, _region| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let drag = s.region_drag.take();
                let tracks = std::mem::take(&mut s.region_drag_tracks);
                // A drag that went up or down moves the region to that track on release.
                if tracks != 0 {
                    if let Some((from, r, _, _)) = drag {
                        let target =
                            (from as i32 + tracks).clamp(0, s.project.tracks.len().max(1) as i32 - 1)
                                as usize;
                        if target != from {
                            let region = s
                                .project
                                .tracks
                                .get_mut(from)
                                .and_then(|t| (r < t.regions.len()).then(|| t.regions.remove(r)));
                            if let Some(region) = region {
                                if let Some(t) = s.project.tracks.get_mut(target) {
                                    let at = t.regions.len();
                                    t.regions.push(region);
                                    s.sel_track = target as i32;
                                    s.sel_region = at as i32;
                                    s.tracks_dirty = true;
                                }
                            }
                        }
                    }
                }
                s.history.record(&s.project);
            }
        });
    }

    // ---- arrangement: zoom, record-enable, and a click in the lanes sets the playhead
    {
        let weak = ui.as_weak();
        ui.on_zoom(move |dir| {
            if let Some(ui) = weak.upgrade() {
                let px = ui.get_bar_px() + dir as f32 * 8.0;
                ui.set_bar_px(px.clamp(20.0, 160.0));
            }
        });
        let st = state.clone();
        ui.on_toggle_rec(move |track| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if let Some(t) = s.project.tracks.get_mut(ti(track)) {
                    t.rec = !t.rec;
                }
                s.tracks_dirty = true;
                s.history.record(&s.project);
            }
        });
        let st = state.clone();
        ui.on_seek_bar(move |bar| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let beats_per_bar = s.project.sig.0.max(1) as f64;
                s.project.position_beats = (bar as f64 * beats_per_bar).max(0.0);
            }
        });
    }

    // ---- arrangement: fades (Team B) — drag the corner handles of the selected region
    {
        let st = state.clone();
        ui.on_fade_press(move |track, region, side| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                if let Some(region) = s.project.tracks.get(t).and_then(|tr| tr.regions.get(r)) {
                    let value = if side == 0 {
                        region.params.fade_in
                    } else {
                        region.params.fade_out
                    };
                    s.fade_drag = Some((t, r, side, value));
                }
            }
        });
        let st = state.clone();
        ui.on_fade_drag(move |track, region, side, delta| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                if let Some((drag_t, drag_r, drag_side, origin)) = s.fade_drag {
                    if drag_t == t && drag_r == r && drag_side == side {
                        let len = s
                            .project
                            .tracks
                            .get(t)
                            .and_then(|tr| tr.regions.get(r))
                            .map_or(0.0, |region| s.project.region_len_beats(region) as f32);
                        if let Some(region) =
                            s.project.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r))
                        {
                            let value = (origin + delta).clamp(0.0, len);
                            if side == 0 {
                                region.params.fade_in = value;
                            } else {
                                region.params.fade_out = value;
                            }
                            s.tracks_dirty = true;
                        }
                    }
                }
            }
        });
    }

    // ---- arrangement: trim handles, Delete and Cmd-T split (Team B)
    {
        let st = state.clone();
        ui.on_region_trim(move |track, region, side, delta| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                if let Some((drag_t, drag_r, origin_start, origin_len)) = s.region_drag {
                    if drag_t == t && drag_r == r {
                        if let Some(region) = s
                            .project
                            .tracks
                            .get_mut(t)
                            .and_then(|tr| tr.regions.get_mut(r))
                        {
                            let snap = |bars: f32| (bars * 4.0).round() / 4.0;
                            if side == 0 {
                                let start = snap(origin_start + delta)
                                    .clamp(1.0, origin_start + origin_len - 0.25);
                                region.start_bar = start;
                                region.len_bars = snap(origin_len - (start - origin_start)).max(0.25);
                            } else {
                                region.len_bars = snap(origin_len + delta).max(0.25);
                            }
                            s.tracks_dirty = true;
                        }
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_delete_region(move |track, region| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                let removed = s
                    .project
                    .tracks
                    .get_mut(t)
                    .is_some_and(|tr| r < tr.regions.len() && {
                        tr.regions.remove(r);
                        true
                    });
                if removed {
                    s.sel_region = -1;
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
        let st = state.clone();
        ui.on_split_region(move |track, region| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let t = track.max(0) as usize;
                let r = region.max(0) as usize;
                let beat = s.project.position_beats;
                if crate::region_edit::split_at(&mut s.project, t, r, beat).is_some() {
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
    }

    // ---- piano roll (Team E): the playhead and a new note in the selected region
    {
        let st = state.clone();
        ui.on_piano_seek(move |offset| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let beat = selected_region_beat(&s.project, s.sel_track, s.sel_region, offset);
                if let Some(beat) = beat {
                    s.project.position_beats = beat;
                }
            }
        });
        let st = state.clone();
        ui.on_piano_add(move |offset, pitch| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let (t, r) = (s.sel_track.max(0) as usize, s.sel_region.max(0) as usize);
                let beats = s.project.sig.0.max(1) as f32;
                let mut added = false;
                if let Some(region) = s
                    .project
                    .tracks
                    .get_mut(t)
                    .and_then(|tr| tr.regions.get_mut(r))
                {
                    let span = (region.len_bars * beats).max(0.25);
                    let start = offset.clamp(0.0, span - 0.25);
                    region.notes.push(crate::model::Note {
                        start,
                        len: 0.25,
                        pitch: pitch.clamp(0, 127) as u8,
                        vel: 100,
                        muted: false,
                    });
                    added = true;
                }
                if added {
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
    }

    // ---- piano roll edits (Team E): drag, resize, erase
    {
        let st = state.clone();
        ui.on_note_press(move |index| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let (t, r) = (s.sel_track.max(0) as usize, s.sel_region.max(0) as usize);
                let i = index.max(0) as usize;
                if let Some(note) = s
                    .project
                    .tracks
                    .get(t)
                    .and_then(|tr| tr.regions.get(r))
                    .and_then(|rg| rg.notes.get(i))
                {
                    s.note_drag = Some((t, r, i, note.start, note.len, note.pitch as i32));
                }
                s.note_sel = i as i32;
                s.tracks_dirty = true;
            }
        });
        let st = state.clone();
        ui.on_note_move(move |index, dbeat, dpitch| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let i = index.max(0) as usize;
                if let Some((t, r, drag_i, start, len, pitch)) = s.note_drag {
                    if drag_i == i {
                        let beats = s.project.sig.0.max(1) as f32;
                        let span = s
                            .project
                            .tracks
                            .get(t)
                            .and_then(|tr| tr.regions.get(r))
                            .map_or(4.0, |rg| (rg.len_bars * beats).max(0.25));
                        if let Some(note) = s
                            .project
                            .tracks
                            .get_mut(t)
                            .and_then(|tr| tr.regions.get_mut(r))
                            .and_then(|rg| rg.notes.get_mut(i))
                        {
                            let raw = (start + dbeat).clamp(0.0, (span - len).max(0.0));
                            note.start = (raw * 4.0).round() / 4.0;
                            note.pitch = (pitch + dpitch).clamp(0, 127) as u8;
                            s.tracks_dirty = true;
                        }
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_note_resize(move |index, dbeats| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let i = index.max(0) as usize;
                if let Some((t, r, drag_i, _start, len, _pitch)) = s.note_drag {
                    if drag_i == i {
                        let beats = s.project.sig.0.max(1) as f32;
                        let span = s
                            .project
                            .tracks
                            .get(t)
                            .and_then(|tr| tr.regions.get(r))
                            .map_or(4.0, |rg| (rg.len_bars * beats).max(0.25));
                        if let Some(note) = s
                            .project
                            .tracks
                            .get_mut(t)
                            .and_then(|tr| tr.regions.get_mut(r))
                            .and_then(|rg| rg.notes.get_mut(i))
                        {
                            let raw = (len + dbeats).clamp(0.0625, span - note.start);
                            note.len = (raw * 4.0).round() / 4.0;
                            s.tracks_dirty = true;
                        }
                    }
                }
            }
        });
        let st = state.clone();
        ui.on_note_release(move |_index| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                s.note_drag = None;
                s.history.record(&s.project);
            }
        });
        let st = state.clone();
        ui.on_note_velocity(move |index, v| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let (t, r) = (s.sel_track.max(0) as usize, s.sel_region.max(0) as usize);
                let i = index.max(0) as usize;
                if let Some(note) = s
                    .project
                    .tracks
                    .get_mut(t)
                    .and_then(|tr| tr.regions.get_mut(r))
                    .and_then(|rg| rg.notes.get_mut(i))
                {
                    note.vel = (v.clamp(0.0, 1.0) * 127.0).round() as u8;
                    s.tracks_dirty = true;
                }
            }
        });
        let weak = ui.as_weak();
        ui.on_piano_zoom_the_tab(move |dir| {
            if let Some(ui) = weak.upgrade() {
                let z = ui.get_piano_zoom() + dir as f32 * 0.15;
                ui.set_piano_zoom(z.clamp(0.5, 3.0));
            }
        });
        let st = state.clone();
        ui.on_note_erase(move |index| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let (t, r) = (s.sel_track.max(0) as usize, s.sel_region.max(0) as usize);
                let i = index.max(0) as usize;
                let removed = s
                    .project
                    .tracks
                    .get_mut(t)
                    .and_then(|tr| tr.regions.get_mut(r))
                    .is_some_and(|rg| i < rg.notes.len() && {
                        rg.notes.remove(i);
                        true
                    });
                if removed {
                    s.note_sel = -1;
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
    }

    // ---- step sequencer (Team E): toggle a sixteenth on a pitch lane
    {
        let st = state.clone();
        ui.on_step_toggle(move |lane, step| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let (t, r) = (s.sel_track.max(0) as usize, s.sel_region.max(0) as usize);
                let pitches = step_pitches(&s.project, t as i32, r as i32);
                let Some(&pitch) = pitches.get(lane.max(0) as usize) else {
                    return;
                };
                let at = step.max(0) as f32 * 0.25;
                let mut changed = false;
                if let Some(region) = s
                    .project
                    .tracks
                    .get_mut(t)
                    .and_then(|tr| tr.regions.get_mut(r))
                {
                    let existing = region
                        .notes
                        .iter()
                        .position(|n| n.pitch == pitch && (n.start - at).abs() < 0.125);
                    match existing {
                        Some(i) => {
                            region.notes.remove(i);
                            changed = true;
                        }
                        None => {
                            region.notes.push(crate::model::Note {
                                start: at,
                                len: 0.25,
                                pitch,
                                vel: 100,
                                muted: false,
                            });
                            changed = true;
                        }
                    }
                }
                if changed {
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
    }

    // ---- mix groups (Team C): the strip's GRP row cycles None and the project's groups,
    // making a group the first time it is needed.
    {
        let st = state.clone();
        ui.on_group_cycle(move |strip| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if s.project.groups.is_empty() {
                    let name = format!("Group {}", s.project.groups.len() + 1);
                    s.project.groups.push(crate::model::MixGroup::new(name));
                }
                let count = s.project.groups.len();
                if let Some(t) = s.project.tracks.get_mut(ti(strip)) {
                    let current = t.group.map_or(-1, |g| g as i32);
                    let next = (current + 1) % (count as i32 + 1);
                    t.group = if next == 0 {
                        None
                    } else {
                        Some((next - 1) as usize)
                    };
                }
                s.tracks_dirty = true;
                s.history.record(&s.project);
            }
        });
    }

    // ---- mix groups editor (Team C)
    {
        let st = state.clone();
        ui.on_open_groups(move || {
            let mut s = st.borrow_mut();
            // The egui app's own Groups window.
            if let Some(app) = s.app.as_mut() {
                app.ui.show_groups = true;
                return;
            }
            if s.groups_window.is_none() {
                let Ok(w) = GroupsWindow::new() else { return };
                apply_look_groups(&w, s.look);
                let st2 = st.clone();
                let ww = w.as_weak();
                w.on_toggle(move |group, attr| {
                    if let Ok(mut guard) = st2.try_borrow_mut() {
                        let s = &mut *guard;
                        if let Some(g) = s.project.groups.get_mut(group.max(0) as usize) {
                            match attr {
                                0 => g.volume = !g.volume,
                                1 => g.pan = !g.pan,
                                2 => g.mute = !g.mute,
                                _ => g.solo = !g.solo,
                            }
                        }
                        if let Some(w) = ww.upgrade() {
                            fill_groups(&w, &s.project);
                        }
                        s.history.record(&s.project);
                    }
                });
                let st3 = st.clone();
                let ww3 = w.as_weak();
                w.on_add_group(move || {
                    if let Ok(mut guard) = st3.try_borrow_mut() {
                        let s = &mut *guard;
                        if s.project.groups.len() < crate::model::MAX_GROUPS {
                            let name = format!("Group {}", s.project.groups.len() + 1);
                            s.project.groups.push(crate::model::MixGroup::new(name));
                            if let Some(w) = ww3.upgrade() {
                                fill_groups(&w, &s.project);
                            }
                            s.tracks_dirty = true;
                            s.history.record(&s.project);
                        }
                    }
                });
                s.groups_window = Some(w);
            }
            if let Some(w) = &s.groups_window {
                fill_groups(w, &s.project);
                let _ = w.show();
            }
        });
    }

    // ---- an insert's power button: one click bypasses it (the original strip's power)
    {
        let st = state.clone();
        ui.on_insert_bypass(move |strip, slot| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                apply_insert_action(&mut s.project, strip, slot.max(0) as usize, 0);
                s.tracks_dirty = true;
                s.history.record(&s.project);
            }
        });
    }

    // ---- insert rows: a vertical drag on a faceplate moves the insert up or down
    {
        let st = state.clone();
        ui.on_insert_move(move |strip, slot, steps| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                // The Stereo Out is strip -1 (it used to move track 1's inserts instead).
                let i = if strip < 0 { crate::mixer::MASTER_STRIP } else { strip as usize };
                let k = slot.max(0) as usize;
                let count = if strip < 0 {
                    s.project.master_inserts.len()
                } else {
                    s.project.tracks.get(i).map_or(0, |t| t.inserts.len())
                };
                if k >= count || steps == 0 {
                    return;
                }
                // `move_insert` takes the slot it goes in *before*: one past the target going down.
                let target = (k as i32 + steps).clamp(0, count as i32 - 1) as usize;
                let before = if target > k { target + 1 } else { target };
                let mut spare = crate::mixer::MixerView::default();
                let view = match s.app.as_mut() {
                    Some(app) => &mut app.ui.mixer,
                    None => &mut spare,
                };
                // Its automation lanes go with it (the swap left them on the old slot).
                let Some((_, dest)) = crate::mixer::move_insert(&mut s.project, view, (i, k), (i, before), false) else {
                    return;
                };
                if dest != k {
                    // The faces open on the slots that moved are closed (their knobs are wired to
                    // a slot number); they reopen on the right insert with their face kept.
                    let (lo, hi) = (k.min(dest), k.max(dest));
                    s.k_windows.retain(|w| {
                        let keep = w.strip != strip || w.slot < lo || w.slot > hi;
                        if !keep {
                            let _ = w.window.hide();
                        }
                        keep
                    });
                    let faces: Vec<_> = s.k_faces.keys().filter(|(t, _)| *t == strip).copied().collect();
                    let moved_face = s.k_faces.remove(&(strip, k));
                    for key in faces {
                        if key.1 >= lo && key.1 <= hi && key.1 != k {
                            s.k_faces.remove(&key);
                        }
                    }
                    if let Some(f) = moved_face {
                        s.k_faces.insert((strip, dest), f);
                    }
                    s.tracks_dirty = true;
                    s.history.record(&s.project);
                }
            }
        });
    }

    // ---- insert menus (Team C): right-click an insert picture in the mixer
    {
        let st = state.clone();
        ui.on_insert_menu(move |strip, slot| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let slot = Some(slot.max(0) as usize);
                let at = egui::pos2(s.click_pos.0, s.click_pos.1);
                s.slot_popup = Some(SlotPopup { strip, slot, at, search: String::new(), frames: 0 });
            }
        });
        let st = state.clone();
        ui.on_insert_action(move |slot, action| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                if let Some((strip, _)) = s.insert_menu {
                    apply_insert_action(&mut s.project, strip, slot.max(0) as usize, action);
                    s.history.record(&s.project);
                    s.insert_menu = None;
                }
            }
        });
    }

    // ---- the strip's EQ and Compressor slots (egui mixer `open_or_insert`): open the strip's
    // Channel EQ / compressor, inserting the stock one when the strip has none.
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_open_or_insert(move |strip, which| {
            let kind = if which == 0 { prowave_engine::FxKind::ChannelEq } else { prowave_engine::FxKind::Compressor };
            let slot = {
                let Ok(mut guard) = st.try_borrow_mut() else { return };
                let s = &mut *guard;
                let Some(t) = s.project.tracks.get_mut(ti(strip)) else { return };
                let same = |k: prowave_engine::FxKind| {
                    k == kind
                        || (kind == prowave_engine::FxKind::ChannelEq && k == prowave_engine::FxKind::MultiEq)
                        || (kind == prowave_engine::FxKind::Compressor && crate::model::is_compressor(k))
                };
                match t.inserts.iter().position(|fx| same(fx.kind)) {
                    Some(k) => k,
                    None => {
                        if t.inserts.len() >= prowave_engine::MAX_INSERTS {
                            return;
                        }
                        t.inserts.push(crate::model::Insert::new(kind));
                        let k = t.inserts.len() - 1;
                        s.history.record(&s.project);
                        s.tracks_dirty = true;
                        k
                    }
                }
            };
            if let Some(m) = weak.upgrade() {
                m.invoke_open_plug(strip, slot as i32);
            }
        });
    }

    // ---- insert picker (Team F): the empty slot's plus adds a stock effect
    {
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_add_insert(move |strip| {
            let mut s = st.borrow_mut();
            // The original picker: manufacturers, then their plug-ins, as the egui slot menu.
            if strip > -1000 {
                let at = egui::pos2(s.click_pos.0, s.click_pos.1);
                s.slot_popup = Some(SlotPopup { strip, slot: None, at, search: String::new(), frames: 0 });
                return;
            }
            let name = if strip < 0 {
                "Stereo Out".to_string()
            } else {
                s.project
                    .tracks
                    .get(strip as usize)
                    .map_or(String::new(), |t| t.name.clone())
            };
            if s.picker.is_none() {
                let Ok(w) = InsertPickerWindow::new() else { return };
                apply_look_picker(&w, s.look);
                // The picker offers the stock effects, then the hosted plug-ins the scan found
                // (effects only: an instrument belongs on a track, not in an FX slot).
                let mut items: Vec<PickerItem> = stock_kinds()
                    .into_iter()
                    .map(PickerItem::Stock)
                    .collect();
                let mut hosted: Vec<crate::hosted_plugins::PluginInfo> =
                    crate::hosted_plugins::catalog()
                        .into_iter()
                        .filter(|p| !p.instrument)
                        .collect();
                hosted.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                items.extend(hosted.into_iter().map(PickerItem::Hosted));
                let names: Vec<slint::SharedString> = items
                    .iter()
                    .map(|item| match item {
                        PickerItem::Stock(k) => slint::SharedString::from(k.name()),
                        PickerItem::Hosted(p) => slint::SharedString::from(p.name.clone()),
                    })
                    .collect();
                s.picker_items = items;
                w.set_names(ModelRc::new(VecModel::from(names)));
                let st2 = st.clone();
                let weak2 = weak.clone();
                let ww = w.as_weak();
                w.on_choose(move |index| {
                    let mut guard = st2.borrow_mut();
                    let s = &mut *guard;
                    let Some(strip) = s.picker_strip else { return };
                    let Some(item) = s.picker_items.get(index.max(0) as usize).cloned() else {
                        return;
                    };
                    let inserts = if strip < 0 {
                        &mut s.project.master_inserts
                    } else {
                        match s.project.tracks.get_mut(strip as usize) {
                            Some(t) => &mut t.inserts,
                            None => return,
                        }
                    };
                    if inserts.len() >= prowave_engine::MAX_INSERTS {
                        return;
                    }
                    let insert = match item {
                        PickerItem::Stock(kind) => crate::model::Insert::new(kind),
                        PickerItem::Hosted(info) => {
                            crate::model::Insert::new_hosted(crate::hosted_plugins::add(&info, None))
                        }
                    };
                    inserts.push(insert);
                    let slot = inserts.len() as i32 - 1;
                    s.history.record(&s.project);
                    if let Some(w) = ww.upgrade() {
                        let _ = w.hide();
                    }
                    s.picker = None;
                    s.picker_strip = None;
                    drop(guard);
                    if let Some(ui) = weak2.upgrade() {
                        ui.invoke_open_plug(strip, slot as i32);
                    }
                });
                s.picker = Some(w);
            }
            s.picker_strip = Some(strip);
            if let Some(w) = &s.picker {
                w.set_strip_name(name.into());
                let _ = w.show();
            }
        });
    }

    // ---- the Stereo Field: which track's wedge is nearest the pointer (by angle, then length)
    {
        let st = state.clone();
        ui.on_field_pick(move |x, y, w, h| {
            let Ok(s) = st.try_borrow() else { return -1 };
            let dx = x / w.max(1.0) * 92.0 - 46.0;
            let dy = 52.0 - y / h.max(1.0) * 56.0;
            let ang = dx.atan2(dy.max(1.0)).to_degrees();
            let mut best: Option<(i32, f32)> = None;
            for (i, t) in s.project.tracks.iter().enumerate() {
                if matches!(t.kind, TrackKind::Folder) {
                    continue;
                }
                let dir = (t.pan.clamp(-1.0, 1.0) * 80.0).clamp(-80.0, 80.0);
                let d = (ang - dir).abs();
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((i as i32, d));
                }
            }
            best.filter(|(_, d)| *d < 25.0).map_or(-1, |(i, _)| i)
        });
    }

    // ---- rename a track from its strip's name plate (double-click)
    {
        let st = state.clone();
        let st2 = state.clone();
        ui.on_strip_reorder(move |strip, delta| {
            let Ok(mut guard) = st2.try_borrow_mut() else { return };
            let s = &mut *guard;
            if strip < 0 || delta == 0 {
                return;
            }
            // The strips in the order the mixer shows them (folders have none).
            let order: Vec<usize> = (0..s.project.tracks.len())
                .filter(|&i| !matches!(s.project.tracks[i].kind, TrackKind::Folder))
                .collect();
            let from = strip as usize;
            let Some(pos) = order.iter().position(|&i| i == from) else { return };
            let target = (pos as i32 + delta).clamp(0, order.len() as i32 - 1) as usize;
            if target == pos {
                return;
            }
            let other = order[target];
            // Moving right: past the strip it lands on (and anything nested under it).
            let to = if target > pos { s.project.folder_end(other) } else { other };
            if let Some(new) = s.project.move_track(from, to) {
                s.project.selected_track = new;
                s.history.record(&s.project);
                s.tracks_dirty = true;
            }
        });
        ui.on_strip_rename(move |strip, name| {
            if let Ok(mut guard) = st.try_borrow_mut() {
                let s = &mut *guard;
                let name = name.trim();
                if let (Some(t), false) = (s.project.tracks.get_mut(ti(strip)), name.is_empty()) {
                    t.name = name.to_string();
                    s.history.record(&s.project);
                    s.tracks_dirty = true;
                }
            }
        });
    }

    // ---- the egui strip controls the round-3 strip keeps (Setting, A, Input, Output, Group,
    // Automation, format, Freeze, Bnc): they run the egui mixer's own code.
    {
        let st = state.clone();
        ui.on_strip_slot(move |strip, which, x, y, w, h| {
            if strip < 0 {
                return;
            }
            if let Ok(mut s) = st.try_borrow_mut() {
                s.strip_widget = Some(StripWidget {
                    strip: strip as usize,
                    which,
                    rect: egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)),
                    frames: 0,
                    opened: false,
                });
            }
        });
        let st = state.clone();
        let weak = ui.as_weak();
        ui.on_strip_auto_gain(move |strip| {
            let Ok(mut guard) = st.try_borrow_mut() else { return };
            let s = &mut *guard;
            let Some(app) = s.app.as_mut() else { return };
            crate::mixer::auto_gain(&mut s.project, &mut app.ui.mixer, strip.max(0) as usize);
            if let Some(note) = app.ui.mixer.notice.take() {
                if let Some(ui) = weak.upgrade() {
                    ui.set_status(note.into());
                }
            }
            s.history.record(&s.project);
            s.tracks_dirty = true;
        });
        let st = state.clone();
        ui.on_strip_freeze(move |strip| {
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(app) = s.app.as_mut() {
                    app.ui.mixer.freeze_cmd = Some((strip.max(0) as usize, crate::freeze::FreezeCmd::Toggle));
                }
            }
        });
        let st = state.clone();
        ui.on_strip_format(move |strip| {
            use crate::channel_format::ChannelFormat;
            let Ok(mut guard) = st.try_borrow_mut() else { return };
            let s = &mut *guard;
            let flip = |f: ChannelFormat| match f {
                ChannelFormat::Mono => ChannelFormat::Stereo,
                ChannelFormat::Stereo => ChannelFormat::Mono,
            };
            if strip < 0 {
                let f = s.project.master_format();
                s.project.output_format = Some(flip(f));
            } else if let Some(t) = s.project.tracks.get_mut(strip as usize) {
                if let Some(f) = t.channel_format() {
                    t.format = Some(flip(f));
                }
            }
            s.history.record(&s.project);
            s.tracks_dirty = true;
        });
        let st = state.clone();
        ui.on_strip_bounce(move || {
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(app) = s.app.as_mut() {
                    app.ui.bounce_cmd = true;
                }
            }
        });
    }

    // ---- the egui layer on the GPU: drawn with egui_glow in Slint's OpenGL context, after
    // Slint's scene, so the original windows are as quick as they were in the egui app.
    {
        let gl = state.borrow().gl.clone();
        let weak = ui.as_weak();
        let _ = ui.window().set_rendering_notifier(move |rs, api| {
            use slint::{GraphicsAPI, RenderingState};
            match rs {
                RenderingState::RenderingSetup => {
                    if let GraphicsAPI::NativeOpenGL { get_proc_address } = api {
                        let ctx = unsafe { glow::Context::from_loader_function_cstr(|name| get_proc_address(name)) };
                        match egui_glow::Painter::new(std::sync::Arc::new(ctx), "", None, false) {
                            Ok(p) => gl.borrow_mut().painter = Some(p),
                            Err(e) => eprintln!("egui layer: no OpenGL painter ({e}); drawing on the CPU"),
                        }
                    }
                }
                RenderingState::AfterRendering => {
                    let Some(ui) = weak.upgrade() else { return };
                    let size = ui.window().size();
                    let mut g = gl.borrow_mut();
                    let GlOverlay { painter, prims, textures, ppp } = &mut *g;
                    if let Some(p) = painter.as_mut() {
                        p.paint_and_update_textures([size.width, size.height], *ppp, prims, textures);
                        *textures = egui::TexturesDelta::default();
                    }
                }
                RenderingState::RenderingTeardown => {
                    if let Some(mut p) = gl.borrow_mut().painter.take() {
                        p.destroy();
                    }
                }
                _ => {}
            }
        });
    }

    // ---- the egui control bar's buttons (transport.rs), on the Slint top bar
    {
        let st = state.clone();
        ui.on_ui_cmd(move |cmd| {
            let Ok(mut guard) = st.try_borrow_mut() else { return };
            let s = &mut *guard;
            let p = &mut s.project;
            let Some(app) = s.app.as_mut() else { return };
            let u = &mut app.ui;
            match cmd.as_str() {
                "library" => u.show_library = !u.show_library,
                "inspector" => u.show_inspector = !u.show_inspector,
                "help" => u.show_quick_help = !u.show_quick_help,
                "toolbar" => u.show_toolbar = !u.show_toolbar,
                "light" => u.light_menus = !u.light_menus,
                "lists" => u.show_lists = !u.show_lists,
                "notes" => u.show_notes = !u.show_notes,
                "loops" => u.browser.toggle(crate::file_browser::Tab::Loops),
                "files" => u.browser.toggle(crate::file_browser::Tab::Files),
                "rew" => {
                    let bar = p.beats_to_bar(p.position_beats);
                    let back = if bar.fract() < 1e-6 { bar - 1.0 } else { bar.floor() };
                    p.position_beats = p.bar_to_beats(back.max(0.0));
                }
                "ff" => p.position_beats = p.next_bar_start(p.position_beats),
                "start" => p.position_beats = 0.0,
                "play" => p.playing = !p.playing,
                "rec" => {
                    p.recording = !p.recording;
                    if p.recording {
                        p.playing = true;
                    }
                }
                "capture" => u.capture_cmd = true,
                "cycle" => p.cycle = !p.cycle,
                "countin" => p.count_in = !p.count_in,
                "metronome" => p.metronome = !p.metronome,
                _ => {}
            }
            if let Some(h) = s.overlay.as_mut() {
                h.mark_dirty();
            }
        });
    }

    // ---- the egui layer's input (embed.rs)
    {
        ui.set_menubar_h(crate::embed::menubar_height());
        ui.set_lcd_w(crate::transport::LCD_WIDTH);
        let st = state.clone();
        ui.on_egui_pointer(move |kind, x, y, button, sh, c, m, a| {
            if kind != 0 && std::env::var_os("PROWAVE_KEYLOG").is_some() { eprintln!("PTRLOG {kind} {x} {y} {button} busy={}", st.try_borrow_mut().is_err()); }
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(h) = s.overlay.as_mut() {
                    h.pointer(kind, x, y, button, egui_mods(sh, c, m, a));
                }
            }
        });
        let st = state.clone();
        ui.on_egui_wheel(move |dx, dy, sh, c, m, a| {
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(h) = s.overlay.as_mut() {
                    h.wheel(dx, dy, egui_mods(sh, c, m, a));
                }
            }
        });
        let st = state.clone();
        ui.on_egui_key(move |text, pressed, sh, c, m, a| {
            if std::env::var_os("PROWAVE_KEYLOG").is_some() { eprintln!("KEYLOG {:?} {pressed}", text.as_str()); }
            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(h) = s.overlay.as_mut() {
                    h.key(text.as_str(), pressed, egui_mods(sh, c, m, a));
                    return true;
                }
            }
            false
        });
    }

    // ---- the frame loop: push to the engine, pull the playhead and the meters back
    let strips = Rc::new(VecModel::<StripData>::default());
    ui.set_strips(ModelRc::from(strips.clone()));
    let insp = Rc::new(VecModel::<StripData>::default());
    ui.set_insp_strips(ModelRc::from(insp.clone()));
    // The inspector's channel strips are the R3 Strip in this window (drawn over the egui
    // inspector's spot for them).
    crate::inspector::SLINT_STRIPS.store(true, std::sync::atomic::Ordering::Relaxed);
    let timer = Timer::default();
    {
        let st = state.clone();
        let weak = ui.as_weak();
        let mut last = std::time::Instant::now();
        let mut last_selected = 0;
        timer.start(TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
            let Some(ui) = weak.upgrade() else { return };
            note_main(&ui);
            let now = std::time::Instant::now();
            let dt = now.duration_since(last).as_secs_f64();
            last = now;
            let mut guard = st.borrow_mut();
            let s = &mut *guard;
            // `--bench` / `--bench-song`: wire them once (the overlay attaches them to the
            // embedded egui app later); the play probe opens its project here, through the
            // same path a double-clicked project takes.
            if !s.bench_wired {
                s.bench_wired = true;
                let args: Vec<String> = std::env::args().collect();
                if let Some(i) = args.iter().position(|a| a == "--bench") {
                    s.bench_out = args.get(i + 1).cloned();
                }
                if let Some(i) = args.iter().position(|a| a == "--bench-song") {
                    if let Some(path) = args.get(i + 1).cloned() {
                        s.bench_song = true;
                        // The import runs from a one-shot timer; hold the loading panel up
                        // from this tick on so the probe is not attached to the demo project.
                        s.loading_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(90));
                        begin_open(&st, &ui, std::path::PathBuf::from(path));
                    }
                }
            }
            // The loading panel: the project's plug-ins starting, one by one.
            if let Some(until) = s.loading_until {
                let (done, total, now) = crate::hosted_plugins::load_progress();
                if done >= total || std::time::Instant::now() > until {
                    s.loading_until = None;
                    ui.set_loading_on(false);
                } else {
                    ui.set_loading_on(true);
                    ui.set_loading_title(format!("Loading plug-ins \u{2014} {done} of {total}").into());
                    ui.set_loading_detail(now.unwrap_or_default().into());
                    ui.set_loading_frac(done as f32 / total.max(1) as f32);
                }
            }
            // An Import Report row's "Show track": select that track here.
            if let Some(name) = REPORT_SHOW_TRACK.with(|r| r.borrow_mut().take()) {
                if let Some(i) = s.project.tracks.iter().position(|t| t.name == name) {
                    s.project.selected_track = i;
                    s.tracks_dirty = true;
                    ui.set_selected(i as i32);
                    let _ = ui.show();
                }
            }
            // The egui app's frame: it syncs the engine, runs the transport, MIDI, recording,
            // file commands and every egui window (embed.rs).
            let insp_before = crate::inspector::STRIPS_RECT
                .lock()
                .map(|mut r| r.take())
                .unwrap_or(None);
            let app_ran = run_overlay(s, &ui);
            if !app_ran {
                // No egui frame this tick: keep last tick's spot.
                if let Ok(mut r) = crate::inspector::STRIPS_RECT.lock() {
                    *r = insp_before;
                }
            }
            if let Some(sync) = s.sync.as_ref() {
                // `take_callback_stats` reads AND resets: the benchmark's probe owns the
                // counters while a run measures, so the health logger must not drain them
                // (it was reading half the run and reporting different maxima than the bench).
                if !s.bench_song {
                    s.health.tick(sync, s.project.playing);
                }
            }
            let n = s.project.tracks.len();
            let lv = match s.sync.as_mut() {
                Some(sync) => {
                    if !app_ran {
                        sync.sync(&mut s.project);
                        // Effect settings go to the engine at once, as the egui window does.
                        sync.sync_effects(&s.project);
                    }
                    Levels {
                        peaks: sync.track_meters(n),
                        rms: sync.track_rms(n),
                        width: sync.track_width(n),
                        gr: sync.gain_reduction(n),
                        master: sync.master_peaks(),
                        master_gr: sync.master_fx_meters().0,
                    }
                }
                None => {
                    if s.project.playing && !app_ran {
                        let map = s.project.tempo_map();
                        s.project.position_beats = map.advance(s.project.position_beats, dt);
                    }
                    Levels { peaks: vec![], rms: vec![], width: vec![], gr: vec![], master: (0.0, 0.0), master_gr: 0.0 }
                }
            };
            // Auto Gain's measurement, as the egui mixer keeps it (mixer.rs).
            if let Some(app) = s.app.as_mut() {
                let v = &mut app.ui.mixer;
                v.auto_hold_db.resize(s.project.tracks.len(), -120.0);
                for (i, &(l, r)) in lv.rms.iter().enumerate().take(s.project.tracks.len()) {
                    let db = crate::mixer::lin_to_db(l.max(r));
                    let hold = &mut v.auto_hold_db[i];
                    *hold = (*hold - 0.02).max(db);
                }
                crate::mixer::auto_gain_feed(&mut s.project, v, &lv.rms);
                if std::mem::take(&mut v.auto_gain_applied) {
                    if let Some(note) = v.notice.take() {
                        ui.set_status(note.into());
                    }
                    s.history.record(&s.project);
                    s.tracks_dirty = true;
                }
            }
            // Open Channel EQ faces follow the project (automation, bypass from the strip).
            let mut e = 0;
            while e < s.eq_windows.len() {
                let (strip, slot) = (s.eq_windows[e].strip, s.eq_windows[e].slot);
                if !s.eq_windows[e].window.window().is_visible() {
                    s.eq_windows.remove(e);
                    continue;
                }
                match insert_ref(&s.project, strip, slot) {
                    Some(fx) => {
                        let ui = s.eq_windows[e].ui.clone();
                        refresh_eq(&s.eq_windows[e].window, fx, &ui.borrow(), s.sample_rate);
                        e += 1;
                    }
                    None => {
                        s.eq_windows.remove(e);
                    }
                }
            }
            // A bounce stops when the transport reaches its end; then the file is written.
            if s.bounce.is_some() {
                let done = !s
                    .bounce
                    .as_ref()
                    .is_some_and(|b| b.poll(&s.project));
                if done {
                    let finished = s.bounce.take();
                    if let Some(bounce) = finished {
                        let result = match s.sync.as_mut() {
                            Some(sync) => bounce.finish(&mut sync.engine, &mut s.project, true),
                            None => Ok(None),
                        };
                        if let Some(sync) = s.sync.as_mut() {
                            sync.set_live_suspended(false);
                        }
                        let message = match result {
                            Ok(Some(f)) => format!("bounced {}", f.path.display()),
                            Ok(None) => "bounce stopped".to_string(),
                            Err(e) => e,
                        };
                        ui.set_status(message.into());
                    }
                }
            }
            // Open Tube faces follow the project.
            let mut t = 0;
            while t < s.tube_windows.len() {
                let (strip, slot) = (s.tube_windows[t].strip, s.tube_windows[t].slot);
                if !s.tube_windows[t].window.window().is_visible() {
                    s.tube_windows.remove(t);
                    continue;
                }
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_tube(&s.tube_windows[t].window, fx);
                }
                t += 1;
            }
            // Open Console faces follow the project.
            let mut c = 0;
            while c < s.console_windows.len() {
                let (strip, slot) = (s.console_windows[c].strip, s.console_windows[c].slot);
                if !s.console_windows[c].window.window().is_visible() {
                    s.console_windows.remove(c);
                    continue;
                }
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_console(&s.console_windows[c].window, fx);
                }
                c += 1;
            }
            // The groups editor follows the project and forgets itself when closed.
            if let Some(w) = &s.groups_window {
                if !w.window().is_visible() {
                    s.groups_window = None;
                } else {
                    fill_groups(w, &s.project);
                }
            }
            // Open Opto faces follow the project.
            let mut o = 0;
            while o < s.opto_windows.len() {
                let (strip, slot) = (s.opto_windows[o].strip, s.opto_windows[o].slot);
                if !s.opto_windows[o].window.window().is_visible() {
                    s.opto_windows.remove(o);
                    continue;
                }
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_opto(&s.opto_windows[o].window, fx);
                }
                o += 1;
            }
            // Open FET faces follow the project.
            let mut f = 0;
            while f < s.fet_windows.len() {
                let (strip, slot) = (s.fet_windows[f].strip, s.fet_windows[f].slot);
                if !s.fet_windows[f].window.window().is_visible() {
                    s.fet_windows.remove(f);
                    continue;
                }
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_fet(&s.fet_windows[f].window, fx);
                }
                f += 1;
            }
            // Open plate faces follow the project (automation moves their values).
            let mut p = 0;
            while p < s.plate_windows.len() {
                let (strip, slot) = (s.plate_windows[p].strip, s.plate_windows[p].slot);
                if !s.plate_windows[p].window.window().is_visible() {
                    s.plate_windows.remove(p);
                    continue;
                }
                if let Some(fx) = insert_ref(&s.project, strip, slot) {
                    refresh_plate(&s.plate_windows[p].window, fx);
                }
                p += 1;
            }
            // A picker the user closed is forgotten (the strip it aimed at too).
            if s.picker
                .as_ref()
                .is_some_and(|w| !w.window().is_visible())
            {
                s.picker = None;
                s.picker_strip = None;
            }
            // Open Compressor faces: their meters come from the strip's levels.
            let mut c = 0;
            while c < s.comp_windows.len() {
                let (strip, slot) = (s.comp_windows[c].strip, s.comp_windows[c].slot);
                if !s.comp_windows[c].window.window().is_visible() {
                    s.comp_windows.remove(c);
                    continue;
                }
                match insert_ref(&s.project, strip, slot) {
                    Some(fx) => {
                        let w = &s.comp_windows[c].window;
                        refresh_comp(w, fx);
                        let (peak, gr_db) = if strip < 0 {
                            (lv.master.0.max(lv.master.1), 0.0)
                        } else {
                            let i = strip as usize;
                            let p = lv.peaks.get(i).copied().unwrap_or((0.0, 0.0));
                            (
                                p.0.max(p.1),
                                lv.gr.get(i).copied().unwrap_or(0.0),
                            )
                        };
                        let makeup = 10f32.powf(fx.params[4] / 20.0);
                        w.set_in_peak(peak.clamp(0.0, 1.0) as f32);
                        w.set_out_peak((peak * makeup).clamp(0.0, 1.0) as f32);
                        let gr_norm = (gr_db / 60.0).clamp(0.0, 1.0) as f32;
                        w.set_gr(gr_norm);
                        // Keep ~four seconds of reduction (60 Hz ticks) and redraw the trace.
                        let out_lin = (peak * makeup).clamp(0.0, 1.0);
                        if let Some(entry) = s.comp_windows.get_mut(c) {
                            entry.levels.push((peak.clamp(0.0, 1.0), out_lin));
                            if entry.levels.len() > 240 {
                                entry.levels.remove(0);
                            }
                            // Level shapes, symmetric around the middle line, on a dB scale so
                            // quiet material still shows (−60 dB at the middle, 0 dB at the edge).
                            let k = entry.window.get_disp_vh().max(1.0) / 100.0;
                            let shape = |pick: fn(&(f32, f32)) -> f32, levels: &[(f32, f32)]| {
                                let n = levels.len();
                                if n < 2 {
                                    return String::new();
                                }
                                let h = |v: f32| ((20.0 * v.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) * 48.0;
                                let mut top = String::with_capacity(n * 14);
                                let mut bottom = Vec::with_capacity(n);
                                for (i, l) in levels.iter().enumerate() {
                                    let x = 100.0 * i as f32 / (n - 1) as f32;
                                    let a = h(pick(l));
                                    top.push_str(&format!("{} {x:.1} {:.1}", if i == 0 { "M" } else { " L" }, (50.0 - a) * k));
                                    bottom.push(format!(" L {x:.1} {:.1}", (50.0 + a) * k));
                                }
                                bottom.reverse();
                                top.push_str(&bottom.concat());
                                top.push_str(" Z");
                                top
                            };
                            entry.window.set_in_path(shape(|l| l.0, &entry.levels).into());
                            entry.window.set_out_path(shape(|l| l.1, &entry.levels).into());
                            entry.trace.push(gr_norm);
                            if entry.trace.len() > 240 {
                                entry.trace.remove(0);
                            }
                            let n = entry.trace.len();
                            let mut path = String::with_capacity(n * 14);
                            for (i, v) in entry.trace.iter().enumerate() {
                                let x = if n > 1 {
                                    100.0 * i as f32 / (n - 1) as f32
                                } else {
                                    0.0
                                };
                                // From the top down, 20 dB across the display (round-3 board).
                                let y = (v.clamp(0.0, 1.0) * 300.0).min(100.0) * k;
                                if i == 0 {
                                    path.push_str(&format!("M {x:.1} {y:.1}"));
                                } else {
                                    path.push_str(&format!(" L {x:.1} {y:.1}"));
                                }
                            }
                            entry.window.set_trace_path(path.into());
                        }
                        c += 1;
                    }
                    None => {
                        s.comp_windows.remove(c);
                    }
                }
            }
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
            // Kardeaa faces: knobs follow their values, needles the engine's gain reduction.
            {
                let mut i = 0;
                while i < s.k_windows.len() {
                    if !s.k_windows[i].window.window().is_visible() || insert_ref(&s.project, s.k_windows[i].strip, s.k_windows[i].slot).is_none() {
                        s.k_windows.remove(i);
                        continue;
                    }
                    let k = &s.k_windows[i];
                    // The face keeps the picture's shape: a window stretched one way (by the
                    // user or the system) is brought back, so no dark bars show beside it.
                    {
                        let win = k.window.window();
                        let (sz, sf) = (win.size(), win.scale_factor().max(1.0));
                        let (w, h) = (sz.width as f32 / sf, sz.height as f32 / sf);
                        // The plate area is the window minus the 44 px header bar.
                        let want = (h - 44.0).max(1.0) * k.window.get_pw() / k.window.get_ph().max(1.0);
                        if h > 60.0 && (want - w).abs() > 2.0 {
                            win.set_size(slint::LogicalSize::new(want.round(), h));
                        }
                    }
                    // The header bar follows the insert: the face's power switch and the bar's
                    // both write the same bypass, so whichever was clicked wins here.
                    if let Some(fx) = insert_ref(&s.project, s.k_windows[i].strip, s.k_windows[i].slot) {
                        let kk = &s.k_windows[i];
                        let on = !fx.bypass;
                        if kk.window.get_power_on() != on { kk.window.set_power_on(on); }
                        let ag = auto_gain_param(fx.kind).map_or(false, |i| fx.params[i] >= 0.5);
                        if kk.window.get_auto_gain_on() != ag { kk.window.set_auto_gain_on(ag); }
                    }
                    let t = k.strip.max(0) as usize;
                    let gr = if k.strip < 0 { lv.master_gr } else { lv.gr.get(t).copied().unwrap_or(0.0) };
                    let (l, r) = if k.strip < 0 { (lv.master.0, lv.master.1) } else { lv.rms.get(t).copied().unwrap_or((0.0, 0.0)) };
                    let level_vu = 20.0 * l.max(r).max(1e-6).log10() + 18.0;
                    // Only rows that changed are written: every write repaints the face, and
                    // writing all of them each frame kept every open face redrawing at full rate
                    // (the CPU spike Traven heard with the faces open).
                    let ctl = k.window.get_ctls();
                    for (n, row) in k_controls_model(k, gr).into_iter().enumerate() {
                        if n < ctl.row_count() && ctl.row_data(n).as_ref() != Some(&row) { ctl.set_row_data(n, row); }
                    }
                    let nd = k.window.get_needles();
                    for (n, mut row) in k_needles_model(k, gr, level_vu).into_iter().enumerate() {
                        // A needle moves in steps of 0.25 degrees: finer is invisible.
                        row.angle = (row.angle * 4.0).round() / 4.0;
                        if n < nd.row_count() && nd.row_data(n).map_or(true, |o| (o.angle - row.angle).abs() > 0.01) { nd.set_row_data(n, row); }
                    }
                    i += 1;
                }
            }
            if ensure_aux_strips(&mut s.project) {
                s.tracks_dirty = true;
            }
            let rows = strips_model(s, &lv);
            // The inspector's pair: the selected track, and what it plays into (the Aux on its
            // output bus, or Stereo Out), as in Logic's inspector.
            {
                let rect = crate::inspector::STRIPS_RECT.lock().map(|r| *r).unwrap_or(None);
                match rect {
                    Some([x, y, w, h]) => {
                        let sel = s.project.selected_track.min(s.project.tracks.len().saturating_sub(1));
                        let dest: i32 = s
                            .project
                            .tracks
                            .get(sel)
                            .map(|t| t.output)
                            .filter(|bus| *bus > 0)
                            .and_then(|bus| {
                                (0..s.project.tracks.len())
                                    .find(|&i| s.project.aux_bus_of(i) == bus)
                            })
                            .map_or(-1, |i| i as i32);
                        let pick = |want: i32| rows.iter().find(|r| r.index == want).cloned();
                        let pair: Vec<StripData> = [pick(sel as i32), pick(dest)]
                            .into_iter()
                            .flatten()
                            .collect();
                        // The same: the inspector's two strips keep their model and their
                        // plates; only what changed is written.
                        if insp.row_count() != pair.len() {
                            insp.set_vec(pair);
                        } else {
                            for (k, row) in pair.into_iter().enumerate() {
                                if let Some(row) = strip_update(insp.row_data(k).as_ref(), row) {
                                    insp.set_row_data(k, row);
                                }
                            }
                        }
                        ui.set_insp_x(x);
                        ui.set_insp_y(y);
                        ui.set_insp_w(w);
                        ui.set_insp_h(h);
                    }
                    None => ui.set_insp_h(0.0),
                }
            }
            // Only strips that changed are written, and a strip's inserts and sends keep their
            // models when they are unchanged: a new model for a `for` makes Slint rebuild every
            // plate and knob in it, which dropped drags half-way and made the strips stutter.
            if strips.row_count() != rows.len() {
                strips.set_vec(rows);
            } else {
                for (k, row) in rows.into_iter().enumerate() {
                    if let Some(row) = strip_update(strips.row_data(k).as_ref(), row) {
                        strips.set_row_data(k, row);
                    }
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
            ui.set_metronome(s.project.metronome);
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
            // The waveform overviews fill on a background thread after import; a rebuild once a
            // second lets them appear without a selection change.
            s.wave_poll = s.wave_poll.wrapping_add(1);
            if s.wave_poll % 60 == 0 {
                s.tracks_dirty = true;
            }
            let sel = ui.get_selected().max(0) as usize;
            // The Slint tracks / piano models are not drawn while the egui app runs (its Tracks
            // area and editors are): no rebuild then.
            if s.app.is_none() && (sel != last_selected || s.tracks_dirty) {
                last_selected = sel;
                ui.set_tracks(tracks_model(&s.project, sel));
                let (notes, beats, low, high, name) =
                    piano_model(&s.project, s.sel_track, s.sel_region, s.note_sel);
                ui.set_piano_notes(ModelRc::new(VecModel::from(notes)));
                ui.set_piano_beats(beats);
                ui.set_piano_low(low);
                ui.set_piano_high(high);
                ui.set_piano_name(name.into());
                let (rows, steps, _) = step_rows(&s.project, s.sel_track, s.sel_region);
                ui.set_step_rows(ModelRc::new(VecModel::from(rows)));
                ui.set_step_count(steps);
                if let Some(settings) = &s.settings {
                    fill_general(settings, &s);
                }
                s.tracks_dirty = false;
            }
            let pending_face = s.pending_face.take();
            drop(guard);
            if let Some((strip, slot)) = pending_face {
                // Through on_open_plug, so the Kardeaa branch is the one place that opens faces.
                ui.invoke_open_plug(strip, slot as i32);
            }
        });
    }
    // `--slint-shot <png>`: one frame, saved, then quit. Used to compare a screen against the
    // round-3 boards in both Horizon and Classic (and the Dark, Light and Black palettes).
    // `PROWAVE_SLINT_OPEN=settings`: open the Settings window before the shot, so Team F's
    // boards can be checked without a hand on the mouse.
    let open = std::env::var("PROWAVE_SLINT_OPEN").ok();
    // `PROWAVE_SLINT_ADDKIND="<effect name>"`: append that stock effect to the first track
    // and open its face, so a face can be photographed without clicking through the mixer.
    if let Ok(name) = std::env::var("PROWAVE_SLINT_ADDKIND") {
        let want = name.trim().to_ascii_lowercase();
        if let Some(kind) = prowave_engine::FxKind::ALL
            .iter()
            .copied()
            .find(|k| k.name().eq_ignore_ascii_case(&want))
        {
            let slot = {
                let mut s = state.borrow_mut();
                s.project.tracks.get_mut(0).and_then(|track| {
                    (track.inserts.len() < prowave_engine::MAX_INSERTS).then(|| {
                        track.inserts.push(crate::model::Insert::new(kind));
                        track.inserts.len() as i32 - 1
                    })
                })
            };
            if let Some(slot) = slot {
                ui.invoke_open_plug(0, slot);
            }
        }
    }
    // `PROWAVE_SLINT_FADE=<track>:<region>:<in beats>:<out beats>`: give a region its fades, so
    // the ramps can be seen in a picture.
    if let Ok(spec) = std::env::var("PROWAVE_SLINT_FADE") {
        let mut parts = spec.split(':');
        let t: usize = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let r: usize = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let fin: f32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
        let fout: f32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
        if let Ok(mut s) = state.try_borrow_mut() {
            if let Some(region) = s.project.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
                region.params.fade_in = fin;
                region.params.fade_out = fout;
                s.tracks_dirty = true;
            }
        }
    }
    // `PROWAVE_SLINT_SELECT=<track>:<region>`: select a region for the shot.
    let select_shot = std::env::var("PROWAVE_SLINT_SELECT").ok();
    if let Some(spec) = select_shot.as_deref() {
        let mut parts = spec.split(':');
        let track: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let region: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        ui.invoke_select_region(track, region);
    }
    // `PROWAVE_SLINT_ROUTE=<strip>:output|send`: open the route picker for the shot.
    let route_shot = std::env::var("PROWAVE_SLINT_ROUTE").ok();
    if let Some(spec) = route_shot.as_deref() {
        let mut parts = spec.split(':');
        let strip: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let kind = match parts.next().map(str::trim) {
            Some("send") => RouteKind::Send,
            _ => RouteKind::Output,
        };
        open_route(&state, &ui.as_weak(), strip, kind);
    }
    // `PROWAVE_SLINT_ADD=<strip>`: open the insert picker for that strip for the shot.
    let add_shot = std::env::var("PROWAVE_SLINT_ADD").ok();
    if let Some(spec) = add_shot.as_deref() {
        let strip: i32 = spec.trim().parse().unwrap_or(0);
        ui.invoke_add_insert(strip);
    }
    // `PROWAVE_SLINT_MENU=<strip>:<slot>`: leave that insert's menu open for the shot.
    if let Ok(spec) = std::env::var("PROWAVE_SLINT_MENU") {
        let mut parts = spec.split(':');
        let strip: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let slot: usize = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        if let Ok(mut s) = state.try_borrow_mut() {
            s.insert_menu = Some((strip, slot));
        }
    }
    // `PROWAVE_SLINT_FX=<strip>:<slot>`: open that insert's face for the shot (Team D's QA).
    // `PROWAVE_SLINT_KARDEAA=1` (pictures): every track gets three Kardeaa units, each a
    // different face, so the mixer shows the mini faceplates the way the Black Mode board does.
    if std::env::var_os("PROWAVE_SLINT_KARDEAA").is_some() {
        let faces = crate::kardeaa::picker_faces();
        if !faces.is_empty() {
            let mut s = state.borrow_mut();
            for (i, t) in s.project.tracks.iter_mut().enumerate() {
                t.inserts.clear();
                for k in 0..3 {
                    let (kind, face, _) = &faces[(i * 3 + k) % faces.len()];
                    let mut fx = crate::model::Insert::new(*kind);
                    fx.face = *face;
                    t.inserts.push(fx);
                }
            }
        }
    }
    // `PROWAVE_SLINT_INSERT=<n>` (pictures): track 1's first insert becomes effect `n` of
    // `FxKind::ALL`, so `PROWAVE_SLINT_FX=0:0` opens that effect's window for its picture.
    if let Some(n) = std::env::var("PROWAVE_SLINT_INSERT").ok().and_then(|v| v.trim().parse::<usize>().ok()) {
        if let Some(kind) = prowave_engine::FxKind::ALL.get(n) {
            let mut s = state.borrow_mut();
            if let Some(t) = s.project.tracks.first_mut() {
                t.inserts.insert(0, crate::model::Insert::new(*kind));
            }
        }
    }
    // `PROWAVE_SLINT_MANY=<n>`: the first track gets n stock inserts (the 50-insert list's test).
    if let Some(n) = std::env::var("PROWAVE_SLINT_MANY").ok().and_then(|v| v.trim().parse::<usize>().ok()) {
        let mut s = state.borrow_mut();
        if let Some(t) = s.project.tracks.first_mut() {
            t.inserts.clear();
            for k in 0..n.min(prowave_engine::MAX_INSERTS) {
                let all = prowave_engine::FxKind::ALL;
                t.inserts.push(crate::model::Insert::new(all[k % all.len()]));
            }
        }
    }
    let fx_shot = std::env::var("PROWAVE_SLINT_FX").ok();
    let add_shot_for_face = std::env::var_os("PROWAVE_SLINT_ADDKIND").is_some();
    if let Some(spec) = fx_shot.as_deref() {
        let mut parts = spec.split(':');
        let strip: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let slot: i32 = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        ui.invoke_open_plug(strip, slot as i32);
        // Again once the egui layer is up (the stock faces are drawn in it): at start-up the
        // first call can come before it exists.
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(2500), move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_open_plug(strip, slot);
            }
        });
    }
    if let Ok(dock) = std::env::var("PROWAVE_SLINT_DOCK") {
        if let Ok(n) = dock.trim().parse::<i32>() {
            ui.set_dock(n);
        }
    }
    // `PROWAVE_SLINT_MIXER_FULL=1`: the mixer over the whole body, for the mixer board picture.
    if std::env::var_os("PROWAVE_SLINT_MIXER_FULL").is_some() {
        ui.set_dock(0);
        ui.set_show_mixer(true);
        ui.set_mixer_full(true);
    }
    if std::env::var_os("PROWAVE_SLINT_NO_DOCK").is_some() {
        ui.set_show_mixer(false);
    }
    if open.as_deref() == Some("menu") {
        ui.set_menu_open(true);
    }
    if open.as_deref() == Some("groups") {
        ui.invoke_open_groups();
    }
    if open.as_deref() == Some("settings") {
        ui.invoke_open_settings();
        if let Some(settings) = &state.borrow().settings {
            if let Ok(page) = std::env::var("PROWAVE_SLINT_SETTINGS_PAGE") {
                if let Ok(n) = page.trim().parse::<i32>() {
                    settings.set_page(n);
                }
            }
            fill_general(settings, &state.borrow());
        }
        if std::env::var("PROWAVE_SLINT_PAGE").as_deref() == Ok("audio") {
            if let Ok(s) = state.try_borrow() {
                if let Some(w) = s.settings.as_ref() {
                    w.set_page(2);
                }
            }
        }
    }
    if let Some(out) = shot {
        let weak = ui.as_weak();
        let shot_state = state.clone();
        let timer = Timer::default();
        let wait = std::env::var("PROWAVE_SLINT_SHOT_MS")
            .ok()
            .and_then(|ms| ms.trim().parse::<u64>().ok())
            .filter(|ms| *ms >= 100)
            .unwrap_or(900);
        timer.start(
            TimerMode::SingleShot,
            std::time::Duration::from_millis(wait),
            move || {
                let settings_shot = open.as_deref() == Some("settings");
                if let Ok(s) = shot_state.try_borrow() {
                    if settings_shot {
                        if let Some(w) = s.settings.as_ref() {
                            save_window_png(w.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                    }
                    if route_shot.is_some() {
                        if let Some(w) = s.route_picker.as_ref() {
                            save_window_png(w.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                    }
                    if add_shot.is_some() {
                        if let Some(w) = s.picker.as_ref() {
                            save_window_png(w.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                    }
                    if fx_shot.is_some() || add_shot_for_face {
                        if let Some(t) =
                            s.tube_windows.iter().find(|t| t.window.window().is_visible())
                        {
                            save_window_png(t.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(c) = s
                            .console_windows
                            .iter()
                            .find(|c| c.window.window().is_visible())
                        {
                            save_window_png(c.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(o) =
                            s.opto_windows.iter().find(|o| o.window.window().is_visible())
                        {
                            save_window_png(o.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(f) =
                            s.fet_windows.iter().find(|f| f.window.window().is_visible())
                        {
                            save_window_png(f.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(p) =
                            s.plate_windows.iter().find(|p| p.window.window().is_visible())
                        {
                            save_window_png(p.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(e) = s.eq_windows.iter().find(|e| e.window.window().is_visible())
                        {
                            save_window_png(e.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some(c) =
                            s.comp_windows.iter().find(|c| c.window.window().is_visible())
                        {
                            save_window_png(c.window.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                        if let Some((_, _, w)) =
                            s.fx_windows.iter().find(|(_, _, w)| w.window().is_visible())
                        {
                            save_window_png(w.window(), &out);
                            let _ = slint::quit_event_loop();
                            return;
                        }
                    }
                }
                if let Some(ui) = weak.upgrade() {
                    save_window_png(ui.window(), &out);
                }
                let _ = slint::quit_event_loop();
            },
        );
        // The timer lives in this scope; leaking it keeps it firing after the event loop starts.
        std::mem::forget(timer);
    }
    let started = std::time::Instant::now();
    match ui.run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("the Slint window stopped: {e}");
            start_log(&format!("the Slint window stopped after {:.1} s: {e}", started.elapsed().as_secs_f32()));
            // A renderer that fails at once: start again once on the other one.
            if started.elapsed().as_secs() < 20 && std::env::var_os("PROWAVE_RENDERER").is_none() {
                if let Ok(exe) = std::env::current_exe() {
                    start_log("starting again with renderer skia");
                    let args: Vec<_> = std::env::args_os().skip(1).collect();
                    if let Ok(status) = std::process::Command::new(exe).args(args).env("PROWAVE_RENDERER", "skia").status() {
                        return status.code().unwrap_or(1);
                    }
                }
            }
            1
        }
    }
}


// ---------------------------------------------------------------- original egui windows
// See src/egui_host.rs: the windows that keep their old look and behaviour run the egui code
// itself; Slint shows the picture and forwards the input.

fn egui_mods(shift: bool, ctrl: bool, meta: bool, alt: bool) -> egui::Modifiers {
    let mac = cfg!(target_os = "macos");
    egui::Modifiers {
        alt,
        ctrl,
        shift,
        mac_cmd: mac && meta,
        command: if mac { meta } else { ctrl },
    }
}

fn same_egui_kind(a: &EguiKind, b: &EguiKind) -> bool {
    match (a, b) {
        (EguiKind::Fx { strip: s1, slot: k1 }, EguiKind::Fx { strip: s2, slot: k2 }) => s1 == s2 && k1 == k2,
        (EguiKind::Picker { .. }, EguiKind::Picker { .. }) => true,
        _ => false,
    }
}

#[allow(dead_code)]
fn open_egui_window(st: &Rc<RefCell<State>>, s: &mut State, kind: EguiKind, title: String, w: f32, h: f32) {
    if let Some(e) = s.egui_wins.iter_mut().find(|e| same_egui_kind(&e.kind, &kind)) {
        // The picker follows the strip it was opened from.
        if let (EguiKind::Picker { strip, slot, .. }, EguiKind::Picker { strip: to, slot: to_slot, .. }) = (&mut e.kind, &kind) {
            *strip = *to;
            *slot = *to_slot;
        }
        e.host.mark_dirty();
        let _ = e.window.show();
        return;
    }
    let Ok(window) = EguiWindow::new() else { return };
    window.set_window_title(title.into());
    window.window().set_size(slint::LogicalSize::new(w, h));
    let id = s.egui_next_id;
    s.egui_next_id += 1;
    let with = move |st: &Rc<RefCell<State>>, f: &dyn Fn(&mut crate::egui_host::EguiHost)| {
        if let Ok(mut guard) = st.try_borrow_mut() {
            if let Some(e) = guard.egui_wins.iter_mut().find(|e| e.id == id) {
                f(&mut e.host);
            }
        }
    };
    let st1 = st.clone();
    window.on_pointer(move |kind, x, y, button, sh, c, m, a| {
        with(&st1, &|h| h.pointer(kind, x, y, button, egui_mods(sh, c, m, a)));
    });
    let st2 = st.clone();
    window.on_wheel(move |dx, dy, sh, c, m, a| {
        with(&st2, &|h| h.wheel(dx, dy, egui_mods(sh, c, m, a)));
    });
    let st3 = st.clone();
    window.on_key(move |text, pressed, sh, c, m, a| {
        with(&st3, &|h| h.key(text.as_str(), pressed, egui_mods(sh, c, m, a)));
    });
    let st4 = st.clone();
    window.window().on_close_requested(move || {
        if let Ok(mut guard) = st4.try_borrow_mut() {
            if let Some(e) = guard.egui_wins.iter_mut().find(|e| e.id == id) {
                e.close = true;
            }
        }
        slint::CloseRequestResponse::HideWindow
    });
    let ppp = window.window().scale_factor();
    let _ = window.show();
    s.egui_wins.push(EguiWin {
        id,
        kind,
        window,
        host: crate::egui_host::EguiHost::new(w, h, ppp),
        sized: false,
        close: false,
    });
}

/// One frame of every open egui window: run its drawing if something changed (input, an
/// animation, live meters while playing), show the picture, and apply what the user chose.
#[allow(dead_code)]
fn pump_egui(s: &mut State, lv: &Levels, main: &MainWindow) {
    if s.egui_wins.is_empty() {
        return;
    }
    let mut wins = std::mem::take(&mut s.egui_wins);
    let ui_state = s.egui_ui.get_or_insert_with(|| {
        crate::fx_ui::EMBEDDED_AT_ORIGIN.store(true, std::sync::atomic::Ordering::Relaxed);
        Box::new(crate::UiState::new())
    });
    let meters = crate::mixer::Meters {
        tracks: lv.peaks.clone(),
        track_rms: lv.rms.clone(),
        reduction: lv.gr.clone(),
        fx_input: Vec::new(),
        master_reduction: lv.master_gr,
        master_fx_input: 0.0,
        master: lv.master,
    };
    let bg = egui::Color32::from_rgb(12, 14, 19);
    let mut picks: Vec<(i32, Option<usize>, SlotAct)> = Vec::new();
    let playing = s.project.playing;
    for win in wins.iter_mut() {
        if win.close {
            continue;
        }
        let live = playing && matches!(win.kind, EguiKind::Fx { .. });
        if !(win.host.is_dirty() || live || !win.sized) {
            continue;
        }
        win.host.ppp = win.window.window().scale_factor().max(1.0);
        let project = &mut s.project;
        let buf = match &mut win.kind {
            EguiKind::Fx { strip, slot } => {
                let ti = if *strip < 0 { crate::mixer::MASTER_STRIP } else { *strip as usize };
                let slot = *slot;
                let mut still = true;
                let buf = win.host.run(bg, |ui| {
                    let ctx = ui.ctx().clone();
                    ui_state.mixer.fx_window = Some((ti, slot));
                    crate::fx_ui::show(&ctx, project, ui_state, &meters);
                    still = ui_state.mixer.fx_window == Some((ti, slot));
                });
                if !still {
                    win.close = true;
                }
                buf
            }
            EguiKind::Picker { strip, slot, search } => {
                let (strip, slot) = (*strip, *slot);
                let have = slot.and_then(|k| insert_ref(project, strip, k).copied());
                let count = if strip < 0 {
                    project.master_inserts.len()
                } else {
                    project.tracks.get(strip as usize).map_or(0, |t| t.inserts.len())
                };
                let mut act = None;
                let buf = win.host.run(bg, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::Frame::menu(ui.style()).show(ui, |ui| {
                            ui.set_min_width(170.0);
                            ui.set_max_width(260.0);
                            act = slot_menu(ui, have.as_ref(), slot.unwrap_or(0), count, search);
                        });
                    });
                });
                if let Some(a) = act {
                    picks.push((strip, slot, a));
                    win.close = true;
                }
                buf
            }
        };
        win.window.set_frame(slint::Image::from_rgba8_premultiplied(buf));
        if !win.sized {
            // Fit the OS window to what the egui code drew.
            win.sized = true;
            if matches!(win.kind, EguiKind::Fx { .. }) {
                let used = win.host.ctx.globally_used_rect();
                if used.is_finite() && used.width() > 50.0 {
                    let (w, h) = (used.max.x.ceil(), used.max.y.ceil());
                    win.host.resize(w, h);
                    win.window.window().set_size(slint::LogicalSize::new(w, h));
                    win.host.mark_dirty();
                }
            }
        }
    }
    for win in wins.iter() {
        if win.close {
            let _ = win.window.hide();
            if matches!(win.kind, EguiKind::Fx { .. }) {
                ui_state.mixer.fx_window = None;
            }
        }
    }
    wins.retain(|w| !w.close);
    s.egui_wins = wins;
    // What the slot menu chose, applied as the egui mixer did (InsertAct).
    for (strip, slot, act) in picks {
        let mut open = None;
        match act {
            SlotAct::Open => open = slot,
            SlotAct::Disable => {
                if let Some(fx) = slot.and_then(|k| insert_mut(&mut s.project, strip, k)) {
                    fx.disabled = !fx.disabled;
                }
            }
            SlotAct::Bypass => {
                if let Some(k) = slot {
                    apply_insert_action(&mut s.project, strip, k, 0);
                }
            }
            SlotAct::Remove => {
                if let Some(k) = slot {
                    apply_insert_action(&mut s.project, strip, k, 2);
                }
            }
            SlotAct::Move(d) => {
                if let Some(k) = slot {
                    apply_insert_action(&mut s.project, strip, k, if d < 0 { 3 } else { 4 });
                }
            }
            SlotAct::Pick(pick) => {
                let insert = match pick {
                    crate::plugin_picker::Pick::Effect(kind) => crate::model::Insert::new(kind),
                    crate::plugin_picker::Pick::Face(kind, face) => crate::model::Insert { face, ..crate::model::Insert::new(kind) },
                    crate::plugin_picker::Pick::Plugin(id) => crate::model::Insert::new_plugin(id),
                    crate::plugin_picker::Pick::Hosted(info) => {
                        crate::model::Insert::new_hosted(crate::hosted_plugins::add(&info, None))
                    }
                };
                let inserts = if strip < 0 {
                    &mut s.project.master_inserts
                } else {
                    match s.project.tracks.get_mut(strip as usize) {
                        Some(t) => &mut t.inserts,
                        None => continue,
                    }
                };
                match slot {
                    // Replace With: the new plug-in takes the slot.
                    Some(k) if k < inserts.len() => {
                        inserts[k] = insert;
                        open = Some(k);
                    }
                    _ => {
                        if inserts.len() >= prowave_engine::MAX_INSERTS {
                            continue;
                        }
                        inserts.push(insert);
                        open = Some(inserts.len() - 1);
                    }
                }
            }
        }
        s.history.record(&s.project);
        s.tracks_dirty = true;
        if let Some(k) = open {
            let weak = main.as_weak();
            Timer::single_shot(std::time::Duration::from_millis(0), move || {
                if let Some(m) = weak.upgrade() {
                    m.invoke_open_plug(strip, k as i32);
                }
            });
        }
    }
}

enum SlotAct {
    Open,
    Bypass,
    Disable,
    Move(i32),
    Remove,
    Pick(crate::plugin_picker::Pick),
}

/// The egui mixer's insert-slot menu (mixer.rs `insert_slot`), item for item.
fn slot_menu(
    ui: &mut egui::Ui,
    have: Option<&crate::model::Insert>,
    k: usize,
    count: usize,
    search: &mut String,
) -> Option<SlotAct> {
    use crate::i18n::tr;
    let mut act = None;
    if let Some(fx) = have {
        if ui.button(tr("No Plug-in")).clicked() {
            act = Some(SlotAct::Remove);
        }
        ui.separator();
        if ui.button(tr("Open")).clicked() {
            act = Some(SlotAct::Open);
        }
        if ui.selectable_label(fx.bypass, tr("Bypass")).clicked() {
            act = Some(SlotAct::Bypass);
        }
        // Disable: the plug-in leaves memory and takes no CPU — not the same as Bypass.
        let label = if fx.disabled { tr("Enable Plug-in") } else { tr("Disable Plug-in") };
        if ui.button(label).clicked() {
            act = Some(SlotAct::Disable);
        }
        ui.add_enabled_ui(k > 0, |ui| {
            if ui.button(tr("Move Up")).clicked() {
                act = Some(SlotAct::Move(-1));
            }
        });
        ui.add_enabled_ui(k + 1 < count, |ui| {
            if ui.button(tr("Move Down")).clicked() {
                act = Some(SlotAct::Move(1));
            }
        });
        ui.separator();
        ui.menu_button(tr("Replace With"), |ui| {
            if let Some(pick) = crate::plugin_picker::show(ui, search) {
                act = Some(SlotAct::Pick(pick));
            }
        });
        if ui.button(tr("Remove")).clicked() {
            act = Some(SlotAct::Remove);
        }
    } else if let Some(pick) = crate::plugin_picker::show(ui, search) {
        act = Some(SlotAct::Pick(pick));
    }
    act
}


// ---------------------------------------------------------------- the egui layer
// One transparent layer over the whole main window, drawn by the egui app (embed.rs). Slint
// only takes the pointer where egui draws (its windows, menus, the editor in the dock): the
// rectangles go to `egui-rects`, and their TouchAreas forward the input here.

/// Where the Slint layout leaves room for egui (window points); mirrors main.slint's layout.
fn overlay_layout(ui: &MainWindow, library: bool, inspector: bool) -> crate::embed::Layout {
    let w = ui.window().size().to_logical(ui.window().scale_factor());
    let (ww, wh) = (w.width, w.height);
    let g = ui.global::<Theme>().get_gutter(); // Theme.gutter (6 in Black Mode, 10 elsewhere)
    let mb = crate::embed::menubar_height();
    let show = ui.get_show_mixer();
    let dock = ui.get_dock();
    // The mixer over the whole body ("Full"): no tracks area under it.
    let full = show && dock == 0 && ui.get_mixer_full();
    let dock_bottom = wh - g - 36.0 - g;
    // main.slint's top bar is 54 px tall (the Black Mode bar).
    let top = g + mb + 54.0 + g;
    let dock_h = if full { dock_bottom - top } else { ui.get_dock_h() };
    let dock_top = dock_bottom - dock_h;
    // The Library and the Inspector are columns down the whole left side while the dock is
    // open, as in Logic: the mixer starts to their right, so the Inspector keeps the room for
    // its channel strips. (The mixer filling the body leaves them out.)
    let cols = if library { crate::embed::LIBRARY_WIDTH } else { 0.0 }
        + if inspector { crate::inspector::WIDTH } else { 0.0 };
    let side = (!(show && ui.get_mixer_full()) && cols > 0.0 && dock_bottom > top + 20.0)
        .then(|| egui::Rect::from_min_max(egui::pos2(g, top), egui::pos2(g + cols, dock_bottom)));
    ui.set_side_w(if show { side.map_or(0.0, |_| cols + g) } else { 0.0 });
    let left = side.map_or(g, |r| r.right() + g);
    let editor = egui::Rect::from_min_max(egui::pos2(left, dock_top + 46.0), egui::pos2(ww - g, dock_bottom - 1.0));
    let bottom = if show { dock_top - g } else { dock_bottom };
    let lcd = Some(egui::Rect::from_min_size(
        egui::pos2(ui.get_lcd_x(), ui.get_lcd_y()),
        egui::vec2(ui.get_lcd_w(), 44.0),
    ));
    crate::embed::Layout {
        lcd,
        editor: (show && dock != 0).then_some(editor),
        body: (!full && bottom > top + 20.0).then(|| {
            egui::Rect::from_min_max(egui::pos2(side.map_or(g, |r| r.right()), top), egui::pos2(ww - g, bottom))
        }),
        side,
    }
}

/// One frame of the egui app; returns whether it ran (and so already synced the engine).
fn run_overlay(s: &mut State, ui: &MainWindow) -> bool {
    // The egui context is made once the GPU painter is up (its first frame uploads the font
    // atlas, which the painter must see); after half a second without one, the CPU draws.
    if s.app.is_none() && s.gl.borrow().painter.is_none() && s.overlay_wait < 30 {
        s.overlay_wait += 1;
        return false;
    }
    if s.app.is_none() {
        crate::fx_ui::EMBEDDED_AT_ORIGIN.store(false, std::sync::atomic::Ordering::Relaxed);
        let ppp = ui.window().scale_factor();
        let size = ui.window().size().to_logical(ppp);
        let host = crate::egui_host::EguiHost::new(size.width, size.height, ppp);
        let mut app = crate::App::new_embedded(&host.ctx, s.project.clone());
        // The benchmarks, as the egui path in `main` attaches them (the overlay never did).
        // The play probe waits for the import (see the per-frame attach above): attaching it
        // here would measure the demo project the overlay was created with.
        app.bench = if s.bench_song {
            None
        } else {
            s.bench_out.clone().map(|o| crate::bench::Probe::new(std::path::PathBuf::from(o)))
        };
        s.overlay = Some(host);
        s.app = Some(Box::new(app));
    }
    let (Some(app), Some(host)) = (s.app.as_mut(), s.overlay.as_mut()) else { return false };
    // The import must be done AND every hosted plug-in loaded: measuring while the
    // plug-ins are still starting skews the numbers (and the loading panel is the gate
    // the interactive path uses).
    if s.bench_song
        && !s.bench_started
        && s.opened_name.as_deref().is_some_and(|n| n != "Demo project")
        && s.loading_until.is_none()
        && app.play_bench.is_none()
    {
        s.bench_started = true;
        tracing::info!(
            "bench: attaching the play probe, project has {} tracks (opened {:?})",
            s.project.tracks.len(),
            s.opened_name
        );
        app.play_bench = Some(crate::bench::PlayProbe::new(std::path::PathBuf::from(
            s.bench_out.clone().unwrap_or_default(),
        )));
    }
    let lay = overlay_layout(ui, app.ui.show_library, app.ui.show_inspector);
    let ppp = ui.window().scale_factor().max(1.0);
    let size = ui.window().size().to_logical(ppp);
    host.ppp = ppp;
    host.resize(size.width, size.height);
    // The Slint side owns the project, engine, history and file path; the app borrows them
    // for its frame.
    std::mem::swap(&mut s.project, &mut app.project);
    std::mem::swap(&mut s.sync, &mut app.sync);
    std::mem::swap(&mut s.history, &mut app.history);
    std::mem::swap(&mut s.path, &mut app.path);
    // The selection belongs to the egui app (its Tracks area and Inspector); a strip clicked in
    // the Slint mixer selects that track there too.
    let slint_sel = ui.get_selected();
    if slint_sel != s.last_selected && slint_sel >= 0 {
        app.project.selected_track = slint_sel as usize;
    }
    // The dock: the Slint tabs and the egui app's Mixer / Piano Roll choice follow each other.
    let dock_now = (ui.get_dock(), ui.get_show_mixer());
    if dock_now != s.last_dock && s.last_dock.0 >= 0 {
        if dock_now.1 {
            app.ui.bottom = if dock_now.0 == 0 { crate::Bottom::Mixer } else { crate::Bottom::PianoRoll };
        }
        app.ui.show_mixer = dock_now.1 && dock_now.0 == 0;
    }
    let bottom_before = (app.ui.bottom, app.ui.show_mixer);
    crate::embed::set_layout(Some(lay));
    let mut act = None;
    let click = egui::pos2(ui.get_click_x(), ui.get_click_y());
    let popup = &mut s.slot_popup;
    let widget = s.strip_widget.as_ref().map(|w| (w.strip, w.which, w.rect));
    let rects_before = s.overlay_rects.len();
    FILE_DRAG.with(|f| {
        let mut f = f.borrow_mut();
        if !f.0.is_empty() || !f.1.is_empty() || !host.hovered_files.is_empty() {
            host.mark_dirty();
        }
        host.hovered_files = f.0.clone();
        host.dropped_files.extend(f.1.drain(..));
    });
    let out = host.pass(|ui| {
        app.frame_ui(ui);
        if let Some(pop) = popup.as_mut() {
            if pop.frames == 0 {
                pop.at = click;
            }
            pop.frames += 1;
            let p = &app.project;
            let have = pop.slot.and_then(|k| insert_ref(p, pop.strip, k).copied());
            let count = if pop.strip < 0 {
                p.master_inserts.len()
            } else {
                p.tracks.get(pop.strip as usize).map_or(0, |t| t.inserts.len())
            };
            // An egui menu popup, as the mixer's slot menu is: its submenus (categories,
            // manufacturers) open on hover, and a click outside closes it.
            let mut open = true;
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("slint-slot-menu-layer"));
            egui::Popup::new(egui::Id::unique("slint-slot-menu"), ui.ctx().clone(), egui::PopupAnchor::Position(pop.at), layer)
                .kind(egui::PopupKind::Menu)
                .open_bool(&mut open)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(170.0);
                    act = slot_menu(ui, have.as_ref(), pop.slot.unwrap_or(0), count, &mut pop.search).map(|a| (pop.strip, pop.slot, a));
                });
            if (!open && pop.frames > 2) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *popup = None;
            }
        }
        if let Some(wd) = widget {
            draw_strip_widget(ui, &mut app.project, &mut app.ui, wd);
        }
    });
    crate::embed::set_layout(None);
    // A stock analog insert opened from the embedded egui side (the Inspector channel strips,
    // or an insert just added there) must still open the Kardeaa face: the egui mixer's
    // `fx_window` is what would paint the old window, so take it before it shows again.
    let mut face_open = None;
    if let Some((ti, slot)) = app.ui.mixer.fx_window {
        let strip = if ti == crate::mixer::MASTER_STRIP { -1 } else { ti as i32 };
        if kardeaa_face(&app.project, strip, slot).is_some() {
            app.ui.mixer.fx_window = None;
            face_open = Some((strip, slot));
        }
    }
    if (app.ui.bottom, app.ui.show_mixer) != bottom_before {
        match app.ui.bottom {
            crate::Bottom::PianoRoll if app.ui.bottom != bottom_before.0 || !app.ui.show_mixer => {
                ui.set_dock(1);
                ui.set_show_mixer(true);
            }
            _ => {
                ui.set_dock(0);
                ui.set_show_mixer(app.ui.show_mixer);
            }
        }
    }
    s.last_dock = (ui.get_dock(), ui.get_show_mixer());
    let rects = crate::embed::hit_rects(&host.ctx, &lay, &app.ui);
    // An egui strip slot: drawn over the Slint one; the first frames click it for the user,
    // then it stays while its menu (or the window it opened) is up.
    if let Some(wd) = s.strip_widget.as_mut() {
        wd.frames += 1;
        let c = wd.rect.center();
        match wd.frames {
            2 => host.pointer(0, c.x, c.y, 0, egui::Modifiers::default()),
            3 => host.pointer(1, c.x, c.y, 0, egui::Modifiers::default()),
            4 => host.pointer(2, c.x, c.y, 0, egui::Modifiers::default()),
            _ => {}
        }
        let any_popup = egui::Popup::is_any_open(&host.ctx);
        if any_popup {
            wd.opened = true;
        }
        if wd.frames > 8 && !any_popup {
            s.strip_widget = None;
            host.mark_dirty();
        }
    }
    let popup_open = egui::Popup::is_any_open(&host.ctx) || s.slot_popup.is_some();
    if popup_open && !s.overlay_popup_open {
        ui.invoke_grab_keys();
    }
    let typing = host.ctx.egui_wants_keyboard_input();
    if ui.get_egui_typing() != typing {
        ui.set_egui_typing(typing);
    }
    std::mem::swap(&mut s.project, &mut app.project);
    std::mem::swap(&mut s.sync, &mut app.sync);
    std::mem::swap(&mut s.history, &mut app.history);
    std::mem::swap(&mut s.path, &mut app.path);
    if let Some((strip, slot)) = face_open {
        s.pending_face = Some((strip, slot));
    }
    if out.close {
        let _ = slint::quit_event_loop();
    }
    if let Some(a) = act {
        s.slot_popup.take();
        apply_slot_act(s, ui, a);
    }
    // Paint when something changed: input, an animation, live meters, or the layer's shape.
    let changed = rects.len() != rects_before || rects.iter().zip(&s.overlay_rects).any(|(a, b)| a != b);
    let live = s.project.playing && !rects.is_empty();
    let host = s.overlay.as_mut().expect("overlay");
    let cursor = crate::egui_host::cursor_code(host.cursor);
    if ui.get_egui_cursor() != cursor {
        ui.set_egui_cursor(cursor);
    }
    let ready = s.gl.borrow().painter.is_some();
    if ready {
        // GPU: hand the meshes to the painter in Slint's OpenGL context (drawn after Slint's
        // own scene, every frame), and every texture change, painted or not.
        let repaint = out.wants_paint || changed || live;
        let (prims, textures) = host.tessellate(out);
        let mut gl = s.gl.borrow_mut();
        gl.textures.append(textures);
        if repaint || gl.ppp != host.ppp {
            gl.prims = prims;
            gl.ppp = host.ppp;
            drop(gl);
            ui.window().request_redraw();
        }
    } else if (out.wants_paint && !rects.is_empty()) || changed || live || s.overlay_rects.is_empty() && !rects.is_empty() {
        let buf = host.paint(out);
        ui.set_overlay(slint::Image::from_rgba8_premultiplied(buf));
    }
    if changed || popup_open != s.overlay_popup_open {
        let model: Vec<EguiRect> = rects
            .iter()
            .map(|r| EguiRect { x: r.min.x, y: r.min.y, w: r.width(), h: r.height() })
            .collect();
        // One model for the window's life, rows written in place: a new model would rebuild
        // the touch areas, and a press whose release lands on a rebuilt one never clicks (menu
        // items, the key list, the bus menus did nothing).
        let cur = ui.get_egui_rects();
        match cur.as_any().downcast_ref::<VecModel<EguiRect>>() {
            Some(vm) => {
                for (k, r) in model.iter().enumerate() {
                    if k < vm.row_count() {
                        if vm.row_data(k).as_ref() != Some(r) { vm.set_row_data(k, r.clone()); }
                    } else {
                        vm.push(r.clone());
                    }
                }
                while vm.row_count() > model.len() { vm.remove(vm.row_count() - 1); }
            }
            None => ui.set_egui_rects(ModelRc::new(VecModel::from(model))),
        }
        ui.set_egui_modal(popup_open);
    }
    s.overlay_rects = rects;
    s.overlay_popup_open = popup_open;
    let sel = s.project.selected_track as i32;
    if ui.get_selected() != sel {
        ui.set_selected(sel);
    }
    s.last_selected = sel;
    if let Some(app) = s.app.as_ref() {
        let u = &app.ui;
        ui.set_lib_on(u.show_library);
        ui.set_insp_on(u.show_inspector);
        ui.set_help_on(u.show_quick_help);
        ui.set_toolbar_on(u.show_toolbar);
        ui.set_light_on(u.light_menus);
        ui.set_lists_on(u.show_lists);
        ui.set_notes_on(u.show_notes);
        ui.set_loops_on(u.browser.open == Some(crate::file_browser::Tab::Loops));
        ui.set_files_on(u.browser.open == Some(crate::file_browser::Tab::Files));
        ui.set_recording(s.project.recording);
        ui.set_count_in(s.project.count_in);
        ui.set_cpu_load(u.cpu_load.clamp(0.0, 1.0));
        ui.set_dsk_load(u.hd_load.clamp(0.0, 1.0));
    }
    true
}

fn apply_slot_act(s: &mut State, main: &MainWindow, a: (i32, Option<usize>, SlotAct)) {
    let (strip, slot, act) = a;
    let mut open = None;
    match act {
        SlotAct::Open => {
            if slot.and_then(|k| insert_ref(&s.project, strip, k)).is_some_and(|fx| fx.disabled) {
                main.set_status(crate::i18n::tr("That plug-in is disabled; enable it to open its window.").into());
            } else {
                open = slot;
            }
        }
        SlotAct::Disable => {
            if let Some(fx) = slot.and_then(|k| insert_mut(&mut s.project, strip, k)) {
                fx.disabled = !fx.disabled;
                if fx.hosted != 0 {
                    if fx.disabled {
                        crate::hosted_plugins::disable(fx.hosted);
                    } else {
                        crate::hosted_plugins::enable(fx.hosted);
                    }
                }
            }
        }
        SlotAct::Bypass => {
            if let Some(k) = slot {
                apply_insert_action(&mut s.project, strip, k, 0);
            }
        }
        SlotAct::Remove => {
            if let Some(k) = slot {
                apply_insert_action(&mut s.project, strip, k, 2);
            }
        }
        SlotAct::Move(d) => {
            if let Some(k) = slot {
                apply_insert_action(&mut s.project, strip, k, if d < 0 { 3 } else { 4 });
            }
        }
        SlotAct::Pick(pick) => {
            let insert = match pick {
                crate::plugin_picker::Pick::Effect(kind) => crate::model::Insert::new(kind),
                    crate::plugin_picker::Pick::Face(kind, face) => crate::model::Insert { face, ..crate::model::Insert::new(kind) },
                crate::plugin_picker::Pick::Plugin(id) => crate::model::Insert::new_plugin(id),
                crate::plugin_picker::Pick::Hosted(info) => {
                    crate::model::Insert::new_hosted(crate::hosted_plugins::add(&info, None))
                }
            };
            let inserts = if strip < 0 {
                &mut s.project.master_inserts
            } else {
                match s.project.tracks.get_mut(strip as usize) {
                    Some(t) => &mut t.inserts,
                    None => return,
                }
            };
            match slot {
                Some(k) if k < inserts.len() => {
                    inserts[k] = insert;
                    open = Some(k);
                }
                _ => {
                    if inserts.len() >= prowave_engine::MAX_INSERTS {
                        return;
                    }
                    inserts.push(insert);
                    open = Some(inserts.len() - 1);
                }
            }
        }
    }
    s.history.record(&s.project);
    s.tracks_dirty = true;
    if let Some(k) = open {
        let weak = main.as_weak();
        Timer::single_shot(std::time::Duration::from_millis(0), move || {
            if let Some(m) = weak.upgrade() {
                m.invoke_open_plug(strip, k as i32);
            }
        });
    }
}

/// One egui strip slot, as mixer.rs draws it on the egui strip.
fn draw_strip_widget(ui: &mut egui::Ui, p: &mut Project, s: &mut crate::UiState, (i, which, r): (usize, i32, egui::Rect)) {
    if i >= p.tracks.len() {
        return;
    }
    egui::Area::new(egui::Id::unique(("slint-strip-widget", i, which)))
        .order(egui::Order::Middle)
        .fixed_pos(r.min)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(r.size(), egui::Sense::hover());
            let g = ui.painter().clone();
            let id = egui::Id::unique(("slint-strip-slot", i, which));
            let v = &mut s.mixer;
            match which {
                0 => crate::mixer::setting_menu(ui, rect, p, v, i, id),
                1 => match p.tracks[i].kind {
                    TrackKind::Audio => crate::mixer::input_slot(ui, &g, rect, p, &mut v.inputs, i, id),
                    _ => crate::mixer::instrument_slot(
                        ui,
                        &g,
                        rect,
                        p,
                        &mut v.instrument_search,
                        &mut v.quick_sampler,
                        &mut v.auto_sampler,
                        &mut v.sampler_view,
                        i,
                        id,
                        crate::mixer::slot_gray(),
                        crate::palette::palette().text,
                        &mut v.notice,
                    ),
                },
                2 => {
                    let mut nav = None;
                    crate::mixer::output_slot(ui, &g, rect, p, v, i, "St Out", id, &mut nav);
                }
                3 => crate::mixer::group_slot(ui, &g, rect, p, i, id),
                5 => {
                    // A new send: the egui strip's empty send slot, whose menu lists the buses.
                    let aux_buses: Vec<u16> = (0..p.tracks.len())
                        .filter(|&j| p.tracks[j].kind == TrackKind::Aux)
                        .map(|j| p.aux_bus_of(j))
                        .collect();
                    let used = p.tracks[i].sends.iter().filter(|x| x.bus.is_some()).count();
                    let mut nav = None;
                    let top = rect.top() - used as f32 * 17.0;
                    let area = egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(rect.width(), (used + 1) as f32 * 17.0));
                    crate::mixer::send_slots(ui, &g, area, top, used + 1, &mut p.tracks[i].sends, i, v, id, false, &aux_buses, &mut nav);
                }
                6 => {
                    // The strip's own menu: a new bus, with this strip playing into it (its
                    // output) or sending to it. The Aux for the bus appears by itself.
                    let resp = ui.interact(rect, id, egui::Sense::click());
                    let used: Vec<u16> = p
                        .tracks
                        .iter()
                        .flat_map(|t| std::iter::once(t.output).chain(t.sends.iter().filter_map(|x| x.bus)).chain(std::iter::once(t.aux_bus)))
                        .chain((0..p.tracks.len()).map(|j| p.aux_bus_of(j)))
                        .collect();
                    let free = (1..=prowave_engine::MAX_BUSES as u16).find(|b| !used.contains(b));
                    egui::Popup::menu(&resp).show(|ui| {
                        ui.set_min_width(190.0);
                        let Some(b) = free else {
                            ui.label(crate::i18n::tr("Every bus is in use"));
                            return;
                        };
                        if ui.button(format!("Route to New Bus (Bus {b})")).clicked() {
                            p.tracks[i].output = b;
                            ui.close();
                        }
                        let room = p.tracks[i].sends.len() < crate::model::MAX_SENDS;
                        if ui.add_enabled(room, egui::Button::new(format!("Send to New Bus (Bus {b})"))).clicked() {
                            p.tracks[i].sends.push(crate::model::SendSlot { bus: Some(b), level: 0.75, pre: false });
                            ui.close();
                        }
                    });
                }
                k if k >= 100 => {
                    let k = (k - 100) as usize;
                    let resp = ui.interact(rect, id, egui::Sense::click());
                    let cur = p.tracks[i].sends.get(k).and_then(|x| x.bus);
                    let names: Vec<(u16, String)> = (1..=prowave_engine::MAX_BUSES.min(32) as u16)
                        .map(|b| {
                            let aux = (0..p.tracks.len()).find(|&j| p.aux_bus_of(j) == b);
                            (b, aux.filter(|&j| p.tracks[j].name != format!("Bus {b}")).map_or(format!("Bus {b}"), |j| format!("Bus {b} · {}", p.tracks[j].name)))
                        })
                        .collect();
                    let mut pick = None;
                    let mut remove = false;
                    egui::Popup::menu(&resp).show(|ui| {
                        ui.set_min_width(150.0);
                        ui.set_max_width(220.0);
                        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([true, true]).show(ui, |ui| {
                            for (b, name) in &names {
                                if ui.selectable_label(cur == Some(*b), name).clicked() {
                                    pick = Some(*b);
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        if ui.button(crate::i18n::tr("Remove Send")).clicked() {
                            remove = true;
                            ui.close();
                        }
                    });
                    if let Some(b) = pick {
                        if let Some(sd) = p.tracks[i].sends.get_mut(k) { sd.bus = Some(b); }
                    }
                    if remove && k < p.tracks[i].sends.len() {
                        p.tracks[i].sends.remove(k);
                    }
                }
                _ => crate::mixer::automation_slot(ui, &g, rect, p, v, i, id),
            }
        });
}

#[derive(Default)]
struct GlOverlay {
    painter: Option<egui_glow::Painter>,
    prims: Vec<egui::ClippedPrimitive>,
    textures: egui::TexturesDelta,
    ppp: f32,
}

#[cfg(test)]
mod route_tests {
    use super::*;

    fn project_with(kind: prowave_engine::FxKind) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut t = crate::model::Track::new("Analog", crate::model::TrackKind::Instrument);
        t.inserts.push(crate::model::Insert::new(kind));
        p.tracks.push(t);
        p
    }

    /// The window an analog insert opens is the Kardeaa face, not the old egui window: the
    /// stock analog kinds say so here, and the embedded egui path checks the same function
    /// before it would show `mixer.fx_window` (the 0.5.28 regression).
    #[test]
    fn the_analog_kinds_route_to_the_kardeaa_face() {
        use prowave_engine::FxKind;
        for kind in [
            FxKind::Opto2a,
            FxKind::Fet76,
            FxKind::BusVca,
            FxKind::ClassicVca,
            FxKind::PultEq,
        ] {
            let p = project_with(kind);
            assert_eq!(
                kardeaa_face(&p, 0, 0),
                crate::kardeaa::default_face(kind),
                "{kind:?} has a Kardeaa face"
            );
        }
        let eq = project_with(FxKind::Compressor);
        assert_eq!(kardeaa_face(&eq, 0, 0), None, "the Compressor stays egui");
        let mut hosted = project_with(FxKind::Opto2a);
        hosted.tracks[0].inserts[0].hosted = 3;
        assert_eq!(kardeaa_face(&hosted, 0, 0), None, "a hosted editor is its own window");
    }
}
