//! Piano Roll (Logic Pro: Piano Roll editor): editor tabs, local toolbar, the left inspector
//! (Time Quantize, Scale Quantize, Velocity), piano keys, ruler with the region strip, and
//! the note grid.
//!
//! Works today: select (click, Shift-click, marquee), move (time and pitch, with Snap),
//! resize from the right edge, create (click), drag-select, delete (Del or right-click), keyboard nudging, Time Quantize
//! with Strength and Swing, Scale Quantize, velocity editing, zoom and scrolling. Edits go to
//! the project and reach the engine when the mouse is released. Score, Step Sequencer and
//! Smart Tempo are not implemented yet and show dimmed.
use crate::i18n::{tr, trf};
use crate::model::{Note, Project, TrackKind};
use crate::note_edit::{self, GRIDS, MODES, ROOTS};
use crate::tracks_area::{snap_step, snap_to, Snap};
use crate::widgets::todo_item;
use crate::UiState;
use egui::{
    pos2, vec2, Align2, Color32, FontId, Key, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};

const TAB_H: f32 = 26.0;
const TOOLBAR_H: f32 = 30.0;
const INSPECTOR_W: f32 = 240.0;
const KEYS_W: f32 = 48.0;
const RULER_H: f32 = 22.0;
const REGION_H: f32 = 18.0;
const SB_H: f32 = 12.0;
const VEL_H: f32 = 72.0;

/// Height of the overview strip above the ruler (design v4): the whole region at a glance.
const OVERVIEW_H: f32 = 14.0;
/// Width of the TrueMIDI dock on the right (design v4).
const TRUEMIDI_W: f32 = 260.0;
/// The narrowest the dock is ever drawn: below this its controls would have to overlap.
const TRUEMIDI_MIN_W: f32 = 220.0;
/// Width of the three panel buttons at the toolbar's right (Ruler / Events / TrueMIDI). Compact
/// enough that the toolbar keeps the Snap menu at the 1024-wide acceptance size.
const PANEL_BTN_W: f32 = 62.0;
const PANELS_W: f32 = 3.0 * PANEL_BTN_W + 2.0 * 6.0;
/// The tool icons' row, the Snap pop-up and the two zoom sliders, with the gap between them.
const TOOL_ROW_W: f32 = 9.0 * 28.0;
const SNAP_W: f32 = 128.0;
/// The "Snap:" caption takes this much left of the pop-up.
const SNAP_LABEL_W: f32 = 42.0;
const SLIDERS_W: f32 = 112.0;
const CLUSTER_GAP: f32 = 8.0;
/// The compact tool menu that replaces the icon row when the toolbar is too narrow for it.
const PICKER_W: f32 = 76.0;

/// The colours the piano roll paints, taken from the active palette so the editor reads as
/// the same family in Dark, Light and Black. The grid recedes into hairlines, the notes are the
/// brightest thing on screen, and every hover/selection colour is the palette's accent.
#[derive(Clone, Copy)]
struct Look {
    light: bool,
    panel: Color32,
    toolbar: Color32,
    text: Color32,
    label: Color32,
    dim: Color32,
    accent: Color32,
    accent_ink: Color32,
    selection: Color32,
    well: Color32,
    row_white: Color32,
    row_black: Color32,
    sub_line: Color32,
    beat_line: Color32,
    bar_line: Color32,
    octave_line: Color32,
    outside: Color32,
    key_white: Color32,
    key_black: Color32,
    key_edge: Color32,
    key_label: Color32,
    key_held: Color32,
    note_sel_edge: Color32,
    note_sel_glow: Color32,
    muted_fill: Color32,
    muted_edge: Color32,
    ruler_bg: Color32,
    ruler_text: Color32,
    ruler_tick: Color32,
    vel_bg: Color32,
    vel_grid: Color32,
    scroll_bg: Color32,
    scroll_thumb: Color32,
    scroll_thumb_hot: Color32,
    btn: Color32,
    btn_hot: Color32,
    btn_ink: Color32,
    btn_ink_off: Color32,
    node_bg: Color32,
    tab_on: Color32,
    tab_ink: Color32,
    hint: Color32,
}

impl Look {
    fn new() -> Self {
        Self::for_palette(crate::palette::palette(), crate::palette::light())
    }

    /// The look for one palette (the tests walk all three; the window uses the active one).
    fn for_palette(p: &crate::palette::Palette, light: bool) -> Self {
        // The two lanes: natural-key rows are the base, black-key rows a quiet step away from
        // them. Near-black tones have tiny contrast ratios, so the step is a fixed sRGB delta
        // (7 points) rather than a percentage. Night mode lifts the black-key rows instead of
        // darkening them, as design v4's boards do.
        let lift = |c: Color32, d: i32| {
            let f = |v: u8| (i32::from(v) + d).clamp(0, 255) as u8;
            Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
        };
        let (row_white, row_black) = if light {
            (p.well, p.ctrl)
        } else if p.app == crate::palette::BLACK.app {
            (p.lane, lift(p.lane, 7))
        } else {
            (p.lane, lift(p.lane, -7))
        };
        // A hairline of the palette's ink over the natural-key lane, opaque: light lines in a
        // dark palette, dark ones in Light.
        let line = move |a: u8| over(row_white, p.text, a);
        let key_white = if light {
            p.raise_
        } else {
            Color32::from_rgb(0xdf, 0xe4, 0xec)
        };
        let key_black = if light {
            Color32::from_rgb(0x25, 0x2b, 0x34)
        } else {
            Color32::from_rgb(0x12, 0x15, 0x1b)
        };
        let key_label = if light {
            p.text
        } else {
            Color32::from_rgb(0x33, 0x3a, 0x45)
        };
        let btn = p.ctrl;
        let btn_hot = p.ctrl_hi;
        Self {
            light,
            panel: p.panel,
            toolbar: p.bar,
            text: p.text,
            label: p.label,
            dim: p.dim,
            accent: p.accent,
            accent_ink: p.accent_text,
            selection: p.sel,
            well: p.well,
            row_white,
            row_black,
            sub_line: line(12),
            beat_line: line(26),
            bar_line: line(42),
            octave_line: line(70),
            outside: if light {
                Color32::from_rgba_unmultiplied(255, 255, 255, 120)
            } else {
                Color32::from_black_alpha(88)
            },
            key_white,
            key_black,
            key_edge: over(key_white, p.text, if light { 40 } else { 96 }),
            key_label,
            key_held: p.accent,
            note_sel_edge: p.accent,
            note_sel_glow: Color32::from_rgba_unmultiplied(
                p.accent.r(),
                p.accent.g(),
                p.accent.b(),
                70,
            ),
            muted_fill: mix(row_white, p.dim, 0.30),
            muted_edge: mix(row_white, p.dim, 0.62),
            ruler_bg: p.bar,
            ruler_text: p.text,
            ruler_tick: line(if light { 60 } else { 80 }),
            vel_bg: p.well,
            vel_grid: line(22),
            scroll_bg: p.bar,
            scroll_thumb: p.label,
            scroll_thumb_hot: p.text,
            btn,
            btn_hot,
            btn_ink: p.text,
            btn_ink_off: p.dim,
            node_bg: p.raise_,
            tab_on: p.accent,
            tab_ink: p.accent_text,
            hint: p.dim,
        }
    }

    /// The ink that reads on `fill` (used for the note names, whose fill is bright).
    fn ink_on(&self, fill: Color32) -> Color32 {
        let l = crate::palette::relative_luminance(fill);
        if l > 0.42 {
            Color32::from_rgb(0x0c, 0x14, 0x0d)
        } else {
            Color32::from_rgb(0xf4, 0xf7, 0xfb)
        }
    }
}

/// `ink` drawn over `base` at `alpha` (0–255), as an opaque colour: the grid hairlines are
/// plain colours so their contrast can be measured and they never double-dim a black-key lane.
fn over(base: Color32, ink: Color32, alpha: u8) -> Color32 {
    let t = f32::from(alpha) / 255.0;
    let f = |x: u8, y: u8| (f32::from(y) * (1.0 - t) + f32::from(x) * t).round() as u8;
    Color32::from_rgb(
        f(ink.r(), base.r()),
        f(ink.g(), base.g()),
        f(ink.b(), base.b()),
    )
}

/// `a` blended `t` of the way to `b` (the same sRGB component mix the palettes use).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// A note's body colour: the Logic velocity hue, darkened a little in the Light palette so it
/// still stands off white paper. Velocity is carried by the hue *and* by the note's height and
/// brightness (see the note drawing).
fn note_color(vel: u8, light: bool) -> Color32 {
    let c = velocity_color(vel);
    if light {
        // On white paper the Logic hues are too pale at mid velocities; deepen them so a note
        // still stands clearly off the lane.
        mix(c, Color32::BLACK, 0.26)
    } else {
        c
    }
}
/// Logic's velocity colours for a note: green when soft, yellow, then red when hard.
pub(crate) fn velocity_color(vel: u8) -> Color32 {
    let t = (vel as f32 / 127.0).clamp(0.0, 1.0);
    let green = Color32::from_rgb(60, 185, 70);
    let yellow = Color32::from_rgb(232, 200, 40);
    let red = Color32::from_rgb(216, 43, 40);
    if t < 0.5 {
        green.lerp_to_gamma(yellow, t / 0.5)
    } else {
        yellow.lerp_to_gamma(red, ((t - 0.5) / 0.37).min(1.0))
    }
}

/// The bright bar colour Logic gives a region in the editor (a yellow track: 253, 197, 0).
fn region_bar_color(c: Color32) -> Color32 {
    let max = c.r().max(c.g()).max(c.b()).max(1) as f32;
    let s = |v: u8| v as f32 * 253.0 / max;
    let (r, g, b) = (s(c.r()), s(c.g()), s(c.b()));
    let lum = 0.3 * r + 0.59 * g + 0.11 * b;
    let k = |v: f32| (lum + (v - lum) * 1.3).clamp(0.0, 253.0) as u8;
    Color32::from_rgb(k(r), k(g), k(b))
}

/// Live notes the Piano Roll wants to play; `main` forwards them to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audition {
    On {
        pitch: u8,
        vel: u8,
        track: u16,
    },
    Off {
        pitch: u8,
    },
    /// A controller played live on a track: its number (128 is the pitch bend) and value.
    Control {
        track: u16,
        number: u8,
        value: u16,
    },
}

/// The event panel's lanes, as FL's event editor and Logic's MIDI Draw list them.
const EVENT_LANES: [Option<u8>; 9] = [
    None,
    Some(1),
    Some(crate::model::PITCH_BEND),
    Some(11),
    Some(64),
    Some(7),
    Some(10),
    Some(2),
    Some(crate::model::CHANNEL_PRESSURE),
];

/// The name of an event panel lane.
fn event_lane_name(lane: Option<u8>) -> String {
    match lane {
        None => tr("Velocity").to_string(),
        Some(1) => tr("Modulation").to_string(),
        Some(crate::model::PITCH_BEND) => tr("Pitch Bend").to_string(),
        Some(11) => tr("Expression").to_string(),
        Some(64) => tr("Sustain").to_string(),
        Some(7) => tr("Volume").to_string(),
        Some(10) => tr("Pan").to_string(),
        Some(2) => tr("Breath").to_string(),
        Some(crate::model::CHANNEL_PRESSURE) => tr("Channel Pressure").to_string(),
        Some(n) => format!("CC {n}"),
    }
}

/// The largest value of a lane: 16383 for pitch bend, 127 for the others.
fn lane_max(num: u8) -> u16 {
    if num == crate::model::PITCH_BEND {
        16383
    } else {
        127
    }
}

/// Draws (`Some(value)`) or erases (`None`) controller `num` in the step that starts at `cell`:
/// the events already in that step go, and the new one is put in order. Returns whether
/// anything changed.
fn paint_control(
    controls: &mut Vec<crate::model::Control>,
    num: u8,
    cell: f32,
    step: f32,
    value: Option<u16>,
) -> bool {
    let before = controls.len();
    controls.retain(|c| !(c.num == num && c.start >= cell - 1e-4 && c.start < cell + step - 1e-4));
    let mut changed = controls.len() != before;
    if let Some(val) = value {
        let at = controls.partition_point(|c| c.start <= cell);
        controls.insert(
            at,
            crate::model::Control {
                start: cell,
                num,
                val,
            },
        );
        changed = true;
    }
    changed
}

/// FL Studio's piano roll tools, in FL's toolbar order, with FL's shortcut keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Draw,
    Paint,
    Delete,
    Mute,
    Slice,
    Select,
    Stretch,
    Zoom,
    Playback,
}

impl Tool {
    const ALL: [Tool; 9] = [
        Tool::Draw,
        Tool::Paint,
        Tool::Delete,
        Tool::Mute,
        Tool::Slice,
        Tool::Select,
        Tool::Stretch,
        Tool::Zoom,
        Tool::Playback,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::Draw => "Draw",
            Tool::Paint => "Paint",
            Tool::Delete => "Delete",
            Tool::Mute => "Mute",
            Tool::Slice => "Slice",
            Tool::Select => "Select",
            Tool::Stretch => "Stretch",
            Tool::Zoom => "Zoom (right-click zooms out)",
            Tool::Playback => "Playback",
        }
    }

    fn key(self) -> Key {
        match self {
            Tool::Draw => Key::P,
            Tool::Paint => Key::B,
            Tool::Delete => Key::D,
            Tool::Mute => Key::T,
            Tool::Slice => Key::C,
            Tool::Select => Key::E,
            Tool::Stretch => Key::X,
            Tool::Zoom => Key::Z,
            Tool::Playback => Key::Y,
        }
    }

    /// Every tool in the FL toolbar works now.
    fn enabled(self) -> bool {
        true
    }

    /// Tools where dragging a note moves it and dragging its end resizes it.
    fn moves_notes(self) -> bool {
        matches!(self, Tool::Draw | Tool::Paint | Tool::Select)
    }

    fn cursor(self) -> egui::CursorIcon {
        use egui::CursorIcon as C;
        match self {
            Tool::Draw | Tool::Paint => C::Crosshair,
            Tool::Delete => C::NotAllowed,
            Tool::Mute => C::Default,
            Tool::Slice => C::VerticalText,
            Tool::Select => C::Default,
            Tool::Stretch => C::ResizeHorizontal,
            Tool::Zoom => C::ZoomIn,
            Tool::Playback => C::PointingHand,
        }
    }

    /// The icon, as lines in a 16 × 16 box.
    fn icon(self) -> &'static [&'static [(f32, f32)]] {
        match self {
            Tool::Draw => &[
                &[
                    (3.0, 13.0),
                    (3.8, 10.0),
                    (11.0, 2.8),
                    (13.2, 5.0),
                    (6.0, 12.2),
                    (3.0, 13.0),
                ],
                &[(9.6, 4.2), (11.8, 6.4)],
            ],
            Tool::Paint => &[
                &[(13.5, 2.5), (8.0, 8.0)],
                &[
                    (8.0, 8.0),
                    (6.0, 7.6),
                    (4.4, 8.6),
                    (4.2, 10.4),
                    (3.6, 12.0),
                    (2.0, 12.5),
                    (4.5, 13.6),
                    (7.2, 13.0),
                    (8.4, 11.2),
                    (8.0, 8.0),
                ],
            ],
            Tool::Delete => &[
                &[
                    (2.5, 9.8),
                    (8.8, 3.5),
                    (12.8, 7.5),
                    (7.2, 13.1),
                    (4.6, 13.1),
                    (2.5, 9.8),
                ],
                &[(6.0, 6.3), (10.0, 10.3)],
                &[(7.2, 13.1), (13.5, 13.1)],
            ],
            Tool::Mute => &[
                &[(6.5, 11.5), (6.5, 4.2), (12.0, 2.8), (12.0, 10.2)],
                &[
                    (6.5, 11.5),
                    (5.6, 13.0),
                    (3.8, 13.0),
                    (3.1, 11.5),
                    (4.0, 10.0),
                    (5.6, 10.0),
                    (6.5, 11.5),
                ],
                &[(2.0, 2.0), (14.0, 14.0)],
            ],
            Tool::Slice => &[
                &[(8.0, 1.5), (8.0, 14.5)],
                &[(4.5, 5.5), (2.0, 8.0), (4.5, 10.5)],
                &[(11.5, 5.5), (14.0, 8.0), (11.5, 10.5)],
            ],
            Tool::Select => &[
                &[(2.0, 4.5), (2.0, 2.0), (4.5, 2.0)],
                &[(7.0, 2.0), (9.0, 2.0)],
                &[(11.5, 2.0), (14.0, 2.0), (14.0, 4.5)],
                &[(14.0, 7.0), (14.0, 9.0)],
                &[(14.0, 11.5), (14.0, 14.0), (11.5, 14.0)],
                &[(9.0, 14.0), (7.0, 14.0)],
                &[(4.5, 14.0), (2.0, 14.0), (2.0, 11.5)],
                &[(2.0, 9.0), (2.0, 7.0)],
            ],
            Tool::Stretch => &[
                &[(1.5, 3.0), (1.5, 13.0)],
                &[(14.5, 3.0), (14.5, 13.0)],
                &[(4.0, 8.0), (12.0, 8.0)],
                &[(6.0, 6.0), (4.0, 8.0), (6.0, 10.0)],
                &[(10.0, 6.0), (12.0, 8.0), (10.0, 10.0)],
            ],
            Tool::Zoom => &[
                &[
                    (12.0, 7.0),
                    (10.5, 3.5),
                    (7.0, 2.0),
                    (3.5, 3.5),
                    (2.0, 7.0),
                    (3.5, 10.5),
                    (7.0, 12.0),
                    (10.5, 10.5),
                    (12.0, 7.0),
                ],
                &[(10.6, 10.6), (14.0, 14.0)],
                &[(5.0, 7.0), (9.0, 7.0)],
                &[(7.0, 5.0), (7.0, 9.0)],
            ],
            Tool::Playback => &[
                &[
                    (2.0, 6.0),
                    (4.8, 6.0),
                    (8.5, 3.0),
                    (8.5, 13.0),
                    (4.8, 10.0),
                    (2.0, 10.0),
                    (2.0, 6.0),
                ],
                &[
                    (11.0, 5.5),
                    (12.3, 6.6),
                    (12.5, 8.0),
                    (12.3, 9.4),
                    (11.0, 10.5),
                ],
                &[
                    (12.8, 3.8),
                    (14.4, 6.0),
                    (14.7, 8.0),
                    (14.4, 10.0),
                    (12.8, 12.2),
                ],
            ],
        }
    }
}
enum Drag {
    None,
    /// Paint tool: notes are laid down along the drag; `last` is the start of the newest one.
    Paint {
        last: f32,
    },
    /// Delete tool: notes under the pointer are deleted while dragging.
    Erase,
    /// Slice tool: a line from `from` cuts the notes it crosses when the mouse is let go.
    Slice {
        from: Pos2,
    },
    /// Stretch tool: notes (index, start, length) scaled around their earliest start.
    Stretch {
        anchor_beat: f32,
        width: f32,
        orig: Vec<(usize, f32, f32)>,
    },
    /// Playback tool: plays the notes under the pointer.
    Play,
    Move {
        anchor_beat: f32,
        anchor_pitch: i32,
        orig: Vec<(usize, f32, u8)>,
    },
    Resize {
        anchor_beat: f32,
        orig: Vec<(usize, f32)>,
    },
    Marquee {
        from: Pos2,
    },
}

pub struct PianoView {
    /// Design v4: the three panel buttons at the top right (⌥O / ⌥E / ⌥T).
    pub show_ruler: bool,
    pub show_events: bool,
    pub show_truemidi: bool,
    /// What the TrueMIDI engine last said about itself (None: not running).
    pub truemidi_health: Option<crate::truemidi::Health>,
    /// The transcription job the dock is watching, if any.
    pub truemidi_job: Option<crate::truemidi::Tracking>,
    /// The dock's Record button: the input being recorded right now.
    pub truemidi_rec: Option<crate::truemidi::Recorder>,
    /// Dock options, as in design v4.
    pub truemidi_quantize: f32,
    pub truemidi_align: bool,
    pub truemidi_from_audio: bool,
    /// When that was asked, so the dock polls a few times a second at most.
    pub truemidi_checked: Option<f64>,
    /// Our DAW: the FL Studio tools (FL Tools menu) and their open window.
    pub fl: crate::fl_tools_ui::FlTools,
    tool: Tool,
    /// The event panel's lane: None = velocity, else a controller number (or `PITCH_BEND`,
    /// `CHANNEL_PRESSURE`).
    lane: Option<u8>,
    /// FL: length of the note touched last (new notes get it); 0 = one snap step.
    last_len: f32,
    /// A right-button drag that is deleting notes.
    right_erase: bool,
    /// Pitch currently sounding because of the mouse (key press or note edit).
    held: Option<u8>,
    /// Fit the region to the width of the editor on the next frame.
    fit: bool,
    /// Note whose velocity stem is being dragged in the velocity lane.
    vel_drag: Option<usize>,
    /// Keep `held` sounding until this time even if the mouse is up (click-created notes).
    release_at: Option<f64>,
    pub beat_px: f32,
    pub key_h: f32,
    scroll_x: f32,
    scroll_y: f32,
    pub selected: Vec<usize>,
    grid: usize,
    strength: f32,
    swing: f32,
    scale_root: Option<u8>,
    scale_mode: usize,
    new_velocity: u8,
    drag: Drag,
    centered_for: Option<(usize, usize)>,
    /// Edits waiting for the mouse to be released before the engine song is rebuilt.
    dirty: bool,
    /// The picture scenes keep the selection through the first centring (see
    /// [`PianoView::keep_selection_for_shot`]).
    keep_selection: bool,
}

impl Default for PianoView {
    fn default() -> Self {
        Self {
            show_ruler: true,
            show_events: true,
            show_truemidi: false,
            truemidi_health: None,
            truemidi_job: None,
            truemidi_rec: None,
            truemidi_quantize: 0.5,
            truemidi_align: true,
            truemidi_from_audio: true,
            truemidi_checked: None,
            tool: Tool::Draw,
            last_len: 0.0,
            lane: None,
            right_erase: false,
            held: None,
            fit: true,
            vel_drag: None,
            release_at: None,
            beat_px: 64.0,
            key_h: 12.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            selected: Vec::new(),
            grid: 3,
            strength: 1.0,
            swing: 0.0,
            scale_root: None,
            scale_mode: 0,
            new_velocity: 100,
            drag: Drag::None,
            centered_for: None,
            dirty: false,
            keep_selection: false,
            fl: Default::default(),
        }
    }
}

impl PianoView {
    /// The picture scenes: keep the selection while the editor centres the region on its first
    /// frame (opening a region normally clears it). The shot harness calls this; the app never
    /// does.
    pub fn keep_selection_for_shot(&mut self) {
        self.keep_selection = true;
    }

    /// The `pianoroll-zoom` picture: taller rows and a closer horizontal zoom, so the note names
    /// and the selection rings are visible. The shot harness calls this; the app never does.
    pub fn zoom_for_shot(&mut self, notes: &[Note]) {
        self.centered_for = Some((0, 0));
        self.fit = false;
        self.key_h = 16.0;
        self.beat_px = 72.0;
        self.scroll_x = 0.0;
        let (lo, hi) = notes
            .iter()
            .fold((127u8, 0u8), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
        let mid = if notes.is_empty() {
            60.0
        } else {
            (f32::from(lo) + f32::from(hi)) / 2.0
        };
        // The middle of the pitch range about a dozen rows below the grid's top: where the
        // editor's notes sit at 1024 × 700.
        self.scroll_y = ((127.0 - mid) * self.key_h - 11.0 * self.key_h).max(0.0);
    }
}

/// Starts, switches or stops the audition note; `pitch = None` releases.
fn audition(
    out: &mut Vec<Audition>,
    held: &mut Option<u8>,
    pitch: Option<u8>,
    vel: u8,
    track: u16,
) {
    if *held == pitch {
        return;
    }
    if let Some(old) = *held {
        out.push(Audition::Off { pitch: old });
    }
    if let Some(pitch) = pitch {
        out.push(Audition::On { pitch, vel, track });
    }
    *held = pitch;
}

/// The bars that start between `from` and `to` (beats from the region's start `origin`), as
/// (beats from `origin`, 0-based bar number).
fn bar_starts(p: &Project, origin: f64, from: f32, to: f32) -> Vec<(f64, u32)> {
    p.bars_in(origin + from as f64, origin + to as f64)
        .into_iter()
        .map(|b| (b.start - origin, b.bar0))
        .filter(|(rel, _)| *rel >= from as f64 - 1e-9)
        .collect()
}

/// Snap step in beats for the Piano Roll. Smart follows the zoom, like Logic's; when zoomed
/// out it falls back to the signature's beat (an eighth in 6/8).
fn piano_step(snap: Snap, beat_px: f32, beats_per_bar: f64, beat_unit: f64) -> f32 {
    match snap {
        Snap::Smart => match beat_px {
            x if x >= 160.0 => 0.0625,
            x if x >= 80.0 => 0.125,
            x if x >= 24.0 => 0.25,
            _ => beat_unit as f32,
        },
        other => snap_step(other, beat_px, beats_per_bar, beat_unit) as f32,
    }
}

/// Shortest a scrollbar thumb is drawn, so it stays easy to grab.
const MIN_THUMB: f32 = 24.0;

/// Length of a scrollbar thumb on a bar `track` long, for a `view` of `content`. Never shorter
/// than [`MIN_THUMB`] unless the bar itself is, and never longer than the bar: a panel dragged
/// very small must not crash the editor.
fn thumb_len(track: f32, view: f32, content: f32) -> f32 {
    let track = track.max(0.0);
    let share = if content > 0.0 { view / content } else { 1.0 };
    let len = track * share;
    if len.is_finite() {
        len.clamp(MIN_THUMB.min(track), track)
    } else {
        track
    }
}

fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("piano_roll", key))
}

// ---------------------------------------------------------------- palette-aware controls
// The shared widgets in `widgets` paint Logic's old fixed graphite. The editor paints every
// control itself from [`Look`] so Dark, Light and Black all read properly (the pop-up *menus*
// are egui's own, which the theme already colours from the palette).

/// A toolbar menu button ("Edit ⌄"), in the palette's ink.
fn menu_button(
    ui: &Ui,
    g: &Painter,
    left: f32,
    cy: f32,
    label: &str,
    id: egui::Id,
    lk: &Look,
) -> (egui::Response, f32) {
    let font = FontId::proportional(13.0);
    let w = g
        .layout_no_wrap(label.into(), font.clone(), lk.text)
        .size()
        .x
        + 22.0;
    let r = Rect::from_min_size(pos2(left, cy - 10.0), vec2(w, 20.0));
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        g.rect_filled(r, 4.0, lk.btn_hot);
    }
    g.text(
        pos2(r.left() + 6.0, cy),
        Align2::LEFT_CENTER,
        label,
        font,
        lk.text,
    );
    let c = pos2(r.right() - 8.0, cy + 1.0);
    g.add(Shape::line(
        vec![
            c + vec2(-3.0, -1.5),
            c + vec2(0.0, 1.5),
            c + vec2(3.0, -1.5),
        ],
        Stroke::new(1.3, lk.dim),
    ));
    (resp, w)
}

/// A pop-up value button ("Smart ⇕"), in the palette's control colours.
fn popup(ui: &Ui, g: &Painter, rect: Rect, id: egui::Id, text: &str, lk: &Look) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    g.rect_filled(rect, 4.0, if resp.hovered() { lk.btn_hot } else { lk.btn });
    let font = FontId::proportional(12.5);
    let shown = crate::mixer::elide(g, text, &font, rect.width() - 26.0);
    g.text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        lk.btn_ink,
    );
    let c = pos2(rect.right() - 9.0, rect.center().y);
    g.add(Shape::line(
        vec![
            c + vec2(-2.5, -1.5),
            c + vec2(0.0, -4.0),
            c + vec2(2.5, -1.5),
        ],
        Stroke::new(1.3, lk.btn_ink),
    ));
    g.add(Shape::line(
        vec![c + vec2(-2.5, 1.5), c + vec2(0.0, 4.0), c + vec2(2.5, 1.5)],
        Stroke::new(1.3, lk.btn_ink),
    ));
    resp
}

/// The editor's own horizontal slider (thin groove, round knob) in the palette's colours.
/// Returns the new 0..1 value when dragged.
fn slider(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    id: egui::Id,
    value: f32,
    enabled: bool,
    lk: &Look,
) -> Option<f32> {
    let cy = rect.center().y;
    let v = value.clamp(0.0, 1.0);
    let groove = Rect::from_min_max(pos2(rect.left(), cy - 2.0), pos2(rect.right(), cy + 2.0));
    g.rect_filled(groove, 2.0, lk.well);
    let knob = pos2(rect.left() + 6.0 + (rect.width() - 12.0) * v, cy);
    if v > 0.0 {
        let filled = Rect::from_min_max(groove.min, pos2(knob.x, groove.max.y));
        g.rect_filled(filled, 2.0, lk.accent);
    }
    let (fill, edge) = if enabled {
        (lk.text, lk.dim)
    } else {
        (lk.dim, lk.well)
    };
    g.circle_filled(knob, 6.0, fill);
    g.circle_stroke(knob, 6.0, Stroke::new(1.0, edge));
    if !enabled {
        return None;
    }
    let resp = ui.interact(rect.expand2(vec2(2.0, 5.0)), id, Sense::click_and_drag());
    resp.interact_pointer_pos()
        .map(|p| ((p.x - rect.left() - 6.0) / (rect.width() - 12.0).max(1.0)).clamp(0.0, 1.0))
}

fn is_black(pitch: i32) -> bool {
    matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Logic octave naming: pitch 60 is C3.
fn c_label(pitch: i32) -> String {
    format!("C{}", pitch / 12 - 2)
}

/// A note's name, e.g. "F5" or "C#4" (Logic octave naming: 60 is C3).
fn pitch_name(pitch: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[pitch.rem_euclid(12) as usize],
        pitch.div_euclid(12) - 2
    )
}

/// The region the editor shows: the selected MIDI region, else the first one of the track.
pub(crate) fn target_region(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    if let Some((t, r)) = s.tracks.selected {
        if p.tracks
            .get(t)
            .is_some_and(|tr| tr.kind != TrackKind::Audio && r < tr.regions.len())
        {
            return Some((t, r));
        }
    }
    let t = p.selected_track.min(p.tracks.len().checked_sub(1)?);
    let tr = &p.tracks[t];
    (tr.kind != TrackKind::Audio && !tr.regions.is_empty()).then_some((t, 0))
}

/// The editor tabs; the one for the region on show is lit, the rest are not there yet.
/// Returns the tab clicked (the Piano Roll and the Score switch when `switch` allows).
fn tabs(ui: &Ui, g: &Painter, bar: Rect, active: usize, switch: bool, lk: &Look) -> Option<usize> {
    let mut clicked = None;
    g.rect_filled(bar, 0.0, lk.panel);
    let tabs = [
        tr("Piano Roll"),
        tr("Score"),
        tr("Step Sequencer"),
        tr("Drummer Editor"),
        tr("Smart Tempo"),
    ];
    let font = FontId::proportional(12.5);
    let widths: Vec<f32> = tabs
        .iter()
        .map(|t| {
            g.layout_no_wrap((*t).into(), font.clone(), lk.text)
                .size()
                .x
                + 28.0
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let mut x = bar.center().x - total / 2.0;
    for (i, (t, w)) in tabs.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, bar.top() + 3.0), vec2(*w, TAB_H - 6.0));
        if switch && i < 2 {
            let resp = ui.interact(r, egui::Id::unique(("editor_tab", i)), Sense::click());
            if resp.hovered() && i != active {
                g.rect_filled(r, 4.0, lk.btn_hot);
            }
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        if i == active {
            g.rect_filled(r, 4.0, lk.tab_on);
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                *t,
                font.clone(),
                lk.tab_ink,
            );
        } else {
            // The editors that are not there yet are dimmed and inert.
            let live = switch && i < 2;
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                *t,
                font.clone(),
                if live { lk.text } else { lk.dim },
            );
        }
        x += *w;
    }
    clicked
}

struct Actions {
    delete: bool,
    select_all: bool,
    quantize: bool,
    scale: bool,
    /// Open the MIDI Transform window, with this preset (or as it was left).
    transform: Option<Option<crate::transform::Preset>>,
    /// Whether there is something to undo / redo, and the one picked in the Edit menu.
    can_undo: bool,
    can_redo: bool,
    undo: Option<crate::undo::UndoCmd>,
    /// Our DAW: an FL tool's window to open, or a one-click FL edit to run.
    fl_open: Option<crate::fl_tools_ui::Tool>,
    fl_quick: Option<crate::fl_tools_ui::Quick>,
}

fn toolbar(
    ui: &Ui,
    bar: Rect,
    v: &mut PianoView,
    has_sel: bool,
    snap: &mut Snap,
    act: &mut Actions,
    lk: &Look,
) {
    const NS: &str = "piano_toolbar";
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, lk.toolbar);
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, lk.sub_line),
    );
    let cy = bar.center().y;
    // Back chevron (nothing to go back to yet, so it is dim and inert, as before).
    g.add(Shape::line(
        vec![
            pos2(bar.left() + 19.0, cy - 5.0),
            pos2(bar.left() + 14.0, cy),
            pos2(bar.left() + 19.0, cy + 5.0),
        ],
        Stroke::new(1.3, lk.dim),
    ));
    let mut x = bar.left() + 32.0;
    let uid = |k: &str| egui::Id::unique((NS, k.to_string()));

    let (edit, w) = menu_button(ui, &g, x, cy, tr("Edit"), uid("Edit"), lk);
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(230.0);
        crate::widgets::undo_items(ui, act.can_undo, act.can_redo, &mut act.undo);
        ui.separator();
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(tr("Delete")).shortcut_text(tr("Del")),
            )
            .clicked()
        {
            act.delete = true;
            ui.close();
        }
        let sc = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            Key::A,
        ));
        if ui
            .add(egui::Button::new(tr("Select All")).shortcut_text(sc))
            .clicked()
        {
            act.select_all = true;
            ui.close();
        }
        ui.separator();
        if ui
            .add(egui::Button::new(tr("Quantize")).shortcut_text("Q"))
            .clicked()
        {
            act.quantize = true;
            ui.close();
        }
    });
    let (func, w) = menu_button(ui, &g, x, cy, tr("Functions"), uid("Functions"), lk);
    x += w + 2.0;
    egui::Popup::menu(&func).show(|ui| {
        ui.set_min_width(230.0);
        if ui
            .add_enabled(
                v.scale_root.is_some(),
                egui::Button::new(tr("Scale Quantize")),
            )
            .clicked()
        {
            act.scale = true;
            ui.close();
        }
        ui.separator();
        use crate::transform::Preset;
        for (label, preset) in [
            (tr("MIDI Transform…"), None),
            (tr("Transpose…"), Some(Preset::Transpose)),
            (tr("Legato"), Some(Preset::Legato)),
            (tr("Humanize…"), Some(Preset::Humanize)),
            (tr("Fixed Velocity…"), Some(Preset::FixedVelocity)),
        ] {
            if ui.button(label).clicked() {
                act.transform = Some(preset);
                ui.close();
            }
        }
        todo_item(ui, tr("Note Repeat…"));
    });
    // Our DAW: FL Studio's piano roll tools.
    let (fl_menu, w) = menu_button(ui, &g, x, cy, "FL Tools", uid("FL Tools"), lk);
    x += w + 2.0;
    egui::Popup::menu(&fl_menu).show(|ui| {
        ui.set_min_width(200.0);
        for tool in crate::fl_tools_ui::Tool::ALL {
            if ui.button(tool.name()).clicked() {
                act.fl_open = Some(tool);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Glue").clicked() {
            act.fl_quick = Some(crate::fl_tools_ui::Quick::Glue);
            ui.close();
        }
        if ui.button("Chop from Start").clicked() {
            act.fl_quick = Some(crate::fl_tools_ui::Quick::ChopFromStart);
            ui.close();
        }
    });
    let (view, w) = menu_button(ui, &g, x, cy, tr("View"), uid("View"), lk);
    x += w + 14.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(230.0);
        if ui.button(tr("Zoom In")).clicked() {
            v.beat_px = (v.beat_px * 1.25).min(400.0);
            ui.close();
        }
        if ui.button(tr("Zoom Out")).clicked() {
            v.beat_px = (v.beat_px / 1.25).max(12.0);
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Zoom to Fit")).clicked() {
            v.fit = true;
            ui.close();
        }
        todo_item(ui, tr("Note Colors"));
    });

    // FL Studio's tool buttons, drawn as icons (shortcut keys P B D T C E X Z Y), the Snap menu
    // and the two zoom sliders. `toolbar_right` places them from the right edge inwards so that
    // they never overlap the tool row or the three panel buttons: at a narrow width it drops the
    // sliders, then wears Snap down to its value, then replaces the icon row with a tool menu.
    let placed = toolbar_right(bar.right(), x, cy);
    if let Some((hz, vz)) = placed.sliders {
        let (lo, hi) = (12f32.ln(), 400f32.ln());
        let t = ((v.beat_px.ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
        if let Some(n) = slider(ui, &g, hz, uid("hz"), t, true, lk) {
            v.beat_px = (lo + n * (hi - lo)).exp();
        }
        let t = (v.key_h - 6.0) / 18.0;
        if let Some(n) = slider(ui, &g, vz, uid("vz"), t, true, lk) {
            v.key_h = 6.0 + n * 18.0;
        }
    }
    if let Some(snap_r) = placed.snap {
        let resp = popup(ui, &g, snap_r, uid("snap"), snap.label(), lk);
        egui::Popup::menu(&resp).show(|ui| {
            for m in Snap::ALL {
                if ui.selectable_label(*snap == m, m.label()).clicked() {
                    *snap = m;
                    ui.close();
                }
            }
        });
        if placed.snap_label {
            g.text(
                pos2(snap_r.left() - 6.0, cy),
                Align2::RIGHT_CENTER,
                tr("Snap:"),
                FontId::proportional(12.5),
                lk.dim,
            );
        }
    }
    if let Some(tx) = placed.tools {
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(tx + i as f32 * 28.0, cy - 11.0), vec2(26.0, 22.0));
            let resp = ui
                .interact(r, uid(&format!("tool_{i}")), Sense::click())
                .on_hover_text(format!("{} ({:?})", tool.name(), tool.key()));
            let on = v.tool == tool;
            if on {
                g.rect_filled(r, 5.0, lk.accent);
            } else if resp.hovered() && tool.enabled() {
                g.rect_filled(r, 5.0, lk.btn_hot);
            }
            let col = match (on, tool.enabled()) {
                (true, _) => lk.accent_ink,
                (false, true) => lk.text,
                (false, false) => lk.dim,
            };
            let o = r.center() - vec2(8.0, 8.0);
            for line in tool.icon() {
                let pts: Vec<Pos2> = line.iter().map(|&(px, py)| o + vec2(px, py)).collect();
                g.add(Shape::line(pts, Stroke::new(1.3, col)));
            }
            if resp.clicked() && tool.enabled() {
                v.tool = tool;
            }
        }
    }
    if let Some(r) = placed.picker {
        let (resp, _) = menu_button(ui, &g, r.left(), cy, v.tool.name(), uid("toolpicker"), lk);
        egui::Popup::menu(&resp).show(|ui| {
            for tool in Tool::ALL {
                let label = format!("{} ({:?})", tool.name(), tool.key());
                if ui
                    .add_enabled(
                        tool.enabled(),
                        egui::Button::new(label).selected(v.tool == tool),
                    )
                    .clicked()
                {
                    v.tool = tool;
                    ui.close();
                }
            }
        });
    }
}

/// Where the toolbar's right-hand cluster goes. Everything is placed from the right edge
/// inwards, so a control is either drawn where it fits or left out entirely; none is ever drawn
/// over another. Pure maths, so the "no clipped control" rule can be tested without a window.
#[derive(Clone, Copy, Debug, Default)]
struct ToolbarRight {
    /// Left edge of the 9-icon tool row, when it fits.
    tools: Option<f32>,
    /// The compact tool menu, when the icon row does not fit.
    picker: Option<Rect>,
    /// The Snap pop-up, and whether its "Snap:" caption fits beside it.
    snap: Option<Rect>,
    snap_label: bool,
    /// (key height slider, horizontal zoom slider).
    sliders: Option<(Rect, Rect)>,
}

fn toolbar_right(bar_right: f32, tools_x: f32, cy: f32) -> ToolbarRight {
    let right = bar_right - 8.0 - PANELS_W - CLUSTER_GAP;
    let avail = right - tools_x;
    let mut out = ToolbarRight::default();
    // The sliders are the first thing dropped: Zoom In / Out / Fit stay in the View menu.
    let sliders_need = TOOL_ROW_W + CLUSTER_GAP + SNAP_W + SNAP_LABEL_W + CLUSTER_GAP + SLIDERS_W;
    if avail >= sliders_need {
        let hz = Rect::from_min_size(pos2(right - SLIDERS_W, cy - 6.0), vec2(60.0, 12.0));
        let vz = Rect::from_min_size(pos2(hz.right() + 8.0, cy - 6.0), vec2(44.0, 12.0));
        out.sliders = Some((hz, vz));
    }
    let sliders_used = if out.sliders.is_some() {
        SLIDERS_W + CLUSTER_GAP
    } else {
        0.0
    };
    let snap_right = right - sliders_used;
    let snap_with_label = TOOL_ROW_W + CLUSTER_GAP + SNAP_W + SNAP_LABEL_W;
    let snap_plain = TOOL_ROW_W + CLUSTER_GAP + SNAP_W;
    let (snap_label, snap_used) = if avail >= snap_with_label + sliders_used {
        (true, SNAP_W + SNAP_LABEL_W + CLUSTER_GAP)
    } else if avail >= snap_plain + sliders_used {
        (false, SNAP_W + CLUSTER_GAP)
    } else {
        (false, 0.0)
    };
    if snap_used > 0.0 {
        out.snap = Some(Rect::from_min_size(
            pos2(snap_right - SNAP_W, cy - 10.0),
            vec2(SNAP_W, 20.0),
        ));
        out.snap_label = snap_label;
    }
    // Now the tool row (or, if even that does not fit, one menu button for the current tool).
    let row_right = snap_right - snap_used;
    if row_right - tools_x >= TOOL_ROW_W {
        out.tools = Some(tools_x);
    } else if row_right - tools_x >= PICKER_W {
        out.picker = Some(Rect::from_min_size(
            pos2(tools_x, cy - 10.0),
            vec2(PICKER_W, 20.0),
        ));
    }
    out
}

fn small_q(ui: &Ui, g: &Painter, r: Rect, key: &str, enabled: bool, lk: &Look) -> bool {
    let resp = enabled.then(|| ui.interact(r, id(("q", key)), Sense::click()));
    let hovered = resp.as_ref().is_some_and(|r| r.hovered());
    g.rect_filled(r, 4.0, if hovered { lk.btn_hot } else { lk.btn });
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        "Q",
        FontId::proportional(12.0),
        if enabled { lk.btn_ink } else { lk.btn_ink_off },
    );
    resp.is_some_and(|r| r.clicked())
}

/// Where every part of the piano roll goes in the panel it is given. Pure maths, so the
/// layout can be tested at 1024 × 700 (and at the narrowest window) without a window.
#[derive(Clone, Copy, Debug)]
struct RollLayout {
    insp: Rect,
    editor: Rect,
    dock: Option<Rect>,
    keys: Rect,
    grid: Rect,
    hbar: Rect,
    vbar: Rect,
    vel_rect: Rect,
    vel_label: Rect,
    overview: Rect,
    ruler: Rect,
    region_bar: Rect,
}

/// The TrueMIDI dock's width for a panel `body_w` wide: design v4's 260 points, narrowed when
/// the inspector and the keyboard would leave the grid too little room, but never so wide that
/// the grid disappears.
fn dock_width(body_w: f32, shown: bool) -> f32 {
    if !shown {
        return 0.0;
    }
    let keep_grid = 120.0;
    let room = body_w - INSPECTOR_W - KEYS_W - SB_H - keep_grid;
    TRUEMIDI_W.min(room.max(TRUEMIDI_MIN_W)).min(room.max(0.0))
}

/// The roll's boxes in its panel (see [`RollLayout`]).
fn layout(body: Rect, show_ruler: bool, show_events: bool, dock_w: f32) -> RollLayout {
    let width = body.width().max(0.0);
    let insp_w = INSPECTOR_W.min(width);
    let dock_w = dock_w.clamp(0.0, (width - insp_w).max(0.0));
    let insp = Rect::from_min_size(body.min, vec2(insp_w, body.height().max(0.0)));
    let dock = (dock_w > 0.5)
        .then(|| Rect::from_min_max(pos2(body.right() - dock_w, body.top()), body.max));
    let editor = Rect::from_min_max(
        pos2(insp.right(), body.top()),
        pos2(body.right() - dock_w, body.bottom()),
    );
    let ruler_h = if show_ruler { RULER_H } else { 0.0 };
    let region_h = if show_ruler { REGION_H } else { 0.0 };
    let overview_h = if show_ruler { OVERVIEW_H } else { 0.0 };
    let vel_h = if show_events { VEL_H } else { 0.0 };
    let lower = (editor.bottom() - SB_H - vel_h - 4.0).max(editor.top());
    let keys_right = (editor.left() + KEYS_W)
        .min(editor.right())
        .max(editor.left());
    let keys = Rect::from_min_max(
        pos2(
            editor.left(),
            (editor.top() + overview_h + ruler_h + region_h).min(lower),
        ),
        pos2(keys_right, lower),
    );
    let grid = Rect::from_min_max(
        pos2(keys.right(), keys.top()),
        pos2((editor.right() - SB_H).max(keys.right()), lower),
    );
    let hbar = Rect::from_min_max(
        pos2(grid.left(), grid.bottom()),
        pos2(grid.right(), grid.bottom() + SB_H),
    );
    let vbar = Rect::from_min_max(
        pos2(grid.right(), grid.top()),
        pos2(editor.right().max(grid.right()), grid.bottom()),
    );
    let vel_top = (hbar.bottom() + 4.0).min(editor.bottom());
    let vel_rect = Rect::from_min_max(
        pos2(grid.left(), vel_top),
        pos2(grid.right(), editor.bottom()),
    );
    let vel_label = Rect::from_min_max(
        pos2(keys.left(), vel_rect.top()),
        pos2(keys.right(), vel_rect.bottom()),
    );
    let overview = Rect::from_min_max(
        pos2(grid.left(), editor.top()),
        pos2(editor.right(), (editor.top() + overview_h).min(keys.top())),
    );
    let ruler = Rect::from_min_max(
        pos2(grid.left(), overview.bottom()),
        pos2(
            editor.right(),
            (overview.bottom() + ruler_h).min(keys.top()),
        ),
    );
    let region_bar = Rect::from_min_max(
        pos2(grid.left(), ruler.bottom()),
        pos2(editor.right(), (ruler.bottom() + region_h).min(keys.top())),
    );
    RollLayout {
        insp,
        editor,
        dock,
        keys,
        grid,
        hbar,
        vbar,
        vel_rect,
        vel_label,
        overview,
        ruler,
        region_bar,
    }
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let g = ui.painter_at(area);
    let lk = Look::new();
    g.rect_filled(area, 0.0, lk.panel);
    let tab_bar = Rect::from_min_size(area.min, vec2(area.width(), TAB_H));
    let region = target_region(p, s);
    // A Pattern or Drummer region has its own editor.
    let generated = region.and_then(|(t, r)| {
        p.tracks[t].regions[r]
            .generated
            .as_ref()
            .map(|g| matches!(g.source, crate::model::Generator::Drummer(_)))
    });
    // Ordinary MIDI regions can be shown as a score as well.
    let ordinary =
        region.is_some_and(|(t, r)| generated.is_none() && p.tracks[t].regions[r].folder.is_none());
    let active = match generated {
        None if ordinary && s.score_tab => 1,
        None => 0,
        Some(false) => 2,
        Some(true) => 3,
    };
    if let Some(i) = tabs(ui, &g, tab_bar, active, ordinary, &lk) {
        s.score_tab = i == 1;
    }
    if let (Some((ti, ri)), true) = (region, active == 1) {
        s.piano_focus = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| area.contains(pt));
        let body = Rect::from_min_max(pos2(area.left(), tab_bar.bottom()), area.max);
        crate::score::show(ui, p, s, ti, ri, body);
        return;
    }
    if let (Some((ti, ri)), Some(_)) = (region, generated) {
        s.piano_focus = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| area.contains(pt));
        let body = Rect::from_min_max(pos2(area.left(), tab_bar.bottom()), area.max);
        crate::step_editor::show(ui, p, s, ti, ri, body);
        return;
    }
    let bar = Rect::from_min_size(
        pos2(area.left(), tab_bar.bottom()),
        vec2(area.width(), TOOLBAR_H),
    );
    let body = Rect::from_min_max(pos2(area.left(), bar.bottom()), area.max);
    let hovered = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| area.contains(pt));
    s.piano_focus = hovered;
    let lay = layout(
        body,
        s.piano.show_ruler,
        s.piano.show_events,
        dock_width(body.width(), s.piano.show_truemidi),
    );

    let has_sel = !s.piano.selected.is_empty();
    let mut act = Actions {
        delete: false,
        select_all: false,
        quantize: false,
        scale: false,
        transform: None,
        fl_open: None,
        fl_quick: None,
        can_undo: s.can_undo,
        can_redo: s.can_redo,
        undo: None,
    };
    let mut snap = s.tracks.snap;
    toolbar(ui, bar, &mut s.piano, has_sel, &mut snap, &mut act, &lk);
    s.tracks.snap = snap;
    // Design v4: the panel buttons, and their key commands (⌥O / ⌥E / ⌥T).
    let (alt_o, alt_e, alt_t) = ui.input(|i| {
        let alt = i.modifiers.alt;
        (
            alt && i.key_pressed(egui::Key::O),
            alt && i.key_pressed(egui::Key::E),
            alt && i.key_pressed(egui::Key::T),
        )
    });
    let v0 = &mut s.piano;
    if alt_o {
        v0.show_ruler = !v0.show_ruler;
    }
    if alt_e {
        v0.show_events = !v0.show_events;
    }
    if alt_t {
        v0.show_truemidi = !v0.show_truemidi;
    }
    let panel_btn = |ui: &mut Ui, right: f32, label: &str, on: bool| -> (f32, bool) {
        let r = Rect::from_min_size(
            pos2(right - PANEL_BTN_W, bar.center().y - 11.0),
            vec2(PANEL_BTN_W, 22.0),
        );
        let resp = ui.interact(r, egui::Id::unique(("panel_btn", label)), Sense::click());
        let (fill, ink) = if on {
            (lk.accent, lk.accent_ink)
        } else if resp.hovered() {
            (lk.btn_hot, lk.text)
        } else {
            (lk.btn, lk.dim)
        };
        ui.painter().rect_filled(r, 4.0, fill);
        let font = FontId::proportional(11.0);
        let shown = crate::mixer::elide(ui.painter(), label, &font, r.width() - 10.0);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, shown, font, ink);
        (r.left() - 6.0, resp.clicked())
    };
    let (x, clicked) = panel_btn(
        ui,
        bar.right() - 8.0,
        &tr("TrueMIDI"),
        s.piano.show_truemidi,
    );
    if clicked {
        s.piano.show_truemidi = !s.piano.show_truemidi;
    }
    let (x, clicked) = panel_btn(ui, x, &tr("Events"), s.piano.show_events);
    if clicked {
        s.piano.show_events = !s.piano.show_events;
    }
    let (_, clicked) = panel_btn(ui, x, &tr("Ruler"), s.piano.show_ruler);
    if clicked {
        s.piano.show_ruler = !s.piano.show_ruler;
    }
    if let Some(preset) = act.transform {
        s.transform.open_with(preset);
    }
    if act.undo.is_some() {
        s.undo_cmd = act.undo;
    }

    if s.piano.show_truemidi {
        let now = ui.input(|i| i.time);
        if s.piano.truemidi_checked.is_none_or(|t| now - t > 3.0) {
            s.piano.truemidi_checked = Some(now);
            s.piano.truemidi_health = crate::truemidi::health().ok().flatten();
        }
        let Some(dock) = lay.dock else { return };

        ui.painter()
            .rect_filled(dock, 0.0, Color32::from_gray(0x22));
        ui.painter().vline(
            dock.left(),
            dock.y_range(),
            Stroke::new(1.0, Color32::from_gray(0x14)),
        );
        let mut y = dock.top() + 12.0;
        ui.painter().text(
            pos2(dock.left() + 12.0, y),
            Align2::LEFT_TOP,
            "TrueMIDI",
            FontId::proportional(15.0),
            Color32::from_gray(0xe8),
        );
        let (dot, line) = match &s.piano.truemidi_health {
            Some(h) if h.muscriptor => (
                Color32::from_rgb(0x6c, 0xd0, 0x5a),
                format!(
                    "engine ready · MuScriptor{}",
                    if h.busy { " · busy" } else { "" }
                ),
            ),
            Some(_) => (
                Color32::from_rgb(0xd8, 0xc0, 0x40),
                "engine ready · Classic only".to_string(),
            ),
            None => (
                Color32::from_rgb(0xe0, 0x8a, 0x3a),
                format!(
                    "engine not running · {}",
                    crate::truemidi::ENDPOINT.trim_start_matches("http://")
                ),
            ),
        };
        ui.painter()
            .circle_filled(pos2(dock.left() + 96.0, y + 6.0), 4.0, dot);
        ui.painter().text(
            pos2(dock.left() + 106.0, y),
            Align2::LEFT_TOP,
            line,
            FontId::proportional(11.0),
            lk.dim,
        );
        y += 30.0;

        // Choose a file, or drop one on the dock.
        let ready = s.piano.truemidi_health.is_some();
        let btn = Rect::from_min_size(pos2(dock.left() + 12.0, y), vec2(dock.width() - 24.0, 24.0));
        let resp = ui.interact(btn, egui::Id::unique("truemidi_choose"), Sense::click());
        ui.painter().rect_filled(
            btn,
            4.0,
            if ready {
                Color32::from_gray(0x33)
            } else {
                Color32::from_gray(0x2a)
            },
        );
        ui.painter().text(
            btn.center(),
            Align2::CENTER_CENTER,
            "Choose audio…  (or drop it here)",
            FontId::proportional(11.5),
            if ready {
                Color32::from_gray(0xe8)
            } else {
                lk.dim
            },
        );
        let mut start_from: Option<std::path::PathBuf> = None;
        // Record: capture the input, then hand the take to the engine (design v4's red button).
        let rec_r = Rect::from_min_size(
            pos2(dock.left() + 12.0, y + 30.0),
            vec2(dock.width() - 24.0, 24.0),
        );
        let recording = s.piano.truemidi_rec.is_some();
        let rec_resp = ui.interact(rec_r, egui::Id::unique("truemidi_record"), Sense::click());
        ui.painter().rect_filled(
            rec_r,
            4.0,
            if recording {
                Color32::from_rgb(0xc0, 0x39, 0x33)
            } else {
                Color32::from_gray(0x33)
            },
        );
        let rec_text = match &s.piano.truemidi_rec {
            Some(rec) => format!("Stop recording · {:.1} s", rec.elapsed(now)),
            None => "Record".to_string(),
        };
        ui.painter().text(
            rec_r.center(),
            Align2::CENTER_CENTER,
            rec_text,
            FontId::proportional(11.5),
            Color32::from_gray(0xee),
        );
        if rec_resp.clicked() && ready {
            if let Some(rec) = s.piano.truemidi_rec.take() {
                match rec.finish() {
                    Ok(path) => start_from = Some(path),
                    Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
                }
            } else {
                match crate::truemidi::start_recording(
                    None,
                    prowave_engine::InputSource::Stereo(0),
                    now,
                ) {
                    Ok(rec) => s.piano.truemidi_rec = Some(rec),
                    Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
                }
            }
        }
        if resp.clicked() && ready {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Audio",
                    &["wav", "aif", "aiff", "mp3", "flac", "m4a", "caf"],
                )
                .pick_file()
            {
                start_from = Some(path);
            }
        }
        // A file dropped anywhere over the dock starts a job.
        let hovered = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| dock.contains(pt));
        let dropped = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        if hovered {
            if let Some(path) = dropped.into_iter().next() {
                start_from = Some(path);
            }
        }
        if let Some(path) = start_from {
            let options = crate::truemidi::Options {
                // No hint: the engine treats a close hint as the truth (within 4%), which turned
                // a 150 BPM sample into the project's 152 BPM.
                bpm_hint: None,
                quantize: s.piano.truemidi_quantize,
                align_to_daw: s.piano.truemidi_align,
                estimate_velocity: s.piano.truemidi_from_audio,
            };
            match crate::truemidi::start(&path, options, now) {
                Ok(tracking) => {
                    s.piano.truemidi_job = Some(tracking);
                    s.status = Some("TrueMIDI: transcribing…".to_string());
                }
                Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
            }
        }
        y += 32.0;

        // Progress bar, as in design v4.
        let bar = Rect::from_min_size(pos2(dock.left() + 12.0, y), vec2(dock.width() - 24.0, 4.0));
        ui.painter().rect_filled(bar, 2.0, Color32::from_gray(0x30));
        let frac = match s
            .piano
            .truemidi_job
            .as_ref()
            .and_then(|j| j.progress.as_ref())
        {
            Some(crate::truemidi::Progress::Running { fraction, .. }) => *fraction,
            Some(crate::truemidi::Progress::Done(_)) => 1.0,
            _ => 0.0,
        };
        if frac > 0.0 {
            let done = Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height()));
            ui.painter().rect_filled(done, 2.0, lk.accent);
        }
        y += 12.0;

        // KEY / TEMPO / METER, from the finished job when there is one.
        let (bpm, key) = match s
            .piano
            .truemidi_job
            .as_ref()
            .and_then(|j| j.progress.as_ref())
        {
            Some(crate::truemidi::Progress::Done(r)) => (r.bpm, r.key.clone()),
            _ => (f64::from(p.tempo), String::new()),
        };
        let (num, den) = p
            .sigs()
            .signature_of_bar(p.beats_to_bar(p.position_beats) as u32);
        let meter = format!("{num}/{den}");
        let box_w = (dock.width() - 24.0 - 16.0) / 3.0;
        for (i, (label, value)) in [
            (
                "KEY",
                if key.is_empty() {
                    "—".to_string()
                } else {
                    key
                },
            ),
            ("TEMPO", format!("{bpm:.1}")),
            ("METER", meter),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(dock.left() + 12.0 + i as f32 * (box_w + 8.0), y),
                vec2(box_w, 34.0),
            );
            ui.painter().rect_filled(r, 4.0, Color32::from_gray(0x2c));
            ui.painter().text(
                pos2(r.left() + 6.0, r.top() + 3.0),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(8.5),
                lk.dim,
            );
            ui.painter().text(
                pos2(r.left() + 6.0, r.top() + 15.0),
                Align2::LEFT_TOP,
                value,
                FontId::proportional(12.0),
                Color32::from_gray(0xe8),
            );
        }
        y += 44.0;

        // Quantize.
        ui.painter().text(
            pos2(dock.left() + 12.0, y),
            Align2::LEFT_TOP,
            "Quantize",
            FontId::proportional(11.0),
            lk.dim,
        );
        let q_r = Rect::from_min_size(
            pos2(dock.left() + 70.0, y - 4.0),
            vec2(dock.width() - 70.0 - 52.0, 18.0),
        );
        ui.put(
            q_r,
            egui::Slider::new(&mut s.piano.truemidi_quantize, 0.0..=1.0).show_value(false),
        );
        ui.painter().text(
            pos2(dock.right() - 46.0, y),
            Align2::LEFT_TOP,
            format!("{:.0}%", s.piano.truemidi_quantize * 100.0),
            FontId::proportional(11.0),
            Color32::from_gray(0xe8),
        );
        y += 24.0;

        // The two switches from the design.
        let align_r =
            Rect::from_min_size(pos2(dock.left() + 8.0, y), vec2(dock.width() - 16.0, 18.0));
        ui.put(
            align_r,
            egui::Checkbox::new(&mut s.piano.truemidi_align, "Line up with project tempo"),
        );
        y += 22.0;
        let vel_r =
            Rect::from_min_size(pos2(dock.left() + 8.0, y), vec2(dock.width() - 16.0, 18.0));
        ui.put(
            vel_r,
            egui::Checkbox::new(&mut s.piano.truemidi_from_audio, "Velocity from audio"),
        );
        y += 26.0;

        // The job, if there is one.
        if let Some(job) = &mut s.piano.truemidi_job {
            if now - job.checked > 0.5 {
                job.checked = now;
                if let Ok(progress) = crate::truemidi::progress(&job.id) {
                    job.progress = Some(progress);
                }
            }
            let text = match &job.progress {
                None | Some(crate::truemidi::Progress::Queued) => "queued".to_string(),
                Some(crate::truemidi::Progress::Running { fraction, message }) => {
                    format!("{message} · {:.0}%", fraction * 100.0)
                }
                Some(crate::truemidi::Progress::Done(r)) => {
                    format!("done · {} BPM · {}", r.bpm, r.key)
                }
                Some(crate::truemidi::Progress::Failed(e)) => format!("failed · {e}"),
            };
            ui.painter().text(
                pos2(dock.left() + 12.0, y),
                Align2::LEFT_TOP,
                text,
                FontId::proportional(11.0),
                lk.dim,
            );
            y += 18.0;
        }

        // Parts: click Open to add one to the project.
        let parts: Vec<crate::truemidi::Part> = s
            .piano
            .truemidi_job
            .as_ref()
            .and_then(|j| match &j.progress {
                Some(crate::truemidi::Progress::Done(r)) => Some(r.parts.clone()),
                _ => None,
            })
            .unwrap_or_default();
        for (i, part) in parts.iter().enumerate() {
            let row =
                Rect::from_min_size(pos2(dock.left() + 8.0, y), vec2(dock.width() - 16.0, 30.0));
            let open =
                Rect::from_min_size(pos2(row.right() - 52.0, row.top() + 4.0), vec2(48.0, 22.0));
            let split_r =
                Rect::from_min_size(pos2(row.right() - 108.0, row.top() + 4.0), vec2(52.0, 22.0));
            // Dragging the row (anywhere but the Open button) carries the MIDI file to a track.
            let drag_r = Rect::from_min_max(row.min, pos2(split_r.left() - 4.0, row.bottom()));
            let drag = ui.interact(
                drag_r,
                egui::Id::unique(("truemidi_drag", i)),
                Sense::drag(),
            );
            if drag.drag_started() {
                egui::DragAndDrop::set_payload(ui.ctx(), part.midi.clone());
            }
            if drag.dragged() {
                if let Some(pt) = ui.ctx().pointer_interact_pos() {
                    ui.painter().text(
                        pt + vec2(12.0, -8.0),
                        Align2::LEFT_TOP,
                        &part.name,
                        FontId::proportional(12.0),
                        lk.accent,
                    );
                }
            }
            ui.painter().rect_filled(row, 3.0, Color32::from_gray(0x2c));
            ui.painter().text(
                pos2(row.left() + 6.0, row.top() + 3.0),
                Align2::LEFT_TOP,
                &part.name,
                FontId::proportional(11.5),
                Color32::from_gray(0xe8),
            );
            let detail = match part.range {
                Some((lo, hi)) => format!("{} notes · {lo}–{hi}", part.notes),
                None => format!("{} notes", part.notes),
            };
            ui.painter().text(
                pos2(row.left() + 6.0, row.top() + 15.0),
                Align2::LEFT_TOP,
                detail,
                FontId::proportional(10.0),
                lk.dim,
            );
            let resp = ui.interact(open, egui::Id::unique(("truemidi_part", i)), Sense::click());
            ui.painter()
                .rect_filled(open, 3.0, Color32::from_gray(0x3d));
            ui.painter().text(
                open.center(),
                Align2::CENTER_CENTER,
                "Open",
                FontId::proportional(10.5),
                Color32::from_gray(0xe8),
            );
            let split_resp = ui.interact(
                split_r,
                egui::Id::unique(("truemidi_split", i)),
                Sense::click(),
            );
            ui.painter()
                .rect_filled(split_r, 3.0, Color32::from_gray(0x3d));
            ui.painter().text(
                split_r.center(),
                Align2::CENTER_CENTER,
                "Split",
                FontId::proportional(10.5),
                Color32::from_gray(0xe8),
            );
            if split_resp.clicked() {
                match crate::truemidi_split::import_split(p, std::path::Path::new(&part.midi)) {
                    Ok(n) => s.status = Some(format!("TrueMIDI: split into {n} tracks")),
                    Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
                }
            }
            if resp.clicked() {
                match crate::midi_file::import_path(p, std::path::Path::new(&part.midi)) {
                    Ok(n) => s.status = Some(format!("TrueMIDI: added {n} to the project")),
                    Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
                }
            }
            y += 34.0;
        }
    }

    let Some((ti, ri)) = region else {
        g.text(
            body.center(),
            Align2::CENTER_CENTER,
            tr("Select a MIDI region to edit its notes"),
            FontId::proportional(13.0),
            lk.dim,
        );
        return;
    };
    // A take folder's notes are its comp: they are edited after it is flattened.
    if p.tracks[ti].regions[ri].folder.is_some() {
        g.text(
            body.center(),
            Align2::CENTER_CENTER,
            tr("This is a take folder: flatten it to edit its notes"),
            FontId::proportional(13.0),
            lk.dim,
        );
        return;
    }
    let origin = p.region_start_beats(&p.tracks[ti].regions[ri]);
    // The bar and beat length where the region starts (the grid draws every bar on its own).
    let bpb = p.bar_len_at(origin);
    let unit = p.beat_unit_at(origin);
    let (region_name, start_bar, len_beats) = {
        let r = &p.tracks[ti].regions[ri];
        (r.name.clone(), r.start_bar, p.region_len_beats(r) as f32)
    };
    let track_name = p.tracks[ti].name.clone();
    let region_color = region_bar_color(p.tracks[ti].color);
    let position = p.position_beats - origin;

    // Layout: the inspector, the dock and the editor's boxes (see [`RollLayout`]).
    let RollLayout {
        insp,
        editor,
        keys,
        grid,
        hbar,
        vbar,
        vel_rect,
        vel_label,
        overview,
        ruler,
        region_bar,
        ..
    } = lay;

    let v = &mut s.piano;
    let (down, now) = ui.input(|i| (i.pointer.primary_down(), i.time));
    if v.held.is_some() && !down {
        match v.release_at {
            Some(t) if now < t => ui
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(30)),
            _ => {
                audition(&mut s.audition, &mut v.held, None, 0, 0);
                v.release_at = None;
            }
        }
    }
    let track_u8 = ti.min(u16::MAX as usize) as u16;
    let notes_len = p.tracks[ti].regions[ri].notes.len();
    v.selected.retain(|i| *i < notes_len);

    // Centre on the notes when a different region is opened.
    if v.centered_for != Some((ti, ri)) {
        v.centered_for = Some((ti, ri));
        v.fit = true;
        let notes = &p.tracks[ti].regions[ri].notes;
        let (lo, hi) = notes
            .iter()
            .fold((127u8, 0u8), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
        let mid = if notes.is_empty() {
            60.0
        } else {
            (lo as f32 + hi as f32) / 2.0
        };
        v.scroll_y = (127.0 - mid) * v.key_h - grid.height() / 2.0;
        v.scroll_x = 0.0;
        if v.keep_selection {
            v.keep_selection = false;
        } else {
            v.selected.clear();
        }
    }

    if v.fit {
        v.fit = false;
        v.beat_px = ((grid.width() - 16.0) / len_beats.max(1.0)).clamp(12.0, 400.0);
        v.scroll_x = 0.0;
    }

    // Wheel: vertical scroll; Shift = horizontal; Ctrl/Cmd = horizontal zoom.
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| editor.contains(pt))
    {
        let (d, m) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        if m.command && d.y != 0.0 {
            v.beat_px = (v.beat_px * (1.0 + d.y * 0.003)).clamp(12.0, 400.0);
        } else if m.shift {
            v.scroll_x -= d.y + d.x;
        } else {
            v.scroll_x -= d.x;
            v.scroll_y -= d.y;
        }
    }
    v.scroll_y = v
        .scroll_y
        .clamp(0.0, (128.0 * v.key_h - grid.height()).max(0.0));
    let content_w = ((len_beats + 2.0) * v.beat_px).max(grid.width());
    let content_h = 128.0 * v.key_h;
    {
        let gs = ui.painter_at(Rect::from_min_max(hbar.min, vbar.max));
        gs.rect_filled(hbar, 0.0, lk.scroll_bg);
        gs.rect_filled(vbar, 0.0, lk.scroll_bg);
        let tw = hbar.width();
        let thumb_w = thumb_len(tw, grid.width(), content_w);
        let max_x = (content_w - grid.width()).max(1.0);
        let thumb_x = hbar.left() + (tw - thumb_w) * (v.scroll_x / max_x).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(thumb_x, hbar.top() + 2.0),
            vec2(thumb_w, hbar.height() - 4.0),
        );
        let r = ui.interact(thumb, id("hthumb"), Sense::drag());
        if r.dragged() {
            v.scroll_x += r.drag_delta().x * max_x / (tw - thumb_w).max(1.0);
        }
        gs.rect_filled(
            thumb,
            4.0,
            if r.hovered() || r.dragged() {
                lk.scroll_thumb_hot
            } else {
                lk.scroll_thumb
            },
        );

        let th = vbar.height();
        let thumb_h = thumb_len(th, grid.height(), content_h);
        let max_y = (content_h - grid.height()).max(1.0);
        let thumb_y = vbar.top() + (th - thumb_h) * (v.scroll_y / max_y).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(vbar.left() + 2.0, thumb_y),
            vec2(vbar.width() - 4.0, thumb_h),
        );
        let r = ui.interact(thumb, id("vthumb"), Sense::drag());
        if r.dragged() {
            v.scroll_y += r.drag_delta().y * max_y / (th - thumb_h).max(1.0);
        }
        gs.rect_filled(
            thumb,
            4.0,
            if r.hovered() || r.dragged() {
                lk.scroll_thumb_hot
            } else {
                lk.scroll_thumb
            },
        );
    }
    v.scroll_y = v.scroll_y.clamp(0.0, (content_h - grid.height()).max(0.0));
    v.scroll_x = v.scroll_x.clamp(0.0, (content_w - grid.width()).max(0.0));
    let (beat_px, key_h, scroll_x, scroll_y) = (v.beat_px, v.key_h, v.scroll_x, v.scroll_y);
    let x_of = |beat: f32| grid.left() + beat * beat_px - scroll_x;
    let y_of = |pitch: i32| grid.top() + (127 - pitch) as f32 * key_h - scroll_y;
    let beat_at = |x: f32| (x - grid.left() + scroll_x) / beat_px;
    let pitch_at =
        |y: f32| (127 - ((y - grid.top() + scroll_y) / key_h).floor() as i32).clamp(0, 127);
    let step = piano_step(s.tracks.snap, beat_px, bpb, unit);
    let bars = bar_starts(
        p,
        origin,
        scroll_x / beat_px,
        (scroll_x + grid.width()) / beat_px,
    );

    // ---- Grid background: the lanes and lines only separate things; the notes must be the
    // brightest thing on screen. Black-key lanes are a quiet step away from the white ones,
    // octave (C) rows get a slightly stronger hairline, bar lines stay low contrast, the beat
    // line is one step stronger, and the lightest subdivisions appear only when zoomed in.
    let gg = ui.painter_at(grid);
    gg.rect_filled(grid, 0.0, lk.row_white);
    let top_pitch = pitch_at(grid.top());
    let bottom_pitch = pitch_at(grid.bottom());
    for pitch in bottom_pitch..=top_pitch {
        let y = y_of(pitch);
        let row = Rect::from_min_size(pos2(grid.left(), y), vec2(grid.width(), key_h));
        if is_black(pitch) {
            gg.rect_filled(row, 0.0, lk.row_black);
        }
    }
    let first = ((scroll_x / beat_px).floor() as i32).max(0);
    let last = ((scroll_x + grid.width()) / beat_px).ceil() as i32;
    // Subdivisions only once they are at least two points apart, and never across the whole
    // grid when they would read as noise.
    let sub = (step < 1.0 && step * beat_px >= 7.0).then_some(step);
    for b in first..=last {
        if let Some(st) = sub {
            let mut k = st;
            while k < 1.0 {
                let sx = x_of(b as f32 + k);
                gg.line_segment(
                    [pos2(sx, grid.top()), pos2(sx, grid.bottom())],
                    Stroke::new(1.0, lk.sub_line),
                );
                k += st;
            }
        }
    }
    for &(rel, _) in &bars {
        let bx = x_of(rel as f32);
        gg.line_segment(
            [pos2(bx, grid.top()), pos2(bx, grid.bottom())],
            Stroke::new(1.0, lk.bar_line),
        );
    }
    // Beats: a touch stronger than the bars around them.
    let bpb_i = bpb.max(1.0) as i32;
    for b in first..=last {
        if b.rem_euclid(bpb_i) == 0 {
            continue;
        }
        let bx = x_of(b as f32);
        gg.line_segment(
            [pos2(bx, grid.top()), pos2(bx, grid.bottom())],
            Stroke::new(1.0, lk.beat_line),
        );
    }
    for pitch in bottom_pitch..=top_pitch {
        if pitch % 12 == 0 {
            let y = y_of(pitch);
            gg.line_segment(
                [pos2(grid.left(), y), pos2(grid.right(), y)],
                Stroke::new(1.0, lk.octave_line),
            );
        }
    }
    // Outside the region: dim.
    let (rx0, rx1) = (x_of(0.0), x_of(len_beats));
    if rx0 > grid.left() {
        gg.rect_filled(
            Rect::from_min_max(grid.min, pos2(rx0.min(grid.right()), grid.bottom())),
            0.0,
            lk.outside,
        );
    }
    if rx1 < grid.right() {
        gg.rect_filled(
            Rect::from_min_max(pos2(rx1.max(grid.left()), grid.top()), grid.max),
            0.0,
            lk.outside,
        );
    }

    // ---- Piano keys: press to play, drag to glissando
    let kresp = ui.interact(keys, id("keys"), Sense::click_and_drag());
    if kresp.is_pointer_button_down_on() {
        if let Some(pt) = kresp.interact_pointer_pos() {
            audition(
                &mut s.audition,
                &mut v.held,
                Some(pitch_at(pt.y) as u8),
                100,
                track_u8,
            );
            v.release_at = None;
        }
    }

    // ---- Interaction (FL Studio behaviour: Draw, Paint, Delete, Slice, Select, Stretch, Zoom,
    // Playback; right-click or right-drag deletes; Cmd/Ctrl-drag selects; Shift-drag on a note
    // copies; Option/Alt turns snap off; new notes take the length of the last note touched).
    let resp = ui.interact(grid, id("grid"), Sense::click_and_drag());
    let (shift, alt, marquee_key) = ui.input(|i| {
        (
            i.modifiers.shift,
            i.modifiers.alt,
            i.modifiers.command || i.modifiers.ctrl,
        )
    });
    let step = if alt { 1.0 / 240.0 } else { step };
    let new_len = if v.last_len > 0.0 {
        v.last_len
    } else {
        step.max(0.0625)
    };
    let edge_beats = 10.0 / beat_px;
    let (notes, region_controls) = {
        let r = &mut p.tracks[ti].regions[ri];
        (&mut r.notes, &mut r.controls)
    };
    let (secondary, secondary_down, hover, down_now) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.button_down(egui::PointerButton::Secondary),
            i.pointer.hover_pos(),
            i.pointer.primary_down(),
        )
    });
    let tool = v.tool;
    let mut zoom_by: Option<(f32, f32)> = None;
    if let Some(pt) = hover.filter(|pt| grid.contains(*pt) && resp.hovered()) {
        let (beat, pitch) = (beat_at(pt.x), pitch_at(pt.y));
        let over_note = note_edit::hit_note(notes, beat, pitch as u8, edge_beats);
        let on_edge = over_note.is_some_and(|(_, e)| e) && tool.moves_notes();
        ui.ctx()
            .set_cursor_icon(if on_edge || matches!(v.drag, Drag::Resize { .. }) {
                egui::CursorIcon::ResizeHorizontal
            } else {
                tool.cursor()
            });
        if tool == Tool::Zoom {
            if secondary {
                zoom_by = Some((1.0 / 1.5, pt.x));
            }
        } else if secondary || (secondary_down && v.right_erase) {
            // FL: right-click deletes, and keeps deleting while the button is held.
            v.right_erase = true;
            if let Some((i, _)) = over_note {
                notes.remove(i);
                v.selected.clear();
                v.dirty = true;
            }
        }
    }
    if !secondary_down {
        v.right_erase = false;
    }
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let Some(pt) = origin.or(resp.interact_pointer_pos()) {
            let (beat, pitch) = (beat_at(pt.x), pitch_at(pt.y));
            let hit = note_edit::hit_note(notes, beat, pitch as u8, edge_beats);
            v.drag = match (tool, hit) {
                _ if marquee_key => {
                    if !shift {
                        v.selected.clear();
                    }
                    Drag::Marquee { from: pt }
                }
                (Tool::Delete, _) => Drag::Erase,
                (Tool::Slice, _) => Drag::Slice { from: pt },
                (Tool::Playback, _) => Drag::Play,
                (Tool::Zoom | Tool::Mute, _) => Drag::None,
                (Tool::Stretch, _) => {
                    let sel: Vec<usize> = if v.selected.is_empty() {
                        (0..notes.len()).collect()
                    } else {
                        v.selected.clone()
                    };
                    match note_edit::span(notes, &sel) {
                        Some((a, b)) if b > a => Drag::Stretch {
                            anchor_beat: beat,
                            width: b - a,
                            orig: sel
                                .iter()
                                .map(|&k| (k, notes[k].start, notes[k].len))
                                .collect(),
                        },
                        _ => Drag::None,
                    }
                }
                (_, Some((i, on_edge))) => {
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        Some(notes[i].pitch),
                        notes[i].vel,
                        track_u8,
                    );
                    v.release_at = None;
                    // FL: the note touched last sets the length and velocity of new notes.
                    v.last_len = notes[i].len;
                    v.new_velocity = notes[i].vel;
                    if !v.selected.contains(&i) {
                        v.selected = vec![i];
                    }
                    if shift && !on_edge {
                        // FL: Shift-drag moves a copy and leaves the originals in place.
                        let copies: Vec<Note> = v.selected.iter().map(|&k| notes[k]).collect();
                        let first = notes.len();
                        notes.extend(copies);
                        v.selected = (first..notes.len()).collect();
                        v.dirty = true;
                    }
                    if on_edge {
                        Drag::Resize {
                            anchor_beat: beat,
                            orig: v.selected.iter().map(|&k| (k, notes[k].len)).collect(),
                        }
                    } else {
                        Drag::Move {
                            anchor_beat: beat,
                            anchor_pitch: pitch,
                            orig: v
                                .selected
                                .iter()
                                .map(|&k| (k, notes[k].start, notes[k].pitch))
                                .collect(),
                        }
                    }
                }
                (Tool::Draw | Tool::Paint, None) if beat >= 0.0 => {
                    let start = (beat / step).floor() * step;
                    notes.push(Note {
                        start,
                        len: new_len,
                        pitch: pitch as u8,
                        vel: v.new_velocity,
                        muted: false,
                    });
                    let index = notes.len() - 1;
                    v.selected = vec![index];
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        Some(pitch as u8),
                        v.new_velocity,
                        track_u8,
                    );
                    v.release_at = None;
                    v.dirty = true;
                    if tool == Tool::Paint {
                        Drag::Paint { last: start }
                    } else {
                        // FL: a new note follows the mouse until it is let go.
                        Drag::Move {
                            anchor_beat: beat,
                            anchor_pitch: pitch,
                            orig: vec![(index, start, pitch as u8)],
                        }
                    }
                }
                (_, None) => {
                    if !shift {
                        v.selected.clear();
                    }
                    Drag::Marquee { from: pt }
                }
            };
        }
    }
    if resp.dragged() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let (beat, pitch) = (beat_at(pt.x), pitch_at(pt.y));
            match &mut v.drag {
                Drag::Move {
                    anchor_beat,
                    anchor_pitch,
                    orig,
                } => {
                    let delta = snap_to((beat - *anchor_beat) as f64, step as f64) as f32;
                    let dp = pitch - *anchor_pitch;
                    for &(i, start, pc) in orig.iter() {
                        if let Some(n) = notes.get_mut(i) {
                            n.start = (start + delta).max(0.0);
                            n.pitch = (pc as i32 + dp).clamp(0, 127) as u8;
                        }
                    }
                    let first = orig.first().map(|o| o.2 as i32).unwrap_or(0);
                    let now_pitch = (first + dp).clamp(0, 127) as u8;
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        Some(now_pitch),
                        v.new_velocity,
                        track_u8,
                    );
                }
                Drag::Resize { anchor_beat, orig } => {
                    let delta = snap_to((beat - *anchor_beat) as f64, step as f64) as f32;
                    for &(i, len) in orig.iter() {
                        if let Some(n) = notes.get_mut(i) {
                            n.len = (len + delta).max(1.0 / 64.0);
                            v.last_len = n.len;
                        }
                    }
                }
                Drag::Marquee { from } => {
                    let (b0, p0) = (beat_at(from.x), pitch_at(from.y));
                    v.selected = note_edit::marquee(notes, b0, beat, p0 as u8, pitch as u8);
                }
                Drag::Paint { last } => {
                    let cell = (beat / new_len).floor() * new_len;
                    let pitch = pitch as u8;
                    let taken = notes.iter().any(|n| {
                        n.pitch == pitch
                            && n.start < cell + new_len - 1e-4
                            && n.start + n.len > cell + 1e-4
                    });
                    if beat >= 0.0 && (cell - *last).abs() > 1e-4 && !taken {
                        notes.push(Note {
                            start: cell,
                            len: new_len,
                            pitch,
                            vel: v.new_velocity,
                            muted: false,
                        });
                        *last = cell;
                        v.dirty = true;
                        audition(
                            &mut s.audition,
                            &mut v.held,
                            Some(pitch),
                            v.new_velocity,
                            track_u8,
                        );
                    }
                }
                Drag::Erase => {
                    if let Some((i, _)) = note_edit::hit_note(notes, beat, pitch as u8, 0.0) {
                        notes.remove(i);
                        v.selected.clear();
                        v.dirty = true;
                    }
                }
                Drag::Stretch {
                    anchor_beat,
                    width,
                    orig,
                } => {
                    let delta = snap_to((beat - *anchor_beat) as f64, step as f64) as f32;
                    note_edit::stretch(notes, orig, (*width + delta) / *width);
                }
                Drag::Play => {
                    let at =
                        note_edit::top_note_at(notes, beat).map(|i| (notes[i].pitch, notes[i].vel));
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        at.map(|a| a.0),
                        at.map_or(100, |a| a.1),
                        track_u8,
                    );
                }
                Drag::Slice { .. } | Drag::None => {}
            }
        }
    }
    if resp.drag_stopped() {
        if let (Drag::Slice { from }, Some(pt)) = (&v.drag, resp.interact_pointer_pos()) {
            let at = snap_to(beat_at(from.x) as f64, step as f64) as f32;
            if note_edit::slice(notes, at, pitch_at(from.y) as u8, pitch_at(pt.y) as u8) > 0 {
                v.selected.clear();
            }
        }
        if !matches!(v.drag, Drag::Marquee { .. } | Drag::None) {
            v.dirty = true;
        }
        v.drag = Drag::None;
    }
    if resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let (beat, pitch) = (beat_at(pt.x), pitch_at(pt.y));
            let hit = note_edit::hit_note(notes, beat, pitch as u8, 0.0);
            match (tool, hit) {
                (Tool::Zoom, _) => zoom_by = Some((1.5, pt.x)),
                (Tool::Mute | Tool::Stretch, _) => {}
                (Tool::Delete, Some((i, _))) => {
                    notes.remove(i);
                    v.selected.clear();
                    v.dirty = true;
                }
                (Tool::Mute, Some((i, _))) => {
                    let muted = !notes[i].muted;
                    notes[i].muted = muted;
                    v.dirty = true;
                }
                (Tool::Slice, _) => {
                    let at = snap_to(beat as f64, step as f64) as f32;
                    if note_edit::slice(notes, at, pitch as u8, pitch as u8) > 0 {
                        v.selected.clear();
                        v.dirty = true;
                    }
                }
                (Tool::Playback, _) => {
                    if let Some(i) = note_edit::top_note_at(notes, beat) {
                        audition(
                            &mut s.audition,
                            &mut v.held,
                            Some(notes[i].pitch),
                            notes[i].vel,
                            track_u8,
                        );
                        v.release_at = Some(now + 0.25);
                    }
                }
                (_, Some((i, _))) if shift || marquee_key => {
                    if let Some(k) = v.selected.iter().position(|x| *x == i) {
                        v.selected.remove(k);
                    } else {
                        v.selected.push(i);
                    }
                }
                (_, Some((i, _))) => {
                    v.selected = vec![i];
                    v.last_len = notes[i].len;
                    v.new_velocity = notes[i].vel;
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        Some(notes[i].pitch),
                        notes[i].vel,
                        track_u8,
                    );
                    v.release_at = Some(now + 0.25);
                }
                // Draw and Paint: a click on empty space adds a note.
                (Tool::Draw | Tool::Paint, None) if !shift && beat >= 0.0 => {
                    let start = (beat / step).floor() * step;
                    notes.push(Note {
                        start,
                        len: new_len,
                        pitch: pitch as u8,
                        vel: v.new_velocity,
                        muted: false,
                    });
                    v.selected = vec![notes.len() - 1];
                    audition(
                        &mut s.audition,
                        &mut v.held,
                        Some(pitch as u8),
                        v.new_velocity,
                        track_u8,
                    );
                    v.release_at = Some(now + 0.25);
                    v.dirty = true;
                }
                (Tool::Select, None) if !shift => v.selected.clear(),
                _ => {}
            }
        }
    }
    if let Some((f, x)) = zoom_by {
        // Zoom around the pointer, so the beat under it stays put.
        let b = beat_at(x);
        v.beat_px = (v.beat_px * f).clamp(12.0, 400.0);
        v.scroll_x = (b * v.beat_px - (x - grid.left())).max(0.0);
    }
    // ---- Controller lanes in the event panel (FL Studio's event editor; Logic's region
    // automation / MIDI Draw): drag to draw values at the snap step, right-drag to erase. The
    // label on the left picks the lane.
    let lresp = ui.interact(vel_label, id("lane_pick"), Sense::click());
    let mut picked_lane = None;
    egui::Popup::menu(&lresp).show(|ui| {
        for num in EVENT_LANES {
            if ui
                .selectable_label(v.lane == num, event_lane_name(num))
                .clicked()
            {
                picked_lane = Some(num);
                ui.close();
            }
        }
    });
    if let Some(l) = picked_lane {
        v.lane = l;
    }
    if let Some(num) = v.lane {
        let cresp = ui.interact(vel_rect, id("cc_lane"), Sense::click_and_drag());
        let (prim, sec, pt) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.secondary_down(),
                i.pointer.hover_pos(),
            )
        });
        let active = cresp.is_pointer_button_down_on() || cresp.dragged() || cresp.clicked();
        if let (true, Some(pt)) = (active || (cresp.hovered() && (prim || sec)), pt) {
            if vel_rect.expand(2.0).contains(pt) || cresp.dragged() {
                let max = lane_max(num) as f32;
                let cell = ((beat_at(pt.x) / step).floor() * step).max(0.0);
                let val = (((vel_rect.bottom() - pt.y) / vel_rect.height()) * max)
                    .round()
                    .clamp(0.0, max) as u16;
                let draw = (prim && !sec && cell < len_beats).then_some(val);
                if paint_control(region_controls, num, cell, step, draw) {
                    v.dirty = true;
                }
            }
        }
    }

    // ---- Velocity lane (FL Studio style): drag a stem up or down to set that note's velocity.
    let vresp = ui.interact(
        vel_rect,
        id("vel_lane"),
        if v.lane.is_none() {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    if vresp.drag_started() || vresp.clicked() {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let Some(pt) = origin.or(vresp.interact_pointer_pos()) {
            let near = |n: &Note| (x_of(n.start) - pt.x).abs();
            let best = notes
                .iter()
                .enumerate()
                .filter(|(_, n)| near(n) <= 7.0)
                .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
                .map(|(i, _)| i);
            v.vel_drag = best;
            if let Some(i) = best {
                if !v.selected.contains(&i) {
                    v.selected = vec![i];
                }
            }
        }
    }
    if let Some(i) = v.vel_drag {
        match (down_now, hover) {
            (true, Some(pt)) => {
                let nv = (((vel_rect.bottom() - pt.y) / vel_rect.height()) * 127.0)
                    .round()
                    .clamp(1.0, 127.0) as i32;
                if let Some(cur) = notes.get(i).map(|n| n.vel as i32) {
                    let delta = nv - cur;
                    let targets = if v.selected.contains(&i) {
                        v.selected.clone()
                    } else {
                        vec![i]
                    };
                    for k in targets {
                        if let Some(n) = notes.get_mut(k) {
                            n.vel = (n.vel as i32 + delta).clamp(1, 127) as u8;
                        }
                    }
                    v.dirty = true;
                }
            }
            (true, None) => {}
            (false, _) => v.vel_drag = None,
        }
    }

    // ---- Keyboard (only while the pointer is over the editor)
    if hovered && !ui.ctx().egui_wants_keyboard_input() {
        let (del, all, q, up, down, left, right, big) = ui.input(|i| {
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.modifiers.command && i.key_pressed(Key::A),
                !i.modifiers.command && i.key_pressed(Key::Q),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.modifiers.shift,
            )
        });
        // FL Studio tool keys (not while Musical Typing turns letters into notes).
        if !s.typing.open {
            let picked = ui.input(|i| {
                if i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt {
                    return None;
                }
                if i.key_pressed(Key::Escape) {
                    return Some(Tool::Draw);
                }
                Tool::ALL
                    .into_iter()
                    .find(|t| t.enabled() && i.key_pressed(t.key()))
            });
            if let Some(t) = picked {
                v.tool = t;
            }
        }
        act.delete |= del;
        act.select_all |= all;
        act.quantize |= q;
        let dp = (up as i32 - down as i32) * if big { 12 } else { 1 };
        let dt = (right as i32 - left as i32) as f32 * step;
        if (dp != 0 || dt != 0.0) && !v.selected.is_empty() {
            for &i in &v.selected {
                notes[i].pitch = (notes[i].pitch as i32 + dp).clamp(0, 127) as u8;
                notes[i].start = (notes[i].start + dt).max(0.0);
            }
            v.dirty = true;
        }
    }
    if act.select_all {
        v.selected = (0..notes.len()).collect();
    }

    // ---- Inspector (left): quantize, scale quantize, velocity
    let gi = ui.painter_at(insp);
    gi.rect_filled(insp, 0.0, lk.panel);
    gi.line_segment(
        [insp.right_top(), insp.right_bottom()],
        Stroke::new(1.0, lk.sub_line),
    );
    let ix = insp.left() + 12.0;
    let iw = insp.width() - 24.0;
    let mut y = insp.top() + 10.0;
    let n_sel = v.selected.len();
    // Region header: icon, name and track, like Logic's MIDI region inspector.
    let icon = Rect::from_min_size(pos2(ix, y - 2.0), vec2(26.0, 22.0));
    crate::track_icons::draw_icon(&gi, icon, crate::track_icons::IconKind::Note);
    let font = FontId::proportional(12.0);
    let name = crate::mixer::elide(&gi, &region_name, &font, iw - 70.0);
    gi.text(
        pos2(insp.center().x, y + 2.0),
        Align2::CENTER_CENTER,
        name,
        font,
        lk.text,
    );
    let font = FontId::proportional(10.0);
    let sub = crate::mixer::elide(&gi, &trf("on Track {}", &[&track_name]), &font, iw - 70.0);
    gi.text(
        pos2(insp.center().x, y + 16.0),
        Align2::CENTER_CENTER,
        sub,
        font,
        lk.dim,
    );
    let box_r = Rect::from_min_size(pos2(ix + iw - 24.0, y), vec2(24.0, 18.0));
    gi.rect_filled(box_r, 3.0, lk.btn);
    gi.rect_stroke(
        Rect::from_center_size(box_r.center(), vec2(10.0, 8.0)),
        1.5,
        Stroke::new(1.0, lk.label),
        StrokeKind::Inside,
    );
    y += 46.0;

    gi.text(
        pos2(ix, y),
        Align2::LEFT_TOP,
        tr("Time Quantize (classic)"),
        FontId::proportional(11.5),
        lk.dim,
    );
    y += 18.0;
    let grid_r = Rect::from_min_size(pos2(ix, y), vec2(iw - 38.0, 20.0));
    let gresp = popup(ui, &gi, grid_r, id("grid_popup"), tr(GRIDS[v.grid].0), &lk);
    egui::Popup::menu(&gresp).show(|ui| {
        for (i, (label, _)) in GRIDS.iter().enumerate() {
            if ui.selectable_label(v.grid == i, tr(label)).clicked() {
                v.grid = i;
                ui.close();
            }
        }
    });
    if small_q(
        ui,
        &gi,
        Rect::from_min_size(pos2(ix + iw - 30.0, y), vec2(30.0, 20.0)),
        "time",
        true,
        &lk,
    ) {
        act.quantize = true;
    }
    y += 34.0;
    for (label, key, value) in [
        (tr("Strength"), "strength", &mut v.strength),
        (tr("Swing"), "swing", &mut v.swing),
    ] {
        gi.text(
            pos2(ix, y),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(11.5),
            lk.dim,
        );
        gi.text(
            pos2(ix + iw, y),
            Align2::RIGHT_TOP,
            format!("{}", (*value * 100.0).round() as i32),
            FontId::proportional(11.5),
            lk.text,
        );
        y += 18.0;
        let r = Rect::from_min_size(pos2(ix, y), vec2(iw, 14.0));
        if let Some(n) = slider(ui, &gi, r, id(key), *value, true, &lk) {
            *value = n;
        }
        y += 28.0;
    }
    gi.line_segment(
        [
            pos2(insp.left() + 6.0, y - 8.0),
            pos2(insp.right() - 6.0, y - 8.0),
        ],
        Stroke::new(1.0, lk.sub_line),
    );
    y += 4.0;

    gi.text(
        pos2(ix, y),
        Align2::LEFT_TOP,
        tr("Scale Quantize"),
        FontId::proportional(11.5),
        lk.dim,
    );
    y += 18.0;
    let root_r = Rect::from_min_size(pos2(ix, y), vec2(70.0, 20.0));
    let root_text = v.scale_root.map_or(tr("Off"), |r| ROOTS[r as usize]);
    let rresp = popup(ui, &gi, root_r, id("root_popup"), root_text, &lk);
    egui::Popup::menu(&rresp).show(|ui| {
        if ui
            .selectable_label(v.scale_root.is_none(), tr("Off"))
            .clicked()
        {
            v.scale_root = None;
            ui.close();
        }
        for (i, r) in ROOTS.iter().enumerate() {
            if ui
                .selectable_label(v.scale_root == Some(i as u8), *r)
                .clicked()
            {
                v.scale_root = Some(i as u8);
                ui.close();
            }
        }
    });
    let mode_r = Rect::from_min_size(pos2(ix + 76.0, y), vec2(iw - 76.0 - 38.0, 20.0));
    let mresp = popup(
        ui,
        &gi,
        mode_r,
        id("mode_popup"),
        tr(MODES[v.scale_mode].0),
        &lk,
    );
    egui::Popup::menu(&mresp).show(|ui| {
        for (i, (label, _)) in MODES.iter().enumerate() {
            if ui.selectable_label(v.scale_mode == i, tr(label)).clicked() {
                v.scale_mode = i;
                ui.close();
            }
        }
    });
    if small_q(
        ui,
        &gi,
        Rect::from_min_size(pos2(ix + iw - 30.0, y), vec2(30.0, 20.0)),
        "scale",
        v.scale_root.is_some(),
        &lk,
    ) {
        act.scale = true;
    }
    y += 38.0;
    gi.line_segment(
        [
            pos2(insp.left() + 6.0, y - 10.0),
            pos2(insp.right() - 6.0, y - 10.0),
        ],
        Stroke::new(1.0, lk.sub_line),
    );

    // Velocity of the selection (average), or the velocity for new notes.
    let vel = if n_sel == 0 {
        v.new_velocity as f32
    } else {
        v.selected.iter().map(|&i| notes[i].vel as f32).sum::<f32>() / n_sel as f32
    };
    gi.text(
        pos2(ix, y),
        Align2::LEFT_TOP,
        tr("Velocity"),
        FontId::proportional(11.5),
        lk.dim,
    );
    gi.text(
        pos2(ix + iw, y),
        Align2::RIGHT_TOP,
        format!("{}", vel.round() as i32),
        FontId::proportional(11.5),
        lk.text,
    );
    y += 18.0;
    if let Some(n) = slider(
        ui,
        &gi,
        Rect::from_min_size(pos2(ix, y), vec2(iw, 14.0)),
        id("velocity"),
        vel / 127.0,
        true,
        &lk,
    ) {
        let new = (n * 127.0).round().clamp(1.0, 127.0) as u8;
        if n_sel == 0 {
            v.new_velocity = new;
        } else {
            let d = new as i32 - vel.round() as i32;
            for &i in &v.selected {
                notes[i].vel = (notes[i].vel as i32 + d).clamp(1, 127) as u8;
            }
            v.dirty = true;
        }
    }

    // Automation / MIDI: what the lane under the notes shows (Note Velocity).
    let ay = insp.bottom() - 112.0;
    if ay > y + 24.0 {
        gi.text(
            pos2(ix, ay),
            Align2::LEFT_TOP,
            tr("Automation/MIDI"),
            FontId::proportional(11.5),
            lk.dim,
        );
        let power = Rect::from_min_size(pos2(ix, ay + 18.0), vec2(26.0, 20.0));
        gi.rect_filled(power, 3.0, lk.accent);
        gi.circle_stroke(power.center(), 5.0, Stroke::new(1.3, lk.accent_ink));
        let region_btn =
            Rect::from_min_size(pos2(ix + 28.0, ay + 18.0), vec2(iw - 28.0 - 34.0, 20.0));
        gi.rect_filled(region_btn, 0.0, lk.accent);
        gi.text(
            region_btn.center(),
            Align2::CENTER_CENTER,
            tr("Region"),
            FontId::proportional(11.5),
            lk.accent_ink,
        );
        let curve = Rect::from_min_size(pos2(ix + iw - 30.0, ay + 18.0), vec2(30.0, 20.0));
        gi.rect_filled(curve, 3.0, lk.btn);
        let box_r = Rect::from_min_size(pos2(ix, ay + 42.0), vec2(iw, 44.0));
        gi.rect_filled(box_r, 3.0, lk.node_bg);
        gi.text(
            pos2(box_r.center().x, box_r.top() + 10.0),
            Align2::CENTER_CENTER,
            tr("Note Velocity"),
            FontId::proportional(11.5),
            note_color(110, lk.light),
        );
    }

    let hint = tr("Click: add · Drag: select · Del/Right-click: delete");
    let hint_font = FontId::proportional(10.5);
    let hint_text = crate::mixer::elide(&gi, hint, &hint_font, iw);
    gi.text(
        pos2(ix, insp.bottom() - 18.0),
        Align2::LEFT_TOP,
        hint_text,
        hint_font,
        lk.hint,
    );

    // ---- Our DAW: FL Tools (window preview, one-click edits)
    if let Some(tool) = act.fl_open {
        v.fl.open(tool, notes, &v.selected);
    }
    if let Some(q) = act.fl_quick {
        if v.fl.quick(q, notes, &mut v.selected) {
            v.dirty = true;
        }
    }
    if v.fl.is_open() && v.fl.window(ui.ctx(), notes, &mut v.selected, len_beats) {
        v.dirty = true;
    }

    // ---- Apply toolbar/inspector actions
    let targets: Vec<usize> = if v.selected.is_empty() {
        (0..notes.len()).collect()
    } else {
        v.selected.clone()
    };
    if act.quantize {
        note_edit::quantize(notes, &targets, GRIDS[v.grid].1, v.strength, v.swing);
        v.dirty = true;
    }
    if act.scale {
        if let Some(root) = v.scale_root {
            note_edit::scale_quantize(notes, &targets, root, MODES[v.scale_mode].1);
            v.dirty = true;
        }
    }
    if act.delete && !v.selected.is_empty() {
        let mut sel = std::mem::take(&mut v.selected);
        sel.sort_unstable_by(|a, b| b.cmp(a));
        for i in sel {
            if i < notes.len() {
                notes.remove(i);
            }
        }
        v.dirty = true;
    }

    // ---- Draw keys, notes, ruler, playhead (after edits so they show immediately)
    let notes = &p.tracks[ti].regions[ri].notes;
    let gk = ui.painter_at(keys);
    gk.rect_filled(keys, 0.0, lk.panel);
    for pitch in bottom_pitch..=top_pitch {
        let y = y_of(pitch);
        let row = Rect::from_min_size(pos2(keys.left(), y), vec2(KEYS_W, key_h));
        // The white key is always there; a black key sits over its left part, rounded, so the
        // keyboard still reads as a keyboard rather than stripes.
        gk.rect_filled(row, 0.0, lk.key_white);
        gk.line_segment(
            [row.left_bottom(), row.right_bottom()],
            Stroke::new(1.0, lk.key_edge),
        );
        if is_black(pitch) {
            let black = Rect::from_min_size(row.min, vec2(KEYS_W * 0.60, key_h - 0.5));
            gk.rect_filled(black, 1.5, lk.key_black);
            gk.line_segment(
                [black.left_bottom(), black.right_bottom()],
                Stroke::new(1.0, mix(lk.key_black, lk.key_white, 0.35)),
            );
        }
        if v.held == Some(pitch as u8) {
            gk.rect_filled(row, 0.0, lk.key_held.gamma_multiply(0.72));
        }
        if pitch % 12 == 0 {
            gk.text(
                pos2(keys.right() - 4.0, y + key_h / 2.0),
                Align2::RIGHT_CENTER,
                c_label(pitch),
                FontId::monospace(10.0),
                lk.key_label,
            );
        }
    }
    for (i, n) in notes.iter().enumerate() {
        // Velocity is carried by the hue *and* by the note's height and brightness, so the
        // picture says how hard a note is even when the colours are close together.
        let t = (n.vel as f32 / 127.0).clamp(0.0, 1.0);
        let h = (key_h - 2.0).max(1.0);
        let body_h = if n.muted {
            h * 0.62
        } else {
            (h * (0.62 + 0.38 * t)).max(2.0)
        };
        let top = y_of(n.pitch as i32) + (h - body_h) / 2.0 + 1.0;
        let r = Rect::from_min_size(
            pos2(x_of(n.start), top),
            vec2((n.len * beat_px).max(3.0), body_h),
        );
        if r.right() < grid.left()
            || r.left() > grid.right()
            || r.bottom() < grid.top()
            || r.top() > grid.bottom()
        {
            continue;
        }
        let selected = v.selected.contains(&i);
        let radius = 2.5_f32.min(body_h / 2.0);
        let color = note_color(n.vel, lk.light);
        if n.muted {
            // Muted notes (the Mute tool) stay visible but grey and quiet.
            gg.rect_filled(r, radius, lk.muted_fill);
            gg.rect_stroke(
                r,
                radius,
                Stroke::new(1.0, lk.muted_edge),
                StrokeKind::Inside,
            );
        } else {
            // A brighter version of the velocity colour as the body, a deeper edge, and a
            // light top line: rounded, lit, and clearly the brightest thing in the grid.
            let fill = mix(color, lk.row_white, 1.0 - (0.86 + 0.14 * t));
            let edge = mix(fill, Color32::BLACK, if lk.light { 0.34 } else { 0.22 });
            gg.rect_filled(r, radius, fill);
            gg.rect_stroke(r, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
            if body_h > 5.0 {
                let sheen = Rect::from_min_max(
                    pos2(r.left() + 2.0, r.top() + 1.0),
                    pos2(r.right() - 2.0, r.top() + 1.5),
                );
                gg.rect_filled(sheen, 0.5, Color32::from_white_alpha(70));
            }
            // The note's name, once the row is tall and the note wide enough to hold it.
            if key_h >= 14.0 && r.width() >= 26.0 {
                let font = FontId::monospace(9.5);
                let name = pitch_name(n.pitch as i32);
                let ink = lk.ink_on(fill);
                let galley = gg.layout_no_wrap(name, font, ink);
                if galley.size().x + 6.0 <= r.width() {
                    gg.galley(
                        pos2(r.left() + 4.0, r.center().y - galley.size().y / 2.0),
                        galley,
                        ink,
                    );
                }
            }
        }
        if selected {
            // Unmistakably ringed: a 2 px accent outline with a soft glow around it.
            gg.rect_stroke(
                r.expand(1.5),
                radius + 1.5,
                Stroke::new(3.0, lk.note_sel_glow),
                StrokeKind::Outside,
            );
            gg.rect_stroke(
                r.expand(0.5),
                radius + 0.5,
                Stroke::new(2.0, lk.note_sel_edge),
                StrokeKind::Outside,
            );
        }
    }
    if let Drag::Marquee { from } = &v.drag {
        if let Some(now) = ui.input(|i| i.pointer.hover_pos()) {
            let r = Rect::from_two_pos(*from, now);
            gg.rect_filled(r, 0.0, lk.selection);
            gg.rect_stroke(r, 0.0, Stroke::new(1.0, lk.accent), StrokeKind::Inside);
        }
    }

    // Velocity lane.
    let gv = ui.painter_at(Rect::from_min_max(vel_label.min, vel_rect.max));
    gv.rect_filled(vel_label, 0.0, lk.panel);
    let lane_name = event_lane_name(v.lane);
    gv.text(
        pos2(vel_label.center().x, vel_label.top() + 10.0),
        Align2::CENTER_TOP,
        format!("{lane_name} ▾"),
        FontId::proportional(10.5),
        lk.label,
    );
    gv.rect_filled(vel_rect, 0.0, lk.vel_bg);
    for f in [0.25f32, 0.5, 0.75] {
        let y = vel_rect.bottom() - f * vel_rect.height();
        gv.line_segment(
            [pos2(vel_rect.left(), y), pos2(vel_rect.right(), y)],
            Stroke::new(1.0, lk.vel_grid),
        );
    }
    for &(rel, _) in &bars {
        let bx = x_of(rel as f32);
        gv.line_segment(
            [pos2(bx, vel_rect.top()), pos2(bx, vel_rect.bottom())],
            Stroke::new(1.0, lk.bar_line),
        );
    }
    if let Some(num) = v.lane {
        // The controller's events as stems, each held until the next (as they play).
        let max = lane_max(num) as f32;
        let ys = |val: u16| vel_rect.bottom() - val as f32 / max * (vel_rect.height() - 6.0);
        if num == crate::model::PITCH_BEND {
            let mid = ys(8192);
            gv.line_segment(
                [pos2(vel_rect.left(), mid), pos2(vel_rect.right(), mid)],
                Stroke::new(1.0, lk.beat_line),
            );
        }
        let events: Vec<_> = p.tracks[ti].regions[ri]
            .controls
            .iter()
            .filter(|c| c.num == num)
            .copied()
            .collect();
        let col = crate::palette::MONITOR;
        for (k, c) in events.iter().enumerate() {
            let x = x_of(c.start);
            let next = events.get(k + 1).map_or(len_beats, |n| n.start);
            let x2 = x_of(next);
            if x2 < vel_rect.left() || x > vel_rect.right() {
                continue;
            }
            let y = ys(c.val);
            gv.line_segment(
                [pos2(x, vel_rect.bottom()), pos2(x, y)],
                Stroke::new(1.5, col),
            );
            gv.line_segment(
                [pos2(x, y), pos2(x2, y)],
                Stroke::new(1.0, col.gamma_multiply(0.6)),
            );
            gv.circle_filled(pos2(x, y), 2.5, col);
        }
    }
    for (i, n) in p.tracks[ti].regions[ri]
        .notes
        .iter()
        .enumerate()
        .filter(|_| v.lane.is_none())
    {
        let x = x_of(n.start);
        if x < vel_rect.left() - 4.0 || x > vel_rect.right() + 4.0 {
            continue;
        }
        let top = vel_rect.bottom() - n.vel as f32 / 127.0 * (vel_rect.height() - 6.0);
        let col = if n.muted {
            lk.muted_edge
        } else {
            note_color(n.vel, lk.light)
        };
        // Logic shows each note's velocity as a dot with a line along the note.
        let end = x_of(n.start + n.len);
        gv.line_segment(
            [pos2(x, top), pos2(end.max(x + 2.0), top)],
            Stroke::new(1.5, col),
        );
        gv.circle_filled(pos2(x, top), 2.5, col);
        if v.selected.contains(&i) {
            gv.circle_stroke(pos2(x, top), 4.0, Stroke::new(1.5, lk.note_sel_edge));
        }
    }

    // Ruler (absolute bar numbers), the overview strip and the region strip.
    let gr = ui.painter_at(Rect::from_min_max(
        pos2(keys.left(), editor.top()),
        editor.max,
    ));
    gr.rect_filled(
        Rect::from_min_max(
            pos2(keys.left(), editor.top()),
            pos2(editor.right(), grid.top()),
        ),
        0.0,
        lk.ruler_bg,
    );
    // Design v4's overview strip: the whole region as thin marks, and a click scrolls there.
    if overview.height() > 1.0 {
        let go = ui.painter_at(Rect::from_min_max(
            pos2(keys.left(), overview.top()),
            editor.max,
        ));
        go.rect_filled(
            Rect::from_min_max(
                pos2(keys.left(), overview.top()),
                pos2(editor.right(), overview.bottom()),
            ),
            0.0,
            lk.ruler_bg,
        );
        go.rect_filled(overview, 0.0, lk.vel_bg);
        let len = p.region_end_beats(&p.tracks[ti].regions[ri]).max(1.0);
        let ov_x = |beat: f64| overview.left() + (beat / len) as f32 * overview.width();
        for n in &p.tracks[ti].regions[ri].notes {
            let x = ov_x(f64::from(n.start));
            let y = overview.bottom()
                - 1.0
                - (f32::from(n.pitch.min(127)) / 127.0) * (overview.height() - 2.0);
            go.line_segment([pos2(x, y), pos2(x + 1.5, y)], Stroke::new(1.0, lk.label));
        }
        // The part of the region in view, and the playhead within it.
        let beat_px = v.beat_px.max(1.0);
        let vis0 = (v.scroll_x / beat_px) as f64;
        let vis1 = vis0 + f64::from(grid.width()) / f64::from(beat_px);
        let window = Rect::from_min_max(
            pos2(ov_x(vis0), overview.top()),
            pos2(ov_x(vis1.min(len)), overview.bottom()),
        );
        go.rect_stroke(window, 0.0, Stroke::new(1.0, lk.accent), StrokeKind::Inside);
        if position >= 0.0 && position <= len {
            let ph = ov_x(position);
            go.line_segment(
                [pos2(ph, overview.top()), pos2(ph, overview.bottom())],
                Stroke::new(1.0, crate::tracks_area::playhead_colors(p.recording).1),
            );
        }
        let resp = ui.interact(
            overview,
            egui::Id::unique("pr_overview"),
            Sense::click_and_drag(),
        );
        if resp.dragged() || resp.clicked() {
            if let Some(pt) = resp.interact_pointer_pos() {
                let f = ((pt.x - overview.left()) / overview.width()).clamp(0.0, 1.0);
                let target =
                    (f as f64 * len - f64::from(grid.width()) / f64::from(beat_px) / 2.0).max(0.0);
                v.scroll_x = (target * f64::from(beat_px)) as f32;
            }
        }
    }
    // The part of the ruler over the region is gold, as in Logic.
    let ruler_gold = Color32::from_rgb(
        (region_color.r() as f32 * 0.66) as u8,
        (region_color.g() as f32 * 0.64) as u8,
        (region_color.b() as f32 * 0.64) as u8,
    );
    let gold = Rect::from_min_max(
        pos2(rx0.max(grid.left()), ruler.top()),
        pos2(rx1.min(grid.right()), ruler.bottom()),
    );
    if gold.width() > 0.0 {
        gr.rect_filled(gold, 0.0, ruler_gold);
    }
    // Bar numbers in the mono face (so they do not wobble while the song plays), every bar
    // where there is room, thicker at the labels.
    let label_every = [1i32, 2, 4, 8, 16]
        .into_iter()
        .find(|n| *n as f32 * bpb as f32 * beat_px >= 36.0)
        .unwrap_or(32);
    for &(rel, bar0) in &bars {
        let x = x_of(rel as f32);
        gr.line_segment(
            [pos2(x, ruler.top() + 3.0), pos2(x, ruler.bottom())],
            Stroke::new(1.0, lk.ruler_tick),
        );
        if (bar0 as i32 - (start_bar as i32 - 1)) % label_every == 0 {
            gr.text(
                pos2(x + 3.0, ruler.top() + 3.0),
                Align2::LEFT_TOP,
                format!("{}", bar0 + 1),
                FontId::monospace(11.0),
                lk.ruler_text,
            );
        }
    }
    let strip = Rect::from_min_max(
        pos2(rx0.max(region_bar.left()), region_bar.top() + 1.0),
        pos2(rx1.min(region_bar.right()), region_bar.bottom() - 0.5),
    );
    if strip.width() > 0.0 {
        gr.rect_filled(strip, 2.0, region_color);
        gr.rect_stroke(
            strip,
            2.0,
            Stroke::new(1.0, mix(region_color, Color32::BLACK, 0.45)),
            StrokeKind::Inside,
        );
        let name_font = FontId::proportional(10.5);
        let shown = crate::mixer::elide(&gr, &region_name, &name_font, strip.width() - 12.0);
        gr.text(
            pos2(strip.left() + 6.0, strip.center().y),
            Align2::LEFT_CENTER,
            shown,
            name_font,
            Color32::from_gray(0x16),
        );
    }
    gr.line_segment(
        [
            pos2(keys.left(), grid.top()),
            pos2(editor.right(), grid.top()),
        ],
        Stroke::new(1.0, lk.bar_line),
    );
    // The playhead: unmistakable. A glow, a 2 px line through the grid and the velocity lane,
    // and a solid head in the ruler.
    let px = x_of(position as f32);
    if px >= grid.left() && px <= grid.right() {
        let (line_c, head_c, _) = crate::tracks_area::playhead_colors(p.recording);
        let glow = Color32::from_rgba_unmultiplied(line_c.r(), line_c.g(), line_c.b(), 60);
        gg.line_segment(
            [
                pos2(px - 1.5, grid.top()),
                pos2(px - 1.5, vel_rect.bottom().min(editor.bottom())),
            ],
            Stroke::new(3.0, glow),
        );
        gg.line_segment(
            [pos2(px, grid.top()), pos2(px, grid.bottom())],
            Stroke::new(2.0, line_c),
        );
        if vel_rect.height() > 2.0 {
            gv.line_segment(
                [pos2(px, vel_rect.top()), pos2(px, vel_rect.bottom())],
                Stroke::new(1.0, line_c.gamma_multiply(0.7)),
            );
        }
        let head = vec![
            pos2(px - 6.0, ruler.top() + 1.0),
            pos2(px + 6.0, ruler.top() + 1.0),
            pos2(px, ruler.top() + 11.0),
        ];
        gr.add(Shape::convex_polygon(
            head.clone(),
            head_c,
            Stroke::new(1.0, mix(head_c, lk.ruler_bg, 0.55)),
        ));
    }

    // Rebuild the engine song once per gesture, not on every frame of a drag.
    if v.dirty && !ui.input(|i| i.pointer.any_down()) {
        v.dirty = false;
        p.song_rev += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_a_controller_replaces_its_step_and_keeps_order() {
        use crate::model::Control;
        let mut c = vec![
            Control {
                start: 0.0,
                num: 1,
                val: 10,
            },
            Control {
                start: 0.5,
                num: 7,
                val: 100,
            },
            Control {
                start: 1.0,
                num: 1,
                val: 20,
            },
        ];
        assert!(paint_control(&mut c, 1, 0.5, 0.25, Some(64)));
        assert_eq!(
            c.iter()
                .map(|x| (x.start, x.num, x.val))
                .collect::<Vec<_>>(),
            [(0.0, 1, 10), (0.5, 7, 100), (0.5, 1, 64), (1.0, 1, 20)]
        );
        // Drawing the same step again replaces it; other controllers stay.
        paint_control(&mut c, 1, 0.5, 0.25, Some(90));
        assert_eq!(c.iter().filter(|x| x.num == 1).count(), 3);
        // Erasing takes it away; erasing an empty step changes nothing.
        assert!(paint_control(&mut c, 1, 0.5, 0.25, None));
        assert!(!paint_control(&mut c, 1, 0.5, 0.25, None));
        assert_eq!(c.len(), 3);
        assert_eq!(lane_max(crate::model::PITCH_BEND), 16383);
    }

    #[test]
    fn zoomed_out_smart_snap_uses_the_signature_beat() {
        assert_eq!(piano_step(Snap::Smart, 10.0, 4.0, 1.0), 1.0);
        assert_eq!(piano_step(Snap::Smart, 10.0, 3.0, 0.5), 0.5);
        assert_eq!(piano_step(Snap::Smart, 100.0, 3.0, 0.5), 0.125);
        assert_eq!(piano_step(Snap::Beat, 100.0, 3.0, 0.5), 0.5);
    }

    #[test]
    fn a_scrollbar_shorter_than_its_thumb_does_not_crash() {
        // The crash report: a 23 px scrollbar, thumb at least 24 px.
        assert_eq!(thumb_len(23.0, 100.0, 2000.0), 23.0);
        assert_eq!(thumb_len(0.0, 100.0, 2000.0), 0.0);
        assert_eq!(thumb_len(-5.0, 100.0, 2000.0), 0.0);
        // Normal sizes: proportional, with the minimum, never past the bar.
        assert_eq!(thumb_len(400.0, 100.0, 200.0), 200.0);
        assert_eq!(thumb_len(400.0, 1.0, 10_000.0), MIN_THUMB);
        assert_eq!(thumb_len(400.0, 500.0, 200.0), 400.0);
        // Nothing to scroll, or no size yet.
        assert_eq!(thumb_len(400.0, 0.0, 0.0), 400.0);
        assert_eq!(thumb_len(400.0, f32::NAN, 200.0), 400.0);
    }

    /// The boxes of the roll at a window size, without a window: every box inside the panel and
    /// no box overlapping another. 1024 × 700 is the acceptance size; the dock adds its 260
    /// points and the grid still has room to work.
    #[test]
    fn the_roll_lays_out_at_1024_by_700() {
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(1024.0, 700.0));
        for show_truemidi in [false, true] {
            let lay = layout(body, true, true, dock_width(body.width(), show_truemidi));
            let named = [
                ("inspector", lay.insp),
                ("editor", lay.editor),
                ("keys", lay.keys),
                ("grid", lay.grid),
                ("h_scrollbar", lay.hbar),
                ("v_scrollbar", lay.vbar),
                ("velocity lane", lay.vel_rect),
                ("velocity label", lay.vel_label),
                ("overview", lay.overview),
                ("ruler", lay.ruler),
                ("region strip", lay.region_bar),
            ];
            for (name, r) in named {
                assert!(
                    r.width() > 0.0 && r.height() > 0.0,
                    "the {name} has no area at 1024x700: {r:?}"
                );
                assert!(
                    body.contains_rect(r),
                    "the {name} overflows the 1024x700 panel: {r:?}"
                );
            }
            // Left to right: inspector, keyboard, grid, scrollbar, dock.
            assert!(lay.insp.right() <= lay.editor.left() + 0.01);
            assert!(lay.keys.right() <= lay.grid.left() + 0.01);
            assert!(lay.editor.right() <= lay.grid.right() + SB_H + 1.0);
            assert!(lay.overview.bottom() <= lay.ruler.top() + 0.01);
            assert!(lay.ruler.bottom() <= lay.region_bar.top() + 0.01);
            assert!(lay.region_bar.bottom() <= lay.keys.top() + 0.01);
            assert!(lay.grid.bottom() <= lay.hbar.top() + 0.01);
            assert!(lay.hbar.bottom() <= lay.vel_rect.top() + 0.01);
            // Enough grid to actually write notes in, dock or no dock.
            assert!(
                lay.grid.width() >= if show_truemidi { 300.0 } else { 600.0 },
                "the note grid is too narrow at 1024x700: {:?}",
                lay.grid
            );
            assert!(
                lay.grid.height() >= 250.0,
                "the note grid is too short: {:?}",
                lay.grid
            );
            match lay.dock {
                Some(dock) => {
                    assert!(body.contains_rect(dock), "the dock overflows: {dock:?}");
                    assert!(
                        dock.width() >= TRUEMIDI_MIN_W,
                        "the dock is narrower than its design: {dock:?}"
                    );
                    assert!(dock.left() >= lay.editor.right() - 0.01);
                }
                None => assert!(!show_truemidi),
            }
        }
    }

    /// Below the app's own minimum window the boxes may get tiny, but they must never invert or
    /// escape the panel (which would draw over the neighbouring areas).
    #[test]
    fn the_roll_shrinks_instead_of_overflowing() {
        for w in [604.0, 400.0, 240.0, 120.0] {
            let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 240.0));
            for show_truemidi in [false, true] {
                let lay = layout(body, true, true, dock_width(w, show_truemidi));
                for r in [
                    lay.insp,
                    lay.editor,
                    lay.keys,
                    lay.grid,
                    lay.hbar,
                    lay.vbar,
                    lay.vel_rect,
                    lay.overview,
                    lay.ruler,
                    lay.region_bar,
                ] {
                    assert!(
                        r.width() >= 0.0 && r.height() >= 0.0,
                        "inverted box at {w}: {r:?}"
                    );
                    assert!(body.contains_rect(r), "box escapes the panel at {w}: {r:?}");
                }
                assert!(lay.grid.width() >= 0.0);
            }
        }
    }

    /// The toolbar's right-hand cluster: at every window width every control it draws is inside
    /// the bar, and no two overlap (or the panel buttons). The 945-wide case is the piano roll
    /// panel of a 1024 × 700 window, the width the design was checked at; 646 is the smallest
    /// window the app allows.
    #[test]
    fn the_toolbar_never_draws_a_control_over_another() {
        for bar_w in [1920.0, 1280.0, 1024.0, 945.0, 646.0, 400.0] {
            let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(bar_w, 30.0));
            let cy = bar.center().y;
            let tools_x = 294.0; // where the tool row starts: after the four menus.
            let placed = toolbar_right(bar.right(), tools_x, cy);
            let mut rects: Vec<(&str, Rect)> = Vec::new();
            if let Some(x) = placed.tools {
                rects.push((
                    "tool row",
                    Rect::from_min_size(pos2(x, cy - 11.0), vec2(TOOL_ROW_W, 22.0)),
                ));
            }
            if let Some(r) = placed.picker {
                rects.push(("tool menu", r));
            }
            if let Some(r) = placed.snap {
                rects.push(("Snap", r));
                if placed.snap_label {
                    rects.push((
                        "Snap caption",
                        Rect::from_min_max(
                            pos2(r.left() - SNAP_LABEL_W, r.top()),
                            pos2(r.left(), r.bottom()),
                        ),
                    ));
                }
            }
            if let Some((hz, vz)) = placed.sliders {
                rects.push(("zoom slider", hz));
                rects.push(("row height slider", vz));
            }
            // The three panel buttons' strip at the right end of the bar.
            let panels = Rect::from_min_size(
                pos2(bar.right() - 8.0 - PANELS_W, cy - 11.0),
                vec2(PANELS_W, 22.0),
            );
            rects.push(("panel buttons", panels));
            for (i, (name, r)) in rects.iter().enumerate() {
                assert!(
                    bar.contains_rect(*r),
                    "at {bar_w}: the {name} escapes the toolbar: {r:?}"
                );
                assert!(
                    r.width() > 0.0 && r.height() > 0.0,
                    "at {bar_w}: empty {name}"
                );
                for (other, o) in rects.iter().skip(i + 1) {
                    assert!(
                        r.intersect(*o).area() < 0.01,
                        "at {bar_w}: the {name} {r:?} is drawn over the {other} {o:?}"
                    );
                }
            }
            // The tool chooser is always reachable at the smallest window the app allows.
            if bar_w >= 646.0 {
                assert!(
                    placed.tools.is_some() || placed.picker.is_some(),
                    "at {bar_w}: no way to choose a tool"
                );
            }
            if bar_w >= 945.0 {
                assert!(
                    placed.tools.is_some(),
                    "at {bar_w}: the tool icons are there"
                );
                assert!(placed.snap.is_some(), "at {bar_w}: the Snap menu is there");
            }
            if bar_w >= 1280.0 {
                assert!(
                    placed.sliders.is_some(),
                    "at {bar_w}: the zoom sliders are there"
                );
            }
        }
    }

    /// The legibility contract, measured in every palette: the grid lines stay low contrast
    /// against the lanes, the lanes are quiet, and every velocity colour stands well clear of
    /// the lane so the notes are the brightest thing on screen.
    #[test]
    fn the_grid_recedes_and_the_notes_stand_out() {
        use crate::palette::{contrast_ratio, palette_for, PaletteId};
        for id in PaletteId::ALL {
            let lk = Look::for_palette(palette_for(id), id.is_light());
            let row = lk.row_white;
            let octave = contrast_ratio(row, lk.octave_line);
            let bar = contrast_ratio(row, lk.bar_line);
            let beat = contrast_ratio(row, lk.beat_line);
            let sub = contrast_ratio(row, lk.sub_line);
            println!("{id:?}: sub {sub:.2}:1 beat {beat:.2}:1 bar {bar:.2}:1 octave {octave:.2}:1");
            assert!(
                sub > 1.0 && sub < beat && beat < bar && bar < octave,
                "{id:?}: weak line hierarchy (sub {sub:.2}, beat {beat:.2}, bar {bar:.2}, octave {octave:.2})"
            );
            assert!(bar < 2.1, "{id:?}: bar lines too loud ({bar:.2}:1)");
            assert!(
                octave < 3.2,
                "{id:?}: the octave line shouts ({octave:.2}:1)"
            );
            let mut worst = f32::MAX;
            for vel in [10u8, 28, 52, 74, 96, 112, 127] {
                let color = note_color(vel, lk.light);
                // The quietest body the drawing makes: the lowest velocity blended 14 % to
                // the lane colour.
                let body = mix(color, row, 0.14);
                let c = contrast_ratio(row, body);
                println!("  vel {vel}: note {c:.2}:1");
                worst = worst.min(c);
            }
            assert!(
                worst >= 2.4,
                "{id:?}: a note is not clearly brighter than its lane ({worst:.2}:1)"
            );
            // Both lanes are distinguishable without being loud: a clear sRGB step, a quiet
            // contrast ratio.
            let delta = i32::from(lk.row_white.r())
                .abs_diff(i32::from(lk.row_black.r()))
                .max(i32::from(lk.row_white.g()).abs_diff(i32::from(lk.row_black.g())))
                .max(i32::from(lk.row_white.b()).abs_diff(i32::from(lk.row_black.b())));
            let lanes = contrast_ratio(lk.row_white, lk.row_black);
            println!("  black-key lanes {lanes:.2}:1 (step {delta})");
            assert!(
                delta >= 5 && lanes > 1.02 && lanes < 2.4,
                "{id:?}: black-key lanes are too quiet or too loud ({lanes:.2}:1, step {delta})"
            );
        }
    }
}

#[cfg(test)]
mod panel_tests {
    use crate::piano_roll::PianoView;

    /// Design v4: the roll opens with the ruler and the event panel showing, the TrueMIDI dock
    /// closed (it is the widest panel and starts hidden).
    #[test]
    fn the_panels_start_in_the_designed_state() {
        let v = PianoView::default();
        assert!(v.show_ruler, "ruler on");
        assert!(v.show_events, "events on");
        assert!(!v.show_truemidi, "truemidi off");
    }
}
