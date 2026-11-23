//! The Tracks area's tools (Logic Pro: the Left-click and Command-click Tool menus of the Tracks
//! area) and the Pointer's click zones (what Logic's Pointer does where it hovers a region).
//!
//! Logic Pro User Guide, followed here:
//! - Overview of tools — two Tool menus, the Left-click tool and the Command-click tool; holding
//!   Command uses the second: <https://support.apple.com/guide/logicpro/lgcp9b92f74c/mac>
//! - Common tools (Pointer, Pencil, Eraser, Text, Scissors, Glue, Solo, Mute, Zoom, Fade,
//!   Automation Select, Automation Curve, Marquee, Flex):
//!   <https://support.apple.com/guide/logicpro/lgcp8b7459e4/mac>
//! - Marquee selections (Delete removes the part inside; playback starts at its left edge):
//!   <https://support.apple.com/guide/logicpro/lgcpf7c0ae21/mac>
//! - Pointer click zones (Settings > General > Editing): "placing the pointer over the
//!   upper-left and upper-right edges of a region activates the Fade tool"; Marquee Tool Click
//!   Zones make the lower half of a region (but its lower-left and lower-right edges, which
//!   resize) a marquee: <https://support.apple.com/guide/logicpro/lgcp35dc6d37/mac>
//!
//! Region looping (Logic's upper-right Loop zone) does not exist in Pro Wave yet, so the
//! upper-right corner of an audio region is its fade out handle and of a MIDI region a trim.
use crate::model::{Project, TrackKind};
use crate::tracks_area::TracksView;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// Every Tracks area tool, in the order of Logic's Tool menu.
pub(crate) const TOOLS: [&str; 14] = [
    "Pointer Tool",
    "Pencil Tool",
    "Eraser Tool",
    "Text Tool",
    "Scissors Tool",
    "Glue Tool",
    "Solo Tool",
    "Mute Tool",
    "Zoom Tool",
    "Fade Tool",
    "Automation Select Tool",
    "Automation Curve Tool",
    "Marquee Tool",
    "Flex Tool",
];

/// A Tracks area tool (Logic Pro: the Tool menus).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrackTool {
    /// Selects, moves, trims and fades regions; its click zones show where it hovers.
    Pointer,
    /// Click an empty stretch of a MIDI lane: a one-bar empty MIDI region. Regions move and
    /// trim as with the Pointer.
    Pencil,
    /// Click a region to delete it (every selected region when it is one of them).
    Eraser,
    /// Click a region to rename it.
    Text,
    /// Click a region to cut it there (Option: into pieces of that length).
    Scissors,
    /// Click a region to join it with the selected regions.
    Glue,
    /// Hold a region to hear it alone from there; drag to scrub.
    Solo,
    /// Click a region to mute or unmute it.
    Mute,
    /// Drag a rectangle to zoom to it; click to go back.
    Zoom,
    /// Drag on an audio region: the left half sets its fade in, the right half its fade out.
    /// Option-click removes that fade.
    Fade,
    /// Drag over automation to select its points.
    AutomationSelect,
    /// Drag a stretch of automation to bend it.
    AutomationCurve,
    /// Drag a time range over tracks; Delete removes what is in it.
    Marquee,
    /// Drag on an audio region: a Flex marker there stretches the sound.
    Flex,
}

impl TrackTool {
    pub const ALL: [TrackTool; 14] = [
        TrackTool::Pointer,
        TrackTool::Pencil,
        TrackTool::Eraser,
        TrackTool::Text,
        TrackTool::Scissors,
        TrackTool::Glue,
        TrackTool::Solo,
        TrackTool::Mute,
        TrackTool::Zoom,
        TrackTool::Fade,
        TrackTool::AutomationSelect,
        TrackTool::AutomationCurve,
        TrackTool::Marquee,
        TrackTool::Flex,
    ];

    /// The English name (translate with `tr`).
    pub fn name(self) -> &'static str {
        TOOLS[self as usize]
    }

    /// The key that picks it while a Tool menu is open (Logic's letters).
    pub fn key(self) -> egui::Key {
        use egui::Key as K;
        match self {
            TrackTool::Pointer => K::T,
            TrackTool::Pencil => K::P,
            TrackTool::Eraser => K::E,
            TrackTool::Text => K::X,
            TrackTool::Scissors => K::I,
            TrackTool::Glue => K::G,
            TrackTool::Solo => K::S,
            TrackTool::Mute => K::M,
            TrackTool::Zoom => K::Z,
            TrackTool::Fade => K::A,
            TrackTool::AutomationSelect => K::U,
            TrackTool::AutomationCurve => K::W,
            TrackTool::Marquee => K::R,
            TrackTool::Flex => K::F,
        }
    }

    /// How it is written in the settings file.
    fn slug(self) -> &'static str {
        match self {
            TrackTool::Pointer => "pointer",
            TrackTool::Pencil => "pencil",
            TrackTool::Eraser => "eraser",
            TrackTool::Text => "text",
            TrackTool::Scissors => "scissors",
            TrackTool::Glue => "glue",
            TrackTool::Solo => "solo",
            TrackTool::Mute => "mute",
            TrackTool::Zoom => "zoom",
            TrackTool::Fade => "fade",
            TrackTool::AutomationSelect => "automation-select",
            TrackTool::AutomationCurve => "automation-curve",
            TrackTool::Marquee => "marquee",
            TrackTool::Flex => "flex",
        }
    }

    fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.slug() == s.trim())
    }

    /// The icon, as lines in a 16 × 16 box (y down), and the point of it that is the pointer's
    /// hot spot when it is drawn as the cursor.
    pub fn icon(self) -> (&'static [&'static [(f32, f32)]], (f32, f32)) {
        match self {
            TrackTool::Pointer => (
                &[&[
                    (4.0, 1.5),
                    (4.0, 13.5),
                    (6.8, 10.8),
                    (8.8, 15.0),
                    (10.6, 14.2),
                    (8.6, 10.0),
                    (12.4, 10.0),
                    (4.0, 1.5),
                ]],
                (4.0, 1.5),
            ),
            TrackTool::Pencil => (
                &[
                    &[
                        (2.5, 13.5),
                        (3.3, 10.4),
                        (11.0, 2.7),
                        (13.3, 5.0),
                        (5.6, 12.7),
                        (2.5, 13.5),
                    ],
                    &[(9.4, 4.3), (11.7, 6.6)],
                ],
                (2.5, 13.5),
            ),
            TrackTool::Eraser => (
                &[
                    &[
                        (2.5, 10.5),
                        (8.5, 4.5),
                        (13.5, 9.5),
                        (7.5, 15.5),
                        (2.5, 10.5),
                    ],
                    &[(5.5, 7.5), (10.5, 12.5)],
                ],
                (3.5, 11.5),
            ),
            TrackTool::Text => (
                &[
                    &[(3.5, 3.0), (12.5, 3.0)],
                    &[(8.0, 3.0), (8.0, 13.5)],
                    &[(6.0, 13.5), (10.0, 13.5)],
                ],
                (8.0, 8.0),
            ),
            TrackTool::Scissors => (
                &[
                    &[(6.0, 10.2), (10.5, 1.5)],
                    &[(10.0, 10.2), (5.5, 1.5)],
                    &[
                        (6.0, 10.2),
                        (6.6, 11.7),
                        (6.0, 13.2),
                        (4.5, 13.8),
                        (3.0, 13.2),
                        (2.4, 11.7),
                        (3.0, 10.2),
                        (4.5, 9.6),
                        (6.0, 10.2),
                    ],
                    &[
                        (10.0, 10.2),
                        (9.4, 11.7),
                        (10.0, 13.2),
                        (11.5, 13.8),
                        (13.0, 13.2),
                        (13.6, 11.7),
                        (13.0, 10.2),
                        (11.5, 9.6),
                        (10.0, 10.2),
                    ],
                ],
                (8.0, 2.0),
            ),
            TrackTool::Glue => (
                &[
                    &[
                        (4.5, 14.5),
                        (4.5, 7.5),
                        (6.0, 5.5),
                        (10.0, 5.5),
                        (11.5, 7.5),
                        (11.5, 14.5),
                        (4.5, 14.5),
                    ],
                    &[(7.0, 5.5), (7.4, 1.5), (8.6, 1.5), (9.0, 5.5)],
                    &[(4.5, 9.5), (11.5, 9.5)],
                ],
                (8.0, 1.5),
            ),
            TrackTool::Solo => (
                &[
                    &[
                        (3.0, 10.0),
                        (3.0, 7.0),
                        (4.6, 4.0),
                        (8.0, 2.6),
                        (11.4, 4.0),
                        (13.0, 7.0),
                        (13.0, 10.0),
                    ],
                    &[
                        (2.0, 10.0),
                        (5.0, 10.0),
                        (5.0, 14.5),
                        (2.0, 14.5),
                        (2.0, 10.0),
                    ],
                    &[
                        (11.0, 10.0),
                        (14.0, 10.0),
                        (14.0, 14.5),
                        (11.0, 14.5),
                        (11.0, 10.0),
                    ],
                ],
                (8.0, 8.0),
            ),
            TrackTool::Mute => (
                &[
                    &[
                        (1.5, 6.0),
                        (4.5, 6.0),
                        (8.5, 2.5),
                        (8.5, 13.5),
                        (4.5, 10.0),
                        (1.5, 10.0),
                        (1.5, 6.0),
                    ],
                    &[(10.5, 5.5), (14.5, 10.5)],
                    &[(14.5, 5.5), (10.5, 10.5)],
                ],
                (8.0, 8.0),
            ),
            TrackTool::Zoom => (
                &[
                    &[
                        (11.0, 6.5),
                        (9.7, 9.7),
                        (6.5, 11.0),
                        (3.3, 9.7),
                        (2.0, 6.5),
                        (3.3, 3.3),
                        (6.5, 2.0),
                        (9.7, 3.3),
                        (11.0, 6.5),
                    ],
                    &[(9.8, 9.8), (14.5, 14.5)],
                    &[(4.5, 6.5), (8.5, 6.5)],
                    &[(6.5, 4.5), (6.5, 8.5)],
                ],
                (6.5, 6.5),
            ),
            TrackTool::Fade => (
                &[
                    &[(2.0, 13.5), (14.0, 13.5)],
                    &[(2.0, 13.5), (2.0, 2.5), (14.0, 13.5)],
                ],
                (8.0, 8.0),
            ),
            TrackTool::AutomationSelect => (
                &[
                    &[
                        (2.5, 1.5),
                        (2.5, 10.5),
                        (4.6, 8.6),
                        (6.0, 11.6),
                        (7.4, 11.0),
                        (6.0, 8.0),
                        (8.8, 8.0),
                        (2.5, 1.5),
                    ],
                    &[(8.0, 14.5), (11.0, 11.5), (14.5, 13.5)],
                ],
                (2.5, 1.5),
            ),
            TrackTool::AutomationCurve => (
                &[
                    &[
                        (2.0, 13.5),
                        (5.0, 13.0),
                        (7.6, 11.4),
                        (9.6, 8.6),
                        (11.4, 5.0),
                        (14.0, 2.5),
                    ],
                    &[
                        (1.0, 12.5),
                        (3.0, 12.5),
                        (3.0, 14.5),
                        (1.0, 14.5),
                        (1.0, 12.5),
                    ],
                    &[
                        (13.0, 1.5),
                        (15.0, 1.5),
                        (15.0, 3.5),
                        (13.0, 3.5),
                        (13.0, 1.5),
                    ],
                ],
                (8.0, 8.0),
            ),
            TrackTool::Marquee => (
                &[&[(8.0, 1.0), (8.0, 15.0)], &[(1.0, 8.0), (15.0, 8.0)]],
                (8.0, 8.0),
            ),
            TrackTool::Flex => (
                &[
                    &[
                        (2.0, 3.0),
                        (14.0, 13.0),
                        (14.0, 3.0),
                        (2.0, 13.0),
                        (2.0, 3.0),
                    ],
                    &[(8.0, 1.0), (8.0, 15.0)],
                ],
                (8.0, 8.0),
            ),
        }
    }

    /// The system pointer it shows, or `None` when its icon is drawn as the pointer instead.
    pub fn os_cursor(self) -> Option<egui::CursorIcon> {
        match self {
            TrackTool::Pointer => Some(egui::CursorIcon::Default),
            TrackTool::Marquee => Some(egui::CursorIcon::Crosshair),
            TrackTool::Text => Some(egui::CursorIcon::Text),
            _ => None,
        }
    }

    /// Whether it edits automation (it needs the automation lanes shown).
    pub fn automation(self) -> bool {
        matches!(
            self,
            TrackTool::AutomationSelect | TrackTool::AutomationCurve
        )
    }

    /// The automation lane mode it gives.
    pub fn lane_mode(self) -> crate::automation::LaneMode {
        match self {
            TrackTool::AutomationSelect => crate::automation::LaneMode::Select,
            TrackTool::AutomationCurve => crate::automation::LaneMode::Curve,
            _ => crate::automation::LaneMode::Normal,
        }
    }
}

/// Draws a polyline icon (16 × 16 box) with its box's top-left corner at `at`, `scale` points
/// per unit.
pub fn draw_lines(g: &Painter, lines: &[&[(f32, f32)]], at: Pos2, scale: f32, stroke: Stroke) {
    for line in lines {
        let pts: Vec<Pos2> = line.iter().map(|&(x, y)| at + vec2(x, y) * scale).collect();
        g.add(Shape::line(pts, stroke));
    }
}

/// A tool's icon centred on `center` (as in the Tool menus and the toolbar).
pub fn draw_icon(g: &Painter, tool: TrackTool, center: Pos2, size: f32, color: Color32) {
    let scale = size / 16.0;
    draw_lines(
        g,
        tool.icon().0,
        center - vec2(8.0, 8.0) * scale,
        scale,
        Stroke::new(1.3, color),
    );
}

/// Draws `lines` as the mouse pointer: hot spot `hot` (in the 16 × 16 box) at `pointer`,
/// white with a dark rim so it shows on any region colour.
pub fn draw_cursor(g: &Painter, lines: &[&[(f32, f32)]], hot: (f32, f32), pointer: Pos2) {
    let scale = 1.15;
    let at = pointer - vec2(hot.0, hot.1) * scale;
    draw_lines(
        g,
        lines,
        at,
        scale,
        Stroke::new(3.4, Color32::from_black_alpha(200)),
    );
    draw_lines(g, lines, at, scale, Stroke::new(1.4, Color32::WHITE));
}

/// The Pointer's trim cursor: a bracket with an arrow out of the region.
pub const TRIM_START_CURSOR: &[&[(f32, f32)]] = &[
    &[(10.0, 2.0), (8.0, 2.0), (8.0, 14.0), (10.0, 14.0)],
    &[(6.0, 8.0), (1.0, 8.0)],
    &[(3.0, 6.0), (1.0, 8.0), (3.0, 10.0)],
];
pub const TRIM_END_CURSOR: &[&[(f32, f32)]] = &[
    &[(6.0, 2.0), (8.0, 2.0), (8.0, 14.0), (6.0, 14.0)],
    &[(10.0, 8.0), (15.0, 8.0)],
    &[(13.0, 6.0), (15.0, 8.0), (13.0, 10.0)],
];
/// The Pointer's fade cursors: the fade's triangle, rising for a fade in and falling for a
/// fade out.
pub const FADE_IN_CURSOR: &[&[(f32, f32)]] =
    &[&[(2.0, 13.0), (13.0, 2.0), (2.0, 2.0), (2.0, 13.0)]];
pub const FADE_OUT_CURSOR: &[&[(f32, f32)]] =
    &[&[(13.0, 13.0), (2.0, 2.0), (13.0, 2.0), (13.0, 13.0)]];
/// The Pointer over the body: a hand (the Smart Tool moves the region from there).
pub const MOVE_CURSOR: &[&[(f32, f32)]] = &[&[
    (4.5, 15.0),
    (3.0, 11.5),
    (3.0, 8.0),
    (4.3, 8.0),
    (4.3, 3.5),
    (5.6, 3.5),
    (5.6, 8.0),
    (6.6, 8.0),
    (6.6, 3.0),
    (7.9, 3.0),
    (7.9, 8.0),
    (8.9, 8.0),
    (8.9, 4.0),
    (10.2, 4.0),
    (10.2, 8.0),
    (11.4, 8.0),
    (11.4, 6.0),
    (12.7, 6.0),
    (12.7, 10.5),
    (11.5, 14.0),
    (9.0, 15.5),
    (4.5, 15.0),
]];
/// The Pointer in the gain band: up/down arrows, the drag that raises or lowers the region.
pub const GAIN_CURSOR: &[&[(f32, f32)]] = &[
    &[(8.0, 2.0), (8.0, 14.0)],
    &[(5.5, 4.5), (8.0, 2.0), (10.5, 4.5)],
    &[(5.5, 11.5), (8.0, 14.0), (10.5, 11.5)],
];

// ------------------------------------------------------------------ the two menus, persisted

/// The tools of the two Tool menus. Logic starts with the Pointer for a left click and the
/// Marquee for a Command-click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ToolPrefs {
    pub left: TrackTool,
    pub command: TrackTool,
}

impl Default for ToolPrefs {
    fn default() -> Self {
        Self {
            left: TrackTool::Pointer,
            command: TrackTool::Marquee,
        }
    }
}

impl ToolPrefs {
    /// Reads `left=<tool>` and `command=<tool>` lines; anything else is ignored.
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            if let Some(t) = line.strip_prefix("left=").and_then(TrackTool::from_slug) {
                prefs.left = t;
            } else if let Some(t) = line.strip_prefix("command=").and_then(TrackTool::from_slug) {
                prefs.command = t;
            }
        }
        prefs
    }

    pub fn to_text(self) -> String {
        format!(
            "left={}\ncommand={}\n",
            self.left.slug(),
            self.command.slug()
        )
    }

    fn file() -> Option<std::path::PathBuf> {
        Some(crate::recent_files::config_dir()?.join("tools.txt"))
    }

    /// The tools chosen last time (`<config>/prowave/tools.txt`), or Logic's defaults.
    pub fn load() -> Self {
        Self::file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Self::default, |t| Self::parse(&t))
    }

    /// Best effort: a tool choice that cannot be saved is not worth interrupting the user for.
    pub fn save(self) {
        let Some(file) = Self::file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.to_text()));
        if let Err(e) = result {
            tracing::warn!("could not save the tool choice: {e}");
        }
    }
}

// ------------------------------------------------------------------ the Pointer's click zones

/// What a drag with the Pointer does where it starts on a region (the Smart Tool's seven
/// zones: trim start, trim end, fade in, fade out, gain, slice, move — plus the handle that
/// bends a fade's curve and Logic's marquee click zone).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SmartZone {
    /// The upper-left corner of an audio region: its fade in.
    FadeIn,
    /// The upper-right corner of an audio region: its fade out.
    FadeOut,
    /// The handle on a fade's line: its curve.
    FadeCurveIn,
    FadeCurveOut,
    /// The left edge band, full height except the corners: the region's start. An audio
    /// region's start trim hides the beginning of its content instead of moving it (Logic):
    /// the region starts later while the audio stays where it is on the timeline.
    TrimStart,
    /// The right edge band: the region's end.
    TrimEnd,
    /// The top band between the fade corners: the region's gain.
    Gain,
    /// The bottom band: hover shows a snapped slice line, a click cuts the region there.
    Slice,
    /// The band under the middle, when the Command-click tool is the Marquee.
    Marquee,
    /// Elsewhere: the region moves.
    Move,
}

impl SmartZone {
    /// The system pointer for the zone, or `None` when one is drawn.
    pub fn os_cursor(self) -> Option<egui::CursorIcon> {
        match self {
            SmartZone::Move => Some(egui::CursorIcon::Grab),
            SmartZone::Marquee => Some(egui::CursorIcon::Crosshair),
            SmartZone::FadeCurveIn | SmartZone::FadeCurveOut => {
                Some(egui::CursorIcon::ResizeHorizontal)
            }
            SmartZone::Gain => Some(egui::CursorIcon::ResizeVertical),
            _ => None,
        }
    }

    /// The pointer drawn for the zone (when it has no system pointer).
    pub fn drawn_cursor(self) -> (&'static [&'static [(f32, f32)]], (f32, f32)) {
        match self {
            SmartZone::TrimStart => (TRIM_START_CURSOR, (8.0, 8.0)),
            SmartZone::TrimEnd => (TRIM_END_CURSOR, (8.0, 8.0)),
            SmartZone::FadeIn => (FADE_IN_CURSOR, (8.0, 8.0)),
            SmartZone::FadeOut => (FADE_OUT_CURSOR, (8.0, 8.0)),
            SmartZone::Slice => {
                let (lines, hot) = TrackTool::Scissors.icon();
                (lines, hot)
            }
            SmartZone::Gain => (GAIN_CURSOR, (8.0, 8.0)),
            SmartZone::Move | SmartZone::Marquee => (MOVE_CURSOR, (8.0, 8.0)),
            _ => {
                let (lines, _) = TrackTool::Fade.icon();
                (lines, (8.0, 8.0))
            }
        }
    }
}

/// The smallest a click zone gets, in points, however small the region is drawn.
pub const MIN_ZONE: f32 = 8.0;

/// The sizes (in points) of the Pointer's click zones of a region drawn at `r`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoneSizes {
    /// The trim start/end bands: 16 px, 25 % of the height, capped at 24 px.
    pub edge: f32,
    /// The gain band: the top 30 % of the height, between the corner handles.
    pub gain: f32,
    /// The slice band: the bottom 25 % of the height.
    pub slice: f32,
    /// The fade corners: 16 px wide...
    pub corner_w: f32,
    /// ...and 12 px tall, or 30 % of the height.
    pub corner: f32,
}

impl ZoneSizes {
    /// The top of the gain band, in the region's own coordinates.
    pub fn gain_bottom(&self, region: Rect) -> f32 {
        (region.top() + self.gain).min(region.bottom())
    }

    /// The top of the slice band.
    pub fn slice_top(&self, region: Rect) -> f32 {
        (region.bottom() - self.slice).max(region.top())
    }
}

/// The Smart Tool's zone sizes for a region drawn at `r` (Studio One's forgiving targets:
/// nothing under 8 points, the edges grow with the track height, the top band is the gain
/// zone and the bottom band the slice zone).
pub fn zone_sizes(r: Rect) -> ZoneSizes {
    let h = r.height().max(1.0);
    let w = r.width().max(1.0);
    let narrow = (w / 3.0).max(MIN_ZONE / 2.0);
    ZoneSizes {
        edge: (h * 0.25).clamp(16.0, 24.0).min(narrow),
        gain: (h * 0.30).max(MIN_ZONE).min(h / 2.0),
        slice: (h * 0.25).max(MIN_ZONE).min(h / 2.0),
        corner_w: 16.0f32.min(narrow),
        corner: (h * 0.30).max(12.0).min(h),
    }
}

/// What a drag at `pointer` does on a region drawn at `region` (its whole extent, not just the
/// part on screen). `fades`: an audio region (MIDI and pattern regions have none, so their
/// upper corners trim). `marquee`: the Command-click tool is the Marquee, so the band under
/// the middle is a marquee zone.
///
/// The priority is the approved Smart Tool's: corners (fades) beat the edges, the edges beat
/// the gain band, gain beats slice, and the body moves.
pub fn smart_zone(region: Rect, pointer: Pos2, fades: bool, marquee: bool) -> SmartZone {
    let z = zone_sizes(region);
    // 1. the corners of an audio region (a MIDI one trims there instead).
    if fades && pointer.y <= region.top() + z.corner {
        if pointer.x <= region.left() + z.corner_w {
            return SmartZone::FadeIn;
        }
        if pointer.x >= region.right() - z.corner_w {
            return SmartZone::FadeOut;
        }
    }
    // 2. the edges: full height, over the gain and slice bands.
    if pointer.x <= region.left() + z.edge {
        return SmartZone::TrimStart;
    }
    if pointer.x >= region.right() - z.edge {
        return SmartZone::TrimEnd;
    }
    // 3. the gain band along the top, between the two corners (between the edges on a MIDI
    // region, whose corners are not fade handles).
    let (left, right) = if fades {
        (region.left() + z.corner_w, region.right() - z.corner_w)
    } else {
        (region.left() + z.edge, region.right() - z.edge)
    };
    if pointer.x > left && pointer.x < right && pointer.y <= z.gain_bottom(region) {
        return SmartZone::Gain;
    }
    // 4. the slice band along the bottom.
    if pointer.y >= z.slice_top(region) {
        return SmartZone::Slice;
    }
    if marquee && pointer.y > region.center().y {
        return SmartZone::Marquee;
    }
    SmartZone::Move
}

/// Draws the slice line the Pointer's slice band shows before a cut: a dashed line through the
/// region, snapped to the project's Snap (or free with Option held).
pub fn draw_slice_line(g: &Painter, full: Rect, x: f32) {
    let stroke = Stroke::new(1.0, Color32::from_white_alpha(235));
    let dark = Stroke::new(2.6, Color32::from_black_alpha(130));
    let x = x.clamp(full.left(), full.right());
    let y0 = full.top() + 2.0;
    let y1 = full.bottom() - 2.0;
    let mut y = y0;
    while y < y1 {
        let end = (y + 5.0).min(y1);
        g.line_segment([pos2(x, y), pos2(x, end)], dark);
        g.line_segment([pos2(x, y), pos2(x, end)], stroke);
        y += 9.0;
    }
    for (at, dir) in [(y0, 1.0f32), (y1, -1.0f32)] {
        g.add(Shape::convex_polygon(
            vec![
                pos2(x - 3.5, at),
                pos2(x + 3.5, at),
                pos2(x, at + 5.0 * dir),
            ],
            Color32::WHITE,
            Stroke::new(1.0, Color32::from_black_alpha(140)),
        ));
    }
}

/// How near (in points) the pointer must be to a fade's curve handle to take it.
pub const CURVE_GRAB: f32 = 7.0;

/// Where along a fade (0 silent .. 1 full level) its curve handle sits: the curves differ most
/// there.
const CURVE_AT: f32 = 0.3;

/// The level a fade curve reaches `t` of the way through it (as the region draws it).
pub fn fade_level(curve: prowave_engine::FadeCurve, t: f32) -> f32 {
    match curve {
        prowave_engine::FadeCurve::Linear => t,
        prowave_engine::FadeCurve::EqualPower => (t * std::f32::consts::FRAC_PI_2).sin(),
        prowave_engine::FadeCurve::SCurve => t * t * (3.0 - 2.0 * t),
    }
}

/// Where the curve handles of a region's fades are: `inner` is its waveform area, `full` the
/// whole region, `fin`/`fout` the fades in points. `None` for a fade that is not there.
pub fn curve_handles(
    full: Rect,
    inner: Rect,
    fin: f32,
    fout: f32,
    curve: prowave_engine::FadeCurve,
) -> [Option<Pos2>; 2] {
    let y = inner.bottom() - fade_level(curve, CURVE_AT) * inner.height();
    [
        (fin > 0.0).then(|| pos2(full.left() + fin * CURVE_AT, y)),
        (fout > 0.0).then(|| pos2(full.right() - fout * CURVE_AT, y)),
    ]
}

/// The fade curve a curve handle dragged to `level` (0 bottom .. 1 top of the waveform area)
/// picks: the one whose line passes nearest to it.
pub fn curve_for_level(level: f32) -> prowave_engine::FadeCurve {
    use prowave_engine::FadeCurve as C;
    [C::SCurve, C::Linear, C::EqualPower]
        .into_iter()
        .min_by(|a, b| {
            (fade_level(*a, CURVE_AT) - level)
                .abs()
                .total_cmp(&(fade_level(*b, CURVE_AT) - level).abs())
        })
        .unwrap_or_default()
}

/// The zone under the pointer, the fade curve handles first.
pub fn pointer_zone(
    full: Rect,
    pointer: Pos2,
    fades: bool,
    marquee: bool,
    handles: [Option<Pos2>; 2],
) -> SmartZone {
    if fades {
        if handles[0].is_some_and(|h| h.distance(pointer) <= CURVE_GRAB) {
            return SmartZone::FadeCurveIn;
        }
        if handles[1].is_some_and(|h| h.distance(pointer) <= CURVE_GRAB) {
            return SmartZone::FadeCurveOut;
        }
    }
    smart_zone(full, pointer, fades, marquee)
}

/// Draws what the Pointer can do on the region it hovers: the fade corners (and the curve
/// handles on fades that are there), the trim brackets at the edges, the gain line and knob,
/// the marquee line, the snapped slice line, and a light over the region for a move. `zone`
/// is the one under the pointer; it is drawn brighter.
#[allow(clippy::too_many_arguments)]
pub fn draw_hover(
    g: &Painter,
    full: Rect,
    clip: Rect,
    zone: SmartZone,
    fades: bool,
    (fin, fout): (f32, f32),
    handles: [Option<Pos2>; 2],
    pointer: Pos2,
    slice_x: Option<f32>,
    gain_db: f32,
) {
    let g = g.with_clip_rect(g.clip_rect().intersect(clip.expand(1.0)));
    let z = zone_sizes(full);
    let lit = Color32::WHITE;
    let dim = Color32::from_white_alpha(130);
    let dark = Stroke::new(3.0, Color32::from_black_alpha(150));
    let col = |on: bool| if on { lit } else { dim };
    // The move zone: a light over the body.
    if zone == SmartZone::Move {
        g.rect_filled(full, 3.0, Color32::from_white_alpha(22));
        g.rect_stroke(
            full,
            3.0,
            Stroke::new(1.0, Color32::from_white_alpha(150)),
            egui::StrokeKind::Inside,
        );
    }
    // Trim brackets at both edges, below the fade corners.
    let y0 = if fades {
        full.top() + z.corner
    } else {
        full.top() + 2.0
    };
    let y1 = full.bottom() - 2.0;
    if y1 - y0 >= 6.0 {
        for (start, on) in [
            (true, zone == SmartZone::TrimStart),
            (false, zone == SmartZone::TrimEnd),
        ] {
            let (x, tick) = if start {
                (full.left() + 2.0, z.edge.min(6.0))
            } else {
                (full.right() - 2.0, -z.edge.min(6.0))
            };
            let pts = vec![
                pos2(x + tick, y0),
                pos2(x, y0),
                pos2(x, y1),
                pos2(x + tick, y1),
            ];
            g.add(Shape::line(pts.clone(), dark));
            g.add(Shape::line(
                pts,
                Stroke::new(if on { 2.0 } else { 1.4 }, col(on)),
            ));
        }
    }
    // The gain band: a thin line across the region with a knob at its middle.
    let gain_on = zone == SmartZone::Gain;
    let gy = z.gain_bottom(full) - z.gain / 2.0;
    let line = Stroke::new(
        if gain_on { 1.6 } else { 1.0 },
        if gain_on {
            Color32::WHITE
        } else {
            Color32::from_white_alpha(110)
        },
    );
    g.line_segment(
        [pos2(full.left() + 1.0, gy), pos2(full.right() - 1.0, gy)],
        line,
    );
    let knob = pos2(full.center().x, gy);
    g.circle_filled(
        knob,
        if gain_on { 4.0 } else { 3.0 },
        Color32::from_black_alpha(160),
    );
    g.circle_filled(knob, if gain_on { 3.0 } else { 2.2 }, col(gain_on));
    if gain_on || gain_db != 0.0 {
        // The region's gain, next to its knob, as Studio One shows it.
        g.text(
            knob + vec2(9.0, 0.0),
            egui::Align2::LEFT_CENTER,
            gain_text(gain_db),
            egui::FontId::proportional(10.0),
            Color32::WHITE,
        );
    }
    if fades {
        // Fade corners: the fade's triangle in each top corner.
        for (corner, on, fade_in) in [
            (full.left_top(), zone == SmartZone::FadeIn, true),
            (full.right_top(), zone == SmartZone::FadeOut, false),
        ] {
            let w = z.corner_w;
            let h = z.corner;
            let tri = if fade_in {
                vec![corner, corner + vec2(w, 0.0), corner + vec2(0.0, h)]
            } else {
                vec![corner, corner - vec2(w, 0.0), corner + vec2(0.0, h)]
            };
            g.add(Shape::convex_polygon(
                tri,
                if on {
                    Color32::from_white_alpha(60)
                } else {
                    Color32::from_white_alpha(20)
                },
                Stroke::new(if on { 1.6 } else { 1.0 }, col(on)),
            ));
        }
        // Fade handles at the top, where each fade ends (at the corner when there is none).
        for (x, on) in [
            (full.left() + fin.max(0.0), zone == SmartZone::FadeIn),
            (full.right() - fout.max(0.0), zone == SmartZone::FadeOut),
        ] {
            let c = pos2(x, full.top() + 3.5);
            g.circle_filled(
                c,
                if on { 4.5 } else { 3.5 },
                Color32::from_black_alpha(170),
            );
            g.circle_filled(c, if on { 3.5 } else { 2.6 }, col(on));
        }
        if zone == SmartZone::FadeIn || zone == SmartZone::FadeOut {
            // A guide from the corner to the pointer: the fade the drag sets.
            let corner = if zone == SmartZone::FadeIn {
                full.left_bottom()
            } else {
                full.right_bottom()
            };
            g.line_segment(
                [corner, pos2(pointer.x, full.top() + 3.5)],
                Stroke::new(1.0, Color32::from_white_alpha(170)),
            );
        }
        for (k, h) in handles.iter().enumerate() {
            if let Some(c) = h {
                let on = zone
                    == if k == 0 {
                        SmartZone::FadeCurveIn
                    } else {
                        SmartZone::FadeCurveOut
                    };
                let r = if on { 4.5 } else { 3.5 };
                let diamond = vec![
                    *c + vec2(0.0, -r),
                    *c + vec2(r, 0.0),
                    *c + vec2(0.0, r),
                    *c + vec2(-r, 0.0),
                ];
                g.add(Shape::convex_polygon(
                    diamond,
                    col(on),
                    Stroke::new(1.0, Color32::from_black_alpha(170)),
                ));
            }
        }
    }
    if zone == SmartZone::Marquee {
        let x = pointer.x;
        g.line_segment(
            [pos2(x, full.center().y), pos2(x, full.bottom())],
            Stroke::new(1.0, lit),
        );
    }
    // The slice zone: the snapped line a click would cut at.
    if let Some(x) = slice_x {
        draw_slice_line(&g, full, x);
    }
}

/// How many dB a region gain drag moves per point: slow enough to land on a half dB, quick
/// enough to cross the whole range in a screen.
pub const GAIN_DB_PER_POINT: f32 = 0.25;

/// The region gain a vertical drag from `db0` at `y0` to `y` sets, in 0.1 dB steps inside the
/// region gain range (Studio One: drag up to raise, down to lower).
pub fn gain_after_drag(db0: f32, y0: f32, y: f32) -> f32 {
    let db = db0 + (y0 - y) * GAIN_DB_PER_POINT;
    (db.clamp(crate::model::MIN_REGION_GAIN, crate::model::MAX_REGION_GAIN) * 10.0).round() / 10.0
}

/// A position in the project's bars, beats and ticks as the trim bubble shows it: bar 5,
/// beat 3, tick 0 is "5 3 0" (Logic's ruler position). A free (Option) trim shows its ticks.
pub fn position_text(p: &Project, beats: f64) -> String {
    let beats = if beats.is_finite() {
        beats.max(0.0)
    } else {
        0.0
    };
    let bar = p.beats_to_bar(beats).floor().max(0.0);
    let unit = p.beat_unit_at(beats).max(1e-6);
    let in_bar = ((beats - p.bar_to_beats(bar)) / unit).max(0.0);
    let beat = in_bar.floor() as i64 + 1;
    let tick = ((in_bar.fract() * 960.0).round() as i64).clamp(0, 959);
    format!("{} {} {}", bar as i64 + 1, beat, tick)
}

/// A small bubble with `text`, its bottom centre over `at`, kept inside `bounds` (the gain
/// bubble while a region gain is dragged, and the position bubble while an edge is trimmed).
pub fn draw_bubble(g: &Painter, bounds: Rect, at: Pos2, text: &str) {
    let galley = g.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(11.0),
        Color32::WHITE,
    );
    let size = galley.size() + vec2(12.0, 6.0);
    let x =
        (at.x - size.x / 2.0).clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left()));
    let y = (at.y - size.y - 6.0).clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top()));
    let rect = Rect::from_min_size(pos2(x, y), size);
    g.rect_filled(rect, 4.0, Color32::from_black_alpha(210));
    g.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, Color32::from_white_alpha(70)),
        egui::StrokeKind::Inside,
    );
    g.galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
}

/// A gain in dB as the region's bubble shows it: "0 dB", "+3.0 dB", "-6.0 dB".
pub fn gain_text(db: f32) -> String {
    if db.abs() < 0.05 {
        "0 dB".into()
    } else {
        format!("{db:+.1} dB")
    }
}

// ------------------------------------------------------------------ what the tools do

/// The Eraser tool: deletes the clicked region, or every selected region when it is one of
/// them (Logic: "click a region to delete it; if several are selected, all are deleted").
pub fn erase(p: &mut Project, v: &mut TracksView, t: usize, r: usize) {
    if p.tracks.get(t).and_then(|tr| tr.regions.get(r)).is_none() {
        return;
    }
    if !v.is_selected(t, r) {
        v.select_only(t, r);
    }
    crate::tracks_area::delete_selected(p, v);
}

/// The Mute tool: mutes the clicked region or unmutes it; when it is selected, every selected
/// region takes its new state (Logic).
pub fn mute(p: &mut Project, v: &TracksView, t: usize, r: usize) {
    let Some(now) = p
        .tracks
        .get(t)
        .and_then(|tr| tr.regions.get(r))
        .map(|reg| !reg.params.mute)
    else {
        return;
    };
    let targets = if v.is_selected(t, r) {
        v.selection()
    } else {
        vec![(t, r)]
    };
    for (gt, gr) in targets {
        if let Some(reg) = p.tracks.get_mut(gt).and_then(|tr| tr.regions.get_mut(gr)) {
            reg.params.mute = now;
        }
    }
    p.song_rev += 1;
}

/// The Scissors tool: cuts the clicked region at beat `at` — and every other selected region
/// under that beat, when the clicked one is selected (Logic). With `repeat` (Option-click)
/// each region is cut into pieces as long as the first one, all along it. The right pieces
/// are selected. Returns whether anything was cut.
pub fn scissors(
    p: &mut Project,
    v: &mut TracksView,
    t: usize,
    r: usize,
    at: f64,
    repeat: bool,
) -> bool {
    let mut targets = if v.is_selected(t, r) {
        v.selection()
    } else {
        vec![(t, r)]
    };
    // Highest index first on each track: a cut appends its right piece, so the others stay.
    targets.sort_unstable();
    targets.reverse();
    let mut made = Vec::new();
    for (gt, gr) in targets {
        let Some(reg) = p.tracks.get(gt).and_then(|tr| tr.regions.get(gr)) else {
            continue;
        };
        let (start, end) = (p.region_start_beats(reg), p.region_end_beats(reg));
        let step = at - start;
        if step <= 1e-6 || at >= end - 1e-6 {
            continue;
        }
        let Some(mut right) = crate::region_edit::split_at(p, gt, gr, at) else {
            continue;
        };
        made.push((gt, right));
        if repeat {
            let mut cut = at + step;
            while cut < end - 1e-6 {
                match crate::region_edit::split_at(p, gt, right, cut) {
                    Some(next) => {
                        made.push((gt, next));
                        right = next;
                    }
                    None => break,
                }
                cut += step;
            }
        }
    }
    if made.is_empty() {
        return false;
    }
    v.select_many(&made);
    p.song_rev += 1;
    true
}

/// The Glue tool: joins the clicked region with the selected regions of its track (Logic:
/// "click any of the selected regions"). A click on a region that is not selected adds it to
/// the selection first, so two clicks glue two regions. Returns whether they were joined.
pub fn glue(p: &mut Project, v: &mut TracksView, t: usize, r: usize) -> bool {
    if p.tracks.get(t).and_then(|tr| tr.regions.get(r)).is_none() {
        return false;
    }
    if !v.is_selected(t, r) {
        // Only the selected regions of the same track glue with it.
        let keep: Vec<(usize, usize)> = v
            .selection()
            .into_iter()
            .filter(|&(st, _)| st == t)
            .chain(std::iter::once((t, r)))
            .collect();
        v.select_many(&keep);
    }
    if !crate::region_edit::can_join(p, v) {
        return false;
    }
    crate::region_edit::join_selected(p, v);
    true
}

/// The Text tool's rename: region `r` of track `t` is called `name` (trimmed). An empty name
/// changes nothing. Returns whether it changed.
pub fn rename(p: &mut Project, t: usize, r: usize, name: &str) -> bool {
    let name = name.trim();
    let Some(reg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) else {
        return false;
    };
    if name.is_empty() || reg.name == name {
        return false;
    }
    reg.name = name.chars().take(64).collect();
    p.song_rev += 1;
    true
}

/// The Pencil tool on an empty stretch of a lane: an empty one-bar MIDI region starting at
/// bar `bar` (1-based). Only on tracks that play MIDI regions.
pub fn pencil(p: &mut Project, t: usize, bar: f32) -> Option<usize> {
    let kind = p.tracks.get(t)?.kind;
    if !kind.has_regions() || kind == TrackKind::Audio {
        return None;
    }
    let ri = p.add_empty_region(t, bar)?;
    p.tracks[t].regions[ri].len_bars = 1.0;
    Some(ri)
}

/// A Marquee selection: a stretch of time (in quarter notes) over a run of tracks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Marquee {
    pub first_track: usize,
    pub last_track: usize,
    pub from: f64,
    pub to: f64,
}

impl Marquee {
    pub fn new(a: (usize, f64), b: (usize, f64)) -> Self {
        Self {
            first_track: a.0.min(b.0),
            last_track: a.0.max(b.0),
            from: a.1.min(b.1),
            to: a.1.max(b.1),
        }
    }

    /// Whether it covers some time (a click leaves a line, which only places the playhead).
    pub fn has_length(&self) -> bool {
        self.to - self.from > 1e-6
    }
}

/// Delete with a marquee: the regions are cut at its edges and the pieces inside removed
/// (Logic). Returns whether anything changed.
pub fn marquee_delete(p: &mut Project, v: &mut TracksView, m: &Marquee) -> bool {
    if !m.has_length() {
        return false;
    }
    let mut changed = false;
    for t in m.first_track..=m.last_track.min(p.tracks.len().saturating_sub(1)) {
        // Cut every region that crosses an edge (each cut appends its right piece).
        for edge in [m.to, m.from] {
            let n = p.tracks[t].regions.len();
            for r in 0..n {
                changed |= crate::region_edit::split_at(p, t, r, edge).is_some();
            }
        }
        let before = p.tracks[t].regions.len();
        let inside: Vec<bool> = p.tracks[t]
            .regions
            .iter()
            .map(|reg| {
                p.region_start_beats(reg) >= m.from - 1e-4 && p.region_end_beats(reg) <= m.to + 1e-4
            })
            .collect();
        let mut k = 0;
        p.tracks[t].regions.retain(|_| {
            k += 1;
            !inside[k - 1]
        });
        changed |= p.tracks[t].regions.len() != before;
    }
    if changed {
        v.clear_selection();
        v.prune(p);
        p.song_rev += 1;
    }
    changed
}

/// The Zoom tool: the zoom (bar width, track height) and scroll that make the rectangle
/// `picked` (in content coordinates: x in points from the song start at the current zoom, y
/// from the first track's top) fill a lanes area of `lanes` size.
pub fn zoom_to_rect(
    bar_w: f32,
    row_h: f32,
    picked: Rect,
    lanes: egui::Vec2,
) -> (f32, f32, f32, f32) {
    let w = picked.width().max(4.0);
    let h = picked.height().max(4.0);
    let new_bar_w = (bar_w * lanes.x / w).clamp(6.0, 600.0);
    let kx = new_bar_w / bar_w;
    let new_row_h = (row_h * (lanes.y / h).max(1.0)).clamp(20.0, 400.0);
    let ky = new_row_h / row_h;
    (
        new_bar_w,
        new_row_h,
        (picked.left() * kx).max(0.0),
        (picked.top() * ky).max(0.0),
    )
}

/// The Solo tool while it is held: what to put back when it is let go.
#[derive(Clone, Debug)]
pub struct SoloHold {
    pub solos: Vec<bool>,
    pub was_playing: bool,
    pub end_beat: f64,
}

/// Starts the Solo tool on region `r` of track `t` at beat `at`: only that track is heard,
/// played from there.
pub fn solo_start(p: &mut Project, t: usize, r: usize, at: f64) -> Option<SoloHold> {
    let reg = p.tracks.get(t)?.regions.get(r)?;
    let end_beat = p.region_end_beats(reg);
    let hold = SoloHold {
        solos: p.tracks.iter().map(|tr| tr.solo).collect(),
        was_playing: p.playing,
        end_beat,
    };
    for (i, tr) in p.tracks.iter_mut().enumerate() {
        tr.solo = i == t;
    }
    p.position_beats = at.max(0.0);
    p.playing = true;
    Some(hold)
}

/// Lets go of the Solo tool: every track's Solo and the transport are as they were.
pub fn solo_end(p: &mut Project, hold: SoloHold) {
    for (tr, was) in p.tracks.iter_mut().zip(hold.solos) {
        tr.solo = was;
    }
    p.playing = hold.was_playing;
}

/// The Fade tool with Option: a click on the left half of a region removes its fade in, on
/// the right half its fade out.
pub fn remove_fade(p: &mut Project, t: usize, r: usize, fade_in: bool) {
    if let Some(reg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
        if fade_in {
            reg.params.fade_in = 0.0;
        } else {
            reg.params.fade_out = 0.0;
        }
        p.song_rev += 1;
    }
}

/// The Flex tool on an audio region: Flex is switched on (in its default mode) when the region
/// has none, so a drag can stretch it. `false` when the region cannot take Flex (it is not
/// audio, or it is a piece of a split recording).
pub fn flex_ready(p: &mut Project, t: usize, r: usize) -> bool {
    let Some(a) = p
        .tracks
        .get(t)
        .and_then(|tr| tr.regions.get(r))
        .and_then(|reg| reg.audio.as_ref())
    else {
        return false;
    };
    if a.flex.is_none() {
        crate::flex_edit::set_mode(p, t, r, prowave_engine::FlexMode::default());
    }
    p.tracks[t].regions[r]
        .audio
        .as_ref()
        .is_some_and(|a| a.flex.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;
    use prowave_engine::FadeCurve;

    fn region() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 40.0))
    }

    // ---------------------------------------------------------------- the two Tool menus

    #[test]
    fn all_fourteen_tools_are_listed_once_with_their_own_key() {
        assert_eq!(TOOLS.len(), 14);
        assert_eq!(TrackTool::ALL.len(), 14);
        let mut names: Vec<&str> = TrackTool::ALL.iter().map(|t| t.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 14, "every tool has its own name");
        for (i, tool) in TrackTool::ALL.into_iter().enumerate() {
            assert_eq!(tool.name(), TOOLS[i]);
        }
        let mut keys: Vec<egui::Key> = TrackTool::ALL.iter().map(|t| t.key()).collect();
        keys.sort_by_key(|k| format!("{k:?}"));
        keys.dedup();
        assert_eq!(keys.len(), 14, "every tool has its own letter");
        // Logic's letters for the Pointer and the Marquee.
        assert_eq!(TrackTool::Pointer.key(), egui::Key::T);
        assert_eq!(TrackTool::Marquee.key(), egui::Key::R);
    }

    #[test]
    fn command_switches_to_the_command_click_tool() {
        let mut v = TracksView::default();
        // Logic starts with the Pointer for a click and the Marquee for a Command-click.
        assert_eq!(v.active_tool(false), TrackTool::Pointer);
        assert_eq!(v.active_tool(true), TrackTool::Marquee);
        v.set_tool(false, TrackTool::Eraser);
        v.set_tool(true, TrackTool::Zoom);
        assert_eq!(v.active_tool(false), TrackTool::Eraser);
        assert_eq!(v.active_tool(true), TrackTool::Zoom);
        // Holding Command does not change the tool it switches back to.
        assert_eq!(v.tool, TrackTool::Eraser);
        assert_eq!(v.cmd_tool, TrackTool::Zoom);
    }

    #[test]
    fn an_automation_tool_shows_the_lanes_it_edits() {
        let mut v = TracksView::default();
        assert!(!v.show_auto);
        v.set_tool(false, TrackTool::Zoom);
        assert!(
            !v.show_auto,
            "an ordinary tool leaves the automation lanes alone"
        );
        v.set_tool(true, TrackTool::AutomationCurve);
        assert!(v.show_auto, "an automation tool needs its lanes shown");
        assert_eq!(
            TrackTool::AutomationSelect.lane_mode(),
            crate::automation::LaneMode::Select
        );
        assert_eq!(
            TrackTool::AutomationCurve.lane_mode(),
            crate::automation::LaneMode::Curve
        );
        assert_eq!(
            TrackTool::Pointer.lane_mode(),
            crate::automation::LaneMode::Normal
        );
    }

    #[test]
    fn the_tools_are_written_and_read_back() {
        let prefs = ToolPrefs {
            left: TrackTool::Scissors,
            command: TrackTool::Zoom,
        };
        assert_eq!(ToolPrefs::parse(&prefs.to_text()), prefs);
        // Unknown tools and junk lines fall back to Logic's defaults, line by line.
        let p = ToolPrefs::parse("left=fade\ncommand=nonsense\njunk\nleft=\n");
        assert_eq!(p.left, TrackTool::Fade);
        assert_eq!(p.command, TrackTool::Marquee);
        assert_eq!(ToolPrefs::default().left, TrackTool::Pointer);
    }

    // ---------------------------------------------------------------- the Pointer's zones

    #[test]
    fn the_zones_grow_with_the_region_but_never_get_too_small() {
        let small = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 20.0));
        let big = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 120.0));
        let (zs, zb) = (zone_sizes(small), zone_sizes(big));
        assert_eq!(zs.edge, 16.0, "16 px on a short region");
        assert_eq!(zb.edge, 24.0, "24 px on a tall one");
        assert!(zs.corner >= 12.0 && zb.corner >= 12.0, "corner height");
        assert!(zs.gain >= MIN_ZONE && zs.slice >= MIN_ZONE, "nothing tiny");
        assert!(zb.gain > zs.gain && zb.slice > zs.slice);
        // No band is taller than the region.
        assert!(zs.gain <= small.height() && zs.slice <= small.height());
        // A narrow region keeps its middle for the move zone.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 60.0));
        let z = zone_sizes(narrow);
        assert!(z.edge <= 20.0 / 3.0 + 1e-6);
        assert_eq!(
            smart_zone(narrow, narrow.center(), false, false),
            SmartZone::Move
        );
    }

    #[test]
    fn the_seven_zones_sit_where_the_approved_spec_puts_them() {
        let r = region(); // 200 x 40 at (100, 50)
        let z = zone_sizes(r);
        // A fade corner; just below it the edge trims.
        assert_eq!(
            smart_zone(r, pos2(r.left() + 3.0, r.top() + 3.0), true, false),
            SmartZone::FadeIn
        );
        assert_eq!(
            smart_zone(
                r,
                pos2(r.left() + 3.0, r.top() + z.corner + 2.0),
                true,
                false
            ),
            SmartZone::TrimStart
        );
        // The top band between the corners is the gain zone; the bottom band is the slice.
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.top() + 3.0), true, false),
            SmartZone::Gain
        );
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.top() + z.gain / 2.0), true, false),
            SmartZone::Gain
        );
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.bottom() - 3.0), true, false),
            SmartZone::Slice
        );
        // The slice band cuts even with the marquee as the Command tool.
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.bottom() - 3.0), true, true),
            SmartZone::Slice
        );
        // The body moves.
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.center().y + 5.0), true, false),
            SmartZone::Move
        );
        // A tall region: the 24 px edge beats the gain band (the fade corner is 16 px wide).
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 120.0));
        assert_eq!(
            smart_zone(tall, pos2(20.0, 5.0), true, false),
            SmartZone::TrimStart
        );
        assert_eq!(
            smart_zone(tall, pos2(150.0, 5.0), true, false),
            SmartZone::Gain
        );
        assert_eq!(
            smart_zone(tall, pos2(5.0, 110.0), true, false),
            SmartZone::TrimStart
        );
        assert_eq!(
            smart_zone(tall, pos2(150.0, 115.0), true, false),
            SmartZone::Slice
        );
        // MIDI: the corners are its trim edges; the gain band is between the edges.
        assert_eq!(
            smart_zone(r, pos2(r.left() + 3.0, r.top() + 3.0), false, false),
            SmartZone::TrimStart
        );
        assert_eq!(
            smart_zone(r, pos2(r.center().x, r.top() + 3.0), false, false),
            SmartZone::Gain
        );
    }

    #[test]
    fn audio_corners_fade_and_midi_corners_trim() {
        let r = region();
        let top = r.top() + 4.0;
        assert_eq!(
            smart_zone(r, pos2(r.left() + 2.0, top), true, false),
            SmartZone::FadeIn
        );
        assert_eq!(
            smart_zone(r, pos2(r.right() - 2.0, top), true, false),
            SmartZone::FadeOut
        );
        assert_eq!(
            smart_zone(r, pos2(r.left() + 2.0, top), false, false),
            SmartZone::TrimStart
        );
        assert_eq!(
            smart_zone(r, pos2(r.right() - 2.0, top), false, false),
            SmartZone::TrimEnd
        );
        assert_eq!(smart_zone(r, r.center(), true, false), SmartZone::Move);
    }

    #[test]
    fn the_marquee_zone_is_between_the_middle_and_the_slice_band() {
        let r = region();
        let z = zone_sizes(r);
        // The band under the middle, above the slice's bottom quarter.
        let y = (r.center().y + z.slice_top(r)) / 2.0;
        assert_eq!(
            smart_zone(r, pos2(r.center().x, y), true, true),
            SmartZone::Marquee
        );
        // Without it, the same point moves the region.
        assert_eq!(
            smart_zone(r, pos2(r.center().x, y), true, false),
            SmartZone::Move
        );
        // The edges still trim, even in the lower half (Logic's click zones).
        assert_eq!(
            smart_zone(r, pos2(r.left() + 2.0, r.bottom() - 4.0), true, true),
            SmartZone::TrimStart
        );
    }

    #[test]
    fn every_zone_has_its_own_pointer() {
        // The drawn handles hide the system pointer and draw their own; the rest use one.
        for zone in [
            SmartZone::FadeIn,
            SmartZone::FadeOut,
            SmartZone::TrimStart,
            SmartZone::TrimEnd,
            SmartZone::Slice,
        ] {
            assert!(zone.os_cursor().is_none(), "{zone:?} draws its pointer");
        }
        assert_eq!(
            SmartZone::Gain.os_cursor(),
            Some(egui::CursorIcon::ResizeVertical),
            "the gain's up/down pointer"
        );
        assert_eq!(
            SmartZone::Move.os_cursor(),
            Some(egui::CursorIcon::Grab),
            "the hand"
        );
        assert_eq!(
            SmartZone::Marquee.os_cursor(),
            Some(egui::CursorIcon::Crosshair)
        );
        assert_eq!(
            SmartZone::FadeCurveIn.os_cursor(),
            Some(egui::CursorIcon::ResizeHorizontal),
            "bending the curve is a left/right drag"
        );
        // The drawn pointers are distinct: trimming in is not trimming out, nor a fade...
        let mut seen: Vec<*const [&[(f32, f32)]]> = Vec::new();
        for zone in [
            SmartZone::FadeIn,
            SmartZone::FadeOut,
            SmartZone::TrimStart,
            SmartZone::TrimEnd,
            SmartZone::Slice,
        ] {
            let lines = zone.drawn_cursor().0;
            assert!(
                !seen.iter().any(|p| std::ptr::eq(*p, lines)),
                "{zone:?} shares its pointer"
            );
            seen.push(lines);
        }
    }

    #[test]
    fn a_position_reads_as_bar_beat_and_tick() {
        let p = Project::demo();
        assert_eq!(position_text(&p, 0.0), "1 1 0");
        assert_eq!(position_text(&p, 16.0), "5 1 0");
        assert_eq!(position_text(&p, 14.5), "4 3 480");
        assert_eq!(position_text(&p, -3.0), "1 1 0", "never before the song");
        assert_eq!(position_text(&p, f64::NAN), "1 1 0");
    }

    #[test]
    fn a_gain_drag_moves_in_quarter_db_steps_and_stays_in_range() {
        assert_eq!(gain_after_drag(0.0, 100.0, 100.0), 0.0);
        assert_eq!(
            gain_after_drag(0.0, 100.0, 80.0),
            5.0,
            "up 20 points: +5 dB"
        );
        assert_eq!(gain_after_drag(0.0, 100.0, 120.0), -5.0, "down 20: -5 dB");
        assert_eq!(
            gain_after_drag(-3.0, 100.0, 100.0),
            -3.0,
            "it adds to the region's own gain"
        );
        assert_eq!(gain_after_drag(0.0, 100.0, 80.1), 5.0, "0.1 dB steps");
        assert_eq!(
            gain_after_drag(0.0, 0.0, 10_000.0),
            crate::model::MIN_REGION_GAIN
        );
        assert_eq!(
            gain_after_drag(0.0, 10_000.0, 0.0),
            crate::model::MAX_REGION_GAIN
        );
        assert_eq!(gain_text(0.0), "0 dB");
        assert_eq!(gain_text(-6.0), "-6.0 dB");
        assert_eq!(gain_text(3.5), "+3.5 dB");
    }

    #[test]
    fn a_fade_curve_handle_picks_the_curve_its_line_passes_nearest() {
        for c in [FadeCurve::Linear, FadeCurve::EqualPower, FadeCurve::SCurve] {
            assert_eq!(curve_for_level(fade_level(c, CURVE_AT)), c);
        }
    }

    #[test]
    fn the_fade_handles_sit_on_their_fade_lines_and_want_the_curve_zone() {
        let full = region();
        let inner = Rect::from_min_max(
            pos2(full.left(), full.top() + 16.0),
            pos2(full.right(), full.bottom() - 2.0),
        );
        assert_eq!(
            curve_handles(full, inner, 0.0, 0.0, FadeCurve::Linear),
            [None, None]
        );
        let h = curve_handles(full, inner, 40.0, 30.0, FadeCurve::Linear);
        let a = h[0].expect("a fade in handle");
        let b = h[1].expect("a fade out handle");
        assert!((a.x - (full.left() + 40.0 * CURVE_AT)).abs() < 1e-6);
        assert!((b.x - (full.right() - 30.0 * CURVE_AT)).abs() < 1e-6);
        assert!((a.y - (inner.bottom() - CURVE_AT * inner.height())).abs() < 1e-4);
        assert_eq!(
            pointer_zone(full, a, true, false, h),
            SmartZone::FadeCurveIn
        );
        assert_eq!(
            pointer_zone(full, b, true, false, h),
            SmartZone::FadeCurveOut
        );
    }

    // ---------------------------------------------------------------- what the tools do

    /// The demo project with a single 4-bar MIDI region on track 0, selected.
    fn rig() -> (Project, TracksView) {
        let mut p = Project::demo();
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].start_bar = 1.0;
        p.tracks[0].regions[0].len_bars = 4.0;
        p.tracks[0].regions[0].params.fade_in = 0.0;
        p.tracks[0].regions[0].params.fade_out = 0.0;
        let mut v = TracksView::default();
        v.select_only(0, 0);
        p.selected_track = 0;
        (p, v)
    }

    #[test]
    fn the_mute_tool_toggles_the_clicked_region() {
        let (mut p, v) = rig();
        mute(&mut p, &v, 0, 0);
        assert!(p.tracks[0].regions[0].params.mute);
        mute(&mut p, &v, 0, 0);
        assert!(!p.tracks[0].regions[0].params.mute);
    }

    #[test]
    fn the_text_tool_renames_and_keeps_an_empty_name() {
        let (mut p, _v) = rig();
        assert!(rename(&mut p, 0, 0, "  Verse  "));
        assert_eq!(p.tracks[0].regions[0].name, "Verse");
        assert!(
            !rename(&mut p, 0, 0, "   "),
            "an empty name changes nothing"
        );
        assert_eq!(p.tracks[0].regions[0].name, "Verse");
    }

    #[test]
    fn the_scissors_cut_at_the_click_and_select_the_right_piece() {
        let (mut p, mut v) = rig();
        let at = p.region_start_beats(&p.tracks[0].regions[0]) + 4.0;
        assert!(scissors(&mut p, &mut v, 0, 0, at, false));
        assert_eq!(p.tracks[0].regions.len(), 2);
        assert_eq!(v.selected, Some((0, 1)));
        // Without Option it makes one cut only.
        assert_eq!(p.tracks[0].regions[1].start_bar, 2.0);
    }

    #[test]
    fn option_scissors_repeat_the_first_piece_all_along_the_region() {
        let (mut p, mut v) = rig();
        let at = p.region_start_beats(&p.tracks[0].regions[0]) + 4.0;
        assert!(scissors(&mut p, &mut v, 0, 0, at, true));
        // 16 beats cut into 4-beat pieces: four regions.
        assert_eq!(p.tracks[0].regions.len(), 4);
    }

    #[test]
    fn the_eraser_deletes_the_selection() {
        let (mut p, mut v) = rig();
        erase(&mut p, &mut v, 0, 0);
        assert!(p.tracks[0].regions.is_empty());
        assert!(v.selection().is_empty());
    }

    #[test]
    fn the_glue_tool_joins_the_selected_regions() {
        let (mut p, mut v) = rig();
        let mut second = p.tracks[0].regions[0].clone();
        second.start_bar = 5.0;
        second.len_bars = 2.0;
        p.tracks[0].regions.push(second);
        v.select_many(&[(0, 0), (0, 1)]);
        assert!(glue(&mut p, &mut v, 0, 0));
        assert_eq!(p.tracks[0].regions.len(), 1);
        assert!((p.tracks[0].regions[0].len_bars - 6.0).abs() < 1e-6);
    }

    #[test]
    fn the_pencil_makes_a_midi_region_only_on_midi_tracks() {
        let (mut p, _v) = rig();
        let midi = p.tracks[0].kind;
        assert!(midi.has_regions());
        assert_eq!(p.tracks[0].regions.len(), 1);
        let ri = pencil(&mut p, 0, 3.0).expect("a new MIDI region");
        assert_eq!(ri, 1);
        assert_eq!(p.tracks[0].regions[1].start_bar, 3.0);
        assert_eq!(p.tracks[0].regions[1].len_bars, 1.0);
        // An audio track takes no MIDI region.
        let audio = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Audio)
            .expect("the demo song has an audio track");
        assert_eq!(pencil(&mut p, audio, 1.0), None);
    }

    #[test]
    fn the_fade_tool_option_click_removes_that_fade() {
        let (mut p, _v) = rig();
        p.tracks[0].regions[0].params.fade_in = 4.0;
        p.tracks[0].regions[0].params.fade_out = 8.0;
        remove_fade(&mut p, 0, 0, true);
        assert_eq!(p.tracks[0].regions[0].params.fade_in, 0.0);
        assert_eq!(p.tracks[0].regions[0].params.fade_out, 8.0);
    }

    #[test]
    fn the_flex_tool_refuses_a_midi_region() {
        let (mut p, _v) = rig();
        assert!(!flex_ready(&mut p, 0, 0));
    }

    #[test]
    fn the_marquee_delete_removes_only_the_stretch_inside() {
        let (mut p, mut v) = rig();
        let start = p.region_start_beats(&p.tracks[0].regions[0]);
        let m = Marquee {
            first_track: 0,
            last_track: 0,
            from: start + 4.0,
            to: start + 8.0,
        };
        assert!(marquee_delete(&mut p, &mut v, &m));
        // One region becomes two: the parts before and after the marquee.
        let regs = &p.tracks[0].regions;
        assert_eq!(regs.len(), 2);
        assert!((p.region_end_beats(&regs[0]) - (start + 4.0)).abs() < 1e-6);
        assert!((p.region_start_beats(&regs[1]) - (start + 8.0)).abs() < 1e-6);
        // A click-sized marquee changes nothing.
        let none = Marquee {
            from: start,
            to: start,
            ..m
        };
        assert!(!marquee_delete(&mut p, &mut v, &none));
    }

    #[test]
    fn the_zoom_tool_rectangle_becomes_the_new_view() {
        let (bar_w, row_h, sx, sy) = zoom_to_rect(
            100.0,
            40.0,
            Rect::from_min_size(pos2(200.0, 40.0), vec2(100.0, 20.0)),
            vec2(400.0, 200.0),
        );
        // Twice as wide, ten tracks tall: the picked 100 points fill 400.
        assert!((bar_w - 400.0).abs() < 1e-4);
        assert!((row_h - 400.0).abs() < 1e-4);
        assert!((sx - 800.0).abs() < 1e-4);
        assert!((sy - 400.0).abs() < 1e-4);
        // Clamped to what the view allows.
        let (bw, rh, _, _) = zoom_to_rect(
            600.0,
            400.0,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(4.0, 4.0)),
            vec2(400.0, 200.0),
        );
        assert_eq!(bw, 600.0);
        assert_eq!(rh, 400.0);
    }

    #[test]
    fn the_solo_tool_sounds_one_track_until_it_is_let_go() {
        let mut p = Project::demo();
        let mut v = TracksView::default();
        let before: Vec<bool> = p.tracks.iter().map(|t| t.solo).collect();
        let was_playing = p.playing;
        let hold = solo_start(&mut p, 0, 0, 4.0).expect("a solo hold");
        assert!(p.tracks[0].solo);
        assert!(p.tracks[1..].iter().all(|t| !t.solo));
        assert!(p.playing);
        assert!((p.position_beats - 4.0).abs() < 1e-9);
        solo_end(&mut p, hold);
        assert_eq!(p.tracks.iter().map(|t| t.solo).collect::<Vec<_>>(), before);
        assert_eq!(p.playing, was_playing);
        v.select_only(0, 0);
    }
}
