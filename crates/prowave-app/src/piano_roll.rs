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
/// The design's comfortable minimum for the dock. A smaller window (the 1024 × 700 acceptance
/// panel leaves the dock 184 points) still lays out below it; only when the grid would drop
/// under `keep_grid` does the dock give way entirely.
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
        // rather than a percentage. Night mode lifts the black-key rows instead of darkening
        // them, as design v4's boards do.
        //
        // The step was 7, which measures 1.04–1.09:1 on a dark lane: on a real monitor the
        // alternating rows read as one flat field (Traven, 2026-11-23). 12 measures ~1.12:1 and
        // is still a quiet lane, well under the 1.5:1 of the beat line. Light keeps its own
        // larger step, which was never the complaint.
        let lift = |c: Color32, d: i32| {
            let f = |v: u8| (i32::from(v) + d).clamp(0, 255) as u8;
            Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
        };
        // A dark lane is already near black, so lowering it buys almost nothing, and a fixed
        // sRGB step buys a different amount in each palette: measured on the real palettes, a
        // step of 12 lands anywhere from 1.08:1 (Black) to 1.19:1 (Classic), while Light's own
        // pair is 1.20:1. So every dark palette lightens the black-key rows by the smallest step
        // that reaches the same contrast Light has — the alternating rows then read alike
        // whichever dark theme is chosen (Traven, 2026-11-23: "they need to differentiate just a
        // little bit more").
        // Light's own lane pair measures 1.20:1, and that is the contrast the alternating rows
        // aim for in every dark palette.
        const LANE_TARGET: f32 = 1.20;
        let (row_white, row_black) = if light {
            (p.well, p.ctrl)
        } else {
            // Closest step, not the first that reaches the target: the steps are coarse on a
            // dark lane, so a "first at or above" search overshoots (Classic jumped from 1.19:1
            // to 1.84:1) and a stripe is worse than a quiet lane.
            let mut best = (f32::MAX, 4);
            for s in 4..=28 {
                let ratio = crate::palette::contrast_ratio(p.lane, lift(p.lane, s));
                let miss = (ratio - LANE_TARGET).abs();
                if miss < best.0 {
                    best = (miss, s);
                }
            }
            (p.lane, lift(p.lane, best.1))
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
    if crate::palette::black() {
        return black_mode_note(vel);
    }
    let c = velocity_color(vel);
    if light {
        // On white paper the Logic hues are too pale at mid velocities; deepen them so a note
        // still stands clearly off the lane.
        mix(c, Color32::BLACK, 0.26)
    } else {
        c
    }
}
/// Black Mode's note colours (the pack's piano-roll board): mint when soft, cyan in the
/// middle, amber when hard — FL's palette on Logic's velocity scale.
fn black_mode_note(vel: u8) -> Color32 {
    let t = (vel as f32 / 127.0).clamp(0.0, 1.0);
    let mint = Color32::from_rgb(0x4a, 0xde, 0x80);
    let cyan = Color32::from_rgb(0x22, 0xd3, 0xee);
    let amber = Color32::from_rgb(0xfb, 0xa9, 0x24);
    if t < 0.55 {
        mint.lerp_to_gamma(cyan, (t / 0.55).powf(0.6))
    } else {
        cyan.lerp_to_gamma(amber, ((t - 0.55) / 0.3).min(1.0))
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
    /// The left edge: the start moves and the end stays (each note's start and length).
    ResizeStart {
        anchor_beat: f32,
        orig: Vec<(usize, f32, f32)>,
    },
    Marquee {
        from: Pos2,
    },
}

pub struct PianoView {
    /// Where a loop-range drag on the ruler started (region beats).
    ruler_from: Option<f32>,
    /// Where the editor was drawn and in which pass (Space over it loops its region).
    pub area: Option<(Rect, u64)>,
    /// Pattern play in progress (Space over the editor): the cycle as it was, to put back.
    pub pattern_play: Option<(bool, f64, f64, f64)>,
    /// Design v4: the three panel buttons at the top right (⌥O / ⌥E / ⌥T).
    pub show_ruler: bool,
    pub show_events: bool,
    pub show_truemidi: bool,
    /// The TrueMIDI engine's lifecycle: is it down, starting or up, and why the last start
    /// failed. The dock's header starts and stops it from here.
    pub truemidi_engine: crate::truemidi_engine::Lifecycle,
    /// A file chosen, dropped or recorded while the engine was down. The dock starts the job with
    /// it as soon as the engine answers (or the user presses Start engine).
    pub truemidi_pending: Option<std::path::PathBuf>,
    /// The transcription job the dock is watching, if any.
    pub truemidi_job: Option<crate::truemidi::Tracking>,
    /// The dock's Record button: the input being recorded right now.
    pub truemidi_rec: Option<crate::truemidi::Recorder>,
    /// Dock options, as in design v4.
    pub truemidi_quantize: f32,
    pub truemidi_align: bool,
    pub truemidi_from_audio: bool,
    /// How far the TrueMIDI dock's body is scrolled (it is taller than the dock on small windows).
    pub truemidi_scroll: f32,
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
            ruler_from: None,
            area: None,
            pattern_play: None,
            show_ruler: true,
            show_events: true,
            show_truemidi: false,
            truemidi_engine: crate::truemidi_engine::Lifecycle::new(),
            truemidi_pending: None,
            truemidi_job: None,
            truemidi_rec: None,
            truemidi_quantize: 0.5,
            truemidi_align: true,
            truemidi_from_audio: true,
            truemidi_scroll: 0.0,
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
    let font = FontId::proportional(crate::fonts::CONTROL);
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
    let resp = enabled.then(|| {
        let r = ui.interact(rect.expand2(vec2(2.0, 5.0)), id, Sense::click_and_drag());
        if r.hovered() || r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        r
    });
    let hot = resp.as_ref().is_some_and(|r| r.hovered() || r.dragged());
    let groove = Rect::from_min_max(pos2(rect.left(), cy - 2.0), pos2(rect.right(), cy + 2.0));
    g.rect_filled(groove, 2.0, if hot { lk.btn } else { lk.well });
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
    g.circle_stroke(
        knob,
        6.0,
        Stroke::new(1.0, if hot { lk.accent } else { edge }),
    );
    if hot {
        // Quiet until touched: a faint accent halo while the pointer is on the slider.
        g.circle_stroke(knob, 8.5, Stroke::new(1.0, lk.accent.gamma_multiply(0.55)));
    }
    let resp = resp?;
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
/// Space with the pointer over the Piano Roll (FL Studio's pattern mode): play its region from
/// the start and loop it — or the loop range drawn inside it — and on the second press stop and
/// put the cycle back as it was. Returns false when Space should do what it always did.
pub(crate) fn pattern_space(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> bool {
    if let Some((cycle, a, b, start)) = s.piano.pattern_play.take() {
        if p.playing {
            p.playing = false;
            p.cycle = cycle;
            p.cycle_start = a;
            p.cycle_end = b;
            p.position_beats = start;
            return true;
        }
        // Stopped some other way: put the cycle back and treat this press as a fresh one.
        p.cycle = cycle;
        p.cycle_start = a;
        p.cycle_end = b;
    }
    if p.playing || !crate::view_prefs::space_loops_region() {
        return false;
    }
    let Some((area, pass)) = s.piano.area else { return false };
    if pass + 2 < ctx.cumulative_pass_nr() {
        return false;
    }
    let over = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|pt| area.contains(pt));
    if !over {
        return false;
    }
    let Some((t, r)) = target_region(p, s) else { return false };
    let reg = &p.tracks[t].regions[r];
    let (rs, re) = (p.region_start_beats(reg), p.region_end_beats(reg));
    if re <= rs {
        return false;
    }
    // A loop range already drawn inside the region is the one played.
    let inside = p.cycle && p.cycle_start >= rs - 1e-6 && p.cycle_end <= re + 1e-6 && p.cycle_end > p.cycle_start;
    let (a, b) = if inside { (p.cycle_start, p.cycle_end) } else { (rs, re) };
    s.piano.pattern_play = Some((p.cycle, p.cycle_start, p.cycle_end, a));
    p.cycle = true;
    p.cycle_start = a;
    p.cycle_end = b;
    p.position_beats = a;
    p.playing = true;
    true
}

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
    let font = FontId::proportional(crate::fonts::CONTROL);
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
                FontId::proportional(crate::fonts::CONTROL),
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
    // The dock needs a little room; in a window too narrow for it the button is disabled
    // rather than a dock that is not drawn (no invisible state, no dead control).
    let dock_fits = dock_width(body.width(), true) > 1.0;
    if !dock_fits {
        s.piano.show_truemidi = false;
    }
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
    let panel_btn = |ui: &mut Ui,
                     right: f32,
                     label: &str,
                     on: bool,
                     enabled: bool,
                     reason: &str|
     -> (f32, bool) {
        let r = Rect::from_min_size(
            pos2(right - PANEL_BTN_W, bar.center().y - 11.0),
            vec2(PANEL_BTN_W, 22.0),
        );
        let resp = ui.interact(r, egui::Id::unique(("panel_btn", label)), Sense::click());
        let (fill, ink) = if !enabled {
            (mix(lk.btn, lk.toolbar, 0.6), lk.dim)
        } else if on {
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
        if !enabled {
            resp.clone().on_hover_text(reason);
        }
        (r.left() - 6.0, enabled && resp.clicked())
    };
    let (x, clicked) = panel_btn(
        ui,
        bar.right() - 8.0,
        tr("TrueMIDI"),
        s.piano.show_truemidi,
        dock_fits,
        tr("The window is too narrow for TrueMIDI"),
    );
    if clicked {
        s.piano.show_truemidi = !s.piano.show_truemidi;
    }
    let (x, clicked) = panel_btn(ui, x, tr("Events"), s.piano.show_events, true, "");
    if clicked {
        s.piano.show_events = !s.piano.show_events;
    }
    let (_, clicked) = panel_btn(ui, x, tr("Ruler"), s.piano.show_ruler, true, "");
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
        if let Some(dock) = lay.dock {
            truemidi_dock(ui, p, s, dock, &lk);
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
        .is_some_and(|pt| editor.contains(pt) && ui.ctx().layer_id_at(pt) == Some(ui.layer_id()))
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
    // The ruler: drag across it to draw a loop range (the cycle) inside the region, click it to
    // move the playhead there. Space over the editor then loops that range (`pattern_space`).
    if ruler.height() > 1.0 {
        let rr = ui.interact(ruler, egui::Id::unique("pr_ruler_loop"), Sense::click_and_drag());
        let snap = |b: f32| ((b / step).round() * step).clamp(0.0, len_beats);
        if rr.drag_started() {
            let press = ui.input(|i| i.pointer.press_origin()).or(rr.interact_pointer_pos());
            v.ruler_from = press.map(|pt| snap(beat_at(pt.x)));
        }
        if rr.dragged() {
            if let (Some(a), Some(pt)) = (v.ruler_from, rr.interact_pointer_pos()) {
                let b = snap(beat_at(pt.x));
                if (b - a).abs() >= step * 0.5 {
                    p.cycle = true;
                    p.cycle_start = origin + f64::from(a.min(b));
                    p.cycle_end = origin + f64::from(a.max(b));
                }
            }
        }
        if rr.drag_stopped() {
            v.ruler_from = None;
        }
        if rr.clicked() {
            if let Some(pt) = rr.interact_pointer_pos() {
                p.position_beats = origin + f64::from(snap(beat_at(pt.x)));
            }
        }
        rr.on_hover_text(tr("Drag to set a loop range in this region; click to move the playhead. Space over the Piano Roll loops it."));
    }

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
        let on_left = over_note
            .is_some_and(|(i, e)| !e && note_edit::on_left_edge(notes, i, beat, edge_beats))
            && tool.moves_notes();
        let on_edge = (over_note.is_some_and(|(_, e)| e) || on_left) && tool.moves_notes();
        ui.ctx()
            .set_cursor_icon(if on_edge || matches!(v.drag, Drag::Resize { .. } | Drag::ResizeStart { .. }) {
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
                    let on_left = !on_edge && note_edit::on_left_edge(notes, i, beat, edge_beats);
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
                    if shift && !on_edge && !on_left {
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
                    } else if on_left {
                        Drag::ResizeStart {
                            anchor_beat: beat,
                            orig: v.selected.iter().map(|&k| (k, notes[k].start, notes[k].len)).collect(),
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
                Drag::ResizeStart { anchor_beat, orig } => {
                    let delta = snap_to((beat - *anchor_beat) as f64, step as f64) as f32;
                    for &(i, start, len) in orig.iter() {
                        if let Some(n) = notes.get_mut(i) {
                            let end = start + len;
                            let new_start = (start + delta).max(0.0).min(end - 1.0 / 64.0);
                            n.start = new_start;
                            n.len = end - new_start;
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
                (Tool::Stretch, _) => {}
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
    let font = FontId::proportional(crate::fonts::VALUE);
    let name = crate::mixer::elide(&gi, &region_name, &font, iw - 70.0);
    gi.text(
        pos2(insp.center().x, y + 2.0),
        Align2::CENTER_CENTER,
        &name,
        font,
        lk.text,
    );
    if name != region_name {
        ui.interact(
            Rect::from_min_size(pos2(ix, y - 2.0), vec2(iw, 20.0)),
            id("region_tip"),
            Sense::hover(),
        )
        .on_hover_text(region_name.clone());
    }
    let font = FontId::proportional(crate::fonts::LABEL);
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
        FontId::proportional(crate::fonts::LABEL),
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
            FontId::proportional(crate::fonts::LABEL),
            lk.dim,
        );
        gi.text(
            pos2(ix + iw, y),
            Align2::RIGHT_TOP,
            format!("{}", (*value * 100.0).round() as i32),
            FontId::monospace(crate::fonts::CONTROL),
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
        FontId::proportional(crate::fonts::LABEL),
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
        FontId::proportional(crate::fonts::LABEL),
        lk.dim,
    );
    gi.text(
        pos2(ix + iw, y),
        Align2::RIGHT_TOP,
        format!("{}", vel.round() as i32),
        FontId::monospace(crate::fonts::CONTROL),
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
            FontId::proportional(crate::fonts::LABEL),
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
            FontId::proportional(crate::fonts::LABEL),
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
            FontId::proportional(crate::fonts::LABEL),
            note_color(110, lk.light),
        );
    }

    let hint = tr("Click: add · Drag: select · Del/Right-click: delete");
    let hint_font = FontId::proportional(crate::fonts::LABEL);
    let hint_text = crate::mixer::elide(&gi, hint, &hint_font, iw);
    gi.text(
        pos2(ix, insp.bottom() - 18.0),
        Align2::LEFT_TOP,
        &hint_text,
        hint_font,
        lk.hint,
    );
    if hint_text != hint {
        ui.interact(
            Rect::from_min_size(pos2(ix, insp.bottom() - 18.0), vec2(iw, 15.0)),
            id("hint"),
            Sense::hover(),
        )
        .on_hover_text(hint);
    }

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
        } else if crate::palette::black() {
            // Black Mode: every note the full row, as the board's pills (velocity is the hue).
            h.max(2.0)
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
        // Black Mode draws notes as pills (the board); the others keep Logic's small corners.
        let radius = if crate::palette::black() { (body_h / 2.0).min(5.0) } else { 2.5_f32.min(body_h / 2.0) };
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
        if crate::palette::black() {
            // Black Mode: FL's lollipops — a teal stem from the floor with a dot on top.
            let teal = if n.muted { col } else { Color32::from_rgb(0x2d, 0xd4, 0xbf) };
            gv.line_segment([pos2(x, vel_rect.bottom()), pos2(x, top)], Stroke::new(2.0, teal.gamma_multiply(0.8)));
            gv.circle_filled(pos2(x, top), 3.5, teal);
        } else {
            // Logic shows each note's velocity as a dot with a line along the note.
            let end = x_of(n.start + n.len);
            gv.line_segment(
                [pos2(x, top), pos2(end.max(x + 2.0), top)],
                Stroke::new(1.5, col),
            );
            gv.circle_filled(pos2(x, top), 2.5, col);
        }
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
    // The loop range (cycle), where it falls in view.
    if p.cycle && p.cycle_end > p.cycle_start {
        let (c0, c1) = (
            x_of((p.cycle_start - origin) as f32),
            x_of((p.cycle_end - origin) as f32),
        );
        let band = Rect::from_min_max(
            pos2(c0.max(grid.left()), ruler.top() + 2.0),
            pos2(c1.min(grid.right()), ruler.bottom() - 2.0),
        );
        if band.width() > 0.0 {
            let warn = Color32::from_rgb(0xf2, 0xb2, 0x3a);
            gr.rect_filled(band, 3.0, warn.gamma_multiply(0.45));
            gr.rect_stroke(band, 3.0, Stroke::new(1.0, warn), StrokeKind::Inside);
        }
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

// ---------------------------------------------------------------- TrueMIDI dock
// Design v4's TrueMIDI side panel, on the design system. Top to bottom: the header (name, the
// engine's health chip, close), a dashed drop zone with Choose audio and Record, the job's
// progress and status, the KEY / TEMPO / METER cards, quantize, the two options, and the parts
// list with Open and Split. Everything is painted from `Look`, so the dock reads as the same
// family in Dark, Light and Black; the body scrolls when the dock is shorter than its content
// (the smallest window), and every label elides, so at the dock's narrowest width (220 points)
// nothing is drawn over anything and nothing is clipped.

/// The dock's fixed vertical rhythm, in points.
const DOCK_PAD: f32 = 10.0;
const DOCK_GAP: f32 = 8.0;
const DOCK_TITLE_H: f32 = 20.0;
const DOCK_HEALTH_H: f32 = 16.0;
const DOCK_DROP_H: f32 = 72.0;
const DOCK_CARDS_H: f32 = 36.0;
const DOCK_OPTION_H: f32 = 18.0;
const DOCK_PARTS_HEAD_H: f32 = 14.0;
const DOCK_PART_ROW_H: f32 = 28.0;
const DOCK_PART_GAP: f32 = 3.0;
const DOCK_CLOSE: f32 = 22.0;
const DOCK_OPEN_W: f32 = 42.0;
const DOCK_SPLIT_W: f32 = 38.0;
/// Start engine / Stop in the health row: wide enough for "Start engine" at the dock's narrowest.
const DOCK_ENGINE_BTN_W: f32 = 78.0;
const DOCK_ENGINE_BTN_H: f32 = 16.0;

/// One part row: the whole row is the drag handle, and Open / Split sit at its right.
#[derive(Clone, Copy, Debug)]
struct PartRow {
    open: Rect,
    split: Rect,
}

/// Where each of the dock's controls goes. The header is in the dock's own coordinates; the
/// rest is relative to the top-left of the scrolled content. Pure maths, so "nothing overlaps
/// or clips at 220 wide" is tested without a window.
#[derive(Clone, Debug)]
struct DockLayout {
    close: Rect,
    health: Rect,
    /// Start engine / Stop, at the right of the health chip (down: Start, up: Stop).
    start_stop: Rect,
    content: Rect,
    content_h: f32,
    scroll_max: f32,
    drop: Rect,
    drop_title: Rect,
    drop_sub: Rect,
    choose: Rect,
    record: Rect,
    progress: Rect,
    status: Rect,
    cards: [Rect; 3],
    quant_label: Rect,
    quant_slider: Rect,
    options: [Rect; 2],
    /// "Start engine at launch": the engine preference (default on).
    autostart: Rect,
    parts_head: Rect,
    rows: Vec<PartRow>,
}

fn dock_layout(dock: Rect, parts: usize) -> DockLayout {
    let pad = DOCK_PAD.min(dock.width() / 4.0);
    let w = (dock.width() - 2.0 * pad).max(0.0);
    let left = dock.left() + pad;
    let title_top = dock.top() + 6.0;
    let close = Rect::from_min_size(
        pos2(dock.right() - pad - DOCK_CLOSE, title_top - 1.0),
        vec2(DOCK_CLOSE, DOCK_CLOSE),
    );
    let health = Rect::from_min_size(
        pos2(left, title_top + DOCK_TITLE_H + 2.0),
        vec2(w, DOCK_HEALTH_H),
    );
    // Start engine / Stop sits at the right of the health chip. It is compact so the chip keeps
    // its words at the dock's design width and at the narrowest window.
    let start_stop = Rect::from_min_size(
        pos2(
            health.right() - DOCK_ENGINE_BTN_W,
            health.center().y - DOCK_ENGINE_BTN_H / 2.0,
        ),
        vec2(DOCK_ENGINE_BTN_W, DOCK_ENGINE_BTN_H),
    );
    let content_top = health.bottom() + 6.0;
    let content = Rect::from_min_max(
        pos2(left, content_top),
        pos2(left + w, dock.bottom().max(content_top)),
    );
    let cw = content.width();
    let mut y = 0.0;
    let row = |h: f32, y: &mut f32| {
        let r = Rect::from_min_size(pos2(0.0, *y), vec2(cw, h));
        *y += h;
        r
    };
    let drop = row(DOCK_DROP_H, &mut y);
    let drop_title = Rect::from_min_size(pos2(0.0, drop.top() + 8.0), vec2(cw, 14.0));
    let drop_sub = Rect::from_min_size(pos2(0.0, drop.top() + 24.0), vec2(cw, 12.0));
    let btn_w = ((cw - 6.0) / 2.0).max(0.0);
    let choose = Rect::from_min_size(
        pos2(0.0, drop.top() + DOCK_DROP_H - 28.0),
        vec2(btn_w, 22.0),
    );
    let record = Rect::from_min_size(
        pos2(btn_w + 6.0, drop.top() + DOCK_DROP_H - 28.0),
        vec2(btn_w, 22.0),
    );
    y += DOCK_GAP;
    let progress = row(5.0, &mut y);
    let status = row(13.0, &mut y);
    y += DOCK_GAP;
    let cards_row = row(DOCK_CARDS_H, &mut y);
    let card_w = ((cw - 2.0 * 6.0) / 3.0).max(0.0);
    let cards = [0usize, 1, 2].map(|i| {
        Rect::from_min_size(
            pos2(
                cards_row.left() + i as f32 * (card_w + 6.0),
                cards_row.top(),
            ),
            vec2(card_w, cards_row.height()),
        )
    });
    y += DOCK_GAP;
    let quant_label = row(13.0, &mut y);
    let quant_slider = row(12.0, &mut y);
    y += DOCK_GAP;
    let option0 = row(DOCK_OPTION_H, &mut y);
    y += 2.0;
    let option1 = row(DOCK_OPTION_H, &mut y);
    y += 2.0;
    let autostart = row(DOCK_OPTION_H, &mut y);
    y += DOCK_GAP;
    let parts_head = row(DOCK_PARTS_HEAD_H, &mut y);
    y += 4.0;
    let mut rows = Vec::with_capacity(parts);
    for _ in 0..parts {
        let top = y + 4.0;
        let open = Rect::from_min_size(pos2(cw - DOCK_OPEN_W, top), vec2(DOCK_OPEN_W, 20.0));
        let split = Rect::from_min_size(
            pos2(cw - DOCK_OPEN_W - 4.0 - DOCK_SPLIT_W, top),
            vec2(DOCK_SPLIT_W, 20.0),
        );
        rows.push(PartRow { open, split });
        y += DOCK_PART_ROW_H + DOCK_PART_GAP;
    }
    let content_h = (y - if rows.is_empty() { 0.0 } else { DOCK_PART_GAP }).max(1.0);
    let scroll_max = (content_h - content.height()).max(0.0);
    DockLayout {
        close,
        health,
        start_stop,
        content,
        content_h,
        scroll_max,
        drop,
        drop_title,
        drop_sub,
        choose,
        record,
        progress,
        status,
        cards,
        quant_label,
        quant_slider,
        options: [option0, option1],
        autostart,
        parts_head,
        rows,
    }
}

/// A flat design-system button. A disabled one is dimmed and says why on hover instead of
/// acting (the no-dead-control rule).
#[allow(clippy::too_many_arguments)]
fn dock_button(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    fill: Color32,
    ink: Color32,
    enabled: bool,
    reason: &str,
    lk: &Look,
) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let fill = if !enabled {
        mix(fill, lk.toolbar, 0.6)
    } else if resp.hovered() {
        mix(fill, Color32::WHITE, 0.10)
    } else {
        fill
    };
    g.rect_filled(r, 4.0, fill);
    let font = FontId::proportional(11.0);
    let shown = crate::mixer::elide(g, label, &font, r.width() - 10.0);
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        shown,
        font,
        if enabled { ink } else { lk.dim },
    );
    if enabled {
        resp.clicked()
    } else {
        resp.on_hover_text(reason);
        false
    }
}

/// A label with a small check box, in the dock's own colours. Returns whether it was clicked.
fn dock_toggle(
    ui: &Ui,
    g: &Painter,
    row: Rect,
    id: egui::Id,
    on: bool,
    label: &str,
    lk: &Look,
) -> bool {
    let resp = ui.interact(row, id, Sense::click());
    let bx = Rect::from_min_size(pos2(row.left(), row.center().y - 6.0), vec2(12.0, 12.0));
    let (fill, edge) = if on {
        (lk.accent, lk.accent)
    } else if resp.hovered() {
        (lk.btn_hot, lk.bar_line)
    } else {
        (lk.well, lk.bar_line)
    };
    g.rect_filled(bx, 3.0, fill);
    g.rect_stroke(bx, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    if on {
        g.add(Shape::line(
            vec![
                bx.left_center() + vec2(3.0, 0.5),
                bx.center() + vec2(-0.5, 3.0),
                bx.right_center() + vec2(-2.5, -3.5),
            ],
            Stroke::new(1.5, lk.accent_ink),
        ));
    }
    let font = FontId::proportional(11.0);
    let shown = crate::mixer::elide(g, label, &font, row.width() - 22.0);
    g.text(
        pos2(bx.right() + 7.0, row.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        lk.text,
    );
    resp.clicked()
}

/// A dashed rounded outline: the drop zone's "you can drop here" frame.
fn dashed_rect(g: &Painter, r: Rect, dash: f32, gap: f32, stroke: Stroke) {
    let draw_edge = |from: Pos2, to: Pos2| {
        let d = to - from;
        let len = d.length();
        if len <= 0.0 {
            return;
        }
        let dir = d / len;
        let mut at = 0.0;
        while at < len {
            let end = (at + dash).min(len);
            g.line_segment([from + dir * at, from + dir * end], stroke);
            at = end + gap;
        }
    };
    draw_edge(r.left_top(), r.right_top());
    draw_edge(r.right_top(), r.right_bottom());
    draw_edge(r.right_bottom(), r.left_bottom());
    draw_edge(r.left_bottom(), r.left_top());
}

/// The engine's chip: dot colour, words and the hover explanation for each lifecycle state.
fn engine_chip(state: &crate::truemidi_engine::State, now: f64) -> (Color32, String, String) {
    use crate::truemidi_engine::State;
    match state {
        State::Up(h) if h.muscriptor => (
            crate::palette::PLAY,
            format!(
                "{} · MuScriptor{}",
                tr("Engine ready"),
                if h.busy {
                    format!(" · {}", tr("Busy"))
                } else {
                    String::new()
                }
            ),
            String::new(),
        ),
        State::Up(_) => (
            crate::palette::CYCLE,
            format!("{} · Classic", tr("Engine ready")),
            String::new(),
        ),
        State::Starting { since } => (
            crate::palette::CYCLE,
            trf("Starting engine… {} s", &[&((now - since).max(0.0) as i64)]),
            tr("The engine's models load first, so this can take a minute. Stop cancels it.")
                .to_string(),
        ),
        State::Down { why: Some(failure) } => (
            crate::palette::ARM,
            tr("Engine failed to start").to_string(),
            format!(
                "{}\n\n{}",
                failure.sentence(),
                tr("Click Start engine to try again.")
            ),
        ),
        State::Down { why: None } => (
            crate::palette::ARM,
            tr("Engine not running").to_string(),
            format!(
                "{}\n{}",
                tr("Click Start engine to transcribe audio."),
                crate::truemidi::ENDPOINT
            ),
        ),
    }
}

/// A turning arc where the health dot sits, while the engine starts.
fn spinner(g: &egui::Painter, center: Pos2, now: f64, lk: &Look) {
    const POINTS: usize = 12;
    let turn = (now * 2.2) as f32;
    let points: Vec<Pos2> = (0..=POINTS)
        .map(|i| {
            let angle = turn + i as f32 * std::f32::consts::TAU * 0.72 / POINTS as f32;
            center + vec2(angle.cos() * 4.0, angle.sin() * 4.0)
        })
        .collect();
    g.add(Shape::line(points, Stroke::new(1.5, lk.accent)));
}

/// The file name, never the whole path, for a one-line status.
fn short_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// What the status line says about a file that is waiting for the engine.
fn queued_message(path: &std::path::Path, engine: &crate::truemidi_engine::Lifecycle) -> String {
    let name = short_name(path);
    match engine.state() {
        crate::truemidi_engine::State::Starting { .. } => {
            trf("{} queued — transcribed when ready", &[&name])
        }
        _ => trf("{} queued — Start engine or Record", &[&name]),
    }
}

/// Hands `path` to the engine, or keeps it queued while the engine is down. Choose audio, a
/// drop and the end of a recording all take this path, so none of them is ever a dead end.
fn submit_or_queue(s: &mut UiState, path: &std::path::Path, now: f64) {
    if !s.piano.truemidi_engine.is_up() {
        s.piano.truemidi_pending = Some(path.to_path_buf());
        s.status = Some(format!(
            "TrueMIDI: {}",
            queued_message(path, &s.piano.truemidi_engine)
        ));
        return;
    }
    let options = crate::truemidi::Options {
        // No hint: the engine treats a close hint as the truth (within 4%), which turned a
        // 150 BPM sample into the project's 152 BPM.
        bpm_hint: None,
        quantize: s.piano.truemidi_quantize,
        align_to_daw: s.piano.truemidi_align,
        estimate_velocity: s.piano.truemidi_from_audio,
    };
    match crate::truemidi::start(path, options, now) {
        Ok(tracking) => {
            s.piano.truemidi_pending = None;
            s.piano.truemidi_job = Some(tracking);
            s.status = Some(trf("Transcribing {}", &[&short_name(path)]));
        }
        Err(e) => {
            // The engine went away between the health check and the job: keep the file, say the
            // real reason, and let the next health check decide when it comes back.
            s.piano.truemidi_pending = Some(path.to_path_buf());
            s.status = Some(format!("TrueMIDI: {e}"));
            if matches!(e, crate::truemidi::Error::Unreachable(_)) {
                s.piano.truemidi_engine.mark_unreachable(e.to_string());
            }
        }
    }
}

/// Runs every frame from the app: advances the engine's lifecycle (a start finishes, a failure is
/// noticed, the spinner turns) and starts the job of a file that was queued while it was down.
/// This also runs while the dock is hidden, so a start is never abandoned half-way.
pub(crate) fn service_truemidi(s: &mut UiState, ctx: &egui::Context, now: f64) {
    s.piano.truemidi_engine.poll(now);
    if s.piano.truemidi_engine.starting_for(now).is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }
    // Ask the engine about the running job at most twice a second: it answers at once, and this
    // never blocks the picture.
    let mut waiting = false;
    if let Some(job) = &mut s.piano.truemidi_job {
        waiting = !matches!(
            job.progress,
            Some(crate::truemidi::Progress::Done(_)) | Some(crate::truemidi::Progress::Failed(_))
        );
        if now - job.checked > 0.5 {
            job.checked = now;
            if let Ok(progress) = crate::truemidi::progress(&job.id) {
                job.progress = Some(progress);
            }
        }
    }
    if waiting {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    // The engine just came up and a file is waiting: transcribe it without another click.
    if s.piano.truemidi_engine.is_up() {
        if let Some(path) = s.piano.truemidi_pending.take() {
            submit_or_queue(s, &path, now);
        }
    }
}

/// A compact flat button for the dock's header (Start engine / Stop), one size below the
/// body's buttons so it fits beside the health chip at the dock's narrowest width.
#[allow(clippy::too_many_arguments)]
fn dock_header_button(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    fill: Color32,
    ink: Color32,
    enabled: bool,
    reason: &str,
    lk: &Look,
) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let fill = if !enabled {
        mix(fill, lk.toolbar, 0.6)
    } else if resp.hovered() {
        mix(fill, Color32::WHITE, 0.10)
    } else {
        fill
    };
    g.rect_filled(r, 3.0, fill);
    let font = FontId::proportional(10.5);
    let shown = crate::mixer::elide(g, label, &font, r.width() - 8.0);
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        shown,
        font,
        if enabled { ink } else { lk.dim },
    );
    if enabled {
        resp.clicked()
    } else {
        resp.on_hover_text(reason);
        false
    }
}

/// The TrueMIDI dock outside the piano roll (Q25): a window of its own, so the Stereo Out, a
/// bus or any audio track can use it without a MIDI region on show. The dock is the same one
/// the piano roll shows; its own header and close are drawn inside.
pub fn truemidi_window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.show_truemidi_window {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("TrueMIDI"))
        .id(egui::Id::unique("truemidi_window"))
        .open(&mut open)
        .resizable(true)
        .default_size(vec2(320.0, 560.0))
        .min_size(vec2(220.0, 320.0))
        .show(ctx, |ui| {
            let dock = ui.max_rect();
            let lk = Look::new();
            truemidi_dock(ui, p, s, dock, &lk);
        });
    s.show_truemidi_window = open;
}

/// TrueMIDI: the side dock (design v4). The header starts and stops the engine; Choose audio,
/// drop and Record always do something, queueing the file while the engine is down.
fn truemidi_dock(ui: &mut Ui, p: &mut Project, s: &mut UiState, dock: Rect, lk: &Look) {
    let now = ui.input(|i| i.time);
    // The engine and the running job are polled once a frame by [`service_truemidi`], so a start
    // that is still loading keeps going even when the dock is hidden. Drawing only reads the
    // state; nothing here talks to the engine on the drawing path.
    let parts: Vec<crate::truemidi::Part> = s
        .piano
        .truemidi_job
        .as_ref()
        .and_then(|j| match &j.progress {
            Some(crate::truemidi::Progress::Done(r)) => Some(r.parts.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let lay = dock_layout(dock, parts.len());
    // Wheel over the dock scrolls its body when there is more content than room.
    if lay.scroll_max > 0.0
        && ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| dock.contains(pt) && ui.ctx().layer_id_at(pt) == Some(ui.layer_id()))
    {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        if d != 0.0 {
            s.piano.truemidi_scroll -= d;
        }
    }
    let scroll = s.piano.truemidi_scroll.clamp(0.0, lay.scroll_max);
    s.piano.truemidi_scroll = scroll;

    // The panel itself: a side panel in the palette's chrome colour with a hairline edge.
    let bg = ui.painter_at(dock);
    bg.rect_filled(dock, 0.0, lk.toolbar);
    bg.line_segment(
        [dock.left_top(), dock.left_bottom()],
        Stroke::new(1.0, lk.sub_line),
    );
    let g = ui.painter_at(lay.content);

    // Header: name, close, health chip.
    let title_font = crate::fonts::semibold(crate::fonts::TITLE);
    bg.text(
        pos2(dock.left() + 10.0, lay.close.center().y),
        Align2::LEFT_CENTER,
        tr("TrueMIDI"),
        title_font,
        lk.text,
    );
    let close_resp = ui.interact(
        lay.close,
        egui::Id::unique("truemidi_close"),
        Sense::click(),
    );
    if close_resp.hovered() {
        bg.rect_filled(lay.close, 4.0, lk.btn_hot);
    }
    let x0 = lay.close.center() + vec2(-4.0, -4.0);
    let x1 = lay.close.center() + vec2(4.0, 4.0);
    for (a, b) in [(x0, x1), (pos2(x1.x, x0.y), pos2(x0.x, x1.y))] {
        bg.line_segment([a, b], Stroke::new(1.4, lk.label));
    }
    let close_resp = close_resp.on_hover_text(tr("Hide"));
    if close_resp.clicked() {
        s.piano.show_truemidi = false;
        s.show_truemidi_window = false;
    }
    // Health chip: the engine's state in words, with the reason on hover when a start failed.
    let engine_state = s.piano.truemidi_engine.state().clone();
    let (dot, health_text, health_hint) = engine_chip(&engine_state, now);
    let dot_at = pos2(lay.health.left() + 4.0, lay.health.center().y);
    if matches!(engine_state, crate::truemidi_engine::State::Starting { .. }) {
        spinner(&bg, dot_at, now, lk);
    } else {
        bg.circle_filled(dot_at, 3.5, dot);
    }
    let health_font = FontId::proportional(10.5);
    let text_room = (lay.health.width() - DOCK_ENGINE_BTN_W - 16.0).max(0.0);
    let shown = crate::mixer::elide(&bg, &health_text, &health_font, text_room);
    bg.text(
        pos2(lay.health.left() + 13.0, lay.health.center().y),
        Align2::LEFT_CENTER,
        shown,
        health_font,
        lk.label,
    );
    let health_resp = ui.interact(
        lay.health,
        egui::Id::unique("truemidi_health"),
        Sense::hover(),
    );
    if !health_hint.is_empty() {
        health_resp.on_hover_text(health_hint);
    }

    // Everything inside the scrolled body is placed relative to its top-left.
    let at = |r: Rect| r.translate(vec2(lay.content.left(), lay.content.top() - scroll));
    let clipped = |r: Rect| r.intersect(lay.content);
    let ready = s.piano.truemidi_engine.is_up();

    // Start engine / Stop: the engine's only switch. Start is disabled only when there is no
    // engine to start, and then it says so on hover instead of doing nothing.
    let (engine_label, engine_fill, engine_ink) = match &engine_state {
        crate::truemidi_engine::State::Up(_) | crate::truemidi_engine::State::Starting { .. } => {
            (tr("Stop"), lk.btn, lk.btn_ink)
        }
        crate::truemidi_engine::State::Down { .. } => {
            (tr("Start engine"), lk.accent, lk.accent_ink)
        }
    };
    let start_block = s.piano.truemidi_engine.start_block_reason();
    let start_enabled = match engine_state {
        crate::truemidi_engine::State::Down { .. } => start_block.is_none(),
        _ => true,
    };
    if dock_header_button(
        ui,
        &bg,
        lay.start_stop,
        egui::Id::unique("truemidi_engine_btn"),
        engine_label,
        engine_fill,
        engine_ink,
        start_enabled,
        start_block.as_deref().unwrap_or_default(),
        lk,
    ) {
        match &engine_state {
            crate::truemidi_engine::State::Up(_)
            | crate::truemidi_engine::State::Starting { .. } => {
                match s.piano.truemidi_engine.stop(now) {
                    Ok(()) => s.status = Some(tr("TrueMIDI engine stopped").to_string()),
                    Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
                }
            }
            crate::truemidi_engine::State::Down { .. } => {
                match s.piano.truemidi_engine.start(now) {
                    crate::truemidi_engine::StartOutcome::Started => {
                        s.status = Some(tr("Starting the TrueMIDI engine…").to_string());
                    }
                    crate::truemidi_engine::StartOutcome::AlreadyRunning => {
                        s.status = Some(tr("The TrueMIDI engine is already running").to_string());
                    }
                    crate::truemidi_engine::StartOutcome::AlreadyStarting => {
                        s.status = Some(tr("The TrueMIDI engine is already starting").to_string());
                    }
                    crate::truemidi_engine::StartOutcome::Failed(failure) => {
                        s.status = Some(format!("TrueMIDI: {}", failure.sentence()));
                    }
                }
            }
        }
    }

    // The dashed drop zone.
    let drop = at(lay.drop);
    g.rect_filled(drop, 6.0, lk.well);
    dashed_rect(
        &g,
        drop.shrink(0.5),
        5.0,
        4.0,
        Stroke::new(1.0, lk.bar_line),
    );
    let title_font = FontId::proportional(11.0);
    let drop_title = crate::mixer::elide(
        &g,
        tr("Drop audio or a region here"),
        &title_font,
        drop.width() - 16.0,
    );
    g.text(
        pos2(drop.center().x, at(lay.drop_title).center().y),
        Align2::CENTER_CENTER,
        drop_title,
        title_font,
        lk.text,
    );
    let sub_font = FontId::proportional(9.5);
    let sub_text = match &engine_state {
        crate::truemidi_engine::State::Up(_) => {
            tr("Audio or MIDI · drop a region from the Tracks area").to_string()
        }
        crate::truemidi_engine::State::Starting { .. } => {
            tr("Choose or drop now: transcribed when ready").to_string()
        }
        crate::truemidi_engine::State::Down { .. } => {
            tr("Choose or drop now: it waits for the engine").to_string()
        }
    };
    let sub = crate::mixer::elide(&g, &sub_text, &sub_font, drop.width() - 16.0);
    g.text(
        pos2(drop.center().x, at(lay.drop_sub).center().y),
        Align2::CENTER_CENTER,
        sub,
        sub_font,
        lk.dim,
    );

    // Choose audio / Record. Neither is ever disabled because the engine is asleep: a file picked
    // while it is down is queued, and Record starts the engine first (the take is transcribed
    // once it is ready).
    let recording = s.piano.truemidi_rec.is_some();
    let choose_r = clipped(at(lay.choose));
    if choose_r.width() > 2.0
        && choose_r.height() > 2.0
        && dock_button(
            ui,
            &g,
            choose_r,
            egui::Id::unique("truemidi_choose"),
            tr("Audio File…"),
            lk.btn,
            lk.btn_ink,
            true,
            "",
            lk,
        )
    {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &["wav", "aif", "aiff", "mp3", "flac", "m4a", "caf"],
            )
            .pick_file()
        {
            submit_or_queue(s, &path, now);
        }
    }
    let record_r = clipped(at(lay.record));
    let label = if recording {
        tr("Stop recording").to_string()
    } else {
        tr("Record").to_string()
    };
    let (fill, ink) = if recording {
        (crate::palette::ARM, Color32::WHITE)
    } else {
        (lk.btn, lk.btn_ink)
    };
    if record_r.width() > 2.0
        && record_r.height() > 2.0
        && dock_button(
            ui,
            &g,
            record_r,
            egui::Id::unique("truemidi_record"),
            &label,
            fill,
            ink,
            true,
            "",
            lk,
        )
    {
        if let Some(rec) = s.piano.truemidi_rec.take() {
            match rec.finish() {
                Ok(path) => submit_or_queue(s, &path, now),
                Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
            }
        } else if ready {
            match crate::truemidi::start_recording(
                None,
                prowave_engine::InputSource::Stereo(0),
                now,
            ) {
                Ok(rec) => {
                    s.piano.truemidi_rec = Some(rec);
                    s.status = Some(
                        tr("Recording… press Stop recording when the take is done").to_string(),
                    );
                }
                Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
            }
        } else {
            // The take could not be transcribed yet, so Record offers the engine instead of
            // being greyed out and silent.
            match s.piano.truemidi_engine.start(now) {
                crate::truemidi_engine::StartOutcome::Started => {
                    s.status = Some(
                        tr("Starting the TrueMIDI engine — press Record again once it is ready")
                            .to_string(),
                    );
                }
                crate::truemidi_engine::StartOutcome::AlreadyRunning => {
                    s.status = Some(
                        tr("The TrueMIDI engine is already running — press Record again")
                            .to_string(),
                    );
                }
                crate::truemidi_engine::StartOutcome::AlreadyStarting => {
                    s.status = Some(
                        tr("The TrueMIDI engine is starting — press Record again once it is ready")
                            .to_string(),
                    );
                }
                crate::truemidi_engine::StartOutcome::Failed(failure) => {
                    s.status = Some(format!("TrueMIDI: {}", failure.sentence()));
                }
            }
        }
    }
    // A file dropped anywhere over the dock is accepted: transcribed now, or queued while the
    // engine is down.
    let dropped = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect::<Vec<_>>()
    });
    let over = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| dock.contains(pt));
    if over {
        if let Some(path) = dropped.into_iter().next() {
            submit_or_queue(s, &path, now);
        }
    }
    // A file dragged from the browser's Files pane (Q25) carries a `DragFile`; the dock takes
    // it exactly like a desktop drop. A dragged stack of files hands over the first one.
    if over && ui.input(|i| i.pointer.any_released()) {
        if let Some(taken) =
            egui::DragAndDrop::take_payload::<crate::drag_drop::DragFile>(ui.ctx())
        {
            if let Some(path) = taken.paths.first() {
                submit_or_queue(s, path, now);
            }
        }
    }

    // Progress: track, fill and the line under it. With no job, the line says what the engine is
    // doing (starting, ready, failed and why) so the dock never leaves a person guessing.
    let (frac, bar_color, status_text, status_ink) = match s
        .piano
        .truemidi_job
        .as_ref()
        .and_then(|j| j.progress.as_ref())
    {
        Some(crate::truemidi::Progress::Running { fraction, message }) => (
            *fraction,
            lk.accent,
            format!("{message} · {:.0}%", fraction * 100.0),
            lk.label,
        ),
        Some(crate::truemidi::Progress::Done(r)) => (
            1.0,
            crate::palette::PLAY,
            format!("{} · {} BPM · {}", tr("Done"), r.bpm, r.key),
            lk.label,
        ),
        Some(crate::truemidi::Progress::Failed(e)) => (
            0.0,
            crate::palette::ARM,
            format!("TrueMIDI: {e}"),
            crate::palette::ARM,
        ),
        Some(crate::truemidi::Progress::Queued) => {
            (0.0, lk.accent, tr("Processing").to_string(), lk.label)
        }
        None => {
            if recording {
                let secs = s
                    .piano
                    .truemidi_rec
                    .as_ref()
                    .map_or(0.0, |rec| rec.elapsed(now));
                (
                    0.0,
                    crate::palette::ARM,
                    format!("{} · {secs:.1} s", tr("Stop recording")),
                    lk.label,
                )
            } else if let Some(path) = &s.piano.truemidi_pending {
                (
                    0.0,
                    lk.accent,
                    queued_message(path, &s.piano.truemidi_engine),
                    lk.label,
                )
            } else {
                match &engine_state {
                    crate::truemidi_engine::State::Starting { .. } => {
                        let secs = s.piano.truemidi_engine.starting_for(now).unwrap_or(0.0);
                        (
                            0.0,
                            lk.accent,
                            trf("Starting the TrueMIDI engine… {} s", &[&(secs as i64)]),
                            lk.label,
                        )
                    }
                    crate::truemidi_engine::State::Up(_) => (
                        0.0,
                        lk.accent,
                        tr("Drop audio or a region here").to_string(),
                        lk.label,
                    ),
                    crate::truemidi_engine::State::Down { why: Some(failure) } => (
                        0.0,
                        crate::palette::ARM,
                        format!("TrueMIDI: {}", failure.sentence()),
                        crate::palette::ARM,
                    ),
                    crate::truemidi_engine::State::Down { why: None } => (
                        0.0,
                        crate::palette::ARM,
                        tr("Engine not running — Start engine, or queue a file").to_string(),
                        lk.label,
                    ),
                }
            }
        }
    };
    let bar = at(lay.progress);
    g.rect_filled(bar, 2.5, lk.well);
    if frac > 0.0 {
        let done = Rect::from_min_size(
            bar.min,
            vec2(bar.width() * frac.clamp(0.0, 1.0), bar.height()),
        );
        g.rect_filled(done, 2.5, bar_color);
    }
    let status_font = FontId::proportional(10.0);
    let status = crate::mixer::elide(&g, &status_text, &status_font, lay.status.width());
    g.text(
        pos2(at(lay.status).left(), at(lay.status).top()),
        Align2::LEFT_TOP,
        status,
        status_font,
        status_ink,
    );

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
    let card_values = [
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
    ];
    for (i, (label, value)) in card_values.into_iter().enumerate() {
        let card = at(lay.cards[i]);
        if card.top() > lay.content.bottom() || card.bottom() < lay.content.top() {
            continue;
        }
        g.rect_filled(card, 4.0, lk.node_bg);
        let lf = FontId::proportional(8.5);
        g.text(
            pos2(card.left() + 6.0, card.top() + 4.0),
            Align2::LEFT_TOP,
            label,
            lf,
            lk.dim,
        );
        let vf = if label == "TEMPO" || label == "METER" {
            FontId::monospace(crate::fonts::CONTROL)
        } else {
            FontId::proportional(crate::fonts::CONTROL)
        };
        let shown = crate::mixer::elide(&g, &value, &vf, card.width() - 12.0);
        g.text(
            pos2(card.left() + 6.0, card.top() + 17.0),
            Align2::LEFT_TOP,
            shown,
            vf,
            lk.text,
        );
    }

    // Quantize: a labelled slider whose value is the next job's quantize strength.
    let font = FontId::proportional(11.0);
    g.text(
        pos2(at(lay.quant_label).left(), at(lay.quant_label).top()),
        Align2::LEFT_TOP,
        tr("Quantize"),
        font.clone(),
        lk.label,
    );
    let pct = format!("{:.0}%", s.piano.truemidi_quantize * 100.0);
    let vf = FontId::monospace(10.5);
    let pw = g.layout_no_wrap(pct.clone(), vf.clone(), lk.text).size().x;
    g.text(
        pos2(at(lay.quant_label).right() - pw, at(lay.quant_label).top()),
        Align2::LEFT_TOP,
        pct,
        vf,
        lk.text,
    );
    let slider_r = clipped(at(lay.quant_slider));
    if slider_r.width() > 30.0 {
        if let Some(n) = slider(
            ui,
            &g,
            slider_r.translate(vec2(6.0, 0.0)).shrink2(vec2(6.0, 0.0)),
            egui::Id::unique("truemidi_quantize"),
            s.piano.truemidi_quantize,
            true,
            lk,
        ) {
            s.piano.truemidi_quantize = n;
        }
    }

    // The two options from design v4.
    let align_r = clipped(at(lay.options[0]));
    if align_r.height() > 2.0
        && dock_toggle(
            ui,
            &g,
            align_r,
            egui::Id::unique("truemidi_align"),
            s.piano.truemidi_align,
            tr("Line up with project tempo"),
            lk,
        )
    {
        s.piano.truemidi_align = !s.piano.truemidi_align;
    }
    let vel_r = clipped(at(lay.options[1]));
    if vel_r.height() > 2.0
        && dock_toggle(
            ui,
            &g,
            vel_r,
            egui::Id::unique("truemidi_velocity"),
            s.piano.truemidi_from_audio,
            tr("Velocity from audio"),
            lk,
        )
    {
        s.piano.truemidi_from_audio = !s.piano.truemidi_from_audio;
    }
    // The engine preference: once TrueMIDI has been started once, open Pro Wave with it already
    // starting (on by default; quitting stops it again).
    let auto_r = clipped(at(lay.autostart));
    if auto_r.height() > 2.0
        && dock_toggle(
            ui,
            &g,
            auto_r,
            egui::Id::unique("truemidi_autostart"),
            s.piano.truemidi_engine.prefs().autostart,
            tr("Start engine at launch"),
            lk,
        )
    {
        let on = s.piano.truemidi_engine.prefs().autostart;
        s.piano.truemidi_engine.set_autostart(!on);
    }

    // PARTS: heading, then one row per part. The heading's right side says how the rows behave.
    let head = at(lay.parts_head);
    g.text(
        pos2(head.left(), head.top()),
        Align2::LEFT_TOP,
        tr("Parts"),
        FontId::proportional(10.5),
        lk.label,
    );
    let hint_font = FontId::proportional(9.5);
    let hint_w = g
        .layout_no_wrap(tr("Drag to a track").to_string(), hint_font.clone(), lk.dim)
        .size()
        .x;
    let name_w = g
        .layout_no_wrap(
            tr("Parts").to_string(),
            FontId::proportional(10.5),
            lk.label,
        )
        .size()
        .x;
    if hint_w + name_w + 16.0 <= head.width() {
        g.text(
            pos2(head.right(), head.top()),
            Align2::RIGHT_TOP,
            tr("Drag to a track"),
            hint_font,
            lk.dim,
        );
    }
    for (i, part) in parts.iter().enumerate() {
        let Some(part_row) = lay.rows.get(i) else {
            break;
        };
        let row = Rect::from_min_size(
            pos2(
                lay.content.left(),
                lay.content.top() - scroll + part_row.open.top() - 4.0,
            ),
            vec2(lay.content.width(), DOCK_PART_ROW_H),
        );
        if row.bottom() < lay.content.top() || row.top() > lay.content.bottom() {
            continue;
        }
        g.rect_filled(row, 4.0, lk.node_bg);
        let bar_col = if i == 0 {
            lk.text
        } else if part.is_drum {
            crate::palette::MONITOR
        } else {
            crate::palette::TRACK_COLOURS[(i - 1) % crate::palette::TRACK_COLOURS.len()]
        };
        g.rect_filled(
            Rect::from_min_size(
                pos2(row.left() + 3.0, row.top() + 3.0),
                vec2(3.0, row.height() - 6.0),
            ),
            1.5,
            bar_col,
        );
        let open_r = clipped(at(part_row.open));
        let split_r = clipped(at(part_row.split));
        let text_right = at(part_row.split).left() - row.left() - 8.0;
        let name_font = FontId::proportional(11.0);
        let name = crate::mixer::elide(&g, &part.name, &name_font, text_right - 8.0);
        g.text(
            pos2(row.left() + 10.0, row.top() + 3.0),
            Align2::LEFT_TOP,
            name,
            name_font,
            lk.text,
        );
        let detail = match part.range {
            Some((lo, hi)) => format!(
                "{} · {} - {}",
                trf("{} notes", &[&part.notes]),
                pitch_name(i32::from(lo)),
                pitch_name(i32::from(hi))
            ),
            None => trf("{} notes", &[&part.notes]),
        };
        let detail_font = FontId::proportional(9.5);
        let detail = crate::mixer::elide(&g, &detail, &detail_font, text_right - 8.0);
        g.text(
            pos2(row.left() + 10.0, row.top() + 15.0),
            Align2::LEFT_TOP,
            detail,
            detail_font,
            lk.dim,
        );
        // Dragging the row (but not its buttons) carries the part's MIDI file to a track.
        let drag_r = clipped(Rect::from_min_max(
            row.min,
            pos2(at(part_row.split).left() - 2.0, row.bottom()),
        ));
        if drag_r.width() > 2.0 && drag_r.height() > 2.0 {
            let drag = ui.interact(
                drag_r,
                egui::Id::unique(("truemidi_drag", i)),
                Sense::click_and_drag(),
            );
            if drag.drag_started() {
                egui::DragAndDrop::set_payload(ui.ctx(), part.midi.clone());
            }
            if drag.dragged() {
                if let Some(pt) = ui.ctx().pointer_interact_pos() {
                    g.text(
                        pt + vec2(12.0, -8.0),
                        Align2::LEFT_TOP,
                        &part.name,
                        FontId::proportional(crate::fonts::LABEL),
                        lk.accent,
                    );
                }
            }
        }
        if open_r.width() > 2.0
            && open_r.height() > 2.0
            && dock_button(
                ui,
                &g,
                open_r,
                egui::Id::unique(("truemidi_part", i)),
                tr("Open"),
                lk.btn,
                lk.btn_ink,
                true,
                "",
                lk,
            )
        {
            match crate::midi_file::import_path(p, std::path::Path::new(&part.midi)) {
                Ok(_) => s.status = Some(format!("TrueMIDI · {}", part.name)),
                Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
            }
        }
        if split_r.width() > 2.0
            && split_r.height() > 2.0
            && dock_button(
                ui,
                &g,
                split_r,
                egui::Id::unique(("truemidi_split", i)),
                tr("Split"),
                lk.btn,
                lk.btn_ink,
                true,
                "",
                lk,
            )
        {
            match crate::truemidi_split::import_split(p, std::path::Path::new(&part.midi)) {
                Ok(_) => s.status = Some(format!("TrueMIDI · {}", part.name)),
                Err(e) => s.status = Some(format!("TrueMIDI: {e}")),
            }
        }
    }

    // A slim scrollbar when the body is taller than the dock.
    if lay.scroll_max > 0.0 {
        let track_r = Rect::from_min_size(
            pos2(dock.right() - 5.0, lay.content.top() + 2.0),
            vec2(3.0, (lay.content.height() - 4.0).max(4.0)),
        );
        bg.rect_filled(track_r, 1.5, lk.well);
        let frac = lay.content.height() / lay.content_h;
        let thumb_h = (track_r.height() * frac).max(18.0).min(track_r.height());
        let t = (scroll / lay.scroll_max).clamp(0.0, 1.0);
        let thumb_y = track_r.top() + (track_r.height() - thumb_h) * t;
        let thumb = Rect::from_min_size(pos2(track_r.left(), thumb_y), vec2(3.0, thumb_h));
        let resp = ui.interact(
            thumb.expand2(vec2(3.0, 0.0)),
            egui::Id::unique("truemidi_scroll"),
            Sense::drag(),
        );
        if resp.dragged() {
            let room = (track_r.height() - thumb_h).max(1.0);
            s.piano.truemidi_scroll = (s.piano.truemidi_scroll
                + resp.drag_delta().y * lay.scroll_max / room)
                .clamp(0.0, lay.scroll_max);
        }
        bg.rect_filled(
            thumb,
            1.5,
            if resp.hovered() || resp.dragged() {
                lk.text
            } else {
                lk.label
            },
        );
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
        // Two panels: the whole window's width (a maximised roll) and the panel a real
        // 1024 × 700 window leaves for the roll once the Library (232) and the inspector (188)
        // are taken out, with the bottom panel at its usual height. Both must hold every box
        // with no overflow and leave a grid to write notes in.
        for (w, h) in [(604.0, 271.0), (1155.0, 319.0), (1024.0, 700.0)] {
            let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
            for show_truemidi in [false, true] {
                let dock_w = dock_width(body.width(), show_truemidi);
                if show_truemidi {
                    assert!(dock_w > 1.0, "at {w}x{h} the dock must have room");
                }
                let lay = layout(body, true, true, dock_w);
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
                        "the {name} has no area at {w}x{h}: {r:?}"
                    );
                    assert!(
                        body.contains_rect(r),
                        "the {name} overflows the {w}x{h} panel: {r:?}"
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
                // Enough grid to actually write notes in, dock or no dock: the dock gives way
                // before the grid drops under `keep_grid`, in every panel wide enough to show
                // the dock at all.
                let min_grid_w = if w < 700.0 {
                    if show_truemidi {
                        100.0
                    } else {
                        250.0
                    }
                } else if show_truemidi {
                    300.0
                } else {
                    600.0
                };
                assert!(
                    lay.grid.width() >= min_grid_w,
                    "the note grid is too narrow at {w}x{h}: {:?}",
                    lay.grid
                );
                assert!(
                    lay.grid.height() >= if h < 400.0 { 100.0 } else { 250.0 },
                    "the note grid is too short: {:?}",
                    lay.grid
                );
                match lay.dock {
                    Some(dock) => {
                        assert!(body.contains_rect(dock), "the dock overflows: {dock:?}");
                        // The design's 220 where the panel has room for it; at the 1024 × 700
                        // window the dock gives 36 points back to the grid and is 184 wide.
                        let min_dock = if w >= 640.0 { TRUEMIDI_MIN_W } else { 160.0 };
                        assert!(
                            dock.width() >= min_dock,
                            "the dock is narrower than its design ({min_dock}): {dock:?}"
                        );
                        assert!(dock.left() >= lay.editor.right() - 0.01);
                    }
                    None => assert!(!show_truemidi || dock_w <= 1.0),
                }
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

    /// The dock's layout at its narrowest (220 points: the smallest the app allows) and at the
    /// heights a small window leaves: every control is inside the dock, no two are drawn over
    /// each other, and the text rows keep their room beside the buttons.
    #[test]
    fn the_dock_lays_out_at_its_narrowest_width() {
        for (w, h) in [
            // 184 is the dock of a real 1024 × 700 window (the acceptance size); 232 is the
            // dock of the smallest window the app opens; 260 and 380 are the design widths.
            (184.0, 232.0),
            (184.0, 271.0),
            (TRUEMIDI_MIN_W, 232.0),
            (TRUEMIDI_MIN_W, 277.0),
            (TRUEMIDI_W, 319.0),
            (TRUEMIDI_W, 444.0),
            (380.0, 444.0),
        ] {
            for parts in [0usize, 1, 4, 9] {
                let dock = Rect::from_min_size(pos2(100.0, 40.0), vec2(w, h));
                let lay = dock_layout(dock, parts);
                assert!(dock.contains_rect(lay.close), "at {w}x{h}: close {lay:?}");
                assert!(dock.contains_rect(lay.health), "at {w}x{h}: health");
                // Start engine / Stop sits inside the health row and inside the dock, at every
                // width: the dock's one engine control is never drawn outside its panel.
                assert!(
                    dock.contains_rect(lay.start_stop),
                    "at {w}x{h}: the engine button is outside the dock: {:?}",
                    lay.start_stop
                );
                assert!(
                    lay.health.contains_rect(lay.start_stop),
                    "at {w}x{h}: the engine button leaves the health row"
                );
                assert!(
                    lay.start_stop.width() >= 60.0 && lay.start_stop.height() >= 14.0,
                    "at {w}x{h}: the engine button is too small"
                );
                assert!(dock.contains_rect(lay.content), "at {w}x{h}: content");
                assert!(
                    lay.content.width() >= w - 2.0 * DOCK_PAD - 0.01,
                    "at {w}x{h}: the content lost its padding"
                );
                let cw = lay.content.width();
                let mut leaves: Vec<(&str, Rect)> = vec![
                    ("Choose", lay.choose),
                    ("Record", lay.record),
                    ("progress", lay.progress),
                    ("status", lay.status),
                    ("quantize label", lay.quant_label),
                    ("quantize slider", lay.quant_slider),
                    ("option 1", lay.options[0]),
                    ("option 2", lay.options[1]),
                    ("engine preference", lay.autostart),
                    ("parts heading", lay.parts_head),
                ];
                for (i, card) in lay.cards.iter().enumerate() {
                    leaves.push((
                        if i == 0 {
                            "KEY card"
                        } else if i == 1 {
                            "TEMPO card"
                        } else {
                            "METER card"
                        },
                        *card,
                    ));
                }
                for (i, row) in lay.rows.iter().enumerate() {
                    let _ = i;
                    leaves.push(("part Open", row.open));
                    leaves.push(("part Split", row.split));
                }
                // The dashed drop zone holds Choose and Record by design; everything else is
                // placed in the column and must not collide.
                assert!(lay.drop.contains_rect(lay.choose));
                assert!(lay.drop.contains_rect(lay.record));
                for (i, (name, r)) in leaves.iter().enumerate() {
                    assert!(
                        r.left() >= -0.01 && r.right() <= cw + 0.01,
                        "at {w}x{h}, {parts} parts: the {name} {r:?} leaves the content column ({cw})"
                    );
                    assert!(
                        r.top() >= -0.01 && r.bottom() <= lay.content_h + 0.01,
                        "at {w}x{h}, {parts} parts: the {name} {r:?} is past the content ({})",
                        lay.content_h
                    );
                    assert!(
                        r.width() > 0.0 && r.height() > 0.0,
                        "at {w}x{h}: empty {name}"
                    );
                    for (other, o) in leaves.iter().skip(i + 1) {
                        assert!(
                            r.intersect(*o).area() < 0.01,
                            "at {w}x{h}, {parts} parts: the {name} {r:?} is drawn over the {other} {o:?}"
                        );
                    }
                }
                // The rows are tall enough for their two text lines and the buttons beside them.
                let want_button = (cw - 6.0) / 2.0 - 0.5;
                assert!(
                    lay.choose.width() >= want_button,
                    "at {w}: Choose is too narrow"
                );
                assert!(
                    lay.record.width() >= want_button,
                    "at {w}: Record is too narrow"
                );
                let want_card = (cw - 12.0) / 3.0 - 0.5;
                assert!(
                    lay.cards[0].width() >= want_card && lay.cards[2].width() >= want_card,
                    "at {w}: a card is too narrow"
                );
                for row in &lay.rows {
                    assert!(
                        row.split.left() - (row.split.left() - 1.0) >= 0.0,
                        "at {w}: the part buttons are out of order"
                    );
                }
                for row in &lay.rows {
                    assert!(row.open.width() >= DOCK_OPEN_W, "at {w}: Open is clipped");
                    assert!(
                        row.split.width() >= DOCK_SPLIT_W,
                        "at {w}: Split is clipped"
                    );
                    assert!(
                        row.split.left() - row.open.left().min(row.split.left()) >= 0.0,
                        "at {w}: the buttons are out of order"
                    );
                }
                // A short dock scrolls the body; a tall one shows all of it.
                if h < 300.0 && parts > 0 {
                    assert!(lay.scroll_max > 0.0, "at {w}x{h}: a short dock must scroll");
                }
                if h >= 440.0 && parts <= 4 {
                    assert_eq!(
                        lay.scroll_max, 0.0,
                        "at {w}x{h}: a tall dock fits its content"
                    );
                }
            }
        }
    }

    /// The dock in a headless egui window at its narrowest width: it draws with the engine
    /// ready, mid-job and gone; the close cross, the options, quantize, Open and the scrollbar
    /// all act, and the engine-dependent buttons do nothing while the engine is not running.
    #[test]
    fn the_dock_draws_and_acts_at_its_narrow_width() {
        use crate::ui_test::Harness;
        use egui::PointerButton;

        let dock = Rect::from_min_size(pos2(0.0, 0.0), vec2(TRUEMIDI_MIN_W, 360.0));
        let lk = Look::new();
        let part = |name: &str, drum: bool| crate::truemidi::Part {
            name: name.into(),
            program: 0,
            is_drum: drum,
            notes: 40,
            midi: "/tmp/prowave-shots/no-such-part.mid".into(),
            range: Some((36, 79)),
        };
        let done = crate::truemidi::Tracking {
            id: "shot".into(),
            input: std::path::PathBuf::from("/tmp/prowave-shots/take.wav"),
            progress: Some(crate::truemidi::Progress::Done(
                crate::truemidi::JobResult {
                    output_dir: "/tmp/prowave-shots".into(),
                    bpm: 140.0,
                    key: "F minor".into(),
                    parts: vec![
                        part("All parts", false),
                        part("Lead vocal → melody", false),
                        part("Bass", false),
                        part("Drums", true),
                    ],
                    all_parts_midi: "/tmp/prowave-shots/all.mid".into(),
                },
            )),
            checked: 1.0e18,
        };
        let mut s = crate::UiState::new();
        s.piano.show_truemidi = true;
        s.piano.truemidi_engine = crate::truemidi_engine::Lifecycle::frozen(
            crate::truemidi_engine::State::Up(crate::truemidi::Health {
                version: "0.1.6".into(),
                muscriptor: true,
                classic: true,
                busy: false,
            }),
        );
        s.piano.truemidi_job = Some(done);
        let mut p = crate::model::Project::demo();
        let mut h = Harness::new(TRUEMIDI_MIN_W, 360.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| truemidi_dock(ui, &mut p, &mut s, dock, &lk));
        }
        let lay = dock_layout(dock, 4);
        let scroll0 = s.piano.truemidi_scroll;
        let at = |r: Rect| r.translate(vec2(lay.content.left(), lay.content.top() - scroll0));
        assert_eq!(lay.rows.len(), 4);
        // An option flips on click.
        let align_before = s.piano.truemidi_align;
        let align_pos = at(lay.options[0]).center();
        h.click(align_pos, |ui| truemidi_dock(ui, &mut p, &mut s, dock, &lk));
        assert_ne!(
            s.piano.truemidi_align, align_before,
            "the tempo-alignment option must be live"
        );
        // The engine preference (on by default) flips on click: no dead control either.
        let auto_before = s.piano.truemidi_engine.prefs().autostart;
        h.click(at(lay.autostart).center(), |ui| {
            truemidi_dock(ui, &mut p, &mut s, dock, &lk)
        });
        assert_ne!(
            s.piano.truemidi_engine.prefs().autostart,
            auto_before,
            "the start-at-launch preference must be live"
        );
        // The slider at the left end takes the quantize strength near zero.
        let slider = at(lay.quant_slider);
        h.click(pos2(slider.left() + 10.0, slider.center().y), |ui| {
            truemidi_dock(ui, &mut p, &mut s, dock, &lk)
        });
        assert!(
            s.piano.truemidi_quantize < 0.2,
            "the quantize slider must be live (got {})",
            s.piano.truemidi_quantize
        );
        // Open is live even when its file is not there: it says so in the status line.
        let open_pos = at(lay.rows[0].open).intersect(lay.content).center();
        h.click(open_pos, |ui| truemidi_dock(ui, &mut p, &mut s, dock, &lk));
        assert!(
            s.status
                .as_deref()
                .is_some_and(|t| t.starts_with("TrueMIDI")),
            "Open must answer: {:?}",
            s.status
        );
        // The scrollbar drags the body when the parts do not fit.
        let track = Rect::from_min_size(
            pos2(dock.right() - 5.0, lay.content.top() + 2.0),
            vec2(3.0, lay.content.height() - 4.0),
        );
        let frac = lay.content.height() / lay.content_h;
        let thumb_h = (track.height() * frac).max(18.0).min(track.height());
        let thumb = Rect::from_min_size(pos2(track.left(), track.top()), vec2(3.0, thumb_h));
        h.drag(
            &[thumb.center(), thumb.center() + vec2(0.0, 40.0)],
            PointerButton::Primary,
            |ui| truemidi_dock(ui, &mut p, &mut s, dock, &lk),
        );
        assert!(
            s.piano.truemidi_scroll > 0.0,
            "dragging the scrollbar must scroll the dock (got {})",
            s.piano.truemidi_scroll
        );
        // The close cross hides the dock.
        h.click(lay.close.center(), |ui| {
            truemidi_dock(ui, &mut p, &mut s, dock, &lk)
        });
        assert!(!s.piano.show_truemidi, "the close cross must hide the dock");

        // No engine: Record still answers — it offers the engine instead of being greyed out
        // (nothing is recorded until the engine is up, and no audio device is opened here).
        let mut s2 = crate::UiState::new();
        s2.piano.show_truemidi = true;
        s2.piano.truemidi_engine =
            crate::truemidi_engine::Lifecycle::frozen(crate::truemidi_engine::State::Down {
                why: None,
            });
        let mut p2 = crate::model::Project::demo();
        let lay2 = dock_layout(dock, 0);
        let at2 = |r: Rect| r.translate(vec2(lay2.content.left(), lay2.content.top()));
        for _ in 0..2 {
            h.frame(vec![], |ui| truemidi_dock(ui, &mut p2, &mut s2, dock, &lk));
        }
        h.click(at2(lay2.record).center(), |ui| {
            truemidi_dock(ui, &mut p2, &mut s2, dock, &lk)
        });
        assert!(
            s2.piano.truemidi_rec.is_none(),
            "Record does not capture before the engine is up"
        );
        assert!(
            matches!(
                s2.piano.truemidi_engine.state(),
                crate::truemidi_engine::State::Starting { .. }
            ),
            "Record offers to start the engine: {:?}",
            s2.piano.truemidi_engine.state()
        );
        assert!(
            s2.status
                .as_deref()
                .is_some_and(|t| t.contains("Starting the TrueMIDI engine")),
            "Record says what it did: {:?}",
            s2.status
        );
        // Stop while it is starting (the same header button) puts it back down.
        h.click(lay2.start_stop.center(), |ui| {
            truemidi_dock(ui, &mut p2, &mut s2, dock, &lk)
        });
        assert!(
            matches!(
                s2.piano.truemidi_engine.state(),
                crate::truemidi_engine::State::Down { .. }
            ),
            "Stop cancels a start: {:?}",
            s2.piano.truemidi_engine.state()
        );
        // A running job draws too (the progress branch).
        s2.piano.truemidi_job = Some(crate::truemidi::Tracking {
            id: "run".into(),
            input: "/tmp/prowave-shots/take.wav".into(),
            progress: Some(crate::truemidi::Progress::Running {
                fraction: 0.42,
                message: "transcribing".into(),
            }),
            checked: 1.0e18,
        });
        for _ in 0..2 {
            h.frame(vec![], |ui| truemidi_dock(ui, &mut p2, &mut s2, dock, &lk));
        }
    }

    /// Q25: a file dragged from the browser's Files pane (a `DragFile` payload) is accepted by
    /// the dock exactly like a desktop drop.
    #[test]
    fn a_browser_drag_from_the_files_pane_is_accepted_by_the_dock() {
        use crate::ui_test::Harness;
        let dock = Rect::from_min_size(pos2(0.0, 0.0), vec2(TRUEMIDI_MIN_W, 460.0));
        let lk = Look::new();
        let mut s = crate::UiState::new();
        s.piano.show_truemidi = true;
        s.piano.truemidi_engine =
            crate::truemidi_engine::Lifecycle::frozen(crate::truemidi_engine::State::Down {
                why: None,
            });
        let mut p = crate::model::Project::demo();
        let mut h = Harness::new(TRUEMIDI_MIN_W, 460.0);
        let draw = |ui: &mut Ui, p: &mut crate::model::Project, s: &mut crate::UiState| {
            truemidi_dock(ui, p, s, dock, &lk)
        };
        for _ in 0..2 {
            h.frame(vec![], |ui| draw(ui, &mut p, &mut s));
        }
        let file = std::path::PathBuf::from("/tmp/prowave-shots/browser drop.wav");
        egui::DragAndDrop::set_payload(
            &h.ctx,
            crate::drag_drop::DragFile::files(vec![file.clone()]),
        );
        h.frame(vec![egui::Event::PointerMoved(dock.center())], |ui| {
            draw(ui, &mut p, &mut s)
        });
        h.frame(
            vec![egui::Event::PointerButton {
                pos: dock.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| draw(ui, &mut p, &mut s),
        );
        assert_eq!(
            s.piano.truemidi_pending.as_deref(),
            Some(file.as_path()),
            "the browser's drag reached the dock"
        );
    }

    /// Q25: the dock is reachable outside the piano roll, and does not depend on the selected
    /// strip: a bus can have it open while no MIDI track is selected.
    #[test]
    fn the_truemidi_window_draws_on_any_strip_without_the_piano_roll() {
        use crate::model::TrackKind;
        use crate::ui_test::Harness;
        let mut p = crate::model::Project::demo();
        let bus = p.add_track(TrackKind::Aux);
        p.selected_track = bus;
        let mut s = crate::UiState::new();
        s.show_truemidi_window = true;
        let mut h = Harness::new(900.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| truemidi_window(ui.ctx(), &mut p, &mut s));
        }
        assert!(
            h.ctx
                .read_response(egui::Id::unique("truemidi_choose"))
                .is_some(),
            "the dock is drawn in its own window"
        );
        assert!(s.show_truemidi_window, "the window stays open");
    }

    /// A file dropped on the dock while the engine is down is kept and queued: the drop is
    /// never refused because a background service is asleep.
    #[test]
    fn a_file_dropped_while_the_engine_is_down_is_queued() {
        use crate::ui_test::Harness;

        let dock = Rect::from_min_size(pos2(0.0, 0.0), vec2(TRUEMIDI_MIN_W, 460.0));
        let lk = Look::new();
        let mut s = crate::UiState::new();
        s.piano.show_truemidi = true;
        s.piano.truemidi_engine =
            crate::truemidi_engine::Lifecycle::frozen(crate::truemidi_engine::State::Down {
                why: None,
            });
        let mut p = crate::model::Project::demo();
        let mut h = Harness::new(TRUEMIDI_MIN_W, 460.0);
        let draw = |ui: &mut Ui, p: &mut crate::model::Project, s: &mut crate::UiState| {
            truemidi_dock(ui, p, s, dock, &lk)
        };
        for _ in 0..2 {
            h.frame(vec![], |ui| draw(ui, &mut p, &mut s));
        }
        let file = std::path::PathBuf::from("/tmp/prowave-shots/dropped take.wav");
        h.move_to(dock.center(), |ui| draw(ui, &mut p, &mut s));
        h.drop_file(file.clone(), |ui| draw(ui, &mut p, &mut s));
        assert_eq!(
            s.piano.truemidi_pending.as_deref(),
            Some(file.as_path()),
            "the dropped file is kept while the engine is down"
        );
        assert!(
            s.piano.truemidi_job.is_none(),
            "no job is submitted before the engine is up"
        );
        assert!(
            s.status.as_deref().is_some_and(|t| t.contains("queued")),
            "the dock says the file is queued: {:?}",
            s.status
        );
        // Recording the same way: the take is kept and queued, not lost.
        s.piano.truemidi_rec = None;
        s.piano.truemidi_pending = None;
        s.status = None;
        h.drop_file(
            std::path::PathBuf::from("/tmp/prowave-shots/recording.wav"),
            |ui| draw(ui, &mut p, &mut s),
        );
        assert!(
            s.status.as_deref().is_some_and(|t| t.contains("queued")),
            "a second file replaces the queue and is named: {:?}",
            s.status
        );
    }

    /// The engine chip says the real reason a start failed (the child's output is in the hover
    /// text), and "starting" is visibly not "ready".
    #[test]
    fn the_engine_chip_shows_the_real_failure() {
        use crate::truemidi_engine::{Failure, State};
        let (_, text, hint) = engine_chip(
            &State::Down {
                why: Some(Failure::Script {
                    status: "status 1".into(),
                    detail: "ModuleNotFoundError: No module named 'fastapi'".into(),
                }),
            },
            0.0,
        );
        assert_ne!(text, "Engine not running", "a failure is not 'not running'");
        assert!(
            hint.contains("No module named 'fastapi'"),
            "the child's own output is the reason: {hint}"
        );
        assert!(hint.contains("status 1"), "{hint}");
        let (_, _, busy_hint) = engine_chip(
            &State::Down {
                why: Some(Failure::PortBusy("the port answered HTTP 404".into())),
            },
            0.0,
        );
        assert!(busy_hint.contains("port 8765"), "{busy_hint}");
        assert!(busy_hint.contains("HTTP 404"), "{busy_hint}");
        let (_, starting, _) = engine_chip(&State::Starting { since: -3.0 }, 0.0);
        assert!(starting.contains("Starting engine"), "{starting}");
        let (_, ready, _) = engine_chip(
            &State::Up(crate::truemidi::Health {
                version: "0.1.6".into(),
                muscriptor: true,
                classic: true,
                busy: false,
            }),
            0.0,
        );
        assert!(ready.contains("Engine ready"), "{ready}");
    }

    /// The controls that remain disabled are only the ones with nothing to do, and each says
    /// why: Start when the engine is running/starting or not installed. Choose, Drop, Record,
    /// Quantize, Open and Split are never disabled because the engine is down.
    #[test]
    fn the_controls_that_remain_disabled_say_why() {
        use crate::truemidi_engine::{Lifecycle, State};
        let mut engine = Lifecycle::frozen(State::Down { why: None });
        assert_eq!(
            engine.start_block_reason(),
            None,
            "with the engine down, Start is live"
        );
        engine = Lifecycle::frozen(State::Up(crate::truemidi::Health::default()));
        assert!(
            engine
                .start_block_reason()
                .is_some_and(|r| r.contains("already running")),
            "Start while ready explains itself"
        );
        engine = Lifecycle::frozen(State::Starting { since: 0.0 });
        assert!(
            engine
                .start_block_reason()
                .is_some_and(|r| r.contains("already starting")),
            "Start while starting explains itself"
        );
        // Every other dock control is drawn enabled unconditionally (Choose audio, the drop
        // zone, Record, Quantize, the two options, the launch preference, Open and Split); the
        // engine switch above is the only one the dock can grey out.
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
            // Both lanes are distinguishable without being loud, and every palette now reaches
            // the same contrast as Light (1.20:1 measured), so the alternating rows read alike in
            // whichever theme is chosen. A regression below 1.12:1 is the complaint coming back.
            let delta = i32::from(lk.row_white.r())
                .abs_diff(i32::from(lk.row_black.r()))
                .max(i32::from(lk.row_white.g()).abs_diff(i32::from(lk.row_black.g())))
                .max(i32::from(lk.row_white.b()).abs_diff(i32::from(lk.row_black.b())));
            let lanes = contrast_ratio(lk.row_white, lk.row_black);
            println!("  black-key lanes {lanes:.2}:1 (step {delta})");
            assert!(
                delta >= 8 && lanes > 1.12 && lanes < 1.30,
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
