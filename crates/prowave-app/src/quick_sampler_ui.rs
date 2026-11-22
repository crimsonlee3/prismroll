//! Quick Sampler: the window for a single-sample instrument (Logic's Quick Sampler).
//!
//! The engine's `Zone` carries it — the part of the sample that plays, a loop inside it, tuning,
//! pitch tracking, gain, an amplitude envelope and (engine ticket E6) a filter stage, reverse,
//! edge fades, the loop crossfade, zero-crossing snap, normalise, root detection and the
//! playhead. This is the window that edits those; `sampler_load` bakes the sample-shaping ones
//! into a private copy when they are asked for.
//!
//! The window follows the Quick Sampler board (`claude/plugin-design/round2/QuickSampler-2`):
//! 950×548 at M, the waveform with its start/end, loop, fade and playhead markers, the five
//! glass groups of Logic's controls, and the bottom bar.
//!
//! The waveform comes from the file's own overview, computed once per file on this thread and
//! kept for the session; a big sample is read once, never per frame.

use crate::fx_look;
use crate::i18n::{tr, trf};
use crate::model::{Project, QuickFilter, QuickMode, QuickSampler, SamplerUse};
use crate::sampler_load::SamplerSource;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BINS: usize = 900;

/// The board's geometry, in points (950×548).
const WIN_W: f32 = 950.0;
const WIN_H: f32 = 548.0;
const TOP_BAR_H: f32 = 44.0;
const BOTTOM_BAR_H: f32 = 34.0;
const STRIP_TOP: f32 = 44.0;
const STRIP_H: f32 = 32.0;
const WAVE: Rect = Rect {
    min: Pos2 { x: 4.0, y: 76.0 },
    max: Pos2 { x: 946.0, y: 326.0 },
};
const WAVE_LABELS_Y: f32 = 322.0;
const PANEL_TOP: f32 = 336.0;
const PANEL_H: f32 = 168.0;
const PANEL_X: f32 = 12.0;
const PANEL_W: f32 = 926.0;
const GROUP_LABEL_Y: f32 = 346.0;

fn txt() -> Color32 {
    fx_look::tokens::text()
}
fn dim() -> Color32 {
    fx_look::tokens::label()
}
fn faint() -> Color32 {
    fx_look::tokens::faint()
}
fn accent() -> Color32 {
    fx_look::tokens::accent()
}
fn green() -> Color32 {
    Color32::from_rgb(0x5f, 0xe3, 0x9a)
}

/// An absolutely placed layout: board coordinates scaled to the window size.
#[derive(Clone, Copy)]
struct G {
    c: Pos2,
    s: f32,
}

impl G {
    fn p(self, x: f32, y: f32) -> Pos2 {
        self.c + vec2(x, y) * self.s
    }
    fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w, h) * self.s)
    }
    fn font(self, size: f32) -> FontId {
        FontId::proportional(size * self.s)
    }
    fn mono(self, size: f32) -> FontId {
        FontId::monospace(size * self.s)
    }
    fn d(self, points: f32) -> f32 {
        points * self.s
    }
}

fn text(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32, align: Align2) {
    p.text(g.p(x, y), align, s, g.font(size), color);
}
fn mono(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32, align: Align2) {
    p.text(g.p(x, y), align, s, g.mono(size), color);
}
fn caps(p: &Painter, g: G, x: f32, y: f32, s: &str, size: f32, color: Color32) {
    fx_look::tracked_text(
        p,
        g.p(x, y),
        s,
        g.font(size),
        color,
        fx_look::SECTION_TRACKING * g.s,
        fx_look::TrackAlign::Left,
    );
}

/// The file facts read once when the window opens.
#[derive(Clone, Copy)]
struct Meta {
    duration: f64,
    sample_rate: u32,
    channels: usize,
}

/// What the window's drawing asked for this frame.
#[derive(Default)]
struct Act {
    close: bool,
    new_path: Option<PathBuf>,
    new_root: Option<u8>,
}

/// A Quick Sampler window's state (the sample itself is in the project's track).
pub struct QuickSamplerWindow {
    pub track: usize,
    /// S, M, L or XL (the board is M).
    size: usize,
    /// The file's duration, rate and channel count.
    meta: Option<Meta>,
    /// The root the file's pitch detection suggests, and the file it was measured from.
    detected_hz: Option<f32>,
    detected_key: Option<u8>,
    detected_for: Option<PathBuf>,
    /// A short message under the file strip ("Loop found").
    status: String,
    /// A short audition started by clicking the waveform: the note and when it ends.
    audition_until: Option<(u8, f64)>,
}

impl QuickSamplerWindow {
    fn new(track: usize) -> Self {
        Self {
            track,
            size: shot_size_index(),
            meta: None,
            detected_hz: None,
            detected_key: None,
            detected_for: None,
            status: String::new(),
            audition_until: None,
        }
    }

    fn size_scale(&self) -> f32 {
        [0.82, 1.0, 1.16, 1.34][self.size.min(3)]
    }
}

#[cfg(not(test))]
fn shot_size_index() -> usize {
    match std::env::var("PROWAVE_FX_SIZE")
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Ok("s") => 0,
        Ok("l") => 2,
        Ok("xl") => 3,
        _ => 1,
    }
}

#[cfg(test)]
fn shot_size_index() -> usize {
    1
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Vec<(f32, f32)>>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<PathBuf, Vec<(f32, f32)>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The file's waveform for drawing, computed once.
fn peaks(path: &Path) -> Vec<(f32, f32)> {
    if let Ok(map) = cache().lock() {
        if let Some(found) = map.get(path) {
            return found.clone();
        }
    }
    let computed = prowave_engine::AudioFile::open(path)
        .and_then(|file| file.peaks(BINS))
        .unwrap_or_default();
    if let Ok(mut map) = cache().lock() {
        map.insert(path.to_path_buf(), computed.clone());
    }
    computed
}

/// The whole file as mono at its own rate, for the root detection and the Optimise loop search.
/// `None` for a file longer than 30 s (far more than a Quick Sampler needs to analyse).
fn mono_of(path: &Path) -> Option<(Vec<f32>, u32)> {
    let file = prowave_engine::AudioFile::open(path).ok()?;
    if file.duration_secs() > 30.0 {
        return None;
    }
    let stereo = file.read_stereo().ok()?;
    let mono = stereo
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| (f[0] + f[1]) * 0.5)
        .collect();
    Some((mono, file.sample_rate))
}

/// Draws the window while it is open. Edits go into the project.
pub fn show(
    ctx: &egui::Context,
    p: &mut Project,
    window: &mut Option<QuickSamplerWindow>,
    playhead: Option<f32>,
    audition: &mut Vec<crate::piano_roll::Audition>,
) {
    let Some(state) = window.as_mut() else {
        return;
    };
    let ti = state.track;
    let Some(track) = p.tracks.get(ti) else {
        *window = None;
        return;
    };
    let Some(SamplerUse { source, quick, .. }) = track.sampler.clone() else {
        *window = None;
        return;
    };
    let SamplerSource::Audio { path, root, .. } = source else {
        // SFZ/EXS instruments have their own mapping; this window is for one sample.
        *window = None;
        return;
    };
    let has_sample = !path.as_os_str().is_empty() && path.is_file();
    if has_sample && state.meta.is_none() {
        if let Ok(file) = prowave_engine::AudioFile::open(&path) {
            state.meta = Some(Meta {
                duration: file.duration_secs(),
                sample_rate: file.sample_rate,
                channels: file.channels,
            });
        }
    }
    // Detect the sample's pitch once per file (off the sample's own audio, not the peak view).
    if has_sample && state.detected_for.as_ref() != Some(&path) {
        state.detected_for = Some(path.clone());
        state.detected_hz = None;
        state.detected_key = None;
        if let Some((mono, rate)) = mono_of(&path) {
            let frames: Vec<[f32; 2]> = mono.iter().map(|s| [*s, *s]).collect();
            state.detected_hz = prowave_engine::sampler::detect_root_hz(&frames, rate);
            state.detected_key = prowave_engine::sampler::root_key(&frames, rate);
        }
    }
    // Finish the short audition a click started.
    if let Some((pitch, until)) = state.audition_until {
        let now = ctx.input(|i| i.time);
        if now >= until {
            audition.push(crate::piano_roll::Audition::Off { pitch });
            state.audition_until = None;
        } else {
            ctx.request_repaint();
        }
    }

    let scale = state.size_scale();
    let mut open = true;
    let mut act = Act::default();
    let mut q = quick;
    let mut win_rect = Rect::NOTHING;
    egui::Window::new(tr("Quick Sampler"))
        .id(egui::Id::unique("quick_sampler_window"))
        .title_bar(false)
        .open(&mut open)
        .resizable(false)
        .frame(fx_look::window_chrome())
        .default_pos({
            let r = ctx.input(|i| i.content_rect());
            pos2(
                (r.center().x - WIN_W * scale / 2.0).max(r.left() + 8.0),
                (r.center().y - WIN_H * scale / 2.0).max(r.top() + 40.0),
            )
        })
        .show(ctx, |ui| {
            let body = fx_look::window_frame(ui);
            body.show(ui, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(vec2(WIN_W * scale, WIN_H * scale), Sense::hover());
                win_rect = area;
                let g = G {
                    c: area.min,
                    s: scale,
                };
                draw(
                    ui, p, state, g, &mut q, &path, root, has_sample, playhead, audition, &mut act,
                );
            });
            fx_look::finish_window(ui, win_rect);
        });

    // ---- apply the edits back into the project
    if let Some(track) = p.tracks.get_mut(ti) {
        if let Some(sampler) = track.sampler.as_mut() {
            sampler.quick = sanitised(q);
            if let Some(new_path) = act.new_path {
                sampler.source = SamplerSource::Audio {
                    path: new_path,
                    root: act.new_root.unwrap_or(root),
                    looped: matches!(sampler.quick.mode, QuickMode::Loop | QuickMode::Sustain),
                };
            } else if let Some(new_root) = act.new_root {
                sampler.source = SamplerSource::Audio {
                    path: path.clone(),
                    root: new_root,
                    looped: matches!(sampler.quick.mode, QuickMode::Loop | QuickMode::Sustain),
                };
            }
        }
    }
    if act.close || !open {
        *window = None;
    }
}

fn draw(
    ui: &mut egui::Ui,
    _p: &Project,
    state: &mut QuickSamplerWindow,
    g: G,
    q: &mut QuickSampler,
    path: &Path,
    root: u8,
    has_sample: bool,
    playhead: Option<f32>,
    audition: &mut Vec<crate::piano_roll::Audition>,
    act: &mut Act,
) {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    top_bar(ui, state, g, path, act);
    file_strip(ui, &painter, state, g, q, has_sample, path);
    panel(ui, &painter, state, g, q, root, has_sample, act);
    bottom_bar(ui, &painter, state, g, q);
    if has_sample {
        waveform(
            ui,
            &painter,
            g,
            q,
            path,
            playhead,
            root,
            state.track,
            audition,
        );
    } else {
        empty_state(ui, &painter, g, act);
    }
}

/// The window with no sample yet: asks for one.
fn empty_state(ui: &mut egui::Ui, painter: &Painter, g: G, act: &mut Act) {
    text(
        painter,
        g,
        WIN_W / 2.0,
        190.0,
        tr("No sample yet — load an audio file here."),
        12.0,
        dim(),
        Align2::CENTER_CENTER,
    );
    let button = g.r(WIN_W / 2.0 - 60.0, 220.0, 120.0, 28.0);
    if action(
        ui,
        painter,
        g,
        button,
        tr("Load sample…"),
        true,
        false,
        "qs_load",
    )
    .clicked()
    {
        if let Some(picked) = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &["wav", "aif", "aiff", "mp3", "flac", "m4a", "caf"],
            )
            .pick_file()
        {
            act.new_path = Some(picked);
        }
    }
}

fn top_bar(ui: &mut egui::Ui, state: &QuickSamplerWindow, g: G, path: &Path, act: &mut Act) {
    let _ = state;
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, TOP_BAR_H));
    fx_look::paint_bar(&painter, g.r(0.0, 0.0, WIN_W, TOP_BAR_H), true);
    fx_look::logo(&painter, g.r(12.0, 11.0, 22.0, 22.0));
    text(
        &painter,
        g,
        43.0,
        22.0,
        tr("Quick Sampler"),
        14.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_else(|| tr("Sample"));
    let field = g.r(WIN_W / 2.0 - 140.0, 8.0, 280.0, 28.0);
    painter.rect_filled(
        field,
        CornerRadius::same((g.d(9.0) as u8).max(2)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 82),
    );
    text(
        &painter,
        g,
        WIN_W / 2.0,
        22.0,
        name,
        12.0,
        txt(),
        Align2::CENTER_CENTER,
    );
    // Help mode, the theme and close, as the other stock windows.
    let help = g.r(WIN_W - 118.0, 9.0, 26.0, 26.0);
    let help_resp = fx_look::icon_button(ui, help, ui.scope_id().with("quick_sampler_help"));
    if help_resp.clicked() {
        let on = !fx_look::help_mode(ui.ctx());
        fx_look::set_help_mode(ui.ctx(), on);
    }
    let help_on = fx_look::help_mode(ui.ctx());
    text(
        &painter,
        g,
        WIN_W - 105.0,
        22.0,
        "?",
        12.0,
        if help_on { accent() } else { dim() },
        Align2::CENTER_CENTER,
    );
    let theme_rect = g.r(WIN_W - 84.0, 9.0, 26.0, 26.0);
    let theme_resp =
        fx_look::icon_button(ui, theme_rect, ui.scope_id().with("quick_sampler_theme"));
    if theme_resp.clicked() {
        fx_look::theme::set(fx_look::theme::current().toggled());
        ui.ctx().request_repaint();
    }
    let centre = theme_rect.center();
    painter.circle_stroke(centre, g.d(4.5), Stroke::new(g.d(1.4), dim()));
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        painter.line_segment(
            [
                centre + vec2(a.cos(), a.sin()) * g.d(6.0),
                centre + vec2(a.cos(), a.sin()) * g.d(8.5),
            ],
            Stroke::new(g.d(1.3), dim()),
        );
    }
    let close = g.r(WIN_W - 50.0, 9.0, 26.0, 26.0);
    if fx_look::icon_button(ui, close, ui.scope_id().with("quick_sampler_close")).clicked() {
        act.close = true;
    }
    let c = close.center();
    let r = g.d(4.0);
    painter.line_segment(
        [c + vec2(-r, -r), c + vec2(r, r)],
        Stroke::new(g.d(1.5), dim()),
    );
    painter.line_segment(
        [c + vec2(-r, r), c + vec2(r, -r)],
        Stroke::new(g.d(1.5), dim()),
    );
    fx_look::help_hover(help_resp, ui.ctx(), tr("Help mode"));
    fx_look::help_hover(theme_resp, ui.ctx(), tr("Theme"));
}

/// The file strip: name, facts, mode chip, and the three sample actions.
fn file_strip(
    ui: &mut egui::Ui,
    painter: &Painter,
    state: &mut QuickSamplerWindow,
    g: G,
    q: &mut QuickSampler,
    has_sample: bool,
    path: &Path,
) {
    painter.rect_filled(
        g.r(0.0, STRIP_TOP, WIN_W, STRIP_H),
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 89),
    );
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_else(|| tr("Sample"));
    let pill_w = (name.len() as f32 * 6.2 + 24.0).clamp(70.0, 250.0);
    let pill = g.r(12.0, 48.0, pill_w, 24.0);
    painter.rect_filled(
        pill,
        CornerRadius::same((g.d(8.0) as u8).max(2)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 115),
    );
    painter.rect_stroke(
        pill,
        CornerRadius::same((g.d(8.0) as u8).max(2)),
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
        StrokeKind::Inside,
    );
    text(
        painter,
        g,
        22.0,
        60.0,
        &shorten(name, 28),
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let mut x = 12.0 + pill_w + 8.0;
    let facts = state.meta.map_or_else(String::new, |m| {
        format!(
            "{:.2} s · {:.1} kHz · {}",
            m.duration,
            m.sample_rate as f32 / 1000.0,
            if m.channels > 1 { "stereo" } else { "mono" }
        )
    });
    mono(
        painter,
        g,
        x,
        60.0,
        &facts,
        10.5,
        dim(),
        Align2::LEFT_CENTER,
    );
    x += facts.len() as f32 * 6.2 + 8.0;
    // The play-mode chip, Logic's green Loop badge.
    let mode = q.mode.label();
    let chip_w = mode.len() as f32 * 6.0 + 16.0;
    let chip = g.r(x, 49.0, chip_w, 22.0);
    let lit = matches!(q.mode, QuickMode::Loop | QuickMode::Sustain);
    if lit {
        painter.rect_filled(chip, CornerRadius::same(11), green().gamma_multiply(0.16));
        painter.rect_stroke(
            chip,
            CornerRadius::same(11),
            Stroke::new(g.d(1.0), green().gamma_multiply(0.5)),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(
            chip,
            CornerRadius::same(11),
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
        );
    }
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        mode,
        g.font(10.0),
        if lit { green() } else { dim() },
    );

    // The actions, right-aligned: Reverse, Snap to zero (a lit toggle), Optimise.
    let reverse = g.r(672.0, 48.0, 66.0, 24.0);
    if action(
        ui,
        painter,
        g,
        reverse,
        tr("Reverse"),
        false,
        q.reverse,
        "qs_reverse",
    )
    .clicked()
    {
        q.reverse = !q.reverse;
    }
    let snap = g.r(746.0, 48.0, 92.0, 24.0);
    if action(
        ui,
        painter,
        g,
        snap,
        tr("Snap to zero"),
        false,
        q.snap_zero,
        "qs_snap",
    )
    .clicked()
    {
        q.snap_zero = !q.snap_zero;
    }
    let optimise = g.r(848.0, 48.0, 88.0, 24.0);
    if action(
        ui,
        painter,
        g,
        optimise,
        tr("Optimise…"),
        false,
        false,
        "qs_optimise",
    )
    .clicked()
        && has_sample
    {
        optimise_sample(q, path);
        state.status = if matches!(q.mode, QuickMode::Loop | QuickMode::Sustain) {
            tr("Loop found").to_string()
        } else {
            tr("No clean loop found.").to_string()
        };
        ui.ctx().request_repaint();
    }
    // The strip's hint, or the result of the last Optimise.
    text(
        painter,
        g,
        656.0,
        60.0,
        if state.status.is_empty() {
            tr("click to audition")
        } else {
            &state.status
        },
        10.0,
        faint(),
        Align2::RIGHT_CENTER,
    );
}

/// Finds the sample's loop and turns looping on (Logic's Optimise). A file with no clean loop
/// keeps its old loop and says so.
fn optimise_sample(q: &mut QuickSampler, path: &Path) {
    let Some((mono, rate)) = mono_of(path) else {
        return;
    };
    // Analyse the played part only.
    let n = mono.len();
    let start = ((q.start.clamp(0.0, 1.0) * n as f32) as usize).min(n);
    let end = ((q.end.clamp(0.0, 1.0) * n as f32) as usize).min(n);
    let Some(loop_) = crate::auto_sampler::detect_loop(&mono[start..end.max(start + 1)], rate)
    else {
        return;
    };
    q.mode = QuickMode::Loop;
    q.loop_start = (start + loop_.0) as f32 / n as f32;
    q.loop_end = (start + loop_.1) as f32 / n as f32;
    q.snap_zero = true;
    if q.xfade_ms <= 0.0 {
        q.xfade_ms = 40.0;
    }
}

/// Draws the waveform with its start, end, loop and fade markers and the playhead.
fn waveform(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    q: &mut QuickSampler,
    path: &Path,
    playhead: Option<f32>,
    root: u8,
    track: usize,
    audition: &mut Vec<crate::piano_roll::Audition>,
) {
    let rect = g.r(WAVE.min.x, WAVE.min.y, WAVE.width(), WAVE.height());
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        Color32::from_rgb(0x0b, 0x0e, 0x13),
    );
    let peaks = peaks(path);
    let duration = prowave_engine::AudioFile::open(path)
        .map(|f| f.duration_secs())
        .unwrap_or(1.0);
    let mid = rect.center().y;
    let half = rect.height() / 2.0 - g.d(6.0);
    if peaks.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "…",
            g.font(12.0),
            dim(),
        );
        return;
    }
    // The played part is lit, the rest dimmed.
    let sx = rect.left() + rect.width() * q.start.clamp(0.0, 1.0);
    let ex = rect.left() + rect.width() * q.end.clamp(0.0, 1.0);
    // Grid and its time labels, ten divisions as the board's.
    let divisions = 10usize;
    for i in 0..=divisions {
        let x = rect.left() + rect.width() * i as f32 / divisions as f32;
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 13)),
        );
        mono(
            painter,
            g,
            (x - rect.left()) / g.s + 4.0,
            WAVE_LABELS_Y,
            &format!("{:.2}s", duration * i as f64 / divisions as f64),
            9.0,
            faint(),
            Align2::LEFT_CENTER,
        );
    }
    // The loop region, tinted.
    let looping = matches!(q.mode, QuickMode::Loop | QuickMode::Sustain);
    let lsx = rect.left() + rect.width() * q.loop_start.clamp(0.0, 1.0);
    let lex = rect.left() + rect.width() * q.loop_end.clamp(0.0, 1.0);
    if looping && lex > lsx {
        painter.rect_filled(
            Rect::from_min_max(pos2(lsx, rect.top()), pos2(lex, rect.bottom())),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0x5f, 0xe3, 0x9a, 14),
        );
    }
    let bins = peaks.len().min(rect.width() as usize);
    for i in 0..bins {
        let (lo, hi) = peaks[i * peaks.len() / bins];
        let x = rect.left() + i as f32 * rect.width() / bins as f32;
        let inside = x >= sx && x <= ex;
        let col = if inside {
            Color32::from_rgb(0x8f, 0xb4, 0xf0)
        } else {
            Color32::from_gray(0x44)
        };
        painter.line_segment(
            [
                pos2(x, mid - hi.min(1.0) * half),
                pos2(x, mid - lo.max(-1.0) * half),
            ],
            Stroke::new(g.d(1.0), col),
        );
    }
    // Fades: shaded wedges at both ends of the played part.
    let fade_in_x =
        sx + rect.width() * (q.fade_in_ms.max(0.0) / 1000.0 / duration.max(0.001) as f32).min(1.0);
    let fade_out_x =
        ex - rect.width() * (q.fade_out_ms.max(0.0) / 1000.0 / duration.max(0.001) as f32).min(1.0);
    if fade_in_x > sx + 1.0 {
        painter.add(Shape::convex_polygon(
            vec![
                pos2(sx, rect.top()),
                pos2(fade_in_x, rect.top()),
                pos2(sx, rect.bottom()),
            ],
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            Stroke::NONE,
        ));
        painter.line_segment(
            [pos2(fade_in_x, rect.top()), pos2(fade_in_x, rect.bottom())],
            Stroke::new(g.d(1.0), Color32::from_gray(0x88)),
        );
    }
    if fade_out_x < ex - 1.0 {
        painter.add(Shape::convex_polygon(
            vec![
                pos2(fade_out_x, rect.top()),
                pos2(ex, rect.top()),
                pos2(ex, rect.bottom()),
            ],
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            Stroke::NONE,
        ));
        painter.line_segment(
            [
                pos2(fade_out_x, rect.top()),
                pos2(fade_out_x, rect.bottom()),
            ],
            Stroke::new(g.d(1.0), Color32::from_gray(0x88)),
        );
    }
    // The start and end markers, white with their labels.
    for (fraction, label, value, side) in [
        (
            q.start,
            "START",
            duration * q.start.clamp(0.0, 1.0) as f64,
            1.0,
        ),
        (q.end, "END", duration * q.end.clamp(0.0, 1.0) as f64, -1.0),
    ] {
        let x = rect.left() + rect.width() * fraction.clamp(0.0, 1.0);
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(g.d(1.6), Color32::from_gray(0xee)),
        );
        let handle = Rect::from_center_size(
            pos2(x, rect.bottom() - g.d(7.0)),
            vec2(g.d(12.0), g.d(14.0)),
        );
        painter.rect_filled(handle, CornerRadius::same(3), Color32::from_gray(0xee));
        let lx = x + side * g.d(4.0);
        let align = if side > 0.0 {
            Align2::LEFT_BOTTOM
        } else {
            Align2::RIGHT_BOTTOM
        };
        painter.text(
            pos2(lx, rect.bottom() - g.d(46.0)),
            align,
            label,
            g.font(9.0),
            Color32::from_gray(0xee),
        );
        painter.text(
            pos2(lx, rect.bottom() - g.d(32.0)),
            align,
            format!("{value:.3} s"),
            g.mono(11.0),
            Color32::from_gray(0xee),
        );
    }
    // Loop markers, green.
    if looping {
        for (fraction, label, value, side) in [
            (
                q.loop_start,
                "LOOP START",
                duration * q.loop_start.clamp(0.0, 1.0) as f64,
                1.0,
            ),
            (
                q.loop_end,
                "LOOP END",
                duration * q.loop_end.clamp(0.0, 1.0) as f64,
                -1.0,
            ),
        ] {
            let x = rect.left() + rect.width() * fraction.clamp(0.0, 1.0);
            painter.line_segment(
                [pos2(x, rect.top() + g.d(14.0)), pos2(x, rect.bottom())],
                Stroke::new(g.d(1.6), green()),
            );
            let handle = Rect::from_center_size(
                pos2(x, rect.bottom() - g.d(14.0)),
                vec2(g.d(12.0), g.d(14.0)),
            );
            painter.rect_filled(handle, CornerRadius::same(3), green());
            let lx = x + side * g.d(4.0);
            let align = if side > 0.0 {
                Align2::LEFT_TOP
            } else {
                Align2::RIGHT_TOP
            };
            painter.text(
                pos2(lx, rect.top() + g.d(20.0)),
                align,
                label,
                g.font(9.0),
                green(),
            );
            painter.text(
                pos2(lx, rect.top() + g.d(34.0)),
                align,
                format!("{value:.3} s"),
                g.mono(11.0),
                Color32::from_gray(0xee),
            );
        }
    }
    // The playhead the engine publishes.
    if let Some(fraction) = playhead {
        let whole = q.start + (q.end - q.start) * fraction.clamp(0.0, 1.0);
        let x = rect.left() + rect.width() * whole.clamp(0.0, 1.0);
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(g.d(1.4), Color32::WHITE),
        );
        painter.circle_filled(pos2(x, rect.top() + g.d(1.0)), g.d(4.0), Color32::WHITE);
    }
    // Dragging near a marker moves it; a click on the waveform auditions the sample.
    let resp = ui.interact(
        rect,
        ui.scope_id().with("quick_sampler_wave"),
        Sense::click_and_drag(),
    );
    if resp.dragged() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let f = ((pt.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let mut best = (f32::INFINITY, 0usize);
            let marks = [q.start, q.end, q.loop_start, q.loop_end];
            for (i, value) in marks.iter().enumerate() {
                if i >= 2 && !looping {
                    continue;
                }
                let d = (value - f).abs();
                if d < best.0 {
                    best = (d, i);
                }
            }
            // Only a drag that starts near a marker moves it; elsewhere the waveform is a
            // click-to-audition surface.
            if best.0 * rect.width() <= g.d(22.0) {
                match best.1 {
                    0 => q.start = f.min(q.end - 0.001).max(0.0),
                    1 => q.end = f.max(q.start + 0.001).min(1.0),
                    2 => q.loop_start = f.min(q.loop_end - 0.001).max(0.0),
                    _ => q.loop_end = f.max(q.loop_start + 0.001).min(1.0),
                }
            }
        }
    } else if resp.clicked() {
        audition.push(crate::piano_roll::Audition::On {
            pitch: root,
            vel: 100,
            track: track.min(usize::from(u16::MAX)) as u16,
        });
    }
    // Fade handle drags (the grey markers at the ends).
    for (id, x, is_in) in [
        ("qs_fade_in", fade_in_x, true),
        ("qs_fade_out", fade_out_x, false),
    ] {
        let handle =
            Rect::from_center_size(pos2(x, rect.top() + g.d(6.0)), vec2(g.d(10.0), g.d(12.0)));
        let r = ui.interact(handle, ui.scope_id().with(id), Sense::drag());
        if r.dragged() {
            if let Some(pt) = r.interact_pointer_pos() {
                let f = ((pt.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                let ms = if is_in {
                    ((f - q.start.clamp(0.0, 1.0)) * duration.max(0.001) as f32 * 1000.0)
                        .clamp(0.0, 5000.0)
                } else {
                    ((q.end.clamp(0.0, 1.0) - f) * duration.max(0.001) as f32 * 1000.0)
                        .clamp(0.0, 5000.0)
                };
                if is_in {
                    q.fade_in_ms = ms;
                } else {
                    q.fade_out_ms = ms;
                }
            }
        }
    }
}

/// The five glass groups of the board's control panel.
fn panel(
    ui: &mut egui::Ui,
    painter: &Painter,
    state: &QuickSamplerWindow,
    g: G,
    q: &mut QuickSampler,
    root: u8,
    has_sample: bool,
    act: &mut Act,
) {
    let panel_rect = g.r(PANEL_X, PANEL_TOP, PANEL_W, PANEL_H);
    fx_look::glass(painter, panel_rect, fx_look::RADIUS_PANEL);
    let groups = [
        (24.0, 176.0, tr("Pitch")),
        (200.0, 284.0, tr("Filter")),
        (484.0, 124.0, tr("Amp")),
        (608.0, 150.0, tr("Envelope")),
        (758.0, 168.0, tr("Loop · Fades")),
    ];
    for (x, _, label) in groups {
        caps(
            painter,
            g,
            x,
            GROUP_LABEL_Y,
            &label.to_uppercase(),
            9.0,
            dim(),
        );
    }
    for x in [200.0, 484.0, 608.0, 758.0] {
        painter.line_segment(
            [g.p(x, PANEL_TOP + 10.0), g.p(x, PANEL_TOP + PANEL_H - 10.0)],
            Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
        );
    }
    // ---- PITCH: the root key, tune, and the detected root with Apply
    let root_pill = g.r(34.0, 372.0, 64.0, 26.0);
    let root_resp = value_pill(
        ui,
        painter,
        g,
        root_pill,
        &crate::inspector::note_name(root),
        true,
    );
    if root_resp.clicked() {
        egui::Popup::menu(&root_resp).show(|ui| {
            let mut r = root;
            ui.add(
                egui::DragValue::new(&mut r)
                    .range(0..=127)
                    .custom_formatter(|n, _| crate::inspector::note_name(n as u8)),
            );
            if r != root {
                act.new_root = Some(r);
            }
        });
    }
    let tune = transient_knob(
        ui,
        g,
        108.0,
        368.0,
        tr("Tune"),
        &mut q.tune_cents,
        -2400.0..=2400.0,
        0.0,
        " ct",
        false,
        |v| format!("{v:+.0} ct"),
    );
    let _ = tune;
    // The detected root: "detected C3 −12 ct" and Apply, as the board.
    if has_sample {
        if let (Some(key), Some(hz)) = (state.detected_key, state.detected_hz) {
            let root_hz = 440.0 * 2f32.powf((f32::from(root) - 69.0) / 12.0);
            let cents = 1200.0 * (hz / root_hz).log2();
            let info = trf(
                "detected {} {}",
                &[
                    &crate::inspector::note_name(key),
                    &format!("{cents:+.0} ct"),
                ],
            );
            text(
                painter,
                g,
                34.0,
                410.0,
                &info,
                10.0,
                faint(),
                Align2::LEFT_CENTER,
            );
            let apply = g.r(34.0, 424.0, 50.0, 20.0);
            if action(ui, painter, g, apply, tr("Apply"), false, false, "qs_apply").clicked() {
                act.new_root = Some(key);
            }
        } else {
            text(
                painter,
                g,
                34.0,
                410.0,
                tr("no clear pitch"),
                10.0,
                faint(),
                Align2::LEFT_CENTER,
            );
        }
    }

    // ---- FILTER: shape, on/off, cutoff, resonance and envelope amount
    let shapes: [QuickFilter; 3] = QuickFilter::ALL;
    for (i, shape) in shapes.into_iter().enumerate() {
        let rect = g.r(214.0 + i as f32 * 31.0, 372.0, 29.0, 22.0);
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("qs_filter_shape", i)),
            Sense::click(),
        );
        let lit = q.filter_mode == shape;
        painter.rect_filled(
            rect,
            CornerRadius::same((g.d(6.0) as u8).max(1)),
            if lit {
                accent().gamma_multiply(0.34)
            } else {
                Color32::TRANSPARENT
            },
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            shape.label(),
            g.font(10.0),
            if lit { txt() } else { dim() },
        );
        if resp.clicked() {
            q.filter_mode = shape;
        }
    }
    let on_rect = g.r(214.0, 405.0, 28.0, 16.0);
    if switch(ui, painter, g, on_rect, q.filter_on, true).clicked() {
        q.filter_on = !q.filter_on;
    }
    text(
        painter,
        g,
        250.0,
        413.0,
        "On",
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    transient_knob(
        ui,
        g,
        306.0,
        368.0,
        tr("Cutoff"),
        &mut q.cutoff_hz,
        20.0..=20_000.0,
        20_000.0,
        "",
        true,
        |v| hz_text(v),
    );
    // Logarithmic cutoff drags like the FabFilter/Twin filters do.
    if q.cutoff_hz < 20.0 {
        q.cutoff_hz = 20.0;
    }
    transient_knob(
        ui,
        g,
        360.0,
        368.0,
        tr("Reso"),
        &mut q.resonance,
        0.0..=1.0,
        0.0,
        "",
        false,
        |v| format!("{:.0} %", v * 100.0),
    );
    transient_knob(
        ui,
        g,
        414.0,
        368.0,
        tr("Env"),
        &mut q.filter_env,
        -1.0..=1.0,
        0.0,
        "",
        false,
        |v| format!("{:+.0} %", v * 100.0),
    );

    // ---- AMP: gain and velocity sensitivity
    transient_knob(
        ui,
        g,
        494.0,
        368.0,
        tr("Gain"),
        &mut q.gain_db,
        -60.0..=24.0,
        0.0,
        " dB",
        false,
        |v| format!("{v:.1} dB"),
    );
    transient_knob(
        ui,
        g,
        546.0,
        368.0,
        tr("Vel"),
        &mut q.vel_sensitivity,
        0.0..=1.0,
        1.0,
        "",
        false,
        |v| format!("{:.0} %", v * 100.0),
    );

    // ---- ENVELOPE: the graph, with draggable attack, decay, sustain and release points
    let graph = g.r(618.0, 368.0, 130.0, 52.0);
    painter.rect_filled(
        graph,
        CornerRadius::same((g.d(4.0) as u8).max(1)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 70),
    );
    envelope_graph(ui, painter, g, graph, q);
    let labels = format!(
        "A {:.0}ms D {:.0} S {:+.0} R {:.2}s",
        q.attack * 1000.0,
        q.decay * 1000.0,
        q.sustain,
        q.release
    );
    mono(
        painter,
        g,
        618.0,
        446.0,
        &labels,
        9.5,
        dim(),
        Align2::LEFT_CENTER,
    );

    // ---- LOOP · FADES: the crossfade and the two edge fades
    transient_knob(
        ui,
        g,
        768.0,
        368.0,
        tr("Xfade"),
        &mut q.xfade_ms,
        0.0..=500.0,
        0.0,
        " ms",
        false,
        |v| format!("{v:.0} ms"),
    );
    transient_knob(
        ui,
        g,
        816.0,
        368.0,
        tr("In"),
        &mut q.fade_in_ms,
        0.0..=5000.0,
        0.0,
        " ms",
        false,
        |v| format!("{v:.0} ms"),
    );
    transient_knob(
        ui,
        g,
        864.0,
        368.0,
        tr("Out"),
        &mut q.fade_out_ms,
        0.0..=5000.0,
        0.0,
        " ms",
        false,
        |v| format!("{v:.0} ms"),
    );
}

/// The ADSR graph: a polyline and four draggable handles.
fn envelope_graph(ui: &mut egui::Ui, painter: &Painter, g: G, rect: Rect, q: &mut QuickSampler) {
    let left = rect.left();
    let bottom = rect.bottom() - g.d(4.0);
    let top = rect.top() + g.d(6.0);
    let w = rect.width() - g.d(8.0);
    let a_x = left + g.d(4.0) + w * 0.22 * (q.attack / 2.0).clamp(0.0, 1.0);
    let d_x = a_x + w * 0.22 * (q.decay / 2.0).clamp(0.0, 1.0);
    let s_x = left + g.d(4.0) + w * 0.72;
    let r_x = s_x + w * 0.24 * (q.release / 2.0).clamp(0.0, 1.0);
    let s_y = bottom - (bottom - top) * q.sustain.clamp(0.0, 1.0);
    let pts = vec![
        pos2(left + g.d(4.0), bottom),
        pos2(a_x, top),
        pos2(d_x, s_y),
        pos2(s_x.min(r_x), s_y),
        pos2(r_x, bottom),
    ];
    painter.add(Shape::line(pts.clone(), Stroke::new(g.d(1.4), accent())));
    for (i, pt) in pts.iter().enumerate().skip(1).take(4) {
        painter.circle_filled(*pt, g.d(2.6), accent());
        let handle = Rect::from_center_size(*pt, vec2(g.d(12.0), g.d(12.0)));
        let resp = ui.interact(handle, ui.scope_id().with(("qs_env", i)), Sense::drag());
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                match i {
                    1 => q.attack = (((p.x - left - g.d(4.0)) / w / 0.22) * 2.0).clamp(0.001, 8.0),
                    2 => q.decay = (((p.x - a_x) / w / 0.22) * 2.0).clamp(0.001, 8.0),
                    3 => q.sustain = ((bottom - p.y) / (bottom - top)).clamp(0.0, 1.0),
                    _ => q.release = (((p.x - s_x) / w / 0.24) * 2.0).clamp(0.001, 8.0),
                }
            }
        }
    }
}

/// The bottom bar: MIDI Learn, play mode, pitch tracking, voices, bypass and the size.
fn bottom_bar(
    ui: &mut egui::Ui,
    painter: &Painter,
    state: &mut QuickSamplerWindow,
    g: G,
    q: &mut QuickSampler,
) {
    let bar = g.r(0.0, WIN_H - BOTTOM_BAR_H, WIN_W, BOTTOM_BAR_H);
    fx_look::paint_bar(painter, bar, false);
    let y = WIN_H - 17.0;
    // MIDI Learn: the Sampler's controls are not insert parameters, so it is disabled with a
    // reason rather than left dead.
    let learn = g.r(12.0, WIN_H - 28.0, 82.0, 22.0);
    let learn_resp = ui.interact(learn, ui.scope_id().with("qs_midi_learn"), Sense::hover());
    text(
        painter,
        g,
        12.0,
        y,
        tr("MIDI Learn"),
        11.0,
        faint(),
        Align2::LEFT_CENTER,
    );
    learn_resp.on_hover_text(tr(
        "The Quick Sampler's controls are not MIDI-learnable yet.",
    ));
    divider(painter, g, 100.0, WIN_H - 24.0, WIN_H - 10.0);
    text(
        painter,
        g,
        112.0,
        y,
        tr("Mode"),
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let mode_pill = g.r(148.0, WIN_H - 25.0, 78.0, 22.0);
    let mode_resp = value_pill(ui, painter, g, mode_pill, q.mode.label(), true);
    if mode_resp.clicked() {
        egui::Popup::menu(&mode_resp).show(|ui| {
            for mode in QuickMode::ALL {
                if ui.selectable_label(q.mode == mode, mode.label()).clicked() {
                    q.mode = mode;
                    ui.close();
                }
            }
        });
    }
    divider(painter, g, 240.0, WIN_H - 24.0, WIN_H - 10.0);
    text(
        painter,
        g,
        252.0,
        y,
        tr("Pitch tracking"),
        11.0,
        if q.pitch_track { txt() } else { dim() },
        Align2::LEFT_CENTER,
    );
    let pt = g.r(338.0, WIN_H - 28.0, 40.0, 22.0);
    let pt_resp = ui.interact(pt, ui.scope_id().with("qs_pitch_tracking"), Sense::click());
    mono(
        painter,
        g,
        346.0,
        y,
        if q.pitch_track { tr("On") } else { tr("Off") },
        11.0,
        accent(),
        Align2::LEFT_CENTER,
    );
    if pt_resp.clicked() {
        q.pitch_track = !q.pitch_track;
    }
    divider(painter, g, 400.0, WIN_H - 24.0, WIN_H - 10.0);
    text(
        painter,
        g,
        412.0,
        y,
        tr("Voices"),
        11.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    let voices = ui.interact(
        g.r(404.0, WIN_H - 28.0, 90.0, 22.0),
        ui.scope_id().with("qs_voices"),
        Sense::hover(),
    );
    mono(
        painter,
        g,
        456.0,
        y,
        &format!("{}", prowave_engine::sampler::VOICES),
        11.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    voices.on_hover_text(tr("The Sampler plays 32 notes at once."));
    // Bypass: the instrument has none (the track's Mute does that), so it is disabled with a
    // reason.
    let bypass = g.r(WIN_W - 360.0, WIN_H - 28.0, 84.0, 22.0);
    let bypass_resp = ui.interact(bypass, ui.scope_id().with("qs_bypass"), Sense::hover());
    text(
        painter,
        g,
        WIN_W - 348.0,
        y,
        tr("Bypass"),
        11.0,
        faint(),
        Align2::LEFT_CENTER,
    );
    bypass_resp.on_hover_text(tr(
        "The Quick Sampler has no bypass; mute the track instead.",
    ));
    // S M L XL.
    let mut size_x = WIN_W - 12.0;
    let mut rects = [Rect::NOTHING; 4];
    for (i, label) in ["S", "M", "L", "XL"].into_iter().enumerate().rev() {
        let w = if label.len() > 1 { 24.0 } else { 20.0 };
        size_x -= w;
        rects[i] = g.r(size_x, WIN_H - 27.0, w, 20.0);
        size_x -= 2.0;
    }
    for (i, label) in ["S", "M", "L", "XL"].into_iter().enumerate() {
        let rect = rects[i];
        let resp = ui.interact(rect, ui.scope_id().with(("qs_size", i)), Sense::click());
        let lit = state.size == i;
        if lit {
            painter.rect_filled(
                rect,
                CornerRadius::same((g.d(5.0) as u8).max(1)),
                Color32::from_rgba_unmultiplied(91, 155, 255, 56),
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            g.font(10.0),
            if lit { txt() } else { dim() },
        );
        if resp.clicked() {
            state.size = i;
        }
    }
}

fn divider(painter: &Painter, g: G, x: f32, y0: f32, y1: f32) {
    painter.line_segment(
        [g.p(x, y0), g.p(x, y1)],
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
}

/// A knob placed at `(x, y)` in board coordinates (the boards' 66 px SVG cells). The knob's
/// value and label come from `fx_look`'s own drawing.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn transient_knob(
    ui: &mut egui::Ui,
    g: G,
    x: f32,
    y: f32,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    unit: &str,
    log: bool,
    text: impl Fn(f32) -> String,
) -> Response {
    let cell = g.r(x, y, 62.0, 74.0);
    let formatter = text;
    let spec = fx_look::KnobSpec::new(label, value, *range.start(), *range.end(), default)
        .size(42.0)
        .width(56.0)
        .unit(unit)
        .log(log)
        .text(&formatter);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(cell)
            .layout(egui::Layout::top_down(egui::Align::Center)),
        move |ui| fx_look::knob(ui, spec),
    )
    .inner
}

fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.1} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// A board action button; `lit` fills it permanently (a toggle that is on).
fn action(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    rect: Rect,
    label: &str,
    primary: bool,
    lit: bool,
    id: &str,
) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with((id, label)), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.09);
    let fill = if lit || primary {
        Color32::from_rgba_unmultiplied(91, 155, 255, 51)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 9)
    };
    let fill = if hover > 0.5 {
        fx_look::mix(
            fill,
            Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            0.5,
        )
    } else {
        fill
    };
    painter.rect_filled(rect, CornerRadius::same((g.d(7.0) as u8).max(2)), fill);
    if lit || primary {
        painter.rect_stroke(
            rect,
            CornerRadius::same((g.d(7.0) as u8).max(2)),
            Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(91, 155, 255, 140)),
            StrokeKind::Inside,
        );
    }
    let ink = if lit || primary { txt() } else { dim() };
    let galley = painter.layout_no_wrap(label.to_string(), g.font(11.0), ink);
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A recessed value pill (the board's dropdown look) with a chevron.
fn value_pill(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    rect: Rect,
    value: &str,
    enabled: bool,
) -> Response {
    let resp = ui.interact(
        rect,
        ui.scope_id().with(("qs_pill", value, rect.min.x as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered() && enabled, 0.09);
    let bg = if enabled {
        fx_look::mix(
            Color32::from_rgba_unmultiplied(0, 0, 0, 71),
            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
            hover,
        )
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 70)
    };
    painter.rect_filled(rect, CornerRadius::same((g.d(8.0) as u8).max(2)), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same((g.d(8.0) as u8).max(2)),
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
        StrokeKind::Inside,
    );
    let ink = if enabled { txt() } else { faint() };
    painter.text(
        pos2(rect.left() + g.d(8.0), rect.center().y),
        Align2::LEFT_CENTER,
        value,
        g.font(12.0),
        ink,
    );
    let c = pos2(rect.right() - g.d(11.0), rect.center().y);
    painter.add(Shape::line(
        vec![
            c + vec2(-g.d(3.0), -g.d(2.0)),
            c + vec2(0.0, g.d(1.5)),
            c + vec2(g.d(3.0), -g.d(2.0)),
        ],
        Stroke::new(g.d(1.4), dim()),
    ));
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The 28×16 switch of the boards.
fn switch(
    ui: &mut egui::Ui,
    painter: &Painter,
    g: G,
    rect: Rect,
    on: bool,
    enabled: bool,
) -> Response {
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("qs_switch", rect.min.x as i32, rect.min.y as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("on"), on, 0.09);
    if t > 0.01 {
        painter.rect_filled(
            rect,
            CornerRadius::same((rect.height() / 2.0) as u8),
            fx_look::mix(accent(), fx_look::tokens::accent_deep(), 0.4),
        );
    } else {
        painter.rect_filled(
            rect,
            CornerRadius::same((rect.height() / 2.0) as u8),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
    }
    let knob_x = rect.left() + g.d(8.0) + t * (rect.width() - g.d(16.0));
    painter.circle_filled(
        pos2(knob_x, rect.center().y),
        rect.height() / 2.0 - g.d(2.0),
        Color32::WHITE,
    );
    resp
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head = max / 2;
    let tail = max - head - 1;
    let start: String = text.chars().take(head).collect();
    let end: String = text
        .chars()
        .rev()
        .take(tail)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{start}…{end}")
}

/// Opens the window for `track`, if it plays a single sample.
pub fn open_for(p: &Project, track: usize) -> Option<QuickSamplerWindow> {
    let sampler = p.tracks.get(track)?.sampler.as_ref()?;
    matches!(sampler.source, SamplerSource::Audio { .. }).then_some(QuickSamplerWindow::new(track))
}

/// A Quick Sampler's settings with every value in range (for a project that had none).
pub fn sanitised(q: QuickSampler) -> QuickSampler {
    QuickSampler {
        start: q.start.clamp(0.0, 0.999),
        end: q.end.clamp(0.001, 1.0),
        loop_start: q.loop_start.clamp(0.0, 0.999),
        loop_end: q.loop_end.clamp(0.001, 1.0),
        attack: q.attack.clamp(0.0005, 8.0),
        decay: q.decay.clamp(0.0005, 8.0),
        sustain: q.sustain.clamp(0.0, 1.0),
        release: q.release.clamp(0.001, 8.0),
        cutoff_hz: if q.cutoff_hz.is_finite() {
            q.cutoff_hz.clamp(20.0, 20_000.0)
        } else {
            20_000.0
        },
        resonance: if q.resonance.is_finite() {
            q.resonance.clamp(0.0, 1.0)
        } else {
            0.0
        },
        filter_env: if q.filter_env.is_finite() {
            q.filter_env.clamp(-1.0, 1.0)
        } else {
            0.0
        },
        xfade_ms: if q.xfade_ms.is_finite() {
            q.xfade_ms.clamp(0.0, 5000.0)
        } else {
            0.0
        },
        fade_in_ms: if q.fade_in_ms.is_finite() {
            q.fade_in_ms.clamp(0.0, 5000.0)
        } else {
            0.0
        },
        fade_out_ms: if q.fade_out_ms.is_finite() {
            q.fade_out_ms.clamp(0.0, 5000.0)
        } else {
            0.0
        },
        vel_sensitivity: if q.vel_sensitivity.is_finite() {
            q.vel_sensitivity.clamp(0.0, 1.0)
        } else {
            1.0
        },
        ..q
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn out_of_range_settings_are_brought_back() {
        let q = QuickSampler {
            start: -1.0,
            end: 4.0,
            sustain: 3.0,
            attack: 0.0,
            cutoff_hz: f32::NAN,
            resonance: 9.0,
            fade_in_ms: -4.0,
            vel_sensitivity: f32::NAN,
            ..QuickSampler::default()
        };
        let fixed = sanitised(q);
        assert_eq!(fixed.start, 0.0);
        assert_eq!(fixed.end, 1.0);
        assert_eq!(fixed.sustain, 1.0);
        assert!(fixed.attack > 0.0);
        assert_eq!(fixed.cutoff_hz, 20_000.0);
        assert_eq!(fixed.resonance, 1.0);
        assert_eq!(fixed.fade_in_ms, 0.0);
        assert_eq!(fixed.vel_sensitivity, 1.0);
    }

    #[test]
    fn the_window_only_opens_for_a_single_sample_instrument() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        assert!(open_for(&p, t).is_none(), "no instrument yet");
        p.tracks[t].sampler = Some(SamplerUse::new(SamplerSource::Audio {
            path: PathBuf::from("/tmp/hit.wav"),
            root: 60,
            looped: false,
        }));
        assert!(open_for(&p, t).is_some());
    }

    #[test]
    fn the_window_draws_and_changes_nothing_by_looking() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].sampler = Some(SamplerUse::new(SamplerSource::Audio {
            path: PathBuf::from("/tmp/does-not-exist.wav"),
            root: 60,
            looped: false,
        }));
        let mut window = Some(QuickSamplerWindow::new(t));
        let mut audition = Vec::new();
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                show(ui.ctx(), &mut p, &mut window, None, &mut audition)
            });
        }
        assert!(window.is_some(), "the window stays open");
        assert!(audition.is_empty(), "nothing plays by looking");
        assert!(p.tracks[t]
            .sampler
            .as_ref()
            .is_some_and(|s| s.quick == QuickSampler::default()));
    }
}
