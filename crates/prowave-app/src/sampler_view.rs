//! Sampler viewer: the zones of an SFZ or EXS instrument, drawn read-only.
//!
//! Logic's Sampler has a zone editor; this is the small first piece the Auto Sampler needs to
//! open its result: the instrument's mapping (the zones over the keyboard and the velocity
//! range), the zone table (key range, root, velocity range, loop mode, sample) and the totals
//! (zones, groups, samples missing). It reads the instrument the way `sampler_load` does, but
//! only the mapping: the sample audio is never decoded, so a large instrument opens at once.
//!
//! **Read-only.** There is no editing here — no keymap surgery and no new engine parameters.
//! The full Sampler zone editor is the separate work item in `claude/PLUGINS-HANDOFF.md` §12;
//! this window is the viewer, and it says so in its bottom bar.
//!
//! It opens from the mixer's instrument slot (double-click) and from the Auto Sampler's result
//! view's "Open in Sampler".

use crate::fx_look;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::sampler_load::SamplerSource;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind,
};
use std::path::{Path, PathBuf};

const WIN_W: f32 = 1080.0;
const WIN_H: f32 = 620.0;
const TOP_BAR_H: f32 = 44.0;
const BOTTOM_BAR_H: f32 = 34.0;
/// The header line under the top bar: the instrument's file on the left, the totals on the right.
const HEADER_Y: f32 = 64.0;
/// The mapping panel: every zone as keys × velocity, the legend in its title row, and the
/// keyboard under it.
const MAP_PANEL: Rect = Rect {
    min: Pos2 { x: 12.0, y: 84.0 },
    max: Pos2 {
        x: WIN_W - 12.0,
        y: 288.0,
    },
};
const MAP_BODY: Rect = Rect {
    min: Pos2 { x: 52.0, y: 106.0 },
    max: Pos2 {
        x: WIN_W - 24.0,
        y: 248.0,
    },
};
const KEYBOARD: Rect = Rect {
    min: Pos2 { x: 52.0, y: 252.0 },
    max: Pos2 {
        x: WIN_W - 24.0,
        y: 280.0,
    },
};
/// The zone table panel.
const TABLE_PANEL: Rect = Rect {
    min: Pos2 { x: 12.0, y: 300.0 },
    max: Pos2 {
        x: WIN_W - 12.0,
        y: 574.0,
    },
};
const TABLE_HEAD_Y: f32 = 333.0;
const TABLE_ROWS_TOP: f32 = 343.0;
const TABLE_ROWS_BOTTOM: f32 = 566.0;
const ROW_H: f32 = 18.0;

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

/// How a zone loops, as the viewer shows it (SFZ and EXS map onto the same four kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopKind {
    /// Plays once and stops at the end (SFZ `no_loop`).
    NoLoop,
    /// Plays once and ignores note-off (SFZ `one_shot`).
    OneShot,
    /// Loops while the key is held and through the release (SFZ `loop_continuous`).
    Continuous,
    /// Loops while the key is held; the release plays the tail (SFZ `loop_sustain`).
    Sustain,
}

impl LoopKind {
    fn colour(self) -> Color32 {
        match self {
            Self::Continuous => accent(),
            Self::Sustain => crate::palette::PLAY,
            Self::OneShot => crate::palette::MONITOR,
            Self::NoLoop => faint(),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Continuous => tr("Loop"),
            Self::Sustain => tr("Sustain"),
            Self::OneShot => tr("One-shot"),
            Self::NoLoop => tr("No loop"),
        }
    }
}

/// One zone of the instrument, as the viewer lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerZone {
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub root: u8,
    pub loop_mode: LoopKind,
    /// The sample file as the instrument names it (relative for SFZ, bare for EXS), or the
    /// SFZ built-in generator (`*sine`, …), which names no file.
    pub sample: String,
    /// The sample file is not where the instrument says it is.
    pub missing: bool,
}

/// What the viewer shows: the instrument's mapping, read without decoding the audio.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewerData {
    /// The instrument file.
    pub path: PathBuf,
    /// `SFZ` or `EXS`, for the header.
    pub kind: &'static str,
    pub zones: Vec<ViewerZone>,
    /// Distinct choke groups (SFZ `group`) or EXS groups; 0 when the format has none.
    pub groups: usize,
    /// Zones whose sample file was not found.
    pub missing: usize,
}

impl ViewerData {
    fn key_span(&self) -> (u8, u8) {
        let low = self.zones.iter().map(|z| z.key_low).min().unwrap_or(0);
        let high = self.zones.iter().map(|z| z.key_high).max().unwrap_or(127);
        (low, high)
    }
}

/// The viewer window's state: which track it shows and the mapping it read.
pub struct SamplerView {
    /// The track whose Sampler instrument this is.
    pub track: usize,
    /// The source the mapping was read from, so a changed instrument reloads.
    source: SamplerSource,
    data: Result<ViewerData, String>,
    /// S, M, L or XL, as the other stock windows (the board is M).
    size: usize,
    /// A layout picture forces the table's scroll to the end (see `PROWAVE_VIEW_SCROLL_END`).
    shot_scroll_end: bool,
}

/// Opens the viewer for `track`, when its Sampler plays an SFZ or EXS instrument.
pub fn open_for(p: &Project, track: usize) -> Option<SamplerView> {
    let source = p.tracks.get(track)?.sampler.as_ref()?.source.clone();
    if !matches!(source, SamplerSource::Sfz(_) | SamplerSource::Exs(_)) {
        return None;
    }
    Some(SamplerView {
        track,
        data: read(&source),
        source,
        size: shot_size_index(),
        shot_scroll_end: shot_scroll_end(),
    })
}

/// Reads the mapping of `source`. Only the instrument file is parsed; the sample audio is not
/// opened (the viewer is a map, not a loader), so a large instrument opens at once.
fn read(source: &SamplerSource) -> Result<ViewerData, String> {
    match source {
        SamplerSource::Sfz(path) => read_sfz(path),
        SamplerSource::Exs(path) => read_exs(path),
        SamplerSource::Audio { .. } => Err(tr("Not a mapped instrument").to_string()),
    }
}

fn read_sfz(path: &Path) -> Result<ViewerData, String> {
    let instrument = prowave_sfz::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut groups = std::collections::BTreeSet::new();
    let mut missing = 0;
    let mut zones = Vec::with_capacity(instrument.regions.len());
    for r in &instrument.regions {
        // An SFZ built-in generator (`*sine`, `*noise`) names no file: it is not missing.
        let builtin = r.sample.starts_with('*');
        let present = builtin || dir.join(&r.sample).is_file();
        if !present {
            missing += 1;
        }
        if r.group > 0 {
            groups.insert(r.group);
        }
        zones.push(ViewerZone {
            key_low: r.key_low,
            key_high: r.key_high,
            vel_low: r.vel_low,
            vel_high: r.vel_high,
            root: r.root_key,
            loop_mode: match r.loop_mode {
                prowave_sfz::LoopMode::NoLoop => LoopKind::NoLoop,
                prowave_sfz::LoopMode::OneShot => LoopKind::OneShot,
                prowave_sfz::LoopMode::Continuous => LoopKind::Continuous,
                prowave_sfz::LoopMode::Sustain => LoopKind::Sustain,
            },
            sample: r.sample.clone(),
            missing: !present,
        });
    }
    Ok(ViewerData {
        path: path.to_path_buf(),
        kind: "SFZ",
        zones,
        groups: groups.len(),
        missing,
    })
}

fn read_exs(path: &Path) -> Result<ViewerData, String> {
    let instrument = prowave_exs::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut missing = 0;
    let mut zones = Vec::with_capacity(instrument.zones.len());
    for z in &instrument.zones {
        let sample = z.sample.and_then(|i| instrument.samples.get(i));
        let name = sample.map_or_else(String::new, |s| s.file_name.clone());
        // EXS stores an absolute path of the machine it was made on: the file is looked for by
        // its name next to the instrument, then in a `Samples` folder there (as sampler_load
        // does when it loads the instrument for real).
        let present = sample.is_some_and(|s| {
            s.file_name_is_safe()
                && [
                    dir.join(&s.file_name),
                    dir.join("Samples").join(&s.file_name),
                ]
                .into_iter()
                .any(|p| p.is_file())
        });
        if !present {
            missing += 1;
        }
        let loop_mode = if z.one_shot {
            LoopKind::OneShot
        } else if z.loop_enabled {
            if z.loop_play_to_end_on_release {
                LoopKind::Continuous
            } else {
                LoopKind::Sustain
            }
        } else {
            LoopKind::NoLoop
        };
        zones.push(ViewerZone {
            key_low: z.key_low,
            key_high: z.key_high,
            vel_low: z.vel_low,
            vel_high: z.vel_high,
            root: z.root_key,
            loop_mode,
            sample: name,
            missing: !present,
        });
    }
    Ok(ViewerData {
        path: path.to_path_buf(),
        kind: "EXS",
        zones,
        groups: instrument.groups.len(),
        missing,
    })
}

/// `PROWAVE_FX_SIZE` chooses the window size a layout picture is taken at (as the other stock
/// windows do).
fn shot_size_index() -> usize {
    #[cfg(not(test))]
    {
        match std::env::var("PROWAVE_FX_SIZE")
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Ok("s") => return 0,
            Ok("l") => return 2,
            Ok("xl") => return 3,
            _ => {}
        }
    }
    1
}

/// `PROWAVE_VIEW_SCROLL_END=1` makes a layout picture show the end of the zone table (the wheel
/// and the scrollbar reach it the same way). Never set by the app.
fn shot_scroll_end() -> bool {
    #[cfg(not(test))]
    {
        std::env::var("PROWAVE_VIEW_SCROLL_END").is_ok()
    }
    #[cfg(test)]
    {
        false
    }
}

/// The `sampler-viewer` layout picture's instrument: a small SFZ written into the temp folder,
/// so the picture never depends on one of the user's own files. Returns the track it went on.
#[cfg(not(test))]
pub fn shot_instrument(p: &mut Project) -> Option<usize> {
    use crate::model::TrackKind;
    let dir = std::env::temp_dir()
        .join("prowave-shots")
        .join("sampler-viewer");
    std::fs::create_dir_all(&dir).ok()?;
    let rate = 48_000u32;
    let loops = ["loop_continuous", "loop_sustain", "one_shot", "no_loop"];
    let roots: [u8; 4] = [48, 55, 60, 67];
    let layers = [(1u8, 31u8), (32, 63), (64, 95), (96, 127)];
    let mut sfz = String::from("// A small SFZ for the Sampler viewer's layout picture.\n");
    for (column, root) in roots.iter().enumerate() {
        let (key_low, key_high) = match column {
            0 => (48u8, 51u8),
            1 => (52, 59),
            2 => (60, 63),
            _ => (64, 72),
        };
        for (layer, (low, high)) in layers.iter().enumerate() {
            let file = format!("note{root:03}_vel{}.wav", layer + 1);
            let path = dir.join(&file);
            if !path.is_file() {
                let frames = 2_400usize;
                let mut audio = Vec::with_capacity(frames * 2);
                let hz = 440.0 * 2f32.powf((f32::from(*root) - 69.0) / 12.0);
                for n in 0..frames {
                    let t = n as f32 / rate as f32;
                    let env = (t * 12.0).min(1.0) * (-t * 3.0).exp() * 0.5;
                    let s = env * (std::f32::consts::TAU * hz * t).sin();
                    audio.push(s);
                    audio.push(s);
                }
                prowave_engine::write_wav(&path, &audio, rate).ok()?;
            }
            use std::fmt::Write as _;
            let _ = writeln!(
                sfz,
                "<region> sample={file} lokey={key_low} hikey={key_high} \
                 pitch_keycenter={root} lovel={low} hivel={high} \
                 loop_mode={} group={}",
                loops[layer],
                layer + 1
            );
        }
    }
    std::fs::write(dir.join("instrument.sfz"), sfz).ok()?;
    let track = p.add_track(TrackKind::Instrument);
    p.tracks[track].name = "Juno Pad".to_string();
    p.tracks[track].sampler = Some(crate::model::SamplerUse::new(SamplerSource::Sfz(
        dir.join("instrument.sfz"),
    )));
    Some(track)
}

/// Draws the Sampler viewer, if it is open.
pub fn show(ctx: &egui::Context, p: &Project, window: &mut Option<SamplerView>) {
    let Some(state) = window.as_mut() else {
        return;
    };
    let Some(track) = p.tracks.get(state.track) else {
        *window = None;
        return;
    };
    let Some(sampler) = track.sampler.as_ref() else {
        *window = None;
        return;
    };
    // A different instrument loaded on the track is a different mapping: read it again. A
    // Quick Sampler is not a mapped instrument at all, so the viewer closes.
    if sampler.source != state.source {
        if !matches!(
            sampler.source,
            SamplerSource::Sfz(_) | SamplerSource::Exs(_)
        ) {
            *window = None;
            return;
        }
        state.source = sampler.source.clone();
        state.data = read(&state.source);
    }
    let scale = [0.82, 1.0, 1.16, 1.34][state.size.min(3)];
    let mut open = true;
    let mut close = false;
    let mut win_rect = Rect::NOTHING;
    egui::Window::new(tr("Sampler"))
        .id(egui::Id::unique("sampler_view_window"))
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
                close = draw(ui, state, g);
            });
            fx_look::finish_window(ui, win_rect);
        });
    if close || !open {
        *window = None;
    }
}

/// Points scaled from board points to the screen (as the other stock windows do).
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

    fn rect(self, r: Rect) -> Rect {
        Rect::from_min_max(self.p(r.min.x, r.min.y), self.p(r.max.x, r.max.y))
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

/// Draws the window's body; returns whether the close button was clicked.
fn draw(ui: &mut egui::Ui, state: &mut SamplerView, g: G) -> bool {
    let painter = ui.painter_at(g.r(0.0, 0.0, WIN_W, WIN_H));
    let close = top_bar(ui, &painter, state, g);
    match &state.data {
        Ok(data) => {
            header(&painter, g, data);
            map_panel(&painter, g, data);
            zone_panel(ui, &painter, g, data, state.shot_scroll_end);
        }
        Err(error) => {
            text(
                &painter,
                g,
                WIN_W / 2.0,
                WIN_H / 2.0 - 20.0,
                &trf("The instrument file could not be read: {}", &[error]),
                12.0,
                crate::palette::ARM,
                Align2::CENTER_CENTER,
            );
        }
    }
    bottom_bar(ui, &painter, state, g);
    close
}

/// The top bar: the logo and title, the instrument's name, help, theme and close.
fn top_bar(ui: &mut egui::Ui, painter: &Painter, state: &SamplerView, g: G) -> bool {
    fx_look::paint_bar(painter, g.r(0.0, 0.0, WIN_W, TOP_BAR_H), true);
    fx_look::logo(painter, g.r(12.0, 11.0, 22.0, 22.0));
    text(
        painter,
        g,
        43.0,
        22.0,
        tr("Sampler"),
        14.0,
        txt(),
        Align2::LEFT_CENTER,
    );
    let field = g.r(WIN_W / 2.0 - 170.0, 8.0, 340.0, 28.0);
    painter.rect_filled(
        field,
        CornerRadius::same((g.d(9.0) as u8).max(2)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 82),
    );
    let name = state
        .data
        .as_ref()
        .map_or_else(|_| state.source.name(), |d| file_name(&d.path));
    text(
        painter,
        g,
        WIN_W / 2.0,
        22.0,
        &name,
        12.0,
        txt(),
        Align2::CENTER_CENTER,
    );

    let mut close = false;
    let help = g.r(WIN_W - 118.0, 9.0, 26.0, 26.0);
    let help_resp = fx_look::icon_button(ui, help, ui.scope_id().with("sampler_view_help"));
    if help_resp.clicked() {
        let on = !fx_look::help_mode(ui.ctx());
        fx_look::set_help_mode(ui.ctx(), on);
    }
    let ink = if fx_look::help_mode(ui.ctx()) {
        accent()
    } else {
        dim()
    };
    text(
        painter,
        g,
        WIN_W - 105.0,
        22.0,
        "?",
        12.0,
        ink,
        Align2::CENTER_CENTER,
    );
    let theme_rect = g.r(WIN_W - 84.0, 9.0, 26.0, 26.0);
    let theme_resp = fx_look::icon_button(ui, theme_rect, ui.scope_id().with("sampler_view_theme"));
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
    let close_rect = g.r(WIN_W - 50.0, 9.0, 26.0, 26.0);
    let close_resp = fx_look::icon_button(ui, close_rect, ui.scope_id().with("sampler_view_close"));
    if close_resp.clicked() {
        close = true;
    }
    let c = close_rect.center();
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
    close
}

/// The header line: the file's kind and path on the left, the totals on the right.
fn header(painter: &Painter, g: G, data: &ViewerData) {
    mono(
        painter,
        g,
        12.0,
        HEADER_Y,
        &format!("{} · {}", data.kind, short_path(&data.path)),
        10.5,
        dim(),
        Align2::LEFT_CENTER,
    );
    let totals = trf(
        "{} zones · {} groups · {} samples missing",
        &[&data.zones.len(), &data.groups, &data.missing],
    );
    mono(
        painter,
        g,
        WIN_W - 12.0,
        HEADER_Y,
        &totals,
        11.0,
        if data.missing > 0 {
            crate::palette::MONITOR
        } else {
            dim()
        },
        Align2::RIGHT_CENTER,
    );
}

/// The key scale the map and the keyboard share: a white key is one unit wide and a black key
/// sits on the boundary after the white keys below it, exactly as on a piano. Both drawings use
/// it, so a zone lines up with the keys under it (a linear key index would not).
struct KeyScale {
    begin: u16,
    end: u16,
    /// Each key's `(start, end)` in white-key units, indexed from `begin`.
    spans: Vec<(f32, f32)>,
    /// The scale's width in units (the number of white keys).
    units: f32,
}

impl KeyScale {
    fn new(key_low: u8, key_high: u8) -> Self {
        let begin = u16::from(key_low) - u16::from(key_low % 12);
        let end = (u16::from(key_high) + (11 - u16::from(key_high) % 12))
            .max(begin + 11)
            .min(127);
        let mut spans = Vec::with_capacity(usize::from(end - begin) + 1);
        let mut whites = 0u16;
        for key in begin..=end {
            if crate::auto_sampler::is_white_key(key as u8) {
                spans.push((whites as f32, whites as f32 + 1.0));
                whites += 1;
            } else {
                // A black key sits on the boundary between the white keys either side of it,
                // i.e. after the last white key below it.
                let boundary = whites as f32;
                spans.push((boundary - 0.3, boundary + 0.3));
            }
        }
        Self {
            begin,
            end,
            spans,
            units: whites.max(1) as f32,
        }
    }

    fn span(&self, key: u16) -> (f32, f32) {
        let key = key.clamp(self.begin, self.end);
        self.spans[(key - self.begin) as usize]
    }

    fn x(&self, units: f32, rect: Rect) -> f32 {
        rect.left() + units / self.units * rect.width()
    }
}

/// The mapping panel: every zone as a rectangle over keys (x) and velocity (y), the legend in
/// its title row and the keyboard under it.
fn map_panel(painter: &Painter, g: G, data: &ViewerData) {
    let panel = g.rect(MAP_PANEL);
    fx_look::glass(painter, panel, fx_look::RADIUS_PANEL);
    caps(painter, g, 24.0, 96.0, &tr("Mapping"), 9.0, faint());
    legend(painter, g);

    let map = g.rect(MAP_BODY);
    let body = map;
    let well = crate::palette::palette().well;
    painter.rect_filled(map, CornerRadius::same((g.d(6.0) as u8).max(2)), well);
    let (key_low, key_high) = data.key_span();
    let scale = KeyScale::new(key_low, key_high);
    let board_y = |screen_y: f32| (screen_y - g.c.y) / g.s;
    let y_of = |velocity: u8| {
        // Velocity 1 is the bottom row, 127 the top.
        let t = f32::from(velocity.saturating_sub(1)) / 126.0;
        map.bottom() - g.d(t * MAP_BODY.height())
    };

    // Octave lines, and velocity guides at the levels a player thinks in. The key names are on
    // the keyboard under the map; the scale here is the velocity one.
    for key in scale.begin..=scale.end {
        if key % 12 == 0 {
            let x = scale.x(scale.span(key).0, body);
            painter.line_segment(
                [pos2(x, map.top()), pos2(x, map.bottom())],
                Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
            );
        }
    }
    for (velocity, label) in [(127u8, "127"), (96, "96"), (64, "64"), (32, "32"), (1, "1")] {
        let y = y_of(velocity);
        painter.line_segment(
            [pos2(map.left(), y), pos2(map.right(), y)],
            Stroke::new(g.d(0.8), Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
        );
        mono(
            painter,
            g,
            44.0,
            board_y(y).clamp(MAP_BODY.min.y + 6.0, MAP_BODY.max.y - 6.0),
            label,
            8.0,
            faint(),
            Align2::RIGHT_CENTER,
        );
    }

    // The zones: a rectangle per zone, coloured by how it loops. They are drawn in order and
    // semi-transparent, so overlapping layers (velocity splits, round robins) read as such.
    for zone in &data.zones {
        let (left, _) = scale.span(u16::from(zone.key_low));
        let (_, right) = scale.span(u16::from(zone.key_high));
        let rect = Rect::from_min_max(
            pos2(scale.x(left, body), y_of(zone.vel_high)),
            pos2(scale.x(right, body), y_of(zone.vel_low)),
        )
        .shrink2(vec2(0.5, 0.5));
        let colour = zone.loop_mode.colour();
        // Mixed against the map's well rather than drawn see-through: the bands read as the
        // legend's colours on both themes, and a zone is opaque over the one below it (zone
        // maps split keys and velocities, so they only meet at their edges).
        let fill = fx_look::mix(well, colour, 0.55);
        painter.rect_filled(rect, CornerRadius::same(2), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(g.d(1.0), colour),
            StrokeKind::Inside,
        );
        if zone.missing {
            // A zone whose sample is not there is outlined in the alarm colour, so a broken
            // instrument reads at a glance.
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(g.d(1.4), crate::palette::ARM),
                StrokeKind::Inside,
            );
        }
    }

    keyboard(painter, g, &scale);
}

/// The legend of the map's four loop kinds, top right of the mapping panel.
fn legend(painter: &Painter, g: G) {
    let mut x = WIN_W - 24.0;
    for kind in [
        LoopKind::NoLoop,
        LoopKind::OneShot,
        LoopKind::Sustain,
        LoopKind::Continuous,
    ] {
        let label = kind.label();
        let width = g.d(label.chars().count() as f32 * 4.6) + g.d(14.0);
        x -= width;
        painter.rect_filled(g.r(x, 91.0, 8.0, 8.0), CornerRadius::same(2), kind.colour());
        text(
            painter,
            g,
            x + 12.0,
            96.0,
            label,
            9.0,
            dim(),
            Align2::LEFT_CENTER,
        );
        x -= g.d(10.0);
    }
}

/// The keyboard under the map: white keys, black keys and the C names. It is not interactive;
/// it exists so the map has a scale to be read against.
fn keyboard(painter: &Painter, g: G, scale: &KeyScale) {
    let keys = g.rect(KEYBOARD);
    let keyboard = g.rect(KEYBOARD);
    for key in scale.begin..=scale.end {
        if crate::auto_sampler::is_white_key(key as u8) {
            let (a, b) = scale.span(key);
            let x0 = scale.x(a, keyboard);
            let x1 = scale.x(b, keyboard);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(x0 + 0.5, keys.top()),
                    pos2((x1 - 0.5).max(x0 + 1.0), keys.bottom()),
                ),
                CornerRadius::same(1),
                Color32::from_gray(0xe9),
            );
        }
    }
    for key in scale.begin..=scale.end {
        if !crate::auto_sampler::is_white_key(key as u8) {
            let (a, b) = scale.span(key);
            let x0 = scale.x(a, keyboard);
            let x1 = scale.x(b, keyboard);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(x0, keys.top()),
                    pos2(x1.max(x0 + 1.0), keys.top() + g.d(19.0)),
                ),
                CornerRadius::same(1),
                Color32::from_gray(0x1b),
            );
        }
    }
    let board_x = |screen_x: f32| (screen_x - g.c.x) / g.s;
    for key in scale.begin..=scale.end {
        if key % 12 == 0 {
            let (a, b) = scale.span(key);
            let x = (scale.x(a, keyboard) + scale.x(b, keyboard)) / 2.0;
            mono(
                painter,
                g,
                board_x(x),
                KEYBOARD.max.y + 5.0,
                &crate::inspector::note_name(key as u8),
                8.0,
                faint(),
                Align2::CENTER_CENTER,
            );
        }
    }
}

/// The zone table: the read-only list of every zone's mapping.
fn zone_panel(ui: &mut egui::Ui, painter: &Painter, g: G, data: &ViewerData, scroll_end: bool) {
    let panel = g.rect(TABLE_PANEL);
    fx_look::glass(painter, panel, fx_look::RADIUS_PANEL);
    caps(painter, g, 24.0, 316.0, &tr("Zones"), 9.0, faint());
    let columns = columns();
    for (label, x) in [
        ("#", columns.index),
        (tr("Keys"), columns.keys),
        (tr("Root:"), columns.root),
        (tr("Velocity"), columns.velocity),
        (tr("Loop mode"), columns.loop_mode),
        (tr("Sample"), columns.sample),
    ] {
        if label == "#" {
            text(
                painter,
                g,
                x,
                TABLE_HEAD_Y,
                label,
                9.0,
                faint(),
                Align2::LEFT_CENTER,
            );
        } else {
            caps(painter, g, x, TABLE_HEAD_Y, label, 9.0, faint());
        }
    }
    divider(painter, g, TABLE_ROWS_TOP - 6.0);
    let rows_rect = g.r(
        16.0,
        TABLE_ROWS_TOP,
        WIN_W - 32.0,
        TABLE_ROWS_BOTTOM - TABLE_ROWS_TOP,
    );
    let row_h = g.d(ROW_H);
    let column_x = |x: f32| g.p(x, 0.0).x;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("sampler_view_zones")
        .auto_shrink([false, false]);
    if scroll_end {
        let max = (data.zones.len() as f32 * ROW_H - (TABLE_ROWS_BOTTOM - TABLE_ROWS_TOP)).max(0.0);
        scroll = scroll.vertical_scroll_offset(g.d(max));
    }
    let columns = &columns;
    let zones = &data.zones;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rows_rect), |ui| {
        // Only the visible rows are laid out: an instrument may have thousands of zones.
        scroll.show_rows(ui, row_h, zones.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(rows_rect.width());
            for i in range {
                let zone = &zones[i];
                let (row, _) =
                    ui.allocate_exact_size(vec2(rows_rect.width(), row_h), Sense::hover());
                let p = ui.painter();
                let y = row.center().y;
                if i % 2 == 1 {
                    p.rect_filled(row, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 5));
                }
                let ink = if zone.missing {
                    crate::palette::ARM
                } else {
                    txt()
                };
                p.text(
                    pos2(column_x(columns.index), y),
                    Align2::LEFT_CENTER,
                    format!("{}", i + 1),
                    g.mono(10.0),
                    faint(),
                );
                p.text(
                    pos2(column_x(columns.keys), y),
                    Align2::LEFT_CENTER,
                    key_range(zone.key_low, zone.key_high),
                    g.mono(10.5),
                    ink,
                );
                p.text(
                    pos2(column_x(columns.root), y),
                    Align2::LEFT_CENTER,
                    crate::inspector::note_name(zone.root),
                    g.mono(10.5),
                    dim(),
                );
                p.text(
                    pos2(column_x(columns.velocity), y),
                    Align2::LEFT_CENTER,
                    format!("{}–{}", zone.vel_low, zone.vel_high),
                    g.mono(10.5),
                    dim(),
                );
                p.text(
                    pos2(column_x(columns.loop_mode), y),
                    Align2::LEFT_CENTER,
                    zone.loop_mode.label(),
                    g.font(10.5),
                    zone.loop_mode.colour(),
                );
                p.text(
                    pos2(column_x(columns.sample), y),
                    Align2::LEFT_CENTER,
                    short_sample(&zone.sample),
                    g.mono(10.5),
                    ink,
                );
            }
        });
    });
    let _ = painter;
}

/// The table's column x positions, in board points.
struct Columns {
    index: f32,
    keys: f32,
    root: f32,
    velocity: f32,
    loop_mode: f32,
    sample: f32,
}

fn columns() -> Columns {
    Columns {
        index: 18.0,
        keys: 44.0,
        root: 150.0,
        velocity: 220.0,
        loop_mode: 310.0,
        sample: 430.0,
    }
}

fn key_range(low: u8, high: u8) -> String {
    if low == high {
        crate::inspector::note_name(low)
    } else {
        format!(
            "{}–{}",
            crate::inspector::note_name(low),
            crate::inspector::note_name(high)
        )
    }
}

/// The sample's file name, shortened from the left so the extension stays readable.
fn short_sample(sample: &str) -> String {
    let name = Path::new(sample)
        .file_name()
        .map_or_else(|| sample.to_string(), |n| n.to_string_lossy().into_owned());
    if name.chars().count() <= 40 {
        return name;
    }
    let tail: String = name.chars().skip(name.chars().count() - 38).collect();
    format!("…{tail}")
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn short_path(path: &Path) -> String {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return path.display().to_string();
    };
    match path.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn divider(painter: &Painter, g: G, y: f32) {
    painter.line_segment(
        [g.p(24.0, y), g.p(WIN_W - 24.0, y)],
        Stroke::new(g.d(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
}

/// The bottom bar: the read-only note on the left, the size pills on the right.
fn bottom_bar(ui: &mut egui::Ui, painter: &Painter, state: &mut SamplerView, g: G) {
    let bar = g.r(0.0, WIN_H - BOTTOM_BAR_H, WIN_W, BOTTOM_BAR_H);
    fx_look::paint_bar(painter, bar, false);
    text(
        painter,
        g,
        12.0,
        WIN_H - 17.0,
        tr("Read-only: the zone editor is not in this build yet."),
        10.0,
        dim(),
        Align2::LEFT_CENTER,
    );
    // S M L XL at the right, the window's own size (as the other stock windows).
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
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("sampler_view_size", i)),
            Sense::click(),
        );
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
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, SamplerUse};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "prowave-sampler-view-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An SFZ of three zones: two with their sample files, one without.
    fn sfz_fixture(dir: &Path) -> PathBuf {
        std::fs::write(dir.join("a.wav"), b"not read by the viewer").unwrap();
        std::fs::write(dir.join("b.wav"), b"not read by the viewer").unwrap();
        let sfz = dir.join("instrument.sfz");
        std::fs::write(
            &sfz,
            "<region> sample=a.wav lokey=48 hikey=52 pitch_keycenter=48 lovel=1 hivel=63 \
             loop_mode=loop_continuous group=1\n\
             <region> sample=b.wav lokey=53 hikey=57 pitch_keycenter=53 lovel=64 hivel=127 \
             loop_mode=one_shot group=2\n\
             <region> sample=missing.wav lokey=58 hikey=60 pitch_keycenter=58 \
             loop_mode=no_loop\n",
        )
        .unwrap();
        sfz
    }

    fn project_with(sampler: Option<SamplerUse>) -> Project {
        let mut p = Project::empty();
        p.tracks[0].sampler = sampler;
        p
    }

    #[test]
    fn an_sfz_instrument_reads_its_zones_counts_and_missing_samples() {
        let dir = temp_dir("sfz");
        let sfz = sfz_fixture(&dir);
        let data = read(&SamplerSource::Sfz(sfz.clone())).unwrap();
        assert_eq!(data.kind, "SFZ");
        assert_eq!(data.zones.len(), 3);
        assert_eq!(data.groups, 2, "two choke groups");
        assert_eq!(data.missing, 1, "missing.wav is not in the folder");
        let first = &data.zones[0];
        assert_eq!((first.key_low, first.key_high), (48, 52));
        assert_eq!((first.vel_low, first.vel_high), (1, 63));
        assert_eq!(first.root, 48);
        assert_eq!(first.loop_mode, LoopKind::Continuous);
        assert!(!first.missing);
        assert_eq!(data.zones[1].loop_mode, LoopKind::OneShot);
        assert_eq!(data.zones[2].loop_mode, LoopKind::NoLoop);
        assert!(data.zones[2].missing);
        assert_eq!(data.key_span(), (48, 60));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_instrument_file_is_an_error_not_a_panic() {
        let data = read(&SamplerSource::Sfz(PathBuf::from(
            "/no/such/instrument.sfz",
        )));
        assert!(data.is_err(), "an unreadable instrument reports its error");
        // An EXS file that is not an EXS file is reported the same way.
        let dir = temp_dir("exs");
        let bad = dir.join("bad.exs");
        std::fs::write(&bad, b"not an EXS instrument").unwrap();
        let error = read(&SamplerSource::Exs(bad)).unwrap_err();
        assert!(error.contains("bad.exs"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_viewer_opens_only_for_an_sfz_or_exs_instrument() {
        let mut p = project_with(None);
        assert!(open_for(&p, 0).is_none(), "no instrument yet");
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Audio {
            path: PathBuf::from("/tmp/x.wav"),
            root: 60,
            looped: false,
        }));
        assert!(
            open_for(&p, 0).is_none(),
            "a Quick Sampler is one sample, not a mapped instrument"
        );
        let dir = temp_dir("open");
        let sfz = sfz_fixture(&dir);
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz.clone())));
        let view = open_for(&p, 0).expect("an SFZ opens the viewer");
        assert_eq!(view.track, 0);
        assert_eq!(view.data.as_ref().unwrap().zones.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_window_draws_the_map_and_the_table_without_touching_the_project() {
        let dir = temp_dir("draw");
        let sfz = sfz_fixture(&dir);
        let mut p = project_with(Some(SamplerUse::new(SamplerSource::Sfz(sfz.clone()))));
        let mut state = open_for(&p, 0);
        assert!(state.is_some());
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut state));
        }
        assert!(state.is_some(), "the window stays open");
        assert_eq!(p.tracks.len(), 1, "viewing changes nothing");
        assert!(p.tracks[0].sampler.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_map_and_the_keyboard_share_one_key_scale() {
        let scale = KeyScale::new(48, 72);
        // C2 is the first white key of the span: one unit wide, starting at zero.
        assert_eq!(scale.span(48), (0.0, 1.0));
        // C#2 is a black key on the boundary between C2 and D2.
        assert_eq!(scale.span(49), (0.7, 1.3));
        // D#2, the last key of the first zone: the zone's right edge is its right half.
        assert_eq!(scale.span(51).1, 2.3);
        // C4, the last mapped key: 14 white keys before it, so its span ends at 15 units.
        assert_eq!(scale.span(72), (14.0, 15.0));
        // The scale covers whole octaves: the keyboard under the map is not cut mid-octave,
        // so it spans C2 to B4, 21 white keys.
        assert_eq!(scale.begin, 48);
        assert_eq!(scale.end, 83);
        assert_eq!(scale.units, 21.0);
    }

    #[test]
    fn the_zone_table_reads_like_a_mapping() {
        assert_eq!(key_range(48, 48), "C2");
        assert_eq!(key_range(48, 52), "C2–E2");
        assert_eq!(key_range(60, 62), "C3–D3");
        assert_eq!(short_sample("samples/Juno Pad C3.wav"), "Juno Pad C3.wav");
        assert_eq!(
            short_sample(&format!("{}.wav", "a".repeat(60)))
                .chars()
                .count(),
            39
        );
        // Every loop kind has a label and a colour, so the legend and the table always read.
        for kind in [
            LoopKind::NoLoop,
            LoopKind::OneShot,
            LoopKind::Continuous,
            LoopKind::Sustain,
        ] {
            assert!(!kind.label().is_empty());
            assert_ne!(kind.colour(), Color32::TRANSPARENT);
        }
    }
}
