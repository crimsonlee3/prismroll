//! Automation (Logic: the Automation menu of the channel strip and the automation lanes).
//!
//! The fader, the pan knob and every parameter of the effects of a strip can be written while
//! the project plays (Touch, Latch, Write) and are played back by the engine (Read). This
//! module records them ([`tick`] and the helpers the Mixer and the effect windows call when a
//! control is moved) and has the Automation editor window, where the points of a lane are
//! added, moved and removed and the stretches between them are bent.
//!
//! A Logic import cannot address a plug-in parameter lane at import time: Logic stores the
//! plug-in's own parameter id and our lanes address a parameter by index, and the plug-in is
//! only loaded when the engine first plays it. Such a lane waits in
//! [`Automation::imported`](crate::model::Automation::imported) and [`bind_imported`] moves it
//! onto its parameter the first frame the loaded instance hands out that id.
use crate::i18n::{tr, trf};
use crate::mixer::{db_to_frac, frac_to_db};
use crate::model::{AutoMode, AutoPoint, AutoTarget, Automation, Project, Track};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use prowave_engine::curve_shape;

/// What is being dragged in a lane (the editor's, or one drawn on a track in the Tracks area).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag {
    /// The selected points.
    Points,
    /// The line between two points (moves both up or down).
    Line,
    /// The handle in the middle of the stretch that starts at a point (it bends it).
    Curve(usize),
    /// A range being selected by dragging over the background.
    Marquee,
}

/// A lane's editing state: what is dragged, the selected points, and for a drag where it
/// began and the selected points as they were then (beat, value, curve).
#[derive(Clone, Debug, Default)]
pub struct LaneEdit {
    pub drag: Option<Drag>,
    pub sel: Vec<usize>,
    anchor: Option<egui::Pos2>,
    orig: Vec<(f64, f32, f32)>,
}

/// The editor window's state.
#[derive(Default)]
pub struct AutoEditor {
    /// The track whose lanes are shown, when the window is open.
    pub track: Option<usize>,
    /// The first beat shown and how many beats are shown (0: not set yet).
    pub from: f64,
    pub span: f64,
    edit: LaneEdit,
}

/// The value of a control in its lane's units: dB, pan, or for an effect parameter its
/// position 0..=1 along its range.
fn current(t: &Track, target: AutoTarget) -> f32 {
    match target {
        AutoTarget::Volume => t.volume_db,
        AutoTarget::Pan => t.pan,
        AutoTarget::Fx { slot, param } => t
            .inserts
            .get(slot as usize)
            .and_then(|i| {
                if i.hosted != 0 {
                    // A hosted plug-in keeps its own settings, as positions 0..=1.
                    return Some(crate::hosted_plugins::param(i.hosted, param as usize));
                }
                let info = i.kind.params().get(param as usize)?;
                Some(info.to_norm(i.params[param as usize]))
            })
            .unwrap_or(0.0),
        AutoTarget::Send { slot } => t.sends.get(slot as usize).map_or(0.0, |s| s.level),
    }
}

/// A lane value in the control's own units (an effect parameter's position 0..=1 becomes
/// its value in dB, Hz, ms...).
pub fn natural(t: &Track, target: AutoTarget, v: f32) -> f32 {
    match target {
        AutoTarget::Fx { slot, param } => t
            .inserts
            .get(slot as usize)
            .and_then(|i| i.kind.params().get(param as usize))
            .map_or(v, |info| info.from_norm(v)),
        _ => v,
    }
}

/// A held plug-in lane that bound: what the import report needs to name it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundLane {
    pub track: String,
    /// Logic's 1-based insert slot.
    pub logic_slot: u8,
    /// The insert's name as the mixer shows it.
    pub insert: String,
    /// The plug-in's own parameter id, as the import report wrote it.
    pub parameter: u32,
    /// The parameter's name on the loaded plug-in.
    pub parameter_name: String,
    pub points: usize,
}

/// Binds the plug-in parameter lanes a Logic import is holding (see
/// [`Automation::imported`](crate::model::Automation::imported)) once their plug-in is loaded:
/// the lane names the plug-in's own parameter id, and the loaded instance knows which of its
/// parameter indices carries that id. Returns how many lanes bound.
///
/// A lane whose plug-in is not loaded yet, or whose id is not among its parameters, stays held
/// — and stays in the import report — because no index may be invented for it. Called once a
/// frame ([`tick`] does): the engine loads a hosted plug-in the first time it plays it, so this
/// is the first frame after that.
pub fn bind_imported(p: &mut Project) -> usize {
    bind_imported_lanes(p).len()
}

/// The binding, asking each loaded plug-in once: `hosted_plugins::instance` hands out a fresh
/// handle per call, and a plug-in can have hundreds of parameters.
fn bind_imported_lanes(p: &mut Project) -> Vec<BoundLane> {
    let mut lists: std::collections::HashMap<u32, Vec<(Option<u32>, String)>> =
        std::collections::HashMap::new();
    for track in &p.tracks {
        for lane in &track.auto.imported {
            if lists.contains_key(&lane.plugin) {
                continue;
            }
            let list = crate::hosted_plugins::instance(lane.plugin).map(|instance| {
                let names = instance.params();
                (0..names.len())
                    .map(|index| (instance.param_id(index), names[index].name.clone()))
                    .collect()
            });
            lists.insert(lane.plugin, list.unwrap_or_default());
        }
    }
    if lists.values().all(Vec::is_empty) {
        return Vec::new();
    }
    bind_imported_with(
        p,
        |plugin| lists.get(&plugin).map_or(0, Vec::len),
        |plugin, index| {
            lists
                .get(&plugin)
                .and_then(|list| list.get(index).map(|(id, _)| *id))
                .flatten()
        },
        |plugin, index| {
            lists
                .get(&plugin)
                .and_then(|list| list.get(index).map(|(_, name)| name.clone()))
                .unwrap_or_default()
        },
    )
}

/// The binding rule, with the plug-in's parameter list passed in. A held lane binds when the
/// parameter at some index carries the lane's id **and** the lane's insert is still the plug-in
/// the import placed there; everything else stays held. Split out from [`bind_imported`] so a
/// test can give a fake parameter list (no Audio Unit is loaded in the test run).
pub fn bind_imported_with(
    p: &mut Project,
    count: impl Fn(u32) -> usize,
    id: impl Fn(u32, usize) -> Option<u32>,
    name: impl Fn(u32, usize) -> String,
) -> Vec<BoundLane> {
    let mut bound = Vec::new();
    for track in &mut p.tracks {
        let track_name = track.name.clone();
        let mut index = 0;
        while index < track.auto.imported.len() {
            let lane = &track.auto.imported[index];
            let Some(insert) = track.inserts.get(lane.slot as usize) else {
                index += 1;
                continue;
            };
            // The insert may have been replaced since the import: a different plug-in number is
            // not the plug-in the lane was saved on.
            if insert.hosted == 0 || insert.hosted != lane.plugin {
                index += 1;
                continue;
            }
            let (plugin, parameter) = (insert.hosted, lane.parameter);
            let found = (0..count(plugin)).find(|&param| id(plugin, param) == Some(parameter));
            let Some(param) = found.and_then(|param| u8::try_from(param).ok()) else {
                index += 1;
                continue;
            };
            let insert_name = insert.name().to_string();
            let lane = track.auto.imported.remove(index);
            for point in &lane.points {
                track.auto.set_point(
                    AutoTarget::Fx {
                        slot: lane.slot,
                        param,
                    },
                    point.beat,
                    point.value,
                );
            }
            bound.push(BoundLane {
                track: track_name.clone(),
                logic_slot: lane.logic_slot,
                insert: insert_name,
                parameter: lane.parameter,
                parameter_name: name(plugin, usize::from(param)),
                points: lane.points.len(),
            });
        }
    }
    bound
}

/// Once a frame, after the playhead was read from the engine: binds what can be bound and
/// writes what the strips that record (Write, and Touch or Latch with a control held) have
/// now. With the import report, a lane that binds replaces its report line — which named the
/// plug-in's raw parameter id — with the parameter's name on the loaded plug-in.
pub fn tick_with_report(p: &mut Project, report: Option<&mut crate::logic_project::Imported>) {
    let bound = bind_imported_lanes(p);
    if let Some(report) = report {
        for lane in &bound {
            report.lane_bound(lane);
        }
    }
    write_automation(p);
}

/// Once a frame, after the playhead was read from the engine: writes what the strips that
/// record (Write, and Touch or Latch with a control held) have now.
pub fn tick(p: &mut Project) {
    tick_with_report(p, None);
}

/// Writes the controls the recording modes hold; `tick` has already bound what could be bound.
fn write_automation(p: &mut Project) {
    let (beat, playing) = (p.position_beats, p.playing);
    for t in p.tracks.iter_mut() {
        if !playing {
            // Latch stops writing when playback stops; the next pass starts afresh.
            if t.auto.mode == AutoMode::Latch {
                t.auto.held = None;
                t.auto.trim_offset = 0.0;
                t.auto.trim_base.clear();
            }
            t.auto.end_pass();
            continue;
        }
        let target = match t.auto.mode {
            AutoMode::Write => Some(t.auto.shown),
            AutoMode::Touch | AutoMode::Latch => t.auto.held,
            AutoMode::Off | AutoMode::Read => None,
        };
        if let Some(target) = target {
            if trimming(t, target) {
                // Trim: the lane that is there, moved by the offset, is what plays and is
                // written.
                if let Some(l) = prowave_engine::lane_value(&t.auto.trim_base, beat) {
                    set_control(t, target, l + t.auto.trim_offset);
                }
            }
            let value = current(t, target);
            t.auto.write(target, beat, value, false);
        }
    }
}

/// Whether moving `target` on this strip trims its lane (Logic: Trim with Touch or Latch, for
/// the fader, pan and sends, on a lane that has points).
pub fn trimming(t: &Track, target: AutoTarget) -> bool {
    t.auto.trim
        && matches!(t.auto.mode, AutoMode::Touch | AutoMode::Latch)
        && matches!(
            target,
            AutoTarget::Volume | AutoTarget::Pan | AutoTarget::Send { .. }
        )
        && !t.auto.lane(target).is_empty()
}

/// Trim: the control was moved to `offset` (its centre is no change). The control is held
/// until it is let go (Touch) or playback stops (Latch).
pub fn trim_moved(t: &mut Track, target: AutoTarget, offset: f32) {
    if t.auto.held != Some(target) {
        t.auto.trim_base = t.auto.lane(target).to_vec();
    }
    t.auto.held = Some(target);
    let (lo, hi) = Automation::range(target);
    let span = hi - lo;
    t.auto.trim_offset = offset.clamp(-span, span);
}

/// Logic's "+" on a track header: the next lane to show under the track: a lane with points
/// that is not shown yet, else the next parameter that is not shown.
pub fn next_sub_lane(t: &Track) -> Option<AutoTarget> {
    let shown = |c: &AutoTarget| *c == t.auto.shown || t.auto.sub_lanes.contains(c);
    let all = choices(t);
    all.iter()
        .copied()
        .find(|c| !shown(c) && !t.auto.lane(*c).is_empty())
        .or_else(|| all.iter().copied().find(|c| !shown(c)))
}

/// What a strip's mode pop-up says: "Touch", or "T-Touch" / "T-Latch" with Trim on.
pub fn mode_label(a: &Automation) -> String {
    let base = tr(a.mode.label());
    if a.trim && matches!(a.mode, AutoMode::Touch | AutoMode::Latch) {
        format!("T-{base}")
    } else {
        base.to_string()
    }
}

/// Whether the user can move the control: not while the strip plays its lane in Read mode.
pub fn editable(t: &Track, target: AutoTarget) -> bool {
    !(t.auto.mode == AutoMode::Read && !t.auto.lane(target).is_empty())
}

/// The value the control shows, in its lane's units: the lane's at `beat` when the strip
/// plays it, else its own.
pub fn shown_value(t: &Track, target: AutoTarget, beat: f64) -> f32 {
    t.auto
        .played(target, beat)
        .unwrap_or_else(|| current(t, target))
}

/// The user moved a control of the strip to `value`: dB for the fader, -1..1 for the pan,
/// the parameter's own value for an effect. In Touch and Latch the control is now held: the
/// strip stops playing its lane and writes.
pub fn moved(t: &mut Track, target: AutoTarget, value: f32) {
    if matches!(t.auto.mode, AutoMode::Touch | AutoMode::Latch) && t.auto.held != Some(target) {
        t.auto.held = Some(target);
    }
    set_control(t, target, value);
}

/// Sets a control without any automation state changing.
fn set_control(t: &mut Track, target: AutoTarget, value: f32) {
    match target {
        AutoTarget::Volume => t.volume_db = value.clamp(-60.0, 6.0),
        AutoTarget::Pan => t.pan = value.clamp(-1.0, 1.0),
        AutoTarget::Fx { slot, param } => {
            if let Some(ins) = t.inserts.get_mut(slot as usize) {
                if ins.hosted != 0 {
                    crate::hosted_plugins::set_param(ins.hosted, param as usize, value);
                } else if let Some(info) = ins.kind.params().get(param as usize) {
                    if value.is_finite() {
                        ins.params[param as usize] = value.clamp(info.min, info.max);
                    }
                }
            }
        }
        AutoTarget::Send { slot } => {
            if let Some(s) = t.sends.get_mut(slot as usize) {
                s.level = value.clamp(0.0, 1.0);
            }
        }
    }
}

/// The user let go of a control. Touch returns to the lane (after writing the last value);
/// Latch keeps writing until playback stops.
pub fn released(t: &mut Track, target: AutoTarget, beat: f64, playing: bool) {
    if t.auto.mode == AutoMode::Touch && t.auto.held == Some(target) {
        if playing {
            let value = current(t, target);
            t.auto.write(target, beat, value, true);
        }
        t.auto.end_pass();
        t.auto.held = None;
        t.auto.trim_offset = 0.0;
        t.auto.trim_base.clear();
    }
}

/// Changes the strip's automation mode. Leaving a mode that plays the lanes, the controls
/// keep the value the lanes had at `beat`, as in Logic.
pub fn set_mode(t: &mut Track, mode: AutoMode, beat: f64) {
    if t.auto.mode == mode {
        return;
    }
    let targets: Vec<AutoTarget> = t.auto.lanes().map(|(target, _)| target).collect();
    for target in targets {
        if let Some(v) = t.auto.played(target, beat) {
            let own = natural(t, target, v);
            set_control(t, target, own);
        }
    }
    t.auto.mode = mode;
    t.auto.held = None;
    t.auto.end_pass();
}

/// The name of a lane: "Volume", "Pan", or the effect and its parameter ("?" when the effect
/// is not there any more).
pub fn lane_label(t: &Track, target: AutoTarget) -> String {
    match target {
        AutoTarget::Volume => tr("Volume").to_string(),
        AutoTarget::Pan => tr("Pan").to_string(),
        AutoTarget::Fx { slot, param } => {
            let hosted = t.inserts.get(slot as usize).filter(|i| i.hosted != 0);
            if let Some(i) = hosted {
                let param = crate::hosted_plugins::param_name(i.hosted, param as usize);
                return format!("{} · {param}", i.name());
            }
            match t
                .inserts
                .get(slot as usize)
                .and_then(|i| Some((i, i.kind.params().get(param as usize)?)))
            {
                Some((i, info)) => format!("{} · {}", i.name(), info.name),
                None => "?".to_string(),
            }
        }
        // A send slot that was taken away has no lane name any more.
        AutoTarget::Send { slot } => match t.sends.get(slot as usize).filter(|s| s.bus.is_some()) {
            Some(_) => trf("Send {}", &[&(slot as usize + 1)]),
            None => "?".to_string(),
        },
    }
}

/// The text of a lane value: "-3.2 dB", "L 40" / "C" / "R 40" for the pan, an effect
/// parameter in its own units.
pub fn value_text(t: &Track, target: AutoTarget, v: f32) -> String {
    match target {
        AutoTarget::Volume => format!("{v:.1} dB"),
        AutoTarget::Pan => {
            let n = (v * 64.0).round() as i32;
            match n {
                0 => "C".into(),
                n if n < 0 => format!("L {}", -n),
                n => format!("R {n}"),
            }
        }
        AutoTarget::Fx { slot, param } => {
            let Some(info) = t
                .inserts
                .get(slot as usize)
                .and_then(|i| i.kind.params().get(param as usize))
            else {
                return format!("{v:.2}");
            };
            let x = info.from_norm(v);
            if info.unit.is_empty() {
                if info.max <= 1.0 {
                    format!("{:.0} %", x * 100.0)
                } else {
                    format!("{x:.2}")
                }
            } else if x.abs() >= 100.0 {
                format!("{x:.0} {}", info.unit)
            } else {
                format!("{x:.1} {}", info.unit)
            }
        }
        AutoTarget::Send { .. } => format!("{:.0} %", v.clamp(0.0, 1.0) * 100.0),
    }
}

/// 0 (bottom) to 1 (top) for a lane value.
fn frac_of(target: AutoTarget, v: f32) -> f32 {
    match target {
        AutoTarget::Volume => db_to_frac(v),
        AutoTarget::Pan => (v.clamp(-1.0, 1.0) + 1.0) / 2.0,
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } => v.clamp(0.0, 1.0),
    }
}

fn value_of(target: AutoTarget, f: f32) -> f32 {
    let (lo, hi) = Automation::range(target);
    match target {
        AutoTarget::Volume => frac_to_db(f).clamp(lo, hi),
        AutoTarget::Pan => (f.clamp(0.0, 1.0) * 2.0 - 1.0).clamp(lo, hi),
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } => f.clamp(lo, hi),
    }
}

/// The bend that puts the value at the middle of a stretch at `f` of the way from the first
/// value to the second (the inverse of what [`curve_shape`] does at 0.5).
fn curve_from_fraction(f: f32) -> f32 {
    let f = f.clamp(0.02, 0.98);
    let ln_half = 0.5f32.ln();
    if (f - 0.5).abs() < 1e-3 {
        0.0
    } else if f < 0.5 {
        ((f.ln() / ln_half - 1.0) / 4.0).clamp(0.0, 1.0)
    } else {
        (-((1.0 - f).ln() / ln_half - 1.0) / 4.0).clamp(-1.0, 0.0)
    }
}

/// How far a click can be from a point and still be on it, in pixels.
const GRAB: f32 = 8.0;
/// The editor's drawing area height.
const CANVAS_H: f32 = 190.0;

/// Where a point is on `canvas` for the beats `from..from + span`.
fn point_pos(
    canvas: Rect,
    from: f64,
    span: f64,
    target: AutoTarget,
    beat: f64,
    value: f32,
) -> egui::Pos2 {
    pos2(
        canvas.left() + ((beat - from) / span) as f32 * canvas.width(),
        canvas.bottom() - frac_of(target, value) * canvas.height(),
    )
}

/// The beat and value under `pos`.
fn beat_value_at(
    canvas: Rect,
    from: f64,
    span: f64,
    target: AutoTarget,
    pos: egui::Pos2,
) -> (f64, f32) {
    let beat = from + ((pos.x - canvas.left()) / canvas.width()).clamp(0.0, 1.0) as f64 * span;
    let f = (canvas.bottom() - pos.y) / canvas.height();
    (beat, value_of(target, f))
}

/// The Automation editor: a window with the lanes of one track.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.mixer.auto_editor.track else {
        return;
    };
    if ti >= p.tracks.len() {
        s.mixer.auto_editor.track = None;
        return;
    }
    let ed = &mut s.mixer.auto_editor;
    if ed.span <= 0.0 {
        let end = p
            .tracks
            .iter()
            .flat_map(|t| &t.regions)
            .map(|r| p.region_end_beats(r))
            .fold(16.0f64, f64::max);
        ed.from = 0.0;
        ed.span = end.max(8.0);
    }
    let mut open = true;
    let title = trf("Automation: {}", &[&p.tracks[ti].name]);
    let beat_now = p.position_beats;
    egui::Window::new(title)
        .id(egui::Id::unique("automation_editor"))
        .open(&mut open)
        .default_size([680.0, 330.0])
        .show(ctx, |ui| {
            let mut mode = p.tracks[ti].auto.mode;
            let mut target = p.tracks[ti].auto.shown;
            // A lane of an effect that is not there any more shows the fader's.
            if lane_label(&p.tracks[ti], target) == "?" {
                target = AutoTarget::Volume;
            }
            ui.horizontal(|ui| {
                ui.label(tr("Mode"));
                egui::ComboBox::from_id_salt("auto_mode")
                    .selected_text(tr(mode.label()))
                    .show_ui(ui, |ui| {
                        for m in AutoMode::ALL {
                            ui.selectable_value(&mut mode, m, tr(m.label()));
                        }
                    });
                ui.label(tr("Parameter"));
                let t = &p.tracks[ti];
                egui::ComboBox::from_id_salt("auto_param")
                    .selected_text(lane_label(t, target))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for c in choices(t) {
                            let dot = if t.auto.lane(c).is_empty() {
                                "  "
                            } else {
                                "• "
                            };
                            ui.selectable_value(
                                &mut target,
                                c,
                                format!("{dot}{}", lane_label(t, c)),
                            );
                        }
                    });
                ui.separator();
                let ed = &mut s.mixer.auto_editor;
                if ui.button("−").on_hover_text(tr("Zoom Out")).clicked() {
                    ed.span = (ed.span * 2.0).min(4096.0);
                }
                if ui.button("+").on_hover_text(tr("Zoom In")).clicked() {
                    ed.span = (ed.span / 2.0).max(1.0);
                }
                if ui.button("◀").clicked() {
                    ed.from = (ed.from - ed.span / 2.0).max(0.0);
                }
                if ui.button("▶").clicked() {
                    ed.from += ed.span / 2.0;
                }
                ui.separator();
                if ui.button(tr("Clear Lane")).clicked() {
                    p.tracks[ti].auto.lane_mut(target).clear();
                    p.tracks[ti].auto.prune();
                }
            });
            if mode != p.tracks[ti].auto.mode {
                set_mode(&mut p.tracks[ti], mode, beat_now);
            }
            p.tracks[ti].auto.shown = target;
            canvas(ui, p, &mut s.mixer.auto_editor, ti, target);
            let n = p.tracks[ti].auto.lane(target).len();
            ui.label(trf("{} points", &[&n]));
        });
    if !open {
        s.mixer.auto_editor.track = None;
        s.mixer.auto_editor.edit = LaneEdit::default();
    }
}

/// Every lane a track can have: the fader, the pan, its effects' parameters (a hosted
/// plug-in's first 256), and its sends that go somewhere.
pub fn choices(t: &Track) -> Vec<AutoTarget> {
    let mut choices = vec![AutoTarget::Volume, AutoTarget::Pan];
    for (slot, ins) in t.inserts.iter().enumerate() {
        // A lane names its parameter in one byte.
        let count = if ins.hosted != 0 {
            crate::hosted_plugins::param_count(ins.hosted).min(256)
        } else {
            ins.kind.params().len()
        };
        for k in 0..count {
            choices.push(AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            });
        }
    }
    for (slot, send) in t.sends.iter().enumerate() {
        if send.bus.is_some() {
            choices.push(AutoTarget::Send { slot: slot as u8 });
        }
    }
    choices
}

/// The editor window's drawing area.
fn canvas(ui: &mut Ui, p: &mut Project, ed: &mut AutoEditor, ti: usize, target: AutoTarget) {
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, CANVAS_H), Sense::hover());
    let (from, span) = (ed.from, ed.span.max(1.0));
    let view = LaneView {
        rect,
        clip: rect,
        from,
        span,
        on_track: false,
        key: 0,
        mode: LaneMode::Normal,
    };
    lane(ui, p, &mut ed.edit, ti, target, view);
}

/// Which Tracks area tool edits a lane (Logic Pro: Automation Select and Automation Curve
/// tools, https://support.apple.com/guide/logicpro/lgcp9b92f74c/mac).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LaneMode {
    /// The Pointer: click adds points, drag moves them, drag the background selects.
    #[default]
    Normal,
    /// Automation Select: a drag anywhere selects the points in its range (a drag that starts
    /// on a point moves the selection); a click never adds a point.
    Select,
    /// Automation Curve: dragging a stretch between two points bends it.
    Curve,
}

/// Where a lane is drawn: `rect` covers the beats `from..from + span`; only `clip` is drawn
/// and clickable. `on_track`: drawn over a track in the Tracks area (see-through, no labels or
/// bar lines of its own: the Tracks area draws its grid).
#[derive(Clone, Copy)]
pub struct LaneView {
    pub rect: Rect,
    pub clip: Rect,
    pub from: f64,
    pub span: f64,
    pub on_track: bool,
    /// Which of a track's lanes this is (0: the main one, 1…: subtracks), for its id.
    pub key: usize,
    /// The tool that edits it.
    pub mode: LaneMode,
}

/// A lane: its line, points and bend handles, and its mouse editing (click or drag on empty
/// space adds a point, drag a point or a handle, right-click or double-click deletes a point
/// or straightens a stretch).
pub fn lane(
    ui: &Ui,
    p: &mut Project,
    edit: &mut LaneEdit,
    ti: usize,
    target: AutoTarget,
    view: LaneView,
) {
    let LaneView {
        rect,
        clip,
        from,
        span,
        on_track,
        key,
        mode,
    } = view;
    let span = span.max(1e-3);
    let resp = ui.interact(
        clip,
        egui::Id::unique(("auto_lane", ti, on_track, key)),
        Sense::click_and_drag(),
    );
    let g = ui.painter_at(clip);
    if on_track {
        g.rect_filled(clip, 0.0, Color32::from_black_alpha(110));
    } else {
        g.rect_filled(rect, 3.0, Color32::from_gray(0x24));
    }
    // Bar lines.
    for bar in p
        .bars_in(from, from + span)
        .into_iter()
        .filter(|_| !on_track)
    {
        let x = rect.left() + ((bar.start - from) / span) as f32 * rect.width();
        if x < rect.left() || x > rect.right() {
            continue;
        }
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x36)),
        );
        if span <= 128.0 || bar.bar0 % 4 == 0 {
            g.text(
                pos2(x + 3.0, rect.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", bar.bar0 + 1),
                FontId::monospace(crate::fonts::LABEL),
                Color32::from_gray(0x80),
            );
        }
    }
    // Value lines: 0 dB, or the centre.
    let marks: &[f32] = match target {
        AutoTarget::Volume => &[6.0, 0.0, -6.0, -20.0, -40.0],
        AutoTarget::Pan => &[-1.0, 0.0, 1.0],
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } => &[0.0, 0.25, 0.5, 0.75, 1.0],
    };
    for m in marks.iter().filter(|_| !on_track) {
        let y = rect.bottom() - frac_of(target, *m) * rect.height();
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_gray(if *m == 0.0 { 0x4a } else { 0x30 })),
        );
        g.text(
            pos2(rect.right() - 4.0, y - 1.0),
            Align2::RIGHT_BOTTOM,
            value_text(&p.tracks[ti], target, *m),
            FontId::proportional(9.0),
            Color32::from_gray(0x78),
        );
    }
    let colour = match target {
        AutoTarget::Volume => Color32::from_rgb(0x6c, 0xd0, 0x5a),
        AutoTarget::Pan => Color32::from_rgb(0x5a, 0xa8, 0xf0),
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } => Color32::from_rgb(0xe6, 0x9a, 0x2e),
    };
    let points: Vec<AutoPoint> = p.tracks[ti].auto.lane(target).to_vec();
    let to_pos = |beat: f64, value: f32| point_pos(rect, from, span, target, beat, value);
    // Where the handle that bends the stretch after point `i` is.
    let handle_pos = |i: usize| {
        let (a, b) = (points[i], points[i + 1]);
        let v = a.value + (b.value - a.value) * curve_shape(0.5, a.curve);
        to_pos((a.beat + b.beat) / 2.0, v)
    };
    if !points.is_empty() {
        let mut line: Vec<egui::Pos2> = Vec::with_capacity(points.len() * 8 + 2);
        line.push(pos2(rect.left(), to_pos(points[0].beat, points[0].value).y));
        for (i, a) in points.iter().enumerate() {
            line.push(to_pos(a.beat, a.value));
            if let Some(b) = points.get(i + 1) {
                if a.curve != 0.0 {
                    for k in 1..16 {
                        let t = k as f32 / 16.0;
                        let v = a.value + (b.value - a.value) * curve_shape(t, a.curve);
                        line.push(to_pos(a.beat + (b.beat - a.beat) * t as f64, v));
                    }
                }
            }
        }
        let last = points[points.len() - 1];
        line.push(pos2(rect.right(), to_pos(last.beat, last.value).y));
        g.add(Shape::line(
            line,
            Stroke::new(if on_track { 2.0 } else { 1.6 }, colour),
        ));
        for i in 0..points.len().saturating_sub(1) {
            if points[i].value == points[i + 1].value {
                continue;
            }
            let c = handle_pos(i);
            if !rect.expand(4.0).contains(c) {
                continue;
            }
            let r = 3.5;
            let diamond = vec![
                c + vec2(0.0, -r),
                c + vec2(r, 0.0),
                c + vec2(0.0, r),
                c + vec2(-r, 0.0),
            ];
            let bent = points[i].curve != 0.0;
            g.add(Shape::convex_polygon(
                diamond,
                if bent || edit.drag == Some(Drag::Curve(i)) {
                    colour
                } else {
                    Color32::from_gray(0x24)
                },
                Stroke::new(1.0, colour),
            ));
        }
        for (i, a) in points.iter().enumerate() {
            let c = to_pos(a.beat, a.value);
            if !rect.expand(4.0).contains(c) {
                continue;
            }
            g.circle_filled(
                c,
                4.0,
                if edit.sel.contains(&i) {
                    Color32::WHITE
                } else {
                    colour
                },
            );
            g.circle_stroke(c, 4.0, Stroke::new(1.0, Color32::from_gray(0x10)));
        }
    } else if on_track {
        // Logic: a lane with no points is a grey line at the control's value.
        let y = to_pos(0.0, current(&p.tracks[ti], target)).y;
        g.line_segment(
            [pos2(clip.left(), y), pos2(clip.right(), y)],
            Stroke::new(1.0, Color32::from_gray(0x80)),
        );
    } else {
        g.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("Click to add a point"),
            FontId::proportional(12.0),
            Color32::from_gray(0x78),
        );
    }
    // The playhead (the Tracks area draws its own).
    let x = rect.left() + ((p.position_beats - from) / span) as f32 * rect.width();
    if !on_track && x >= rect.left() && x <= rect.right() {
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, crate::tracks_area::PLAYHEAD_LINE),
        );
    }
    if !on_track {
        g.rect_stroke(
            rect,
            3.0,
            Stroke::new(1.0, Color32::from_gray(0x10)),
            StrokeKind::Inside,
        );
    }

    // Editing (Logic): click on the line adds a point there; click an empty lane adds one at
    // the project start with the current value; double-click empty space adds a point;
    // double-click (or right-click) a point deletes it; click selects, Shift-click adds to the
    // selection; drag the background to select a range; drag points or a line to move them
    // (Control = fine); Control-Shift-drag a line, or drag its diamond, bends it; Delete
    // removes the selected points.
    let mods = ui.input(|i| i.modifiers);
    let value_at = |beat: f64| -> Option<f32> {
        let first = points.first()?;
        if beat <= first.beat {
            return Some(first.value);
        }
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            if beat < b.beat {
                let t = ((beat - a.beat) / (b.beat - a.beat).max(1e-9)) as f32;
                return Some(a.value + (b.value - a.value) * curve_shape(t, a.curve));
            }
        }
        points.last().map(|l| l.value)
    };
    let near_point = |pos: egui::Pos2| {
        points
            .iter()
            .position(|pt| to_pos(pt.beat, pt.value).distance(pos) <= GRAB)
    };
    let near_handle = |pos: egui::Pos2| {
        (0..points.len().saturating_sub(1)).find(|i| {
            points[*i].value != points[*i + 1].value && handle_pos(*i).distance(pos) <= GRAB
        })
    };
    // On the line: Some(segment start), or Some(None) before the first / after the last point.
    let near_line = |pos: egui::Pos2| -> Option<Option<usize>> {
        let (b, _) = beat_value_at(rect, from, span, target, pos);
        let v = value_at(b)?;
        if (to_pos(b, v).y - pos.y).abs() > GRAB * 0.75 {
            return None;
        }
        Some(
            (0..points.len().saturating_sub(1))
                .find(|&i| b >= points[i].beat && b < points[i + 1].beat),
        )
    };
    if resp.drag_started() {
        if let Some(pos) = ui
            .input(|i| i.pointer.press_origin())
            .or(resp.interact_pointer_pos())
        {
            edit.anchor = Some(pos);
            let line = near_line(pos);
            let curve_tool = mode == LaneMode::Curve;
            edit.drag = if let (true, Some(Some(i))) = (mods.ctrl && mods.shift || curve_tool, line)
            {
                Some(Drag::Curve(i))
            } else if let (true, Some(i)) = (curve_tool, near_handle(pos)) {
                Some(Drag::Curve(i))
            } else if curve_tool {
                // The Curve tool only bends.
                None
            } else if let Some(i) = near_point(pos) {
                if !edit.sel.contains(&i) {
                    if mods.shift {
                        edit.sel.push(i);
                    } else {
                        edit.sel = vec![i];
                    }
                }
                Some(Drag::Points)
            } else if let Some(i) = near_handle(pos) {
                Some(Drag::Curve(i))
            } else if let (LaneMode::Normal, Some(Some(i))) = (mode, line) {
                // Dragging a line moves the two points at its ends.
                if !mods.shift {
                    edit.sel.clear();
                }
                for k in [i, i + 1] {
                    if !edit.sel.contains(&k) {
                        edit.sel.push(k);
                    }
                }
                Some(Drag::Line)
            } else {
                if !mods.shift {
                    edit.sel.clear();
                }
                Some(Drag::Marquee)
            };
            edit.sel.retain(|&k| k < points.len());
            edit.sel.sort_unstable();
            edit.orig = edit
                .sel
                .iter()
                .map(|&k| (points[k].beat, points[k].value, points[k].curve))
                .collect();
        }
    }
    if let (Some(d), Some(pos), Some(anchor), true) = (
        edit.drag,
        resp.interact_pointer_pos(),
        edit.anchor,
        resp.dragged(),
    ) {
        match d {
            Drag::Points | Drag::Line => {
                let fine = if mods.ctrl { 0.2 } else { 1.0 };
                let dx = if d == Drag::Line {
                    0.0
                } else {
                    ((pos.x - anchor.x) / rect.width()) as f64 * span
                };
                let df = (anchor.y - pos.y) / rect.height() * fine;
                let lane = p.tracks[ti].auto.lane_mut(target);
                // Take the moved points out, put them back where they go now (keeping the
                // lane in order), and select them at their new places.
                let mut idx = edit.sel.clone();
                idx.sort_unstable_by(|a, b| b.cmp(a));
                for k in idx {
                    if k < lane.len() {
                        lane.remove(k);
                    }
                }
                let mut moved: Vec<AutoPoint> = edit
                    .orig
                    .iter()
                    .map(|&(b, v, c)| AutoPoint {
                        beat: (b + dx).max(0.0),
                        value: value_of(target, frac_of(target, v) + df),
                        curve: c,
                    })
                    .collect();
                moved.sort_by(|a, b| a.beat.total_cmp(&b.beat));
                edit.sel.clear();
                for m in moved {
                    let k = lane.partition_point(|q| q.beat <= m.beat);
                    lane.insert(k, m);
                    for s in edit.sel.iter_mut() {
                        if *s >= k {
                            *s += 1;
                        }
                    }
                    edit.sel.push(k);
                }
            }
            Drag::Curve(i) => {
                let (_, v) = beat_value_at(rect, from, span, target, pos);
                let lane = p.tracks[ti].auto.lane_mut(target);
                if i + 1 < lane.len() {
                    let (a, c) = (lane[i], lane[i + 1]);
                    if c.value != a.value {
                        lane[i].curve = curve_from_fraction((v - a.value) / (c.value - a.value));
                    }
                }
            }
            Drag::Marquee => {
                let (x0, x1) = (anchor.x.min(pos.x), anchor.x.max(pos.x));
                edit.sel = points
                    .iter()
                    .enumerate()
                    .filter(|(_, pt)| {
                        let x = to_pos(pt.beat, pt.value).x;
                        x >= x0 && x <= x1
                    })
                    .map(|(k, _)| k)
                    .collect();
                let band = Rect::from_min_max(pos2(x0, clip.top()), pos2(x1, clip.bottom()));
                g.rect_filled(band, 0.0, Color32::from_white_alpha(18));
            }
        }
    }
    if resp.drag_stopped() {
        edit.drag = None;
        edit.anchor = None;
    }
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some(i) = near_point(pos) {
                if mods.shift {
                    if let Some(k) = edit.sel.iter().position(|&s| s == i) {
                        edit.sel.remove(k);
                    } else {
                        edit.sel.push(i);
                    }
                } else {
                    edit.sel = vec![i];
                }
            } else if near_handle(pos).is_some() || mode != LaneMode::Normal {
                // A click on a bend handle does nothing (drag it, or double-click to straighten),
                // and the Select and Curve tools never add points.
                if mode == LaneMode::Select && !mods.shift {
                    edit.sel.clear();
                }
            } else if points.is_empty() {
                // An empty lane: the first point goes at the project start, at the value the
                // control has now.
                let v = current(&p.tracks[ti], target);
                p.tracks[ti].auto.set_point(target, 0.0, v);
            } else if near_line(pos).is_some() {
                let (b, _) = beat_value_at(rect, from, span, target, pos);
                if let Some(v) = value_at(b) {
                    p.tracks[ti].auto.set_point(target, b, v);
                }
                edit.sel.clear();
            } else if !mods.shift {
                edit.sel.clear();
            }
        }
    }
    if resp.double_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let lane = p.tracks[ti].auto.lane_mut(target);
            if let Some(i) = near_point(pos) {
                if i < lane.len() {
                    lane.remove(i);
                }
            } else if let Some(i) = near_handle(pos) {
                // A double click on a handle makes the stretch straight again.
                if i < lane.len() {
                    lane[i].curve = 0.0;
                }
            } else if near_line(pos).is_none() && !points.is_empty() {
                let (b, v) = beat_value_at(rect, from, span, target, pos);
                p.tracks[ti].auto.set_point(target, b, v);
            }
            edit.sel.clear();
        }
    }
    if resp.secondary_clicked() {
        if let Some(i) = resp.interact_pointer_pos().and_then(near_point) {
            let lane = p.tracks[ti].auto.lane_mut(target);
            if i < lane.len() {
                lane.remove(i);
            }
            edit.sel.clear();
        }
    }
    // Delete removes the selected points (and nothing else: the key is used up here).
    let pointer_in = resp.hover_pos().is_some();
    if pointer_in && !edit.sel.is_empty() && !ui.ctx().egui_wants_keyboard_input() {
        let del = ui.ctx().input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                | i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
        });
        if del {
            let lane = p.tracks[ti].auto.lane_mut(target);
            let mut idx = std::mem::take(&mut edit.sel);
            idx.sort_unstable_by(|a, b| b.cmp(a));
            idx.dedup();
            for k in idx {
                if k < lane.len() {
                    lane.remove(k);
                }
            }
        }
    }
    let n = p.tracks[ti].auto.lane(target).len();
    edit.sel.retain(|&k| k < n);
    p.tracks[ti].auto.prune();
    // Hover: the value under the pointer.
    if let Some(pos) = resp.hover_pos() {
        let (b, v) = match near_point(pos) {
            Some(i) => (points[i].beat, points[i].value),
            None => beat_value_at(rect, from, span, target, pos),
        };
        let bar = p.beats_to_bar(b) + 1.0;
        let text = format!("{} · {:.2}", value_text(&p.tracks[ti], target, v), bar);
        resp.on_hover_text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_engine::FxKind;

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks[0].auto.mode = AutoMode::Touch;
        p
    }

    #[test]
    fn a_send_lane_moves_the_send_knob_like_the_other_controls() {
        let mut p = project();
        let target = AutoTarget::Send { slot: 0 };
        p.tracks[0].sends = vec![crate::model::SendSlot {
            bus: Some(3),
            level: 0.2,
            pre: false,
        }];
        assert_eq!(current(&p.tracks[0], target), 0.2);
        moved(&mut p.tracks[0], target, 0.7);
        assert_eq!(p.tracks[0].sends[0].level, 0.7);
        assert_eq!(value_text(&p.tracks[0], target, 0.7), "70 %");
        assert_eq!(lane_label(&p.tracks[0], target), "Send 1");
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(target, 0.0, 0.9);
        assert_eq!(shown_value(&p.tracks[0], target, 1.0), 0.9);
        assert!(!editable(&p.tracks[0], target), "the lane plays it");
        // A send slot that was taken away has no lane name.
        p.tracks[0].sends.clear();
        assert_eq!(lane_label(&p.tracks[0], target), "?");
    }

    #[test]
    fn touch_writes_while_held_and_returns_to_the_lane() {
        let mut p = project();
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 100.0, -6.0);
        p.playing = true;
        p.position_beats = 8.0;
        // Nothing held: the strip plays the lane and tick writes nothing.
        tick(&mut p);
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 8.0), -6.0);
        // The fader is touched and pulled down while playing.
        moved(&mut p.tracks[0], AutoTarget::Volume, -20.0);
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Volume));
        for k in 0..8 {
            p.position_beats = 8.0 + k as f64 * 0.25;
            tick(&mut p);
        }
        released(&mut p.tracks[0], AutoTarget::Volume, p.position_beats, true);
        assert_eq!(p.tracks[0].auto.held, None);
        let written: Vec<_> = p.tracks[0]
            .auto
            .volume
            .iter()
            .filter(|pt| (8.0..=10.0).contains(&pt.beat))
            .collect();
        assert!(written.len() >= 8 && written.iter().all(|pt| pt.value == -20.0));
        // Before and after the written stretch the old lane remains.
        assert_eq!(p.tracks[0].auto.volume[0], AutoPoint::new(0.0, -6.0));
        assert_eq!(
            p.tracks[0].auto.volume.last().copied(),
            Some(AutoPoint::new(100.0, -6.0))
        );
        // The lane plays again once the control is let go: it climbs back to the old value.
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 100.0), -6.0);
        assert!(shown_value(&p.tracks[0], AutoTarget::Volume, 50.0) < -6.0);
    }

    #[test]
    fn write_overwrites_the_passed_stretch_and_latch_stops_with_playback() {
        let mut p = project();
        p.tracks[0].auto.mode = AutoMode::Write;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 4.5, 0.0);
        p.tracks[0].volume_db = -12.0;
        p.playing = true;
        for k in 0..12 {
            p.position_beats = 4.0 + k as f64 * 0.25;
            tick(&mut p);
        }
        // The old point at 4.5 lies inside the written stretch and is gone.
        assert!(p.tracks[0].auto.volume.iter().all(|pt| pt.value == -12.0));
        assert!(p.tracks[0].auto.volume.len() >= 6);
        // Write mode is not played back, so the fader shows its own value.
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 5.0), -12.0);
        // Latch: held after a touch, still writing after the release, cleared by stop.
        set_mode(&mut p.tracks[0], AutoMode::Latch, 6.0);
        moved(&mut p.tracks[0], AutoTarget::Pan, 0.5);
        released(&mut p.tracks[0], AutoTarget::Pan, 6.0, true);
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Pan));
        p.position_beats = 6.0;
        tick(&mut p);
        assert!(!p.tracks[0].auto.pan.is_empty());
        p.playing = false;
        tick(&mut p);
        assert_eq!(p.tracks[0].auto.held, None);
    }

    #[test]
    fn leaving_read_keeps_the_value_and_read_locks_the_control() {
        let mut p = project();
        let t = &mut p.tracks[0];
        t.auto.mode = AutoMode::Read;
        assert!(editable(t, AutoTarget::Volume), "no lane yet: free");
        t.auto.set_point(AutoTarget::Volume, 0.0, -9.0);
        assert!(!editable(t, AutoTarget::Volume));
        assert!(editable(t, AutoTarget::Pan));
        set_mode(t, AutoMode::Off, 3.0);
        assert_eq!(t.volume_db, -9.0);
        assert!(editable(t, AutoTarget::Volume));
        assert_eq!(shown_value(t, AutoTarget::Volume, 3.0), -9.0);
    }

    #[test]
    fn points_stay_sorted_in_range_and_bounded() {
        let mut a = Automation::default();
        a.set_point(AutoTarget::Volume, 4.0, 3.0);
        a.set_point(AutoTarget::Volume, 2.0, -500.0);
        a.set_point(AutoTarget::Volume, 4.0, -3.0);
        a.set_point(AutoTarget::Volume, f64::NAN, 0.0);
        a.set_point(AutoTarget::Pan, 1.0, 7.0);
        assert_eq!(
            a.volume,
            [AutoPoint::new(2.0, -60.0), AutoPoint::new(4.0, -3.0)]
        );
        assert_eq!(a.pan, [AutoPoint::new(1.0, 1.0)]);
        let t = Project::empty().tracks.remove(0);
        assert_eq!(value_text(&t, AutoTarget::Pan, 0.0), "C");
        assert_eq!(value_text(&t, AutoTarget::Pan, -0.5), "L 32");
        assert_eq!(value_text(&t, AutoTarget::Volume, -3.25), "-3.2 dB");
        for target in [AutoTarget::Volume, AutoTarget::Pan] {
            let (lo, hi) = Automation::range(target);
            assert!((value_of(target, frac_of(target, lo)) - lo).abs() < 0.5);
            assert!((value_of(target, frac_of(target, hi)) - hi).abs() < 0.5);
        }
    }

    #[test]
    fn the_bend_handle_puts_the_middle_of_a_stretch_where_it_is_dragged() {
        for f in [0.05f32, 0.2, 0.4, 0.5, 0.6, 0.8, 0.95] {
            let c = curve_from_fraction(f);
            assert!((-1.0..=1.0).contains(&c));
            let back = curve_shape(0.5, c);
            // Within what the bend can reach (the ends of its range hold the nearest).
            let expected = f.clamp(curve_shape(0.5, 1.0), curve_shape(0.5, -1.0));
            assert!((back - expected).abs() < 0.01, "{f}: {back} vs {expected}");
        }
        assert_eq!(curve_from_fraction(0.5), 0.0);
    }

    /// Q27: the appended Output trim is an ordinary automation target: a lane at +6 dB writes
    /// the insert's own parameter.
    #[test]
    fn the_appended_io_gain_is_automatable() {
        let mut p = project();
        let t = &mut p.tracks[0];
        t.inserts = vec![crate::model::Insert::new(FxKind::ChannelEq)];
        let (_, out) = FxKind::ChannelEq.io_gains();
        let idx = out.unwrap();
        let target = AutoTarget::Fx {
            slot: 0,
            param: idx as u8,
        };
        t.auto.set_point(target, 1.0, 0.65);
        let db = natural(t, target, 0.65);
        assert!((db - 6.0).abs() < 0.1, "0.65 of -20..20 is +6 dB: {db}");
        set_control(t, target, db);
        assert!((t.inserts[0].params[idx] - 6.0).abs() < 0.1);
        assert_eq!(lane_label(t, target), "Channel EQ · Output");
        t.auto.mode = AutoMode::Read;
        assert!(!editable(t, target), "a lane owns the control");
    }

    #[test]
    fn effect_parameters_are_written_played_and_follow_their_effects() {
        let mut p = project();
        let t = &mut p.tracks[0];
        t.inserts = vec![
            crate::model::Insert::new(FxKind::Compressor),
            crate::model::Insert::new(FxKind::ChannelEq),
        ];
        let thr = AutoTarget::Fx { slot: 0, param: 0 };
        // Touch the Threshold slider while playing: its value is written as a position.
        p.playing = true;
        p.position_beats = 2.0;
        moved(&mut p.tracks[0], thr, -30.0);
        assert_eq!(p.tracks[0].auto.held, Some(thr));
        assert_eq!(p.tracks[0].inserts[0].params[0], -30.0);
        tick(&mut p);
        released(&mut p.tracks[0], thr, 2.5, true);
        let lane = p.tracks[0].auto.lane(thr).to_vec();
        assert!(!lane.is_empty());
        // -30 dB in -60..0 is half way.
        assert!((lane[0].value - 0.5).abs() < 1e-5, "{}", lane[0].value);
        assert_eq!(p.tracks[0].auto.fx.len(), 1);
        // Played back: the slider shows the lane's value in dB.
        p.tracks[0].auto.mode = AutoMode::Read;
        let v = shown_value(&p.tracks[0], thr, 3.0);
        assert!((natural(&p.tracks[0], thr, v) + 30.0).abs() < 1e-3);
        assert_eq!(value_text(&p.tracks[0], thr, v), "-30.0 dB");
        assert_eq!(lane_label(&p.tracks[0], thr), "Compressor · Threshold");
        assert!(!editable(&p.tracks[0], thr));
        // Leaving Read keeps the value the lane had.
        p.tracks[0].inserts[0].params[0] = -10.0;
        set_mode(&mut p.tracks[0], AutoMode::Off, 3.0);
        assert!((p.tracks[0].inserts[0].params[0] + 30.0).abs() < 1e-3);
        // Effects that move or go take their lanes with them.
        p.tracks[0]
            .auto
            .set_point(AutoTarget::Fx { slot: 1, param: 1 }, 1.0, 0.8);
        p.tracks[0].auto.insert_swapped(0, 1);
        assert!(!p.tracks[0]
            .auto
            .lane(AutoTarget::Fx { slot: 1, param: 0 })
            .is_empty());
        assert!(!p.tracks[0]
            .auto
            .lane(AutoTarget::Fx { slot: 0, param: 1 })
            .is_empty());
        p.tracks[0].auto.insert_removed(0);
        assert_eq!(p.tracks[0].auto.fx.len(), 1);
        assert_eq!(p.tracks[0].auto.fx[0].slot, 0, "the later effect moved up");
        p.tracks[0].auto.insert_replaced(0);
        assert!(p.tracks[0].auto.fx.is_empty());
        // A lane of an effect that is not there has no name and does not break anything.
        let gone = AutoTarget::Fx { slot: 9, param: 0 };
        assert_eq!(lane_label(&p.tracks[0], gone), "?");
        moved(&mut p.tracks[0], gone, 1.0);
        assert_eq!(current(&p.tracks[0], gone), 0.0);
    }

    #[test]
    fn the_plus_button_shows_recorded_lanes_first() {
        let mut p = Project::empty();
        let t = &mut p.tracks[0];
        t.auto.set_point(AutoTarget::Pan, 1.0, 0.5);
        // Volume is the main lane; Pan has points, so it comes next.
        assert_eq!(next_sub_lane(t), Some(AutoTarget::Pan));
        t.auto.sub_lanes.push(AutoTarget::Pan);
        // Nothing else to show on a track with no effects or sends...
        assert_eq!(next_sub_lane(t), None);
        // ...then an effect's first parameter.
        t.inserts = vec![crate::model::Insert::new(prowave_engine::FxKind::Limiter)];
        assert_eq!(next_sub_lane(t), Some(AutoTarget::Fx { slot: 0, param: 0 }));
    }

    #[test]
    fn trim_offsets_the_lane_that_is_there() {
        let mut p = Project::empty();
        let t = &mut p.tracks[0];
        t.auto.set_point(AutoTarget::Volume, 0.0, -10.0);
        t.auto.set_point(AutoTarget::Volume, 8.0, -20.0);
        t.auto.mode = AutoMode::Touch;
        t.auto.trim = true;
        assert!(trimming(t, AutoTarget::Volume));
        assert_eq!(mode_label(&t.auto), "T-Touch");
        trim_moved(t, AutoTarget::Volume, 3.0);
        p.playing = true;
        for beat in [2.0, 4.0, 6.0] {
            p.position_beats = beat;
            tick(&mut p);
        }
        let lane = &p.tracks[0].auto.volume;
        // At beat 4 the lane was -15 dB: now -12.
        let v4 = prowave_engine::lane_value(lane, 4.0).unwrap_or(0.0);
        assert!((v4 + 12.0).abs() < 0.2, "{lane:?}");
        let t = &mut p.tracks[0];
        released(t, AutoTarget::Volume, 6.0, true);
        assert_eq!(t.auto.trim_offset, 0.0);
        assert!(t.auto.held.is_none());
        // With no lane there is nothing to trim.
        assert!(!trimming(t, AutoTarget::Pan));
    }

    #[test]
    fn a_track_lane_edits_points_like_logic() {
        let mut p = Project::empty();
        p.tracks[0].volume_db = -3.0;
        let mut edit = LaneEdit::default();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 100.0));
        let view = LaneView {
            rect,
            clip: rect,
            from: 0.0,
            span: 16.0,
            on_track: true,
            key: 0,
            mode: LaneMode::Normal,
        };
        let mut h = crate::ui_test::Harness::new(900.0, 300.0);
        let t = AutoTarget::Volume;
        let y_of = |v: f32| 100.0 - frac_of(t, v) * 100.0;
        // An empty lane: a click puts the first point at the start with the fader's value.
        h.click(pos2(400.0, 80.0), |ui| {
            lane(ui, &mut p, &mut edit, 0, t, view)
        });
        h.settle(|ui| lane(ui, &mut p, &mut edit, 0, t, view));
        assert_eq!(p.tracks[0].auto.volume.len(), 1);
        assert_eq!(p.tracks[0].auto.volume[0].beat, 0.0);
        assert!((p.tracks[0].auto.volume[0].value + 3.0).abs() < 1e-3);
        // A click on the line adds a point there, on the line.
        h.click(pos2(400.0, y_of(-3.0)), |ui| {
            lane(ui, &mut p, &mut edit, 0, t, view)
        });
        h.settle(|ui| lane(ui, &mut p, &mut edit, 0, t, view));
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        assert!((p.tracks[0].auto.volume[1].beat - 8.0).abs() < 0.05);
        // A click away from the line adds nothing.
        h.click(pos2(600.0, 95.0), |ui| {
            lane(ui, &mut p, &mut edit, 0, t, view)
        });
        h.settle(|ui| lane(ui, &mut p, &mut edit, 0, t, view));
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        // Dragging a point up raises its value.
        h.drag(
            &[
                pos2(400.0, y_of(-3.0)),
                pos2(400.0, y_of(-3.0) - 10.0),
                pos2(400.0, y_of(-3.0) - 20.0),
            ],
            egui::PointerButton::Primary,
            |ui| lane(ui, &mut p, &mut edit, 0, t, view),
        );
        h.settle(|ui| lane(ui, &mut p, &mut edit, 0, t, view));
        assert!(
            p.tracks[0].auto.volume[1].value > -3.0,
            "{:?}",
            p.tracks[0].auto.volume
        );
        assert_eq!(edit.sel, vec![1]);
        // Delete removes the selected point.
        h.move_to(pos2(200.0, 50.0), |ui| {
            lane(ui, &mut p, &mut edit, 0, t, view)
        });
        h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Delete,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| lane(ui, &mut p, &mut edit, 0, t, view),
        );
        assert_eq!(p.tracks[0].auto.volume.len(), 1);
        assert!(edit.sel.is_empty());
    }

    #[test]
    fn the_editor_opens_draws_edits_and_bends_a_lane() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.mixer.auto_editor.track = Some(0);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.mixer.auto_editor.span >= 8.0, "a range was chosen");
        p.tracks[0].auto.set_point(AutoTarget::Volume, 2.0, -6.0);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 6.0, -30.0);
        p.tracks[0].auto.volume[0].curve = 0.6;
        // An effect lane shows too.
        p.tracks[0].inserts = vec![crate::model::Insert::new(FxKind::Limiter)];
        p.tracks[0].auto.shown = AutoTarget::Fx { slot: 0, param: 1 };
        let fx = p.tracks[0].auto.shown;
        p.tracks[0].auto.set_point(fx, 1.0, 0.3);
        p.tracks[0].auto.set_point(fx, 4.0, 0.9);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        assert_eq!(p.tracks[0].auto.volume[0].curve, 0.6);
        // The effect goes away: the editor falls back to the fader.
        p.tracks[0].inserts.clear();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert_eq!(p.tracks[0].auto.shown, AutoTarget::Volume);
        // A track that goes away closes the editor.
        p.tracks.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.mixer.auto_editor.track.is_none());
    }
}
