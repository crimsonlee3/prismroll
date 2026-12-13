//! Tracks area (Logic Pro: main window "Tracks" area): local toolbar, ruler with cycle area and
//! playhead, track headers and the region lanes.
//!
//! Works today: select/move regions with Snap, Delete and Repeat regions, Set Locators by
//! Regions, drag in the ruler to set the cycle, click to move the playhead, scroll, zoom
//! (sliders and Ctrl+wheel), Catch playhead, add/duplicate tracks, M/S/R/I, volume, pan.
//! Menu entries that are not implemented yet are shown disabled.
use crate::i18n::{tr, trf};
use crate::model::HeaderPart;
use crate::model::{Project, Region, Track, TrackKind, STACK_COLOR};
use crate::palette;
use crate::track_icons::{draw_icon, track_icon};
use crate::widgets::{context_click, context_menu, menu_title, popup_button, stroke, todo_item};
use crate::{Bottom, UiState};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui,
};

const TOOLBAR_H: f32 = 34.0;
/// Height of the Tracks area's contextual hint line under the lanes (the selection gestures).
const HINT_H: f32 = 17.0;
const RULER_H: f32 = 26.0;
const HEADER_W: f32 = 264.0;
const NUM_W: f32 = 18.0;
/// How far each folder nesting level moves a track header's contents to the right.
const INDENT_W: f32 = 14.0;

/// The tracks bar's fill (the palette's `bar`).
fn toolbar_bg() -> Color32 {
    palette::palette().bar
}
/// A track header's fill and its selected state (`sel` over `panel`).
fn header_bg() -> Color32 {
    palette::palette().panel
}
fn header_sel() -> Color32 {
    palette::palette().sel
}
/// A lane and the selected lane tint (design handoff §2: `lane` / `lane_alt`).
fn lane_bg() -> Color32 {
    palette::palette().lane
}
fn lane_alt_bg() -> Color32 {
    palette::palette().lane_alt
}
fn lane_sel() -> Color32 {
    palette::palette().sel
}
/// The band over a track stack's tracks in its parent's lane: violet-grey.
fn stack_band_colour() -> Color32 {
    palette::mix_over(palette::VCA, 0.28, palette::palette().lane)
}
/// The ruler's fill (the `panel` colour).
fn ruler_bg() -> Color32 {
    palette::palette().panel
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    Smart,
    Bar,
    Beat,
    Division,
    Ticks,
}

impl Snap {
    pub(crate) const ALL: [Snap; 5] = [
        Snap::Smart,
        Snap::Bar,
        Snap::Beat,
        Snap::Division,
        Snap::Ticks,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Snap::Smart => tr("Smart"),
            Snap::Bar => tr("Bar"),
            Snap::Beat => tr("Beat"),
            Snap::Division => tr("Division"),
            Snap::Ticks => tr("Ticks"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    Overlap,
    NoOverlap,
    XFade,
    ShuffleR,
    ShuffleL,
}

impl DragMode {
    const ALL: [DragMode; 5] = [
        DragMode::Overlap,
        DragMode::NoOverlap,
        DragMode::XFade,
        DragMode::ShuffleR,
        DragMode::ShuffleL,
    ];
    fn label(self) -> &'static str {
        match self {
            DragMode::Overlap => tr("Overlap"),
            DragMode::NoOverlap => tr("No Overlap"),
            DragMode::XFade => tr("X-Fade"),
            DragMode::ShuffleR => tr("Shuffle R"),
            DragMode::ShuffleL => tr("Shuffle L"),
        }
    }
}

use crate::track_tools::{SmartZone, TrackTool};

/// A Normalize Region Gain scan running on its own thread: reading a long recording to find
/// its loudest sample takes seconds, which would freeze the window if done on the UI thread.
pub struct NormalizeJob {
    track: usize,
    region: usize,
    path: std::path::PathBuf,
    /// The file's peak, or why it could not be read.
    result: std::sync::mpsc::Receiver<Result<f32, String>>,
}

/// A rectangle being dragged in the lanes: where it began, in beats and in points from the
/// first track's top (so it stays put when the view scrolls).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct RectDrag {
    kind: RectKind,
    beat: f64,
    y: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RectKind {
    /// The Marquee tool (or the Pointer's marquee zone): a stretch of time.
    Marquee,
    /// A drag from empty space: Logic's rubber band, which selects every region it touches.
    Select,
    /// The Zoom tool.
    Zoom,
}

/// What a click with a tool does, done once every region is drawn (some of them change their
/// track's regions, which cannot happen while the regions are being walked).
#[derive(Clone, Copy, PartialEq, Debug)]
enum ToolClick {
    Erase(usize, usize),
    Mute(usize, usize),
    Glue(usize, usize),
    /// The Text tool: edit this region's name.
    Rename(usize, usize),
    /// The Scissors tool: cut at this beat (Option: into equal pieces).
    Scissors(usize, usize, f64, bool),
    /// The Fade tool with Option: remove the fade in (`true`) or out.
    RemoveFade(usize, usize, bool),
    /// A click with the Marquee tool: put the playhead there.
    MarqueeAt(usize, f64),
    /// A click with the Zoom tool: back to the zoom before its last rectangle.
    ZoomBack,
    /// The Flex tool: a marker at this x in this region.
    FlexMarker(usize, usize, Rect, f32),
}

/// The region the Pointer hovers, and what to draw over it: its click zones, its fade handles
/// and a light over the part a drag would move (Logic's Smart Tool, made visible). `slice_x`
/// is where the snapped slice line in the slice band is, and `bubble` the value bubble shown
/// while a gain or trim drag runs.
#[derive(Clone)]
struct HoverPaint {
    track: usize,
    region: usize,
    full: Rect,
    clip: Rect,
    zone: SmartZone,
    audio: bool,
    fades: (f32, f32),
    handles: [Option<Pos2>; 2],
    pointer: Pos2,
    slice_x: Option<f32>,
    gain_db: f32,
    bubble: Option<(Pos2, String)>,
}

/// A trim gesture (the Smart Tool's trim start/end zones): which region, its start and end (bars
/// counted from the song's start) when the drag began, which edge is held, and for a start trim
/// the audio content offset it had then, so the trim hides the beginning instead of moving the
/// content with the edge (see `region_edit::audio_start_trim`). `stretch` is Option: the drag
/// time-stretches the region with Flex instead of hiding content (see [`StretchTrim`]).
#[derive(Clone, Copy)]
struct TrimDrag {
    track: usize,
    region: usize,
    start: f32,
    end: f32,
    at_start: bool,
    content_offset: u64,
    stretch: bool,
}

/// An Option+trim time stretch in progress: the region, the Flex edit it started from (`None`
/// for a region that plays its recording) and the length of its sound then, in seconds. Every
/// frame of the drag stretches from that state instead of compounding its own changes.
struct StretchTrim {
    track: usize,
    region: usize,
    flex: Option<crate::flex_edit::FlexEdit>,
    base_len: f64,
}

pub struct TracksView {
    /// Width of one bar in points (horizontal zoom).
    pub bar_w: f32,
    /// Track height in points (vertical zoom).
    pub row_h: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub snap: Snap,
    pub drag_mode: DragMode,
    /// Logic's Left-click tool.
    pub tool: TrackTool,
    /// Logic's Command-click tool: the tool while Command is held.
    pub cmd_tool: TrackTool,
    /// Whether a change of tool is saved for the next start (set once the saved choice has
    /// been read; never in tests).
    pub save_tools: bool,
    /// The tool a drag began with: it keeps it even when Command is let go during the drag.
    drag_tool: Option<TrackTool>,
    /// A rectangle being dragged (Marquee, Zoom, or selecting regions).
    rect_drag: Option<RectDrag>,
    /// The marquee selection (Marquee tool): Delete removes what is inside it.
    pub marquee: Option<crate::track_tools::Marquee>,
    /// The zooms the Zoom tool left (a click with it goes back to the last one): bar width,
    /// track height and scroll.
    zoom_back: Vec<(f32, f32, f32, f32)>,
    /// The Text tool's name field: the region and the name being typed.
    rename: Option<(usize, usize, String)>,
    /// Set while the Text tool's name field still needs the keyboard focus.
    rename_fresh: bool,
    /// The Solo tool while it is held.
    solo_hold: Option<crate::track_tools::SoloHold>,
    /// For the layout pictures (`--layout-shots`) only: the pointer is shown hovering this
    /// region, at this fraction of its width and height.
    pub shot_hover: Option<(usize, usize, f32, f32)>,
    /// For the layout pictures only: a rubber band from (track row, beat) to (track row, beat),
    /// drawn as if the pointer were dragging it from empty space.
    pub shot_band: Option<((usize, f64), (usize, f64))>,
    /// For the layout pictures only: the Left-click Tool menu is shown open.
    pub shot_tools_menu: bool,
    /// For the layout pictures only: the Command-click Tool menu is shown open.
    pub shot_menu_command: bool,
    /// For the layout pictures only: Option is shown held on the region under `shot_hover`,
    /// so an Option+trim's Flex indicator is drawn.
    pub shot_stretch: bool,
    /// The track row and bar a file dragged over the lanes would land on, worked out every
    /// frame (see [`crate::drag_drop`]). The browser's drop, the operating system's drop and
    /// the drop preview all read it.
    pub drop_target: Option<crate::drag_drop::DropTarget>,
    /// For pictures only: a drag frozen over this track and bar, of these files, so a single
    /// `--screenshot` can show the ghost without a pointer (`PROWAVE_SHOT_SCENE=drop`/`drops`).
    pub shot_drag: Option<(usize, u32, Vec<std::path::PathBuf>)>,
    /// The dragged files' label and longest length in bars, measured once per drag for the
    /// ghost.
    drop_ghost: Option<(Vec<std::path::PathBuf>, String, f64)>,
    /// The region and edge whose Option+trim Flex indicator is drawn this frame, if any.
    pub stretch_indicator: Option<(usize, usize, bool)>,
    /// Logic's View > Show Automation (A): every track shows its automation lane over its
    /// regions, and its header the automation mode and parameter.
    pub show_auto: bool,
    /// The automation point or handle being dragged, and on which track.
    auto_drag: Option<((usize, usize), crate::automation::LaneEdit)>,
    /// A Fade tool drag in progress: `true` for a fade in, `false` for a fade out.
    fade_drag: Option<bool>,
    /// A fade curve handle being dragged (the Pointer): `true` for the fade in's handle.
    curve_drag: Option<bool>,
    /// A Flex Time marker being dragged: (track, region, marker, the result's length in
    /// seconds when it was grabbed). The length stays fixed for the whole drag: scaling by a
    /// length that the drag itself changes would make the marker run away from the pointer.
    flex_drag: Option<(usize, usize, usize, f64)>,
    pub catch: bool,
    /// Global Tempo track above the tracks (Track > Show Tempo Track).
    pub show_tempo: bool,
    /// Global Marker track above the tracks (Track > Show Marker Track).
    pub show_markers: bool,
    /// Global Signature track above the tracks (Track > Show Signature Track).
    pub show_signatures: bool,
    /// The selected region (track, region): the one the Inspector shows, and the one a drag moves
    /// first. Every other selected region is in `extra`.
    pub selected: Option<(usize, usize)>,
    /// Where the lane context menu was opened: (track row, bar). Its Create Region entries use
    /// this rather than the pointer, which by then is over the menu.
    lane_menu: Option<(usize, f32)>,
    /// Selected regions besides `selected` (Select All, Shift-click). Never holds `selected`.
    pub extra: Vec<(usize, usize)>,
    /// Selected tracks besides `Project::selected_track` (Shift- and Command-click on headers).
    pub track_extra: Vec<usize>,
    /// The track whose header is being dragged to reorder the list (Q22), and the gap
    /// (`0..=len`, before track `i`) it would go into: the insertion line is drawn there.
    pub track_drag: Option<usize>,
    pub track_drop: Option<usize>,
    /// Width of the lanes at the last frame (for Navigate > Zoom to Fit).
    pub lanes_w: f32,
    grab_beats: f64,
    /// A drag of selected regions in progress: each one's (track, region, start in beats) when it
    /// began, so they all move by the same distance.
    group_drag: Vec<(usize, usize, f64)>,
    /// The selection when a rubber-band drag began, for the drags that add to it (Command or
    /// Shift held at the press). Empty for a drag that replaces the selection.
    select_base: Vec<(usize, usize)>,
    /// Studio One's Smart Tool: a drag on a region edge trims it.
    trim_drag: Option<TrimDrag>,
    /// An Option+trim time stretch in progress (see [`StretchTrim`]).
    stretch_trim: Option<StretchTrim>,
    /// A drag of the whole selection began in the body; the other click zones do their own
    /// thing instead of moving the region.
    move_drag: bool,
    /// A region gain drag in progress: where the pointer went down and the gain then, so the
    /// drag adds to the region's own gain.
    gain_drag: Option<(f32, f32)>,
    /// The Smart Tool zone the mouse went down in, and on which region: it is captured at the
    /// press and holds for the whole gesture. Recomputing the zone once the pointer had moved
    /// is what turned "grab the edge and trim" into "move the whole region".
    press_zone: Option<(usize, usize, SmartZone)>,
    cycle_anchor: Option<f64>,
    /// A swipe on a take row in progress: the comp as it was and where the swipe began.
    swipe: Option<(Vec<crate::model::CompSegment>, f32)>,
    /// Normalize Region Gain scans still running.
    pub normalize_jobs: Vec<NormalizeJob>,
    /// For the layout pictures (`--shots`) only: the right-click menu shown open, of a track
    /// (`(t, None)`) or of a region (`(t, Some(r))`).
    pub shot_menu: Option<(usize, Option<usize>)>,
    /// Smart Tempo analyses still running.
    pub tempo_jobs: Vec<crate::smart_tempo::Job>,
    /// The multitrack Smart Tempo analysis, while it runs.
    pub tempo_all: Option<crate::smart_tempo::AllJob>,
    /// The Smart Tempo Editor window.
    pub tempo_editor: crate::smart_tempo::Editor,
}

impl TracksView {
    /// The dragged files' label and longest length in bars, measured once per drag so the
    /// ghost does not reopen the files on every frame. One file is labelled with its name;
    /// several are labelled with the count (one ghost plus a count, the ticket's shape).
    fn ghost_for(&mut self, p: &Project, paths: &[std::path::PathBuf]) -> (String, f64) {
        if self.drop_ghost.as_ref().map(|g| g.0.as_slice()) != Some(paths) {
            let label = match paths {
                [one] => one
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Audio")
                    .to_string(),
                many => crate::i18n::trf("{} files", &[&many.len()]),
            };
            let len = paths
                .iter()
                .filter_map(|path| crate::drag_drop::length_bars(p, path))
                .fold(0.0f64, f64::max)
                .max(0.05);
            self.drop_ghost = Some((paths.to_vec(), label, len));
        }
        let ghost = self.drop_ghost.as_ref().expect("just set");
        (ghost.1.clone(), ghost.2)
    }

    /// Whether region `r` of track `t` is selected.
    pub fn is_selected(&self, t: usize, r: usize) -> bool {
        self.selected == Some((t, r)) || self.extra.contains(&(t, r))
    }

    /// Every selected region, in track and region order.
    pub fn selection(&self) -> Vec<(usize, usize)> {
        let mut all: Vec<(usize, usize)> = self
            .selected
            .into_iter()
            .chain(self.extra.iter().copied())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Selects region `r` of track `t` alone.
    pub fn select_only(&mut self, t: usize, r: usize) {
        self.selected = Some((t, r));
        self.extra.clear();
    }

    /// Selects exactly these regions; the first one is the primary one. Nothing when empty.
    pub fn select_many(&mut self, regions: &[(usize, usize)]) {
        self.clear_selection();
        for &x in regions {
            if self.selected.is_none() {
                self.selected = Some(x);
            } else if self.selected != Some(x) && !self.extra.contains(&x) {
                self.extra.push(x);
            }
        }
    }

    /// Sets the selection to one region, or to nothing.
    pub fn set_primary(&mut self, one: Option<(usize, usize)>) {
        match one {
            Some((t, r)) => self.select_only(t, r),
            None => self.clear_selection(),
        }
    }

    /// Selects nothing.
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.extra.clear();
        self.group_drag.clear();
    }

    /// Shift-click: adds region `r` of track `t` to the selection, or takes it out again.
    pub fn toggle(&mut self, t: usize, r: usize) {
        if self.selected == Some((t, r)) {
            // The primary one goes: the most recently added region takes its place.
            self.selected = self.extra.pop();
        } else if let Some(i) = self.extra.iter().position(|x| *x == (t, r)) {
            self.extra.remove(i);
        } else if self.selected.is_none() {
            self.selected = Some((t, r));
        } else {
            self.extra.push((t, r));
        }
    }

    /// Shift-click: extends the selection from the primary (anchored) region to the clicked
    /// one, across tracks and in region order, as Logic does. The anchor stays primary. With
    /// nothing selected, the clicked region is selected alone.
    pub fn extend_to(&mut self, p: &crate::model::Project, t: usize, r: usize) {
        let Some(anchor) = self.selected else {
            self.select_only(t, r);
            return;
        };
        if !p.tracks.get(t).is_some_and(|track| r < track.regions.len()) {
            return;
        }
        let (lo, hi) = if anchor <= (t, r) {
            (anchor, (t, r))
        } else {
            ((t, r), anchor)
        };
        let mut range = Vec::new();
        for ti in lo.0..=hi.0 {
            let Some(track) = p.tracks.get(ti) else {
                continue;
            };
            let from = if ti == lo.0 { lo.1 } else { 0 };
            let to = if ti == hi.0 {
                hi.1
            } else {
                track.regions.len().saturating_sub(1)
            };
            for ri in from..=to {
                if ri < track.regions.len() {
                    range.push((ti, ri));
                }
            }
        }
        if range.is_empty() {
            return;
        }
        self.selected = Some(anchor);
        self.extra = range.into_iter().filter(|&one| one != anchor).collect();
    }

    /// A click on a region that is already selected: it becomes the primary one and the rest of
    /// the selection stays.
    pub fn make_primary(&mut self, t: usize, r: usize) {
        if let Some(i) = self.extra.iter().position(|x| *x == (t, r)) {
            if let Some(old) = self.selected {
                self.extra[i] = old;
            } else {
                self.extra.remove(i);
            }
            self.selected = Some((t, r));
        }
    }

    /// Edit > Select All: every region of every track.
    pub fn select_all(&mut self, p: &crate::model::Project) {
        let all: Vec<(usize, usize)> = p
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(t, tr)| (0..tr.regions.len()).map(move |r| (t, r)))
            .collect();
        self.select_many(&all);
    }

    /// Every selected track, in order: the selected track and the ones picked with Shift or
    /// Command click (Track > Create Track Stack needs two or more).
    pub fn selected_tracks(&self, p: &crate::model::Project) -> Vec<usize> {
        let mut all: Vec<usize> = std::iter::once(p.selected_track)
            .chain(self.track_extra.iter().copied())
            .filter(|&t| t < p.tracks.len())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether track `i` is one of the selected tracks.
    pub fn track_selected(&self, p: &crate::model::Project, i: usize) -> bool {
        p.selected_track == i || self.track_extra.contains(&i)
    }

    /// A click on track `i`'s header, as the Mac and Logic do it: a plain click selects that track
    /// alone, Shift selects every track from the selected one to it, and Command toggles it in or
    /// out of the selection.
    pub fn click_track(
        &mut self,
        p: &mut crate::model::Project,
        i: usize,
        shift: bool,
        toggle: bool,
    ) {
        if i >= p.tracks.len() {
            return;
        }
        if shift {
            let (from, to) = (p.selected_track.min(i), p.selected_track.max(i));
            self.track_extra = (from..=to).filter(|&t| t != p.selected_track).collect();
        } else if toggle {
            if !self.track_selected(p, i) {
                self.track_extra.push(i);
            } else if i == p.selected_track {
                // The selected track goes out: the most recently picked one takes its place.
                if let Some(next) = self.track_extra.pop() {
                    p.selected_track = next;
                }
            } else {
                self.track_extra.retain(|&t| t != i);
            }
        } else {
            self.track_extra.clear();
            p.selected_track = i;
        }
    }

    /// The tool a click uses now: the Command-click tool while Command is held (Logic).
    pub fn active_tool(&self, command: bool) -> TrackTool {
        if command {
            self.cmd_tool
        } else {
            self.tool
        }
    }

    /// Picks the Left-click (`command == false`) or the Command-click tool, and keeps the
    /// choice for the next start. An automation tool shows the automation lanes it edits.
    pub fn set_tool(&mut self, command: bool, tool: TrackTool) {
        if command {
            self.cmd_tool = tool;
        } else {
            self.tool = tool;
        }
        if tool.automation() {
            self.show_auto = true;
        }
        if self.save_tools {
            crate::track_tools::ToolPrefs {
                left: self.tool,
                command: self.cmd_tool,
            }
            .save();
        }
    }

    /// Takes the tools saved last time (from then on, a change of tool is saved too).
    pub fn load_tools(&mut self) {
        let prefs = crate::track_tools::ToolPrefs::load();
        self.tool = prefs.left;
        self.cmd_tool = prefs.command;
        self.save_tools = true;
    }

    /// Forgets selected regions the project no longer has (after a delete or an undo).
    pub fn prune(&mut self, p: &crate::model::Project) {
        self.track_extra
            .retain(|&t| t < p.tracks.len() && t != p.selected_track);
        let valid = |(t, r): (usize, usize)| p.tracks.get(t).is_some_and(|tr| r < tr.regions.len());
        self.extra.retain(|x| valid(*x));
        if self.selected.is_some_and(|x| !valid(x)) {
            self.selected = None;
        }
        if self.selected.is_none() {
            self.selected = self.extra.pop();
        }
    }
}

/// The timeline zoom a new session opens at: points per bar, and the ladder of tracks.
pub const DEFAULT_BAR_W: f32 = 62.0;
/// The height of a track lane at zoom 1 (a track's own `height` multiplies it).
pub const DEFAULT_ROW_H: f32 = 46.0;

impl Default for TracksView {
    fn default() -> Self {
        Self {
            bar_w: DEFAULT_BAR_W,
            row_h: DEFAULT_ROW_H,
            show_auto: false,
            auto_drag: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            lanes_w: 1000.0,
            snap: Snap::Smart,
            drag_mode: DragMode::NoOverlap,
            tool: TrackTool::Pointer,
            cmd_tool: TrackTool::Marquee,
            save_tools: false,
            drag_tool: None,
            rect_drag: None,
            marquee: None,
            zoom_back: Vec::new(),
            rename: None,
            rename_fresh: false,
            solo_hold: None,
            shot_hover: None,
            shot_band: None,
            shot_tools_menu: false,
            shot_menu_command: false,
            shot_stretch: false,
            drop_target: None,
            shot_drag: None,
            drop_ghost: None,
            stretch_indicator: None,
            fade_drag: None,
            curve_drag: None,
            flex_drag: None,
            catch: true,
            show_tempo: false,
            show_markers: false,
            show_signatures: false,
            selected: None,
            extra: Vec::new(),
            track_extra: Vec::new(),
            track_drag: None,
            track_drop: None,
            grab_beats: 0.0,
            group_drag: Vec::new(),
            select_base: Vec::new(),
            trim_drag: None,
            stretch_trim: None,
            move_drag: false,
            press_zone: None,
            gain_drag: None,
            cycle_anchor: None,
            swipe: None,
            normalize_jobs: Vec::new(),
            shot_menu: None,
            lane_menu: None,
            tempo_jobs: Vec::new(),
            tempo_all: None,
            tempo_editor: Default::default(),
        }
    }
}

/// True when another track is soloed and `track` is not: it is silent until solo is released
/// (Logic plays only soloed tracks and greys the others' regions).
pub(crate) fn silenced_by_solo(p: &Project, track: usize) -> bool {
    p.tracks.get(track).is_some() && !p.is_soloed(track) && p.any_solo()
}

/// A region while it is being recorded.
const RECORDING_FILL: Color32 = Color32::from_rgb(86, 14, 14);

/// The outline of a selected region.
const SELECTED_EDGE: Color32 = Color32::from_rgb(176, 200, 72);

/// The ruler over a selected region is gold.
const RULER_SELECTION: Color32 = Color32::from_rgb(169, 126, 25);
const RULER_SELECTION_EDGE: Color32 = Color32::from_rgb(95, 69, 20);

/// Logic's playhead is yellow: a pale yellow line and a yellow head.
pub(crate) const PLAYHEAD_LINE: Color32 = Color32::from_rgb(214, 196, 112);
pub(crate) const PLAYHEAD_HEAD: Color32 = Color32::from_rgb(240, 206, 84);
pub(crate) const PLAYHEAD_EDGE: Color32 = Color32::from_rgb(146, 118, 30);
/// While recording the playhead turns red.
const PLAYHEAD_LINE_REC: Color32 = Color32::from_rgb(176, 42, 38);
const PLAYHEAD_HEAD_REC: Color32 = Color32::from_rgb(206, 32, 26);
const PLAYHEAD_EDGE_REC: Color32 = Color32::from_rgb(112, 16, 14);

/// The playhead's line, head and outline colours.
pub(crate) fn playhead_colors(recording: bool) -> (Color32, Color32, Color32) {
    if recording {
        (PLAYHEAD_LINE_REC, PLAYHEAD_HEAD_REC, PLAYHEAD_EDGE_REC)
    } else {
        (PLAYHEAD_LINE, PLAYHEAD_HEAD, PLAYHEAD_EDGE)
    }
}

/// Half the width of the playhead head's grab zone in the ruler.
const PLAYHEAD_GRAB: f32 = 8.0;

/// Beat under screen x `x` while dragging the playhead (never before the start of the song).
fn playhead_beat(x: f32, lanes_left: f32, scroll_x: f32, beat_px: f32) -> f64 {
    ((x - lanes_left + scroll_x) / beat_px.max(1e-3)).max(0.0) as f64
}

/// Half the height of the grab zone on a track's lower edge.
const RESIZE_GRIP: f32 = 3.0;

/// `(top, height)` of every track row in points, from the top of the first track (unscrolled):
/// the global track zoom `row_h` times each track's own height factor.
fn row_layout(p: &Project, row_h: f32, show_auto: bool) -> Vec<(f32, f32)> {
    let mut top = 0.0;
    p.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            // The tracks of a folded folder take no room (every loop below skips them).
            let h = if p.hidden_by_fold(i) {
                0.0
            } else {
                (row_h * t.height).round().max(1.0) + extra_height(t, show_auto)
            };
            let row = (top, h);
            top += h;
            row
        })
        .collect()
}

/// Index of the track row containing `y` (same origin as [`row_layout`]).
/// The gap (0..=len) a header drag at `y` would drop into: before the first row whose middle
/// is below the pointer, else after the last.
fn drop_gap(rows: &[(f32, f32)], headers: Rect, scroll_y: f32, y: f32) -> usize {
    for (i, &(top, h)) in rows.iter().enumerate() {
        if h > 0.0 && y < headers.top() + top - scroll_y + h * 0.5 {
            return i;
        }
    }
    rows.len()
}

/// Where gap `insert`'s line is drawn in the headers.
fn gap_y(rows: &[(f32, f32)], headers: Rect, scroll_y: f32, insert: usize) -> f32 {
    let y = match rows.get(insert) {
        Some(&(top, _)) => headers.top() + top - scroll_y,
        None => headers.top() + rows.last().map_or(0.0, |&(top, h)| top + h) - scroll_y,
    };
    y.clamp(headers.top(), headers.bottom())
}

fn row_at(rows: &[(f32, f32)], y: f32) -> Option<usize> {
    rows.iter().position(|&(top, h)| y >= top && y < top + h)
}

fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("tracks_area", key))
}

/// Whether the snap goes to bar lines (which is not a fixed step once signatures change).
fn snaps_to_bars(snap: Snap, beat_px: f32, beat_unit: f64) -> bool {
    match snap {
        Snap::Bar => true,
        Snap::Smart => beat_px * (beat_unit as f32) < 12.0,
        _ => false,
    }
}

/// Fade tool steps per quarter note (1/16 notes, as the Inspector's fades).
const FADE_STEPS_PER_BEAT: f64 = 4.0;

/// The fade (in quarter notes) the Fade tool sets when dragged to `at`, for a region that
/// starts at `start` and is `len` long: from its start for a fade in, from its end for a fade
/// out; in 1/16 notes and never longer than the region.
fn fade_for_drag(at: f64, start: f64, len: f64, fade_in: bool) -> f32 {
    let raw = if fade_in {
        at - start
    } else {
        start + len - at
    };
    ((raw * FADE_STEPS_PER_BEAT).round().max(0.0) / FADE_STEPS_PER_BEAT).min(len) as f32
}

/// How near (in points) the pointer must be to a Flex marker to take it.
const FLEX_GRAB_W: f32 = 6.0;

/// The Flex marker of region `r` of track `t` under screen x `x` (within [`FLEX_GRAB_W`]), and
/// the length of the sound it plays, in seconds. `full` is where the region is.
fn flex_marker_under(p: &Project, t: usize, r: usize, full: Rect, x: f32) -> Option<(usize, f64)> {
    let a = p.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    let f = a.flex.as_ref()?;
    // The scale is the length of the Flex result, not of the file it replaces: after a drag
    // the sound is longer (or shorter) than the original.
    let secs = f.length().max(1e-3);
    let per_sec = f64::from(full.width()) / secs;
    if per_sec <= 0.0 {
        return None;
    }
    let dst = f64::from(x - full.left()) / per_sec;
    crate::flex_edit::marker_near(&f.markers, dst, f64::from(FLEX_GRAB_W) / per_sec)
        .map(|i| (i, secs))
}

/// A double-click on region `r` of track `t` with Flex Time: on a marker it removes it,
/// elsewhere it adds one where the pointer is (Logic: click to add a Flex marker,
/// double-click it to remove it). The message to show when the edit changed.
fn flex_double_click(
    p: &mut Project,
    t: usize,
    r: usize,
    full: Rect,
    x: f32,
) -> Option<&'static str> {
    let a = p.tracks.get_mut(t)?.regions.get_mut(r)?.audio.as_mut()?;
    let f = a.flex.as_mut()?;
    let secs = f.length().max(1e-3);
    let per_sec = f64::from(full.width()) / secs;
    if per_sec <= 0.0 {
        return None;
    }
    let dst = (f64::from(x - full.left()) / per_sec).clamp(0.0, secs);
    if let Some(i) =
        crate::flex_edit::marker_near(&f.markers, dst, f64::from(FLEX_GRAB_W) / per_sec)
    {
        return crate::flex_edit::remove_marker(&mut f.markers, i)
            .then_some("Flex: marker removed");
    }
    let src = crate::flex_edit::source_at(&f.markers, dst);
    crate::flex_edit::add_marker(&mut f.markers, src, dst)
        .is_some()
        .then_some("Flex: marker added")
}

/// Whether region `ri` of track `ti` overlaps another region of the track.
fn overlaps_another(p: &Project, ti: usize, ri: usize) -> bool {
    let track = &p.tracks[ti];
    let (s, e) = (
        p.region_start_beats(&track.regions[ri]),
        p.region_end_beats(&track.regions[ri]),
    );
    track.regions.iter().enumerate().any(|(j, o)| {
        j != ri && p.region_start_beats(o) < e - 1e-9 && p.region_end_beats(o) > s + 1e-9
    })
}

/// Snap step in beats (quarter notes) for the current setting and zoom. `beat_px` is pixels
/// per quarter note; `beat_unit` is the signature's beat in quarter notes (0.5 in 6/8), so
/// Beat snaps to eighths in x/8 as in Logic. Divisions stay 16th notes.
pub(crate) fn snap_step(snap: Snap, beat_px: f32, beats_per_bar: f64, beat_unit: f64) -> f64 {
    match snap {
        Snap::Smart if beat_px >= 48.0 => 0.25,
        Snap::Smart if beat_px * beat_unit as f32 >= 12.0 => beat_unit,
        Snap::Smart => beats_per_bar,
        Snap::Bar => beats_per_bar,
        Snap::Beat => beat_unit,
        Snap::Division => 0.25,
        Snap::Ticks => 1.0 / 960.0,
    }
}

pub(crate) fn snap_to(b: f64, step: f64) -> f64 {
    (b / step).round() * step
}

/// Where a trim drag's edge lands, in bars counted from the song's start: the pointer's snapped
/// position, kept one snap step from the other edge. A start trim of an audio region also stops
/// where its hidden content runs out (see `region_edit::audio_start_trim`), so the edge can sit
/// to the right of where the pointer is. Also returns the content offset the start edge leaves
/// (the region's current one for anything that is not an audio start trim).
fn trim_edge(p: &Project, d: TrimDrag, pointer_beat: f64, step: f64) -> (f32, u64) {
    let min = p.beats_to_bar(step) as f32;
    let bar = p.beats_to_bar(pointer_beat.max(0.0)) as f32;
    if !d.at_start {
        return (bar.max(d.start + min), 0);
    }
    let edge = bar.min(d.end - min).max(0.0);
    let Some(region) = p.tracks.get(d.track).and_then(|t| t.regions.get(d.region)) else {
        return (edge, d.content_offset);
    };
    if region.audio.is_none() {
        return (edge, d.content_offset);
    }
    // Audio: hide the frames between the old start and the new one, and stop where there is no
    // more hidden content to reveal.
    let trim = crate::region_edit::audio_start_trim(
        p,
        region,
        p.bar_to_beats(d.start as f64),
        d.content_offset,
        p.bar_to_beats(edge as f64),
    );
    (p.beats_to_bar(trim.start_beat) as f32, trim.content_offset)
}

/// Starts an Option+trim time stretch on region `r` of track `ti` if the region can take one
/// (see [`crate::flex_edit::stretchable_len`]); returns whether the drag will stretch instead
/// of trimming. A region that plays part of its recording trims by hiding, as a plain drag
/// does, because Flex cannot be rendered for a part yet.
fn begin_stretch(p: &Project, v: &mut TracksView, ti: usize, ri: usize, option: bool) -> bool {
    if !option {
        return false;
    }
    let Some(base_len) = crate::flex_edit::stretchable_len(p, ti, ri) else {
        return false;
    };
    let flex = p.tracks[ti].regions[ri]
        .audio
        .as_ref()
        .and_then(|a| a.flex.clone());
    v.stretch_trim = Some(StretchTrim {
        track: ti,
        region: ri,
        flex,
        base_len,
    });
    true
}

/// Stretches the sound of the region being Option+trimmed to `target` seconds, keeping its
/// pitch: the region keeps a Flex edit (Logic Pro: Flex Time) and the sound itself is made in
/// the background by [`crate::flex_edit::poll`].
fn apply_stretch(p: &mut Project, v: &TracksView, ti: usize, ri: usize, target: f64) {
    let Some(st) = v
        .stretch_trim
        .as_ref()
        .filter(|s| (s.track, s.region) == (ti, ri))
    else {
        return;
    };
    let Some(a) = p
        .tracks
        .get_mut(ti)
        .and_then(|t| t.regions.get_mut(ri))
        .and_then(|r| r.audio.as_mut())
    else {
        return;
    };
    // Dragged back to where it started: the recording plays as it did, no render needed.
    if (target - st.base_len).abs() <= 1e-3 {
        a.flex = st.flex.clone();
        return;
    }
    let mut flex = match &st.flex {
        Some(f) => f.clone(),
        None => crate::flex_edit::FlexEdit::new(a.file.clone(), prowave_engine::FlexMode::Rhythmic),
    };
    flex.stretch_to(target);
    a.flex = Some(flex);
}

/// The Flex Time indicator an Option+trim draws on the edge it stretches (Logic Pro: the region
/// is time-stretched, not trimmed): the edge in the Flex green with a two-headed arrow along
/// the waveform.
fn draw_stretch_indicator(g: &Painter, full: Rect, clip: Rect, at_start: bool) {
    const FLEX: Color32 = Color32::from_rgb(0x54, 0xc8, 0x6a);
    let g = g.with_clip_rect(g.clip_rect().intersect(clip.expand(1.0)));
    let (top, bottom) = (full.top() + 2.0, full.bottom() - 2.0);
    if bottom - top < 10.0 || full.width() < 6.0 {
        return;
    }
    let x = if at_start {
        full.left() + 1.0
    } else {
        full.right() - 1.0
    };
    g.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(2.0, FLEX));
    // The two-headed arrow over the waveform: both directions of a time stretch.
    let (a, b) = if at_start {
        (x + 6.0, full.right() - 8.0)
    } else {
        (full.left() + 8.0, x - 6.0)
    };
    if b - a < 6.0 {
        return;
    }
    let y = full.top() + (full.height() * 0.66).min(full.height() - 4.0);
    g.line_segment([pos2(a, y), pos2(b, y)], Stroke::new(1.6, FLEX));
    // Heads pointing out of the region: the sound is stretched both ways.
    for (at, dir) in [(a, -1.0f32), (b, 1.0f32)] {
        g.add(Shape::convex_polygon(
            vec![
                pos2(at, y),
                pos2(at + dir * 5.0, y + 3.5),
                pos2(at + dir * 5.0, y - 3.5),
            ],
            FLEX,
            Stroke::NONE,
        ));
    }
}

// ------------------------------------------------------------------ small widgets

fn icon_button(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    key: &str,
    on: bool,
    draw: impl FnOnce(&Painter, Rect, Color32),
) -> egui::Response {
    let resp = ui.interact(rect, id(("icon", key)), Sense::click());
    if on {
        g.rect_filled(rect, 4.0, palette::palette().accent);
    } else if resp.hovered() {
        g.rect_filled(rect, 4.0, Color32::from_white_alpha(14));
    }
    draw(
        g,
        rect,
        if on {
            Color32::WHITE
        } else {
            palette::palette().text
        },
    );
    resp
}

/// Horizontal mini slider; returns the new 0..1 value.
fn mini_slider(ui: &Ui, g: &Painter, rect: Rect, key: &str, value: f32) -> f32 {
    let resp = ui.interact(
        rect.expand2(vec2(4.0, 6.0)),
        id(("slider", key)),
        Sense::click_and_drag(),
    );
    let mut v = value;
    if let Some(p) = resp.interact_pointer_pos() {
        v = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    }
    let cy = rect.center().y;
    g.line_segment(
        [pos2(rect.left(), cy), pos2(rect.right(), cy)],
        Stroke::new(2.0, Color32::from_gray(0x22)),
    );
    g.circle_filled(
        pos2(rect.left() + rect.width() * v, cy),
        5.5,
        Color32::from_gray(0xc8),
    );
    v
}

fn header_button_bg(selected_row: bool) -> Color32 {
    if selected_row {
        palette::palette().ctrl_hi
    } else {
        palette::palette().ctrl
    }
}

#[allow(clippy::too_many_arguments)]
fn header_button(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    key: (usize, &str),
    label: &str,
    on: bool,
    on_col: Color32,
    selected_row: bool,
) -> bool {
    let resp = ui.interact(rect, id(("hdrbtn", key)), Sense::click());
    if let Some(text) = crate::tooltips::button_tip(label) {
        resp.clone().on_hover_text(crate::i18n::tr(text));
    }
    g.rect_filled(
        rect,
        3.0,
        if on {
            on_col
        } else {
            header_button_bg(selected_row)
        },
    );
    if !on && palette::black() {
        // Black Mode: the board's buttons carry a hairline.
        g.rect_stroke(rect, 3.0, Stroke::new(1.0, palette::palette().hair2), StrokeKind::Inside);
    }
    let txt = if on && on_col == palette::SOLO {
        palette::SOLO_TEXT
    } else if on {
        Color32::WHITE
    } else {
        palette::palette().label
    };
    g.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(crate::fonts::LABEL),
        txt,
    );
    resp.clicked()
}

// ------------------------------------------------------------------ toolbar icons

fn draw_grid_icon(g: &Painter, r: Rect, c: Color32) {
    for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
        g.rect_filled(
            Rect::from_center_size(r.center() + vec2(dx, dy), vec2(5.0, 5.0)),
            1.0,
            c,
        );
    }
}

fn draw_list_icon(g: &Painter, r: Rect, c: Color32) {
    for i in -1..=1 {
        let y = r.center().y + i as f32 * 4.0;
        g.rect_filled(
            Rect::from_center_size(pos2(r.center().x, y), vec2(13.0, 2.4)),
            1.0,
            c,
        );
    }
}

fn draw_curve_icon(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    let pts: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            p + vec2(-7.0 + 14.0 * t, 5.0 - 10.0 * (t * t * (3.0 - 2.0 * t)))
        })
        .collect();
    g.add(Shape::line(pts, stroke(c)));
    g.circle_filled(p + vec2(-7.0, 5.0), 1.8, c);
    g.circle_filled(p + vec2(7.0, -5.0), 1.8, c);
}

fn draw_flex_icon(g: &Painter, r: Rect, c: Color32) {
    // Hourglass on its side (Flex).
    let p = r.center();
    g.add(Shape::line(
        vec![
            p + vec2(-7.0, -5.0),
            p + vec2(7.0, 5.0),
            p + vec2(7.0, -5.0),
            p + vec2(-7.0, 5.0),
            p + vec2(-7.0, -5.0),
        ],
        stroke(c),
    ));
}

fn draw_catch_icon(g: &Painter, r: Rect, c: Color32) {
    // Playhead with a follow arrow.
    let p = r.center();
    g.line_segment([p + vec2(-4.0, -7.0), p + vec2(-4.0, 7.0)], stroke(c));
    g.add(Shape::convex_polygon(
        vec![
            p + vec2(-8.0, -7.0),
            p + vec2(0.0, -7.0),
            p + vec2(-4.0, -3.0),
        ],
        c,
        Stroke::NONE,
    ));
    g.line_segment([p + vec2(-1.0, 2.0), p + vec2(6.0, 2.0)], stroke(c));
    g.add(Shape::line(
        vec![p + vec2(3.5, -0.5), p + vec2(6.5, 2.0), p + vec2(3.5, 4.5)],
        stroke(c),
    ));
}

/// Shows the pointer for a tool or a click zone: the system pointer when it has one, else the
/// drawn `icon` at `at` (the system pointer is hidden). `painted` (the layout pictures) always
/// draws it, so a picture shows the pointer too.
fn tool_cursor(
    ctx: &egui::Context,
    os: Option<egui::CursorIcon>,
    icon: (&'static [&'static [(f32, f32)]], (f32, f32)),
    at: Pos2,
    painted: bool,
) {
    if !painted {
        if let Some(c) = os {
            ctx.set_cursor_icon(c);
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
    let layer = egui::LayerId::new(egui::Order::Tooltip, id("tool_cursor"));
    crate::track_tools::draw_cursor(&ctx.layer_painter(layer), icon.0, icon.1, at);
}

fn draw_zoom_icon(g: &Painter, at: Pos2, c: Color32, vertical: bool) {
    let (a, b) = if vertical {
        (vec2(0.0, -6.0), vec2(0.0, 6.0))
    } else {
        (vec2(-6.0, 0.0), vec2(6.0, 0.0))
    };
    g.line_segment([at + a, at + b], stroke(c));
    let n = if vertical {
        vec2(2.5, 0.0)
    } else {
        vec2(0.0, 2.5)
    };
    let d = if vertical {
        vec2(0.0, 2.5)
    } else {
        vec2(2.5, 0.0)
    };
    g.add(Shape::line(
        vec![at + a + n + d, at + a, at + a - n + d],
        stroke(c),
    ));
    g.add(Shape::line(
        vec![at + b + n - d, at + b, at + b - n - d],
        stroke(c),
    ));
}

fn shortcut(ui: &Ui, mods: Modifiers, key: Key) -> String {
    ui.ctx().format_shortcut(&KeyboardShortcut::new(mods, key))
}

// ------------------------------------------------------------------ toolbar

fn toolbar(ui: &Ui, p: &mut Project, s: &mut UiState, bar: Rect, lanes_w: f32) {
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, toolbar_bg());
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;
    let (can_undo, can_redo) = (s.can_undo, s.can_redo);
    let mut undo_pick = None;
    // T opens the Left-click Tool menu (Logic), unless the keys play Musical Typing or edit.
    let tool_keys = !s.piano_focus && !s.typing.open && !ui.ctx().egui_wants_keyboard_input();
    let v = &mut s.tracks;

    // Back chevron (dim: no previous view to return to).
    let c = pos2(bar.left() + 16.0, cy);
    g.add(Shape::line(
        vec![c + vec2(3.0, -5.0), c + vec2(-2.0, 0.0), c + vec2(3.0, 5.0)],
        stroke(palette::palette().label),
    ));

    let mut x = bar.left() + 32.0;
    let sel = v.selected;
    let (edit, w) = menu_title(ui, &g, x, cy, tr("Edit"), id(("menu", "Edit")));
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(260.0);
        crate::widgets::undo_items(ui, can_undo, can_redo, &mut undo_pick);
        ui.separator();
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Cut")))
            .clicked()
        {
            crate::region_edit::cut_selected(p, v, &mut s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Copy")))
            .clicked()
        {
            crate::region_edit::copy_selected(p, v, &mut s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_paste(p, &s.region_clip),
                egui::Button::new(tr("Paste")),
            )
            .clicked()
        {
            crate::region_edit::paste_at_playhead(p, v, &s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Delete")).shortcut_text(tr("Del")),
            )
            .clicked()
        {
            delete_selected(p, v);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                p.tracks.iter().any(|t| !t.regions.is_empty()),
                egui::Button::new(tr("Select All")),
            )
            .clicked()
        {
            v.select_all(p);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_split(p, v),
                egui::Button::new(tr("Split Regions at Playhead")),
            )
            .clicked()
        {
            crate::region_edit::split_at_playhead(p, v);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_join(p, v),
                egui::Button::new(tr("Join Regions")),
            )
            .clicked()
        {
            crate::region_edit::join_selected(p, v);
            ui.close();
        }
        let rep = shortcut(ui, Modifiers::COMMAND, Key::R);
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Repeat Regions")).shortcut_text(rep),
            )
            .clicked()
        {
            repeat_selected(p, v);
            ui.close();
        }
    });
    if undo_pick.is_some() {
        s.undo_cmd = undo_pick;
    }
    let (func, w) = menu_title(ui, &g, x, cy, tr("Functions"), id(("menu", "Functions")));
    x += w + 2.0;
    egui::Popup::menu(&func).show(|ui| {
        ui.set_min_width(260.0);
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Set Locators by Regions")),
            )
            .clicked()
        {
            set_locators_by_region(p, v);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                crate::region_edit::can_quantize(p, v),
                egui::Button::new(tr("Quantize")),
            )
            .clicked()
        {
            crate::region_edit::quantize_selected(p, v);
            ui.close();
        }
        todo_item(ui, tr("Bounce in Place…"));
        todo_item(ui, tr("Convert to New Sampler Track…"));
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Move to Playhead")))
            .clicked()
        {
            crate::region_edit::move_to_playhead(p, v);
            ui.close();
        }
    });
    let (view, w) = menu_title(ui, &g, x, cy, tr("View"), id(("menu", "View")));
    x += w + 10.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(260.0);
        if ui.button(tr("Zoom to Fit")).clicked() {
            zoom_to_fit(p, v, lanes_w);
            ui.close();
        }
        if ui.button(tr("Zoom In")).clicked() {
            v.bar_w = (v.bar_w * 1.25).min(600.0);
            ui.close();
        }
        if ui.button(tr("Zoom Out")).clicked() {
            v.bar_w = (v.bar_w / 1.25).max(6.0);
            ui.close();
        }
        ui.separator();
        if ui.checkbox(&mut v.catch, tr("Catch Playhead")).clicked() {
            ui.close();
        }
        todo_item(ui, tr("Show Global Tracks"));
        if ui.button(tr("Configure Track Header…")).clicked() {
            s.track_dialog = Some(crate::track_dialogs::TrackDialog::Header);
            ui.close();
        }
    });

    // View buttons: grid (Live Loops) / list (Tracks, active).
    let r = Rect::from_center_size(pos2(x + 13.0, cy), vec2(26.0, 20.0));
    let _ = icon_button(ui, &g, r, "grid", false, draw_grid_icon);
    let r = Rect::from_center_size(pos2(x + 41.0, cy), vec2(26.0, 20.0));
    let _ = icon_button(ui, &g, r, "list", true, draw_list_icon);
    x += 66.0;
    let r = Rect::from_center_size(pos2(x + 13.0, cy), vec2(26.0, 20.0));
    if icon_button(ui, &g, r, "automation", v.show_auto, draw_curve_icon)
        .on_hover_text(tr("Show Automation"))
        .clicked()
    {
        v.show_auto = !v.show_auto;
    }
    let r = Rect::from_center_size(pos2(x + 41.0, cy), vec2(26.0, 20.0));
    let _ = icon_button(ui, &g, r, "flex", false, draw_flex_icon);
    let r = Rect::from_center_size(pos2(x + 69.0, cy), vec2(26.0, 20.0));
    if icon_button(ui, &g, r, "catch", v.catch, draw_catch_icon).clicked() {
        v.catch = !v.catch;
    }
    let left_end = x + 90.0;

    // Right-hand side, laid out from the right edge.
    // Horizontal zoom (log scale, 6..600 points per bar).
    let hz = Rect::from_min_size(pos2(bar.right() - 72.0, cy - 6.0), vec2(64.0, 12.0));
    let (lo, hi) = (6f32.ln(), 600f32.ln());
    let t = ((v.bar_w.ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let t2 = mini_slider(ui, &g, hz, "hzoom", t);
    if t2 != t {
        v.bar_w = (lo + t2 * (hi - lo)).exp();
        crate::view_prefs::remember_zoom(v.bar_w, v.row_h);
    }
    draw_zoom_icon(
        &g,
        pos2(hz.left() - 13.0, cy),
        palette::palette().text,
        false,
    );
    // Vertical zoom (track height 36..140).
    let vz = Rect::from_min_size(pos2(hz.left() - 26.0 - 54.0, cy - 6.0), vec2(54.0, 12.0));
    let t = ((v.row_h - 36.0) / (140.0 - 36.0)).clamp(0.0, 1.0);
    let t2 = mini_slider(ui, &g, vz, "vzoom", t);
    if t2 != t {
        v.row_h = 36.0 + t2 * (140.0 - 36.0);
        crate::view_prefs::remember_zoom(v.bar_w, v.row_h);
    }
    draw_zoom_icon(
        &g,
        pos2(vz.left() - 13.0, cy),
        palette::palette().text,
        true,
    );
    // What fits between the two sides; the rest is left out rather than drawn on top.
    let mut rx = vz.left() - 30.0;
    // SNAP_W and DRAG_W allow for the English "Snap:" and "Drag:"; longer translations take
    // the difference from the room left.
    let label_w = |t: &str| {
        g.layout_no_wrap(
            t.to_owned(),
            FontId::proportional(crate::fonts::CONTROL),
            palette::palette().text,
        )
        .size()
        .x
    };
    let longer = (label_w(tr("Snap:")) - label_w("Snap:")).max(0.0)
        + (label_w(tr("Drag:")) - label_w("Drag:")).max(0.0);
    let show = fit_toolbar(rx - left_end - longer);
    // Waveform zoom / fit buttons (not implemented yet: drawn dim).
    for i in 0..2 {
        if !show.wave {
            break;
        }
        let c = pos2(rx - 10.0 - i as f32 * 26.0, cy);
        g.line_segment(
            [c + vec2(-5.0, -6.0), c + vec2(-5.0, 6.0)],
            stroke(palette::palette().label),
        );
        g.line_segment(
            [c + vec2(5.0, -6.0), c + vec2(5.0, 6.0)],
            stroke(palette::palette().label),
        );
        if i == 0 {
            g.line_segment(
                [c + vec2(-3.0, 0.0), c + vec2(3.0, 0.0)],
                stroke(palette::palette().label),
            );
        } else {
            g.line_segment(
                [c + vec2(0.0, -4.0), c + vec2(0.0, 4.0)],
                stroke(palette::palette().label),
            );
        }
    }
    if show.wave {
        rx -= 62.0;
    }

    if show.drag {
        rx = drag_menu(ui, &g, v, rx, cy);
    }
    if show.snap {
        rx = snap_menu(ui, &g, v, rx, cy);
    }
    if show.tools {
        tool_menus(ui, &g, v, rx, cy, tool_keys);
    }
}

/// Which optional toolbar items are shown, given the free width between the left-hand group
/// and the zoom sliders. Logic hides toolbar items that do not fit; most useful first: Snap,
/// Drag, the two tool menus, then the waveform zoom buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ToolbarFit {
    snap: bool,
    drag: bool,
    tools: bool,
    wave: bool,
}

/// Widths (with their labels and gaps) of the optional toolbar items.
const SNAP_W: f32 = 204.0;
const DRAG_W: f32 = 160.0;
const TOOLS_W: f32 = 92.0;
/// Width of a Tool menu, and of one of its rows.
const MENU_W: f32 = 250.0;
const WAVE_W: f32 = 62.0;

fn fit_toolbar(free: f32) -> ToolbarFit {
    let mut left = free;
    let mut take = |w: f32| {
        let fits = left >= w;
        if fits {
            left -= w;
        }
        fits
    };
    let snap = take(SNAP_W);
    let drag = take(DRAG_W);
    let tools = take(TOOLS_W);
    let wave = take(WAVE_W);
    ToolbarFit {
        snap,
        drag,
        tools,
        wave,
    }
}

/// "Drag:" mode menu ending at `rx`; returns where the next item to its left ends.
fn drag_menu(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32) -> f32 {
    let drag_r = Rect::from_min_size(pos2(rx - 110.0, cy - 10.0), vec2(110.0, 20.0));
    let resp = popup_button(ui, g, drag_r, id(("popup", "drag")), v.drag_mode.label());
    egui::Popup::menu(&resp).show(|ui| {
        for m in DragMode::ALL {
            if ui.selectable_label(v.drag_mode == m, m.label()).clicked() {
                v.drag_mode = m;
                ui.close();
            }
        }
    });
    let label = g.text(
        pos2(drag_r.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        tr("Drag:"),
        FontId::proportional(12.5),
        palette::palette().label,
    );
    label.left() - 8.0
}

/// "Snap:" menu ending at `rx`; returns where the next item to its left ends.
fn snap_menu(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32) -> f32 {
    let snap_r = Rect::from_min_size(pos2(rx - 150.0, cy - 10.0), vec2(150.0, 20.0));
    let resp = popup_button(ui, g, snap_r, id(("popup", "snap")), v.snap.label());
    egui::Popup::menu(&resp).show(|ui| {
        for m in Snap::ALL {
            if ui.selectable_label(v.snap == m, m.label()).clicked() {
                v.snap = m;
                ui.close();
            }
        }
    });
    let label = g.text(
        pos2(snap_r.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        tr("Snap:"),
        FontId::proportional(12.5),
        palette::palette().label,
    );
    label.left() - 12.0
}

/// One row of a Tool menu: the tool's icon, its name and the key that picks it (Logic's
/// layout), with a check mark on the tool in use. Returns whether it was clicked.
fn tool_row(ui: &mut Ui, tool: TrackTool, current: bool) -> bool {
    // A fixed width: the key letter sits on the right edge, where a justified layout would
    // stretch the row across the whole window.
    let (rect, resp) = ui.allocate_exact_size(vec2(MENU_W, 22.0), Sense::click());
    let g = ui.painter();
    let hot = resp.hovered();
    if hot {
        g.rect_filled(rect, 4.0, palette::palette().accent);
    }
    let ink = if hot {
        Color32::WHITE
    } else {
        palette::palette().text
    };
    if current {
        let c = pos2(rect.left() + 10.0, rect.center().y);
        g.add(Shape::line(
            vec![
                c + vec2(-4.0, 0.0),
                c + vec2(-1.0, 3.5),
                c + vec2(4.5, -4.0),
            ],
            Stroke::new(1.6, ink),
        ));
    }
    crate::track_tools::draw_icon(
        g,
        tool,
        pos2(rect.left() + 32.0, rect.center().y),
        15.0,
        ink,
    );
    g.text(
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        tr(tool.name()),
        FontId::proportional(13.0),
        ink,
    );
    g.text(
        pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        tool.key().name(),
        FontId::proportional(12.0),
        if hot {
            Color32::WHITE
        } else {
            palette::palette().label
        },
    );
    resp.clicked()
}

/// The Left-click and Command-click Tool menus ending at `rx` (Logic: the two Tool menus of
/// the Tracks area). Each button shows its tool's icon. `keys`: T opens the Left-click menu
/// and, while a menu is open, a tool's letter picks it.
fn tool_menus(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32, keys: bool) {
    for (i, key) in ["tool_l", "tool_r"].iter().enumerate() {
        let command = i == 1;
        let r = Rect::from_min_size(
            pos2(rx - 40.0 - (1 - i) as f32 * 44.0, cy - 10.0),
            vec2(40.0, 20.0),
        );
        let resp = ui
            .interact(r, id(*key), Sense::click())
            .on_hover_text(if command {
                tr("Command-click Tool")
            } else {
                tr("Left-click Tool")
            });
        if resp.hovered() {
            g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
        }
        let current = v.active_tool(command);
        crate::track_tools::draw_icon(
            g,
            current,
            pos2(r.left() + 13.0, cy),
            15.0,
            palette::palette().text,
        );
        let c = pos2(r.right() - 9.0, cy + 1.0);
        g.add(Shape::line(
            vec![
                c + vec2(-3.0, -1.5),
                c + vec2(0.0, 1.5),
                c + vec2(3.0, -1.5),
            ],
            stroke(palette::palette().label),
        ));
        let popup_id = egui::Popup::default_response_id(&resp);
        let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let shot_open = (v.shot_tools_menu && !command) || (v.shot_menu_command && command);
        if shot_open
            || (!command
                && keys
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input(|k| k.modifiers.is_none() && k.key_pressed(Key::T)))
        {
            egui::Popup::open_id(ui.ctx(), popup_id);
        }
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(MENU_W);
            ui.set_max_width(MENU_W);
            ui.label(
                egui::RichText::new(if command {
                    tr("Command-click Tool")
                } else {
                    tr("Left-click Tool")
                })
                .size(11.5)
                .color(palette::palette().label),
            );
            for tool in TrackTool::ALL {
                let typed =
                    was_open && ui.input(|k| k.modifiers.is_none() && k.key_pressed(tool.key()));
                if tool_row(ui, tool, current == tool) || typed {
                    v.set_tool(command, tool);
                    ui.close();
                }
            }
        });
    }
}

// ------------------------------------------------------------------ right-click menus

/// An entry picked in one of the Tracks area's right-click menus; run once the menus are drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
enum CtxAction {
    NewTrack(TrackKind),
    ZoomToFit,
    OpenPianoRoll,
    /// A Pattern or Drummer region becomes an ordinary MIDI region.
    ConvertToMidi(usize, usize),
    /// An empty MIDI region at `bar` on `track`, opened in the Piano Roll.
    CreateMidiRegion {
        track: usize,
        bar: f32,
    },
    /// A generated Pattern region at `bar`.
    CreatePatternRegion {
        track: usize,
        bar: f32,
    },
    /// A Drummer region at `bar`.
    CreateDrummerRegion {
        track: usize,
        bar: f32,
    },
    ToggleRegionMute(usize, usize),
    ToggleReverse(usize, usize),
    ToggleTakeFolder(usize, usize),
    FlattenTakeFolder(usize, usize),
    Normalize(usize, usize),
    /// Smart Tempo: say the region's tempo (false) or make it the project's (true).
    DetectTempo(usize, usize, bool),
    /// Smart Tempo of every audio region together (multitrack).
    AdaptTempoToAll,
    SmartTempoEditor(usize, usize),
    FlexMode(usize, usize, prowave_engine::FlexMode),
    Flex(usize, usize, crate::flex_edit::Command),
    FlexRemove(usize, usize),
    RepeatRegion,
    LocatorsByRegion,
    DeleteRegion,
    CreateStack(usize),
    ReleaseStack(usize),
    ToggleMute(usize),
    ToggleSolo(usize),
    ResetHeight(usize),
    DeleteTrack(usize),
    /// Makes the track the Groove Track, or (if it is) no track.
    ToggleGrooveTrack(usize),
    ToggleFollowGroove(usize),
    /// A main-menu command (menus.rs), for the region menu's Cut / Copy / Split / Bounce…
    Menu(&'static str),
    /// MIDI region: set (or clear) its Quantize.
    Quantize(usize, usize, Option<f32>),
    /// MIDI region: add semitones to its Transpose.
    Transpose(usize, usize, i8),
}

/// What the track menu needs to know about the track that was right-clicked.
struct TrackInfo {
    i: usize,
    folder: bool,
    /// Two or more tracks are selected, so they can be made into a track stack.
    stackable: bool,
    mute: bool,
    solo: bool,
    custom_height: bool,
    last: bool,
    /// The Groove Track, and whether this track follows it (`None`: there is none).
    groove: bool,
    follow_groove: Option<bool>,
}

fn pick(ui: &mut Ui, label: &str, key: &str, action: CtxAction, picked: &mut Option<CtxAction>) {
    if ui
        .add(egui::Button::new(label).shortcut_text(key))
        .clicked()
    {
        *picked = Some(action);
    }
}

fn new_track_items(ui: &mut Ui, picked: &mut Option<CtxAction>) {
    for (label, kind) in [
        (tr("New Software Instrument Track"), TrackKind::Instrument),
        (tr("New Audio Track"), TrackKind::Audio),
        (tr("New Aux Track"), TrackKind::Aux),
        (tr("New VCA Track"), TrackKind::Vca),
        (tr("New External MIDI Track"), TrackKind::ExternalMidi),
    ] {
        pick(ui, label, "", CtxAction::NewTrack(kind), picked);
    }
}

#[allow(clippy::too_many_arguments)]
fn region_items(
    ui: &mut Ui,
    is_audio: bool,
    muted: bool,
    folder: Option<bool>,
    generated: bool,
    ti: usize,
    ri: usize,
    picked: &mut Option<CtxAction>,
) {
    // The edit commands first, as in Logic and Studio One (the main menu's own commands).
    let key = |k: Key| ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, k));
    let (kx, kc, kv, kt, kj) = (key(Key::X), key(Key::C), key(Key::V), key(Key::T), key(Key::J));
    pick(ui, tr("Cut"), &kx, CtxAction::Menu("Cut"), picked);
    pick(ui, tr("Copy"), &kc, CtxAction::Menu("Copy"), picked);
    pick(ui, tr("Paste"), &kv, CtxAction::Menu("Paste"), picked);
    ui.separator();
    pick(ui, tr("Split at Playhead"), &kt, CtxAction::Menu("Split at Playhead"), picked);
    pick(ui, tr("Join"), &kj, CtxAction::Menu("Join"), picked);
    pick(ui, tr("Bounce and Join"), "", CtxAction::Menu("Bounce and Join"), picked);
    pick(ui, tr("Bounce Regions in Place…"), "", CtxAction::Menu("Regions in Place…"), picked);
    ui.separator();
    if !is_audio && !generated {
        ui.menu_button(tr("Quantize"), |ui| {
            for (label, q) in [
                ("Off", None),
                ("1/4 Note", Some(1.0)),
                ("1/8 Note", Some(0.5)),
                ("1/16 Note", Some(0.25)),
                ("1/32 Note", Some(0.125)),
                ("1/8 Triplet", Some(1.0 / 3.0)),
                ("1/16 Triplet", Some(1.0 / 6.0)),
            ] {
                pick(ui, tr(label), "", CtxAction::Quantize(ti, ri, q), picked);
            }
        });
        ui.menu_button(tr("Transpose"), |ui| {
            for (label, st) in [("+1 Octave", 12i8), ("+1 Semitone", 1), ("−1 Semitone", -1), ("−1 Octave", -12)] {
                pick(ui, tr(label), "", CtxAction::Transpose(ti, ri, st), picked);
            }
        });
        pick(ui, tr("Export as MIDI File…"), "", CtxAction::Menu("Selection as MIDI File…"), picked);
        ui.separator();
    }
    if !is_audio {
        let open = if generated {
            tr("Open Editor")
        } else {
            tr("Open in Piano Roll")
        };
        pick(ui, open, "", CtxAction::OpenPianoRoll, picked);
        if generated {
            pick(
                ui,
                tr("Convert to MIDI Region"),
                "",
                CtxAction::ConvertToMidi(ti, ri),
                picked,
            );
        }
        ui.separator();
    }
    if let Some(open) = folder {
        let toggle = if open {
            tr("Close Take Folder")
        } else {
            tr("Open Take Folder")
        };
        pick(ui, toggle, "", CtxAction::ToggleTakeFolder(ti, ri), picked);
        pick(
            ui,
            tr("Flatten Take Folder"),
            "",
            CtxAction::FlattenTakeFolder(ti, ri),
            picked,
        );
        ui.separator();
    }
    let mute = if muted {
        tr("Unmute Region")
    } else {
        tr("Mute Region")
    };
    pick(ui, mute, "", CtxAction::ToggleRegionMute(ti, ri), picked);
    if is_audio {
        pick(
            ui,
            tr("Normalize Region Gain"),
            "",
            CtxAction::Normalize(ti, ri),
            picked,
        );
        ui.menu_button(tr("Smart Tempo"), |ui| {
            pick(
                ui,
                tr("Smart Tempo Editor…"),
                "",
                CtxAction::SmartTempoEditor(ti, ri),
                picked,
            );
            pick(
                ui,
                tr("Detect Tempo"),
                "",
                CtxAction::DetectTempo(ti, ri, false),
                picked,
            );
            pick(
                ui,
                tr("Adapt Project Tempo to Region"),
                "",
                CtxAction::DetectTempo(ti, ri, true),
                picked,
            );
            pick(
                ui,
                tr("Adapt Project Tempo to All Audio Regions"),
                "",
                CtxAction::AdaptTempoToAll,
                picked,
            );
            pick(
                ui,
                tr("Region Follows Project Tempo"),
                "",
                CtxAction::Flex(ti, ri, crate::flex_edit::Command::FollowProjectTempo),
                picked,
            );
        });
        ui.menu_button(tr("Flex Time"), |ui| {
            ui.menu_button(tr("Flex Mode"), |ui| {
                for mode in prowave_engine::FlexMode::ALL {
                    pick(
                        ui,
                        crate::flex_edit::mode_label(mode),
                        "",
                        CtxAction::FlexMode(ti, ri, mode),
                        picked,
                    );
                }
            });
            pick(
                ui,
                tr("Quantize Audio to 1/16"),
                "",
                CtxAction::Flex(ti, ri, crate::flex_edit::Command::Quantize { grid: 0.25 }),
                picked,
            );
            pick(
                ui,
                tr("Quantize Audio to 1/8"),
                "",
                CtxAction::Flex(ti, ri, crate::flex_edit::Command::Quantize { grid: 0.5 }),
                picked,
            );
            pick(
                ui,
                tr("Remove Flex Edits"),
                "",
                CtxAction::FlexRemove(ti, ri),
                picked,
            );
        });
        ui.menu_button(tr("Flex Pitch"), |ui| {
            pick(
                ui,
                tr("Correct Pitch to Key"),
                "",
                CtxAction::Flex(ti, ri, crate::flex_edit::Command::CorrectPitch),
                picked,
            );
            pick(
                ui,
                tr("Create MIDI Track from Flex Pitch"),
                "",
                CtxAction::Flex(ti, ri, crate::flex_edit::Command::MidiFromPitch),
                picked,
            );
        });
        pick(
            ui,
            tr("Reverse Region"),
            "",
            CtxAction::ToggleReverse(ti, ri),
            picked,
        );
    }
    let repeat_key = ui
        .ctx()
        .format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::R));
    pick(
        ui,
        tr("Repeat Region"),
        &repeat_key,
        CtxAction::RepeatRegion,
        picked,
    );
    pick(
        ui,
        tr("Set Locators by Region"),
        "",
        CtxAction::LocatorsByRegion,
        picked,
    );
    ui.separator();
    pick(ui, tr("Delete"), "⌫", CtxAction::DeleteRegion, picked);
}

fn track_items(ui: &mut Ui, t: &TrackInfo, picked: &mut Option<CtxAction>) {
    new_track_items(ui, picked);
    ui.separator();
    if ui
        .add_enabled(t.stackable, egui::Button::new(tr("Create Track Stack")))
        .clicked()
    {
        *picked = Some(CtxAction::CreateStack(t.i));
    }
    if t.folder {
        pick(
            ui,
            tr("Release Track Stack"),
            "",
            CtxAction::ReleaseStack(t.i),
            picked,
        );
    }
    ui.separator();
    let mute = if t.mute {
        tr("Unmute Track")
    } else {
        tr("Mute Track")
    };
    pick(ui, mute, "", CtxAction::ToggleMute(t.i), picked);
    let solo = if t.solo {
        tr("Unsolo Track")
    } else {
        tr("Solo Track")
    };
    pick(ui, solo, "", CtxAction::ToggleSolo(t.i), picked);
    if t.custom_height {
        pick(
            ui,
            tr("Reset Track Height"),
            "",
            CtxAction::ResetHeight(t.i),
            picked,
        );
    }
    ui.separator();
    let groove = if t.groove {
        tr("Clear Groove Track")
    } else {
        tr("Set as Groove Track")
    };
    pick(ui, groove, "", CtxAction::ToggleGrooveTrack(t.i), picked);
    if let Some(follows) = t.follow_groove {
        let label = if follows {
            tr("Stop Following Groove Track")
        } else {
            tr("Follow Groove Track")
        };
        pick(ui, label, "", CtxAction::ToggleFollowGroove(t.i), picked);
    }
    ui.separator();
    let delete = ui.add_enabled(!t.last, egui::Button::new(tr("Delete Track")));
    if delete.clicked() {
        *picked = Some(CtxAction::DeleteTrack(t.i));
    }
}

/// Runs a right-click menu entry.
fn apply_ctx(action: CtxAction, p: &mut Project, s: &mut UiState, lanes_w: f32) {
    let v = &mut s.tracks;
    match action {
        CtxAction::NewTrack(kind) => {
            p.add_track(kind);
        }
        CtxAction::ZoomToFit => zoom_to_fit(p, v, lanes_w),
        CtxAction::OpenPianoRoll => s.bottom = Bottom::PianoRoll,
        CtxAction::ConvertToMidi(t, r) => p.convert_to_midi_region(t, r),
        CtxAction::CreateMidiRegion { track, bar } => {
            if let Some(ri) = p.add_empty_region(track, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
                s.bottom = Bottom::PianoRoll;
            }
        }
        CtxAction::CreatePatternRegion { track, bar } => {
            if let Some(ri) = p.add_generated_region(track, false, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
                s.bottom = Bottom::PianoRoll;
            }
        }
        CtxAction::CreateDrummerRegion { track, bar } => {
            if let Some(ri) = p.add_generated_region(track, true, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
            }
        }
        CtxAction::ToggleRegionMute(t, r) => {
            if crate::region_params::toggle_mute(p, v, t, r) {
                p.song_rev += 1;
            }
        }
        CtxAction::ToggleTakeFolder(t, r) => {
            if let Some(f) = p
                .tracks
                .get_mut(t)
                .and_then(|t| t.regions.get_mut(r))
                .and_then(|r| r.folder.as_mut())
            {
                f.open = !f.open;
            }
        }
        // The comp as it is becomes an ordinary region: the other takes are let go.
        CtxAction::FlattenTakeFolder(t, r) => {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                region.folder = None;
            }
        }
        CtxAction::ToggleReverse(t, r) => {
            // The region menu's Reverse is a parameter edit like Mute: the selection follows
            // the clicked region (a single unselected region is edited alone).
            if crate::region_params::toggle_reverse(p, v, t, r) {
                p.song_rev += 1;
            }
        }
        CtxAction::Normalize(t, r) => start_normalize(p, s, t, r),
        CtxAction::DetectTempo(t, r, adapt) => crate::smart_tempo::start(p, s, t, r, adapt),
        CtxAction::AdaptTempoToAll => crate::smart_tempo::start_all(p, s),
        CtxAction::ToggleGrooveTrack(i) => {
            let was = p.tracks.get(i).is_some_and(|t| t.params.groove);
            crate::groove::set_groove_track(p, (!was).then_some(i));
        }
        CtxAction::ToggleFollowGroove(i) => {
            if let Some(t) = p.tracks.get_mut(i) {
                t.params.follow_groove = !t.params.follow_groove;
                p.song_rev += 1;
            }
        }
        CtxAction::SmartTempoEditor(t, r) => crate::smart_tempo::open_editor(p, s, t, r),
        CtxAction::FlexMode(t, r, mode) => {
            crate::flex_edit::set_mode(p, t, r, mode);
            p.song_rev += 1;
        }
        CtxAction::Flex(t, r, command) => crate::flex_edit::start(p, s, t, r, command),
        CtxAction::FlexRemove(t, r) => s.flex.remove_later(t, r),
        CtxAction::RepeatRegion => repeat_selected(p, v),
        CtxAction::LocatorsByRegion => set_locators_by_region(p, v),
        CtxAction::DeleteRegion => delete_selected(p, v),
        CtxAction::Menu(label) => crate::menus::apply(label, p, s),
        CtxAction::Quantize(t, r, q) => {
            if let Some(reg) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                reg.params.quantize = q;
                p.song_rev += 1;
            }
        }
        CtxAction::Transpose(t, r, st) => {
            if let Some(reg) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                reg.params.transpose = reg.params.transpose.saturating_add(st).clamp(-96, 96);
                p.song_rev += 1;
            }
        }
        CtxAction::CreateStack(_) => s.stack_dialog.open(),
        CtxAction::ReleaseStack(i) => {
            if p.release_track_stack(i) {
                forget_track_indexes(s);
            }
        }
        CtxAction::ToggleMute(i) => {
            let mute = !p.tracks[i].mute;
            p.set_folder_flags(i, Some(mute), None);
        }
        CtxAction::ToggleSolo(i) => {
            let solo = !p.tracks[i].solo;
            p.set_folder_flags(i, None, Some(solo));
        }
        CtxAction::ResetHeight(i) => p.tracks[i].height = 1.0,
        CtxAction::DeleteTrack(i) => {
            if p.delete_track(i) {
                forget_track_indexes(s);
            }
        }
    }
}

/// Logic's Normalize Region Gain: finds the region's loudest sample on a background thread,
/// then [`poll_normalize`] sets the gain that brings it to 0 dBFS. The file is not changed.
fn start_normalize(p: &Project, s: &mut UiState, track: usize, region: usize) {
    let Some(audio) = p
        .tracks
        .get(track)
        .and_then(|t| t.regions.get(region))
        .and_then(|r| r.audio.as_ref())
    else {
        s.status = Some(tr("Normalize: this region has no recorded audio").into());
        return;
    };
    // The loudest sample is looked for in the whole file, which a piece does not play.
    if p.tracks[track].regions[region].audio_plays_part() {
        s.status = Some(tr("This region plays only part of its recording, which this command cannot handle yet").into());
        return;
    }
    let jobs = &mut s.tracks.normalize_jobs;
    if jobs.iter().any(|j| (j.track, j.region) == (track, region)) {
        return;
    }
    let file = audio.file.clone();
    let path = file.path.clone();
    let (tx, result) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-normalize".into())
        .spawn(move || {
            let peak = prowave_engine::peak_of(&file).map_err(|e| e.to_string());
            let _ = tx.send(peak);
        });
    match spawned {
        Ok(_) => {
            jobs.push(NormalizeJob {
                track,
                region,
                path,
                result,
            });
            s.status = Some(tr("Normalizing…").into());
        }
        Err(e) => s.status = Some(format!("cannot start the normalize scan: {e}")),
    }
}

/// Applies the Normalize Region Gain scans that have finished. Call once per frame.
pub fn poll_normalize(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    use std::sync::mpsc::TryRecvError;
    if s.tracks.normalize_jobs.is_empty() {
        return;
    }
    let mut finished = Vec::new();
    let mut message = None;
    s.tracks
        .normalize_jobs
        .retain(|job| match job.result.try_recv() {
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
            Ok(peak) => {
                finished.push((job.track, job.region, job.path.clone(), peak));
                false
            }
        });
    for (track, region, path, peak) in finished {
        // The project may have changed while the file was being read.
        let Some(r) = p
            .tracks
            .get_mut(track)
            .and_then(|t| t.regions.get_mut(region))
            .filter(|r| r.audio.as_ref().is_some_and(|a| a.file.path == path))
        else {
            continue;
        };
        match peak {
            Ok(peak) => match crate::model::RegionParams::normalize_gain(peak) {
                Some(gain) => r.params.gain_db = gain,
                None => message = Some(tr("Normalize: the region is silent").to_string()),
            },
            Err(e) => {
                message = Some(trf("Normalize: cannot read {}: {}", &[&path.display(), &e]));
            }
        }
    }
    if s.tracks.normalize_jobs.is_empty() {
        // Clears "Normalizing…" (or shows what went wrong).
        s.status = message;
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// Track numbers shifted, so a remembered region or note selection may point at another track.
fn forget_track_indexes(s: &mut UiState) {
    s.tracks.clear_selection();
    s.tracks.track_extra.clear();
    s.piano.selected.clear();
}

// ------------------------------------------------------------------ actions

pub(crate) fn delete_selected(p: &mut Project, v: &mut TracksView) {
    let mut sel = v.selection();
    if sel.is_empty() {
        return;
    }
    // Highest index first on each track, so the ones still to go keep their numbers.
    sel.sort_unstable();
    sel.reverse();
    for (t, r) in sel {
        if let Some(track) = p.tracks.get_mut(t) {
            if r < track.regions.len() {
                track.regions.remove(r);
            }
        }
    }
    v.clear_selection();
    p.song_rev += 1;
}

fn repeat_selected(p: &mut Project, v: &mut TracksView) {
    let mut made = Vec::new();
    for (t, r) in v.selection() {
        let Some(src) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)).cloned() else {
            continue;
        };
        let track = &mut p.tracks[t];
        track.regions.push(Region {
            start_bar: src.start_bar + src.len_bars,
            ..src
        });
        made.push((t, track.regions.len() - 1));
    }
    if !made.is_empty() {
        v.select_many(&made);
        p.song_rev += 1;
    }
}

fn set_locators_by_region(p: &mut Project, v: &TracksView) {
    // The span from the start of the first selected region to the end of the last one.
    let span = v
        .selection()
        .into_iter()
        .filter_map(|(t, r)| p.tracks.get(t)?.regions.get(r))
        .map(|reg| (p.region_start_beats(reg), p.region_end_beats(reg)))
        .fold(None, |acc: Option<(f64, f64)>, (s, e)| match acc {
            None => Some((s, e)),
            Some((a, b)) => Some((a.min(s), b.max(e))),
        });
    if let Some((start, end)) = span {
        p.cycle_start = start;
        p.cycle_end = end;
        p.cycle = true;
    }
}

pub(crate) fn zoom_to_fit(p: &Project, v: &mut TracksView, lanes_w: f32) {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| r.start_bar - 1.0 + r.len_bars)
        .fold(0.0f32, f32::max);
    if end > 0.0 {
        v.bar_w = ((lanes_w - 20.0) / end).clamp(6.0, 600.0);
        v.scroll_x = 0.0;
    }
}

// ------------------------------------------------------------------ drawing

/// The body colour of a region. Logic draws regions deeper than the track colour; these four
/// were measured from Logic Pro itself (yellow is estimated from the others).
const LOGIC_REGION_COLORS: [([u8; 3], [u8; 3]); 4] = [
    ([0x4e, 0xb0, 0x4a], [43, 150, 53]),
    ([0x3f, 0x5f, 0xc0], [60, 102, 176]),
    ([0xd9, 0xaa, 0x2a], [196, 158, 26]),
    ([0x7a, 0x4f, 0xc0], [97, 63, 175]),
];

/// A selected region keeps its colour but gets deeper and more saturated (Logic: a green
/// region goes from 43, 150, 53 to 15, 136, 29).
fn selected_fill(c: Color32) -> Color32 {
    let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
    let lum = 0.3 * r + 0.59 * g + 0.11 * b;
    let k = |v: f32| ((lum + (v - lum) * 1.45) * 0.8).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(k(r), k(g), k(b))
}

fn region_fill(c: Color32) -> Color32 {
    if let Some((_, [r, g, b])) = LOGIC_REGION_COLORS
        .iter()
        .find(|(track, _)| *track == [c.r(), c.g(), c.b()])
    {
        return Color32::from_rgb(*r, *g, *b);
    }
    // Any other colour gets the same kind of darkening.
    let ch = |v: u8| v as f32 * 0.72;
    let (r, g, b) = (ch(c.r()), ch(c.g()), ch(c.b()));
    let lum = 0.3 * r + 0.59 * g + 0.11 * b;
    let sat = |v: f32| (lum + (v - lum) * 1.1).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(sat(r), sat(g), sat(b))
}

// ------------------------------------------------------------------ take folders

/// Height of one take's row in an opened take folder.
const TAKE_ROW_H: f32 = 22.0;
/// The yellow header of a take folder.
const FOLDER_HEAD_H: f32 = 14.0;
/// Logic's take folder header is yellow.
const FOLDER_YELLOW: Color32 = Color32::from_rgb(253, 197, 0);

/// Extra height a track's row needs for its opened take folders (one row per take).
/// Height of a track's automation subtracks (Logic: under the track while automation is shown
/// and the track's disclosure triangle is open).
const SUB_LANE_H: f32 = 44.0;
fn sub_lanes_height(t: &Track, show_auto: bool) -> f32 {
    if show_auto && t.auto.sub_open && !t.is_stack_parent() {
        t.auto.sub_lanes.len() as f32 * SUB_LANE_H
    } else {
        0.0
    }
}

/// What a track has under its own row: open take folders, then automation subtracks.
fn extra_height(t: &Track, show_auto: bool) -> f32 {
    take_rows_height(t) + sub_lanes_height(t, show_auto)
}

fn take_rows_height(t: &Track) -> f32 {
    t.regions
        .iter()
        .filter_map(|r| r.folder.as_ref())
        .filter(|f| f.open)
        .map(|f| f.takes.len() as f32 * TAKE_ROW_H)
        .fold(0.0, f32::max)
}

/// The triangle that opens and closes a take folder, at the left of its header.
fn folder_toggle_rect(full: Rect) -> Rect {
    Rect::from_min_size(full.min, vec2(16.0, FOLDER_HEAD_H))
}

/// The row of take number `take` (0 = first take) in an opened folder: the latest take is on
/// top, as in Logic. `full` is the folder's own rectangle.
fn take_row_rect(full: Rect, takes: usize, take: usize) -> Rect {
    let k = takes - 1 - take;
    Rect::from_min_size(
        pos2(full.left(), full.bottom() + 1.0 + k as f32 * TAKE_ROW_H),
        vec2(full.width(), TAKE_ROW_H - 2.0),
    )
}

/// Thin note lines (pitch up, time right) of `notes` in `inner`, clipped to `clip`.
#[allow(clippy::too_many_arguments)]
fn draw_note_lines<'a>(
    g: &Painter,
    inner: Rect,
    left: f32,
    beat_px: f32,
    notes: impl Iterator<Item = &'a crate::model::Note>,
    lo: f32,
    hi: f32,
    ink: Color32,
) {
    let step = (2.0f32).min((inner.height() - 4.0) / (hi - lo).max(1.0));
    let mid = (lo + hi) / 2.0;
    for n in notes {
        let nx = left + n.start * beat_px;
        if nx > inner.right() || nx + n.len * beat_px < inner.left() {
            continue;
        }
        let ny = inner.center().y - (n.pitch as f32 - mid) * step;
        let nr = Rect::from_min_max(
            pos2(nx.max(inner.left()), ny - 0.75),
            pos2(
                (nx + (n.len * beat_px).max(2.0)).min(inner.right()),
                ny + 0.75,
            ),
        );
        g.rect_filled(nr, 0.0, ink);
    }
}

/// A take folder as Logic draws it: a yellow header with the name and a triangle, and under
/// it the comp, the stretches of the takes that play, side by side with thin lines between.
/// Opened, a row for each take follows, the stretches the comp uses lit in the region colour.
#[allow(clippy::too_many_arguments)]
fn draw_take_folder(
    g: &Painter,
    full: Rect,
    track: &Track,
    region: &Region,
    folder: &crate::model::TakeFolder,
    beat_px: f32,
    selected: bool,
    silenced: bool,
) {
    let base = if region.params.mute {
        Color32::from_gray(0x6a)
    } else {
        track.color
    };
    let fill = if silenced {
        Color32::from_rgb(0x2e, 0x2e, 0x30)
    } else if selected {
        selected_fill(region_fill(base))
    } else {
        region_fill(base)
    };
    let ink = if silenced {
        Color32::from_gray(0x8c)
    } else {
        fill.lerp_to_gamma(Color32::WHITE, if selected { 0.75 } else { 0.6 })
    };
    let head_h = FOLDER_HEAD_H.min(full.height() * 0.4);
    let round = 4;
    let body = Rect::from_min_max(pos2(full.left(), full.top() + head_h), full.max);
    // The comp: one block per stretch, rounded at the ends of the folder only.
    let last = folder.comp.len().saturating_sub(1);
    for (i, seg) in folder.comp.iter().enumerate() {
        let x0 = (full.left() + seg.start * beat_px).max(full.left());
        let x1 = (full.left() + seg.end * beat_px).min(full.right());
        if x1 <= x0 {
            continue;
        }
        g.rect_filled(
            Rect::from_min_max(pos2(x0, body.top()), pos2(x1, body.bottom())),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: if i == 0 { round } else { 0 },
                se: if i == last { round } else { 0 },
            },
            fill,
        );
    }
    // The header.
    let head = Rect::from_min_size(full.min, vec2(full.width(), head_h));
    let head_fill = if silenced {
        Color32::from_gray(0x70)
    } else {
        FOLDER_YELLOW
    };
    g.rect_filled(
        head,
        egui::CornerRadius {
            nw: round,
            ne: round,
            sw: 0,
            se: 0,
        },
        head_fill,
    );
    let dark = Color32::from_rgb(40, 30, 0);
    // The triangle: pointing right when closed, down when opened.
    let c = pos2(full.left() + 8.0, head.center().y);
    let tri = if folder.open {
        vec![
            c + vec2(-3.5, -2.0),
            c + vec2(3.5, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -3.5),
            c + vec2(-2.0, 3.5),
            c + vec2(3.0, 0.0),
        ]
    };
    g.add(Shape::convex_polygon(tri, dark, Stroke::NONE));
    g.text(
        head.left_center() + vec2(16.0, 0.0),
        Align2::LEFT_CENTER,
        &region.name,
        FontId::proportional(10.5),
        dark,
    );
    // Where one stretch gives way to the next: a notch in the header and a line below it.
    for seg in folder.comp.iter().skip(1) {
        let x = full.left() + seg.start * beat_px;
        if x <= full.left() || x >= full.right() {
            continue;
        }
        g.line_segment(
            [pos2(x, head.bottom() - 4.0), pos2(x, head.bottom())],
            Stroke::new(1.0, dark),
        );
        g.line_segment(
            [pos2(x, body.top()), pos2(x, body.bottom())],
            Stroke::new(1.0, Color32::from_black_alpha(150)),
        );
    }
    // What the comp plays.
    let (lo, hi) = pitch_range(&region.notes);
    let inner = Rect::from_min_max(
        pos2(body.left(), body.top() + 2.0),
        body.max - vec2(0.0, 2.0),
    );
    draw_note_lines(
        g,
        inner,
        full.left(),
        beat_px,
        region.notes.iter(),
        lo,
        hi,
        ink,
    );
    let border = if selected {
        SELECTED_EDGE
    } else {
        Color32::from_black_alpha(110)
    };
    g.rect_stroke(
        full,
        egui::CornerRadius::same(round),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    // The takes, newest on top.
    if folder.open {
        for (take_idx, take) in folder.takes.iter().enumerate() {
            let row = take_row_rect(full, folder.takes.len(), take_idx);
            g.rect_filled(row, 3.0, Color32::from_gray(0x3a));
            let row_inner =
                Rect::from_min_max(pos2(row.left(), row.top() + 2.0), row.max - vec2(0.0, 2.0));
            let (lo, hi) = pitch_range(&take.notes);
            // The stretches of this take that the comp plays are lit.
            for seg in folder.comp.iter().filter(|s| s.take == take_idx) {
                let x0 = (full.left() + seg.start * beat_px).max(full.left());
                let x1 = (full.left() + seg.end * beat_px).min(full.right());
                if x1 > x0 {
                    g.rect_filled(
                        Rect::from_min_max(pos2(x0, row.top()), pos2(x1, row.bottom())),
                        3.0,
                        fill,
                    );
                }
            }
            let used = |start: f32| {
                folder
                    .comp
                    .iter()
                    .any(|s| s.take == take_idx && start >= s.start && start < s.end)
            };
            draw_note_lines(
                g,
                row_inner,
                full.left(),
                beat_px,
                take.notes.iter().filter(|n| used(n.start)),
                lo,
                hi,
                ink,
            );
            draw_note_lines(
                g,
                row_inner,
                full.left(),
                beat_px,
                take.notes.iter().filter(|n| !used(n.start)),
                lo,
                hi,
                Color32::from_gray(0x86),
            );
            g.text(
                row.left_top() + vec2(5.0, 1.0),
                Align2::LEFT_TOP,
                trf("Take {}", &[&(take_idx + 1)]),
                FontId::proportional(9.5),
                Color32::from_white_alpha(200),
            );
        }
    }
}

/// Lowest and highest pitch of `notes` (a default span when there are none).
fn pitch_range(notes: &[crate::model::Note]) -> (f32, f32) {
    let lo = notes.iter().map(|n| n.pitch).min().unwrap_or(48) as f32;
    let hi = notes.iter().map(|n| n.pitch).max().unwrap_or(72) as f32;
    (lo, hi)
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn draw_region(
    g: &Painter,
    rr: Rect,
    full: Rect,
    p: &Project,
    track: &Track,
    region: &Region,
    fades: (f32, f32),
    beat_px: f32,
    tempo: &prowave_engine::TempoMap,
    selected: bool,
    recording: bool,
    silenced: bool,
    seed: u32,
) {
    // Muted regions are drawn grey, like Logic.
    let base = if region.params.mute {
        Color32::from_gray(0x6a)
    } else {
        track.color
    };
    // The design's region body: the track colour at `region_a`, its header strip at `region_h`
    // (handoff §1 and §2), drawn with alpha so the lane shows through.
    let pal = palette::palette();
    let alpha =
        |a: f32| Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), (a * 255.0) as u8);
    let body = if recording {
        // The region being recorded is red until the recording stops.
        RECORDING_FILL
    } else if silenced {
        // Another track is soloed: dark grey body, grey content, name in the track colour.
        Color32::from_rgb(0x2e, 0x2e, 0x30)
            .lerp_to_gamma(Color32::WHITE, if selected { 0.06 } else { 0.0 })
    } else {
        alpha(pal.region_a)
    };
    g.rect_filled(rr, 5.0, body);
    let head_h = 13.0f32.min(rr.height() * 0.4);
    let head = Rect::from_min_size(rr.min, vec2(rr.width(), head_h));
    g.rect_filled(
        head,
        egui::CornerRadius {
            nw: 5,
            ne: 5,
            sw: 0,
            se: 0,
        },
        if silenced {
            body.lerp_to_gamma(Color32::WHITE, 0.03)
        } else {
            alpha(pal.region_h)
        },
    );
    let name_color = if silenced { pal.text } else { pal.region_txt };
    if let Some(generated) = &region.generated {
        if head.width() > 44.0 {
            draw_generated_mark(
                g,
                head,
                matches!(generated.source, crate::model::Generator::Drummer(_)),
                name_color,
            );
        }
    }
    g.text(
        head.left_center() + vec2(5.0, 0.0),
        Align2::LEFT_CENTER,
        &region.name,
        FontId::proportional(9.5),
        name_color,
    );
    let inner = Rect::from_min_max(
        pos2(rr.left(), head.bottom() + 2.0),
        rr.max - vec2(0.0, 2.0),
    );
    // A Flex edit: its mode in the corner of the name bar and its markers over the waveform.
    if let Some(f) = region.audio.as_ref().and_then(|a| a.flex.as_ref()) {
        if head.width() > 90.0 {
            let mark = if f.pitch.is_empty() {
                crate::flex_edit::mode_label(f.mode).to_string()
            } else {
                format!("{} ♪", crate::flex_edit::mode_label(f.mode))
            };
            g.text(
                head.right_center() - vec2(5.0, 0.0),
                Align2::RIGHT_CENTER,
                mark,
                FontId::proportional(9.5),
                name_color,
            );
        }
        // Markers are placed on the result's length, as the pointer is mapped to it.
        let secs = f.length().max(1e-3);
        for m in &f.markers {
            let x = full.left() + (m.dst / secs) as f32 * full.width();
            if x > inner.left() && x < inner.right() {
                g.line_segment(
                    [pos2(x, inner.top()), pos2(x, inner.bottom())],
                    Stroke::new(1.0, Color32::from_rgb(0xff, 0xb0, 0x30).gamma_multiply(0.7)),
                );
            }
        }
    }
    let ink = if recording {
        Color32::from_rgb(236, 152, 155)
    } else if silenced {
        Color32::from_gray(0x8c)
    } else if palette::light() {
        // Light palette: the content is ink-dark over the pale tint.
        palette::mix_over(base, 0.9, Color32::BLACK)
    } else if palette::black() {
        // Black Mode: the waveform and notes in a light tint of the track colour (the board).
        base.lerp_to_gamma(Color32::WHITE, 0.45)
    } else {
        // Dark palettes: the content is pale (handoff: the waveform at 62 %).
        palette::palette().text.gamma_multiply(0.72)
    };
    let edit = region.audio.is_some() || track.kind == TrackKind::Audio;
    if let Some(peaks) = region.audio.as_ref().and_then(|a| a.peaks.get()) {
        let gain = 10f32.powf(region.params.gain_db / 20.0);
        if let (Some(a), Some((_, part_len))) = (&region.audio, region.audio_part()) {
            // The region's sound is cut at the region's end (an end trim hides the rest of the
            // file): draw only what the stream plays.
            let played = crate::engine_sync::audio_span_in(tempo, p, region)
                .and_then(|span| span.len)
                .unwrap_or(part_len)
                .min(part_len);
            draw_waveform(
                g,
                inner,
                full,
                region.audio_peaks_part(peaks),
                part_len,
                played,
                p.region_start_beats(region),
                a.file.sample_rate,
                tempo,
                beat_px,
                gain,
                region.params.reverse,
                ink,
            );
        }
    } else if region.audio.is_some() {
        g.line_segment(
            [
                pos2(inner.left(), inner.center().y),
                pos2(inner.right(), inner.center().y),
            ],
            Stroke::new(1.0, ink),
        );
    } else if track.kind == TrackKind::Audio {
        fake_waveform(g, inner, full.left(), beat_px, ink, seed);
    } else if !region.notes.is_empty() {
        let lo = region.notes.iter().map(|n| n.pitch).min().unwrap_or(48) as f32;
        let hi = region.notes.iter().map(|n| n.pitch).max().unwrap_or(72) as f32;
        // Logic keeps a fixed, small step per semitone and centres the notes in the region.
        let step = (2.0f32).min((inner.height() - 4.0) / (hi - lo).max(1.0));
        let mid = (lo + hi) / 2.0;
        for n in &region.notes {
            let nx = full.left() + n.start * beat_px;
            if nx > inner.right() || nx + n.len * beat_px < inner.left() {
                continue;
            }
            let ny = inner.center().y - (n.pitch as f32 - mid) * step;
            let nr = Rect::from_min_max(
                pos2(nx.max(inner.left()), ny - 0.75),
                pos2(
                    (nx + (n.len * beat_px).max(2.0)).min(inner.right()),
                    ny + 0.75,
                ),
            );
            g.rect_filled(nr, 0.0, ink);
        }
    }
    if edit {
        draw_fades(g, rr, inner, full, region, fades, beat_px);
    }
    let border = if recording {
        Color32::from_rgb(120, 22, 22)
    } else if selected {
        // The selected regions' outline is the palette's text ink (bright in the dark
        // palettes, dark in Light), so a multi-selection reads at a glance.
        palette::palette().text
    } else if silenced {
        Color32::from_gray(0x44)
    } else {
        alpha(0.55)
    };
    g.rect_stroke(
        rr,
        5.0,
        Stroke::new(if selected && !recording { 1.6 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
}

/// A rubber band over the lanes: the rectangle a drag draws. A selection band (`selecting`)
/// is tinted with the palette's accent so the regions it touches stand out against the lanes
/// in both the dark and the light palette; the time Marquee and the Zoom tool keep the light
/// grey band.
fn draw_rubber_band(g: &Painter, rect: Rect, selecting: bool) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let (fill, stroke) = if selecting {
        let accent = palette::palette().accent;
        (
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 42),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 235),
        )
    } else {
        (
            Color32::from_white_alpha(30),
            Color32::from_white_alpha(200),
        )
    };
    g.rect_filled(rect, 0.0, fill);
    g.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
}

/// A small mark at the right of a region's header that tells a Drummer region (a drum with
/// its sticks) from a Pattern region (a grid of steps).
fn draw_generated_mark(g: &Painter, head: Rect, drummer: bool, color: Color32) {
    let c = pos2(head.right() - 10.0, head.center().y);
    let stroke = Stroke::new(1.0, color);
    if drummer {
        g.rect_stroke(
            Rect::from_center_size(c + vec2(0.0, 1.5), vec2(8.0, 4.5)),
            1.0,
            stroke,
            StrokeKind::Middle,
        );
        g.line_segment([c + vec2(-4.0, -2.0), c + vec2(-1.0, -4.5)], stroke);
        g.line_segment([c + vec2(4.0, -2.0), c + vec2(1.0, -4.5)], stroke);
    } else {
        for row in 0..2 {
            for col in 0..3 {
                let at = c + vec2(col as f32 * 3.6 - 3.6, row as f32 * 3.6 - 1.8);
                g.rect_filled(Rect::from_center_size(at, vec2(2.6, 2.6)), 0.5, color);
            }
        }
    }
}

/// Height (0.3..1.0) of a demo audio track's pseudo-waveform `beats` into its region. It
/// depends only on the position in the region, so the waveform moves with the region when the
/// view scrolls or zooms.
fn fake_level(seed: u32, beats: f32) -> f32 {
    let step = (beats * 16.0).floor() as u32;
    let mut s = seed ^ step.wrapping_mul(0x9e37_79b9);
    s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    s ^= s >> 15;
    s = s.wrapping_mul(0x2c1b_3c6d);
    s ^= s >> 12;
    ((beats * 1.6).sin().abs() * 0.6 + 0.3) * ((s >> 24) as f32 / 255.0 * 0.6 + 0.4)
}

/// Demo audio tracks without a file get a stable pseudo-waveform. `rect` is the visible part
/// of the region; `x0` is where the whole region starts on screen.
fn fake_waveform(g: &Painter, rect: Rect, x0: f32, beat_px: f32, col: Color32, seed: u32) {
    let mid = rect.center().y;
    // Start on the same 2-px grid as the region's left edge, so columns do not shimmer.
    let mut x = x0 + ((rect.left() - x0) / 2.0).floor().max(0.0) * 2.0;
    while x < rect.right() {
        let h = fake_level(seed, (x - x0) / beat_px.max(1e-3)) * rect.height() * 0.45;
        g.line_segment([pos2(x, mid - h), pos2(x, mid + h)], Stroke::new(1.0, col));
        x += 2.0;
    }
}

/// Real waveform from min/max peaks. `x0`/`full_w` describe the unclipped region.
/// Shades what the region's fades take away: a triangle from the region's start up to where
/// the fade in ends, and one down to the region's end for the fade out, with the curve's line.
fn draw_fades(
    g: &Painter,
    rr: Rect,
    inner: Rect,
    full: Rect,
    region: &Region,
    (fin, fout): (f32, f32),
    beat_px: f32,
) {
    if fin <= 0.0 && fout <= 0.0 {
        return;
    }
    let g = g.with_clip_rect(g.clip_rect().intersect(rr));
    let shade = Color32::from_black_alpha(110);
    let line = Stroke::new(1.2, Color32::from_white_alpha(220));
    let curve = |x: f32| match region.params.fade_curve {
        prowave_engine::FadeCurve::Linear => x,
        prowave_engine::FadeCurve::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
        prowave_engine::FadeCurve::SCurve => x * x * (3.0 - 2.0 * x),
    };
    // `x0` where the fade is silent, `x1` where it reaches full level.
    let fade = |x0: f32, x1: f32| {
        const STEPS: usize = 16;
        let pts: Vec<Pos2> = (0..=STEPS)
            .map(|k| {
                let t = k as f32 / STEPS as f32;
                let y = inner.bottom() - curve(t) * inner.height();
                pos2(x0 + (x1 - x0) * t, y)
            })
            .collect();
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            g.add(Shape::convex_polygon(
                vec![pos2(a.x, inner.top()), pos2(b.x, inner.top()), b, a],
                shade,
                Stroke::NONE,
            ));
        }
        g.add(Shape::line(pts, line));
    };
    if fin > 0.0 {
        fade(full.left(), full.left() + fin * beat_px);
    }
    if fout > 0.0 {
        fade(full.right(), full.right() - fout * beat_px);
    }
}

/// Draws a recorded waveform: `full_x` is the left edge and width of the whole region on
/// screen, `gain` its region gain (linear) and `reverse` plays it back to front.
/// How tall a waveform sample of size `a` (0 to 1, or more when the region is boosted) is
/// drawn, as a fraction of the full height: a soft logarithmic curve, so a quiet recording (a
/// microphone peaks at 0.05 to 0.2) shows its shape instead of a flat line, while silence stays
/// a line and full scale stays full height. It only changes the picture, never the audio.
pub(crate) fn display_amp(a: f32) -> f32 {
    const K: f32 = 40.0;
    if !a.is_finite() {
        return 0.0;
    }
    let m = a.abs().min(4.0);
    (1.0 + K * m).ln() / (1.0 + K).ln() * a.signum()
}

/// Draws an audio region's waveform at its true time scale (Logic Pro: the waveform under the
/// region sits where the recording does, and a trimmed region shows only the part it plays).
///
/// Each column is the file frame that sounds at its time on the timeline — through the tempo
/// map, so a tempo change inside the region is drawn where it is heard — and the wave stops at
/// the region's end, or where the file does if the region runs longer. Stretching the whole
/// file's overview across the region instead (the old way) made an end trim *squeeze* the
/// waveform: the file's loud end appeared again at the cut.
// Eight pieces of state: all of them are needed to place one column, and none is a constant.
#[allow(clippy::too_many_arguments)]
fn draw_waveform(
    g: &Painter,
    body: Rect,
    full: Rect,
    peaks: &[(f32, f32)],
    part_len: u64,
    played: u64,
    start_beat: f64,
    sample_rate: u32,
    tempo: &prowave_engine::TempoMap,
    beat_px: f32,
    gain: f32,
    reverse: bool,
    col: Color32,
) {
    if peaks.is_empty() || part_len == 0 || played == 0 || beat_px <= 0.0 {
        return;
    }
    let mid = body.center().y;
    let half = body.height() * 0.48;
    let rate = f64::from(sample_rate.max(1));
    let origin = tempo.seconds_at(start_beat);
    let n = peaks.len() as u64;
    // The played frame (from the part's start) at screen x: the region plays in real time.
    let frame_at = |x: f32| -> u64 {
        let beat = start_beat + f64::from((x - full.left()) / beat_px);
        ((tempo.seconds_at(beat) - origin).max(0.0) * rate).round() as u64
    };
    let mut x = body.left().floor();
    while x < body.right() {
        let from = frame_at(x);
        if from >= played {
            break;
        }
        let to = frame_at(x + 1.0).min(played).max(from + 1);
        // The overview entries this one-point column covers, in recording order.
        let (a, b) = if reverse {
            // A reversed region plays its part from its last frame down.
            let hi = part_len - from;
            let lo = part_len - to;
            (
                (lo * n / part_len) as usize,
                ((hi * n / part_len) as usize).max(1),
            )
        } else {
            ((from * n / part_len) as usize, (to * n / part_len) as usize)
        };
        let a = a.min(peaks.len() - 1);
        let b = b.clamp(a + 1, peaks.len());
        let (lo, hi) = peaks[a..b]
            .iter()
            .fold((0f32, 0f32), |(l, h), p| (l.min(p.0), h.max(p.1)));
        let (lo, hi) = (display_amp(lo * gain), display_amp(hi * gain));
        g.line_segment(
            [
                pos2(x, mid - hi.min(1.0) * half),
                pos2(x, mid - lo.max(-1.0) * half),
            ],
            Stroke::new(1.0, col),
        );
        x += 1.0;
    }
}

/// Triangle pointing down (open) or right (folded), drawn as a shape so it needs no font glyph.
fn disclosure_triangle(g: &Painter, c: Pos2, open: bool, col: Color32) {
    let pts = if open {
        vec![
            c + vec2(-4.0, -2.5),
            c + vec2(4.0, -2.5),
            c + vec2(0.0, 3.5),
        ]
    } else {
        vec![
            c + vec2(-2.5, -4.0),
            c + vec2(-2.5, 4.0),
            c + vec2(3.5, 0.0),
        ]
    };
    g.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// A folder's M and S buttons: they set the same state on every track inside the folder.
fn folder_buttons(ui: &Ui, g: &Painter, p: &mut Project, i: usize, x: f32, y: f32, selected: bool) {
    let size = vec2(18.0, 15.0);
    let (mute, solo) = (p.tracks[i].mute, p.tracks[i].solo);
    if header_button(
        ui,
        g,
        Rect::from_min_size(pos2(x, y), size),
        (i, "m"),
        "M",
        mute,
        palette::MUTE,
        selected,
    ) {
        p.set_folder_flags(i, Some(!mute), None);
    }
    if header_button(
        ui,
        g,
        Rect::from_min_size(pos2(x + 21.0, y), size),
        (i, "s"),
        "S",
        solo,
        palette::SOLO,
        selected,
    ) {
        p.set_folder_flags(i, None, Some(!solo));
    }
}

const SLIDER_W: f32 = 58.0;
const SLIDER_H: f32 = 14.0;

/// Where 0 dB sits on a track header's volume slider (Logic puts unity about two thirds up).
const SLIDER_UNITY: f32 = 0.65;

/// Slider position (0..1) for a volume in dB (-60..+6): most of the travel is below unity,
/// the last third is the boost to +6 dB.
fn db_to_slider(db: f32) -> f32 {
    let db = db.clamp(-60.0, 6.0);
    if db >= 0.0 {
        SLIDER_UNITY + (1.0 - SLIDER_UNITY) * db / 6.0
    } else {
        SLIDER_UNITY * ((db + 60.0) / 60.0).sqrt()
    }
}

fn slider_to_db(f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    if f >= SLIDER_UNITY {
        (f - SLIDER_UNITY) / (1.0 - SLIDER_UNITY) * 6.0
    } else {
        -60.0 + 60.0 * (f / SLIDER_UNITY).powi(2)
    }
}

/// Draws track `i`'s header and returns the response of its background (for the right-click
/// menu; the buttons on it handle their own clicks).
/// The volume slider of a track header (dB, -60..+6; double-click resets to 0 dB) with the level
/// meters inside it.
fn volume_slider(
    ui: &Ui,
    g: &Painter,
    t: &mut Track,
    i: usize,
    hdr: Rect,
    peaks: (f32, f32),
    reduction: f32,
    silenced: bool,
) {
    // Volume slider (dB, -60..+6; double-click resets to 0 dB) and pan knob.
    // Logic's slider: a dark pill with a grey thumb that stays inside it.
    let sl = Rect::from_min_size(
        pos2(hdr.right() - 98.0, hdr.center().y - SLIDER_H / 2.0),
        vec2(SLIDER_W, SLIDER_H),
    );
    let travel = (sl.left() + SLIDER_H / 2.0, sl.right() - SLIDER_H / 2.0);
    let resp = ui.interact(
        sl.expand2(vec2(4.0, 6.0)),
        id(("vol", i)),
        Sense::click_and_drag(),
    );
    if let Some(pt) = resp.interact_pointer_pos() {
        let f = (pt.x - travel.0) / (travel.1 - travel.0);
        t.volume_db = slider_to_db(f.clamp(0.0, 1.0));
    }
    if resp.double_clicked() {
        t.volume_db = 0.0;
    }
    // Round 3: a slim track with the level filled in the accent up to the cap, the meters
    // as two hairlines under it, and an SSL-style cap (below).
    let pal = palette::palette();
    let track_r = Rect::from_center_size(sl.center(), vec2(sl.width(), 4.0));
    g.rect_filled(track_r, 2.0, pal.well);
    let cap_x = travel.0 + (travel.1 - travel.0) * db_to_slider(t.volume_db);
    g.rect_filled(
        Rect::from_min_max(track_r.min, pos2(cap_x, track_r.max.y)),
        2.0,
        // Black Mode: the board's green level fill; elsewhere the accent.
        if palette::black() { Color32::from_rgb(0x22, 0xc5, 0x5e) } else { pal.accent }
            .gamma_multiply(if t.mute || silenced { 0.35 } else { 0.85 }),
    );
    // Level meter inside the pill, as in Logic: two thin bars (L over R) that follow the
    // slider's own scale, green, yellow from -6 dB and red above 0 dB.
    let silent = t.mute || silenced;
    for (k, peak) in [peaks.0, peaks.1].into_iter().enumerate() {
        let db = crate::mixer::lin_to_db(peak);
        if db <= -60.0 {
            continue;
        }
        let y = sl.bottom() - 1.0 + k as f32 * 2.5;
        let x0 = sl.left() + 3.0;
        let x_at = |db: f32| x0 + (sl.right() - 3.0 - x0) * db_to_slider(db);
        let mut from = -60.0f32;
        for edge in [-6.0f32, 0.0, 6.0] {
            let to = db.min(edge);
            if to > from {
                let r = Rect::from_min_max(pos2(x_at(from), y), pos2(x_at(to), y + 1.5));
                let color = if silent {
                    Color32::from_gray(0x70)
                } else {
                    crate::mixer::meter_colour(to - 0.01)
                };
                g.rect_filled(r, 1.0, color);
            }
            from = edge;
        }
    }
    // Gain reduction beside the level meters (Pro Tools pairs the two): a thin bar that grows
    // downward from the top, orange, full scale 24 dB. Always drawn, dim at rest — a meter that
    // only appears when a compressor is inserted is a meter nobody finds.
    let gr = Rect::from_min_max(
        pos2(sl.left() - 8.0, hdr.top() + 4.0),
        pos2(sl.left() - 4.0, hdr.bottom() - 4.0),
    );
    // It has to read as a meter at rest: a dark well with a visible outline, not a dark tick
    // on a dark header (which is why it looked missing).
    g.rect_filled(gr, 2.0, Color32::from_gray(0x14));
    g.rect_stroke(
        gr,
        2.0,
        Stroke::new(1.0, Color32::from_white_alpha(28)),
        StrokeKind::Inside,
    );
    // A hairline at the top marks full scale, so an empty meter still shows where it starts.
    g.line_segment(
        [pos2(gr.left() + 1.0, gr.top() + 1.0), pos2(gr.right() - 1.0, gr.top() + 1.0)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xe6, 0xa0, 0x2a, 90)),
    );
    let pushed = reduction.max(0.0);
    if pushed > 0.05 {
        let h = crate::fx_look::GrBallistics::fraction(pushed) * gr.height();
        g.rect_filled(
            Rect::from_min_max(gr.min, pos2(gr.right(), gr.top() + h)),
            1.0,
            Color32::from_rgb(0xe6, 0xa0, 0x2a),
        );
    }
    // The number while it is pushing, so the amount is readable and not only a length.
    if pushed > 0.05 {
        g.text(
            pos2(gr.center().x - 1.0, gr.bottom() + 8.0),
            Align2::CENTER_CENTER,
            format!("-{pushed:.1}"),
            FontId::proportional(8.0),
            Color32::from_rgb(0xe6, 0xa0, 0x2a),
        );
    }
    // The cap: a small console fader cap (dark body, grip lines, white index line).
    let cap = Rect::from_center_size(pos2(cap_x, sl.center().y), vec2(9.0, SLIDER_H + 2.0));
    g.rect_filled(cap.translate(vec2(0.0, 1.0)), 2.5, Color32::from_black_alpha(110));
    g.rect_filled(cap, 2.5, Color32::from_rgb(0x2b, 0x2f, 0x37));
    g.rect_stroke(cap, 2.5, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    for dy in [-4.5f32, -2.5, 2.5, 4.5] {
        g.line_segment(
            [pos2(cap.left() + 2.0, cap.center().y + dy), pos2(cap.right() - 2.0, cap.center().y + dy)],
            Stroke::new(1.0, Color32::from_white_alpha(22)),
        );
    }
    g.line_segment(
        [pos2(cap.left() + 1.5, cap.center().y), pos2(cap.right() - 1.5, cap.center().y)],
        Stroke::new(1.5, Color32::from_gray(0xf2)),
    );
    if resp.hovered() || resp.dragged() {
        g.text(
            pos2(sl.center().x, sl.top() - 5.0),
            Align2::CENTER_CENTER,
            format!("{:+.1} dB", t.volume_db),
            FontId::monospace(8.5),
            pal.text,
        );
    }
}

/// The pan knob of a track header (drag up or down; double-click centres it).
fn pan_knob(ui: &Ui, g: &Painter, t: &mut Track, i: usize, hdr: Rect) {
    let kc = pos2(hdr.right() - 22.0, hdr.center().y);
    let kresp = ui.interact(
        Rect::from_center_size(kc, vec2(22.0, 22.0)),
        id(("pan", i)),
        Sense::click_and_drag(),
    );
    if kresp.dragged() {
        t.pan = (t.pan - kresp.drag_delta().y * 0.01).clamp(-1.0, 1.0);
    }
    if kresp.double_clicked() {
        t.pan = 0.0;
    }
    // Round 3: a ring knob, the arc from centre to the pan position in the accent.
    let pal = palette::palette();
    let r = 9.0f32;
    let ring = |from: f32, to: f32| -> Vec<Pos2> {
        let n = 24;
        (0..=n)
            .map(|k| {
                let a = (from + (to - from) * k as f32 / n as f32).to_radians();
                kc + vec2(a.cos(), a.sin()) * r
            })
            .collect()
    };
    g.add(egui::Shape::line(ring(135.0, 405.0), Stroke::new(2.0, Color32::from_white_alpha(24))));
    let now = 270.0 + 135.0 * t.pan;
    if t.pan.abs() > 0.005 {
        g.add(egui::Shape::line(ring(270.0f32.min(now), 270.0f32.max(now)), Stroke::new(2.0, pal.accent)));
    }
    g.circle_filled(kc, r - 3.5, Color32::from_rgb(0x22, 0x26, 0x2e));
    g.circle_stroke(kc, r - 3.5, Stroke::new(1.0, Color32::from_white_alpha(30)));
    let a = now.to_radians();
    g.line_segment(
        [kc + vec2(a.cos(), a.sin()) * 1.5, kc + vec2(a.cos(), a.sin()) * (r - 4.0)],
        Stroke::new(1.5, pal.text),
    );
    if kresp.hovered() || kresp.dragged() {
        let pan_i = (t.pan * 64.0).round() as i32;
        let txt = if pan_i == 0 { "C".to_string() } else if pan_i < 0 { format!("L{}", -pan_i) } else { format!("R{pan_i}") };
        g.text(pos2(kc.x, kc.y - r - 6.0), Align2::CENTER_CENTER, txt, FontId::monospace(8.5), pal.text);
    }
}

/// The lane band of a track stack: the span, in quarter notes, of the regions of the tracks
/// inside it. `None` when none of them has a region.
fn stack_band(p: &Project, i: usize) -> Option<(f64, f64)> {
    let end = p.folder_end(i);
    let mut span: Option<(f64, f64)> = None;
    for t in &p.tracks[i + 1..end] {
        for r in &t.regions {
            let (a, b) = (p.region_start_beats(r), p.region_end_beats(r));
            span = Some(span.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
        }
    }
    span
}

/// What a track header shows besides the project: the level meters, whether solo silences the
/// track, and whether the track is among the selected ones (Shift- or Command-click).
#[derive(Clone, Copy)]
struct HeaderState {
    peaks: (f32, f32),
    /// Gain reduction of the track's compressors, in dB (Pro Tools shows this beside the level).
    reduction: f32,
    silenced: bool,
    picked: bool,
    /// Automation is shown (the header has the mode and parameter pop-ups).
    auto: bool,
}

/// Logic's automation colours for the modes.
/// Logic's Automation Mode pop-up colours: Off grey, Read green, Touch mustard, Latch
/// orange, Write purple.
pub(crate) fn auto_mode_color(m: crate::model::AutoMode) -> Color32 {
    use crate::model::AutoMode;
    match m {
        AutoMode::Off => Color32::from_gray(0x5a),
        AutoMode::Read => Color32::from_rgb(0x4c, 0xb0, 0x3e),
        AutoMode::Touch => Color32::from_rgb(0xc8, 0xa2, 0x2c),
        AutoMode::Latch => Color32::from_rgb(0xe8, 0x82, 0x24),
        AutoMode::Write => Color32::from_rgb(0x9a, 0x5c, 0xd8),
    }
}

/// A small pop-up button in a track header ("Read ▾", "Volume ▾").
fn header_chip(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: (usize, &str),
    text: &str,
    col: Color32,
    fill: Option<Color32>,
) -> egui::Response {
    let resp = ui.interact(r, id(("auto_chip", key.0, key.1)), Sense::click());
    let pal = palette::palette();
    let base = fill.unwrap_or(pal.ctrl);
    g.rect_filled(
        r,
        3.0,
        if resp.hovered() {
            base.gamma_multiply(1.15)
        } else {
            base
        },
    );
    g.rect_stroke(r, 3.0, Stroke::new(1.0, pal.hair2), StrokeKind::Inside);
    let clip = g.with_clip_rect(r.shrink2(vec2(4.0, 0.0)).intersect(g.clip_rect()));
    clip.text(
        pos2(r.left() + 5.0, r.center().y),
        Align2::LEFT_CENTER,
        format!("{text} ▾"),
        FontId::proportional(10.5),
        col,
    );
    resp
}

/// Logic's automation subtracks in the track header: the disclosure triangle at the lower left
/// opens them (with one lane if there were none), "+" adds the next lane, and each subtrack
/// has its parameter pop-up and an "×" that hides it (its points stay).
fn sub_lane_headers(ui: &Ui, g: &Painter, p: &mut Project, i: usize, hdr: Rect, sub_h: f32) {
    let open = p.tracks[i].auto.sub_open;
    let tri = Rect::from_center_size(
        pos2(hdr.left() + 12.0, hdr.bottom() - 9.0),
        vec2(14.0, 14.0),
    );
    if ui
        .interact(tri, id(("sub_tri", i)), Sense::click())
        .on_hover_text(tr("Show Automation"))
        .clicked()
    {
        let a = &mut p.tracks[i].auto;
        a.sub_open = !open;
        if a.sub_open && a.sub_lanes.is_empty() {
            if let Some(c) = crate::automation::next_sub_lane(&p.tracks[i]) {
                p.tracks[i].auto.sub_lanes.push(c);
            }
        }
    }
    disclosure_triangle(g, tri.center(), open, palette::palette().label);
    if open {
        let plus =
            Rect::from_center_size(pos2(tri.right() + 10.0, tri.center().y), vec2(14.0, 14.0));
        let resp = ui.interact(plus, id(("sub_plus", i)), Sense::click());
        g.text(
            plus.center(),
            Align2::CENTER_CENTER,
            "+",
            FontId::proportional(13.0),
            if resp.hovered() {
                palette::palette().text
            } else {
                palette::palette().label
            },
        );
        if resp.clicked() {
            if let Some(c) = crate::automation::next_sub_lane(&p.tracks[i]) {
                p.tracks[i].auto.sub_lanes.push(c);
            }
        }
    }
    if sub_h <= 0.0 {
        return;
    }
    let mut remove = None;
    let mut change = None;
    for k in 0..p.tracks[i].auto.sub_lanes.len() {
        let top = hdr.bottom() + k as f32 * SUB_LANE_H;
        let row = Rect::from_min_size(pos2(hdr.left(), top), vec2(hdr.width(), SUB_LANE_H));
        g.rect_filled(row, 0.0, Color32::from_gray(0x30));
        g.line_segment(
            [row.left_bottom(), row.right_bottom()],
            Stroke::new(1.0, Color32::from_gray(0x2a)),
        );
        let target = p.tracks[i].auto.sub_lanes[k];
        let label = crate::automation::lane_label(&p.tracks[i], target);
        let chip = Rect::from_min_size(
            pos2(row.left() + NUM_W + 30.0, row.center().y - 8.0),
            vec2((row.width() - NUM_W - 150.0).max(80.0), 16.0),
        );
        let resp = header_chip(
            ui,
            g,
            chip,
            (i, &format!("sub{k}")),
            &label,
            palette::palette().text,
            None,
        );
        egui::Popup::menu(&resp).show(|ui| {
            if let Some(c) = param_menu(ui, &p.tracks[i], target) {
                change = Some((k, c));
                ui.close();
            }
        });
        let x =
            Rect::from_center_size(pos2(chip.right() + 14.0, chip.center().y), vec2(16.0, 16.0));
        let xr = ui.interact(x, id(("sub_x", i, k)), Sense::click());
        g.text(
            x.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(13.0),
            if xr.hovered() {
                palette::palette().text
            } else {
                palette::palette().label
            },
        );
        if xr.on_hover_text(tr("Hide")).clicked() {
            remove = Some(k);
        }
    }
    let a = &mut p.tracks[i].auto;
    if let Some((k, c)) = change {
        a.sub_lanes[k] = c;
    }
    if let Some(k) = remove {
        a.sub_lanes.remove(k);
        if a.sub_lanes.is_empty() {
            a.sub_open = false;
        }
    }
}

/// Logic's Automation Parameter pop-up: Volume and Pan, a submenu per plug-in ("1 Channel EQ",
/// by slot) with its parameters, then the sends. A dot marks a lane with points. Returns the
/// parameter picked.
fn param_menu(
    ui: &mut egui::Ui,
    t: &Track,
    target: crate::model::AutoTarget,
) -> Option<crate::model::AutoTarget> {
    use crate::automation;
    use crate::model::AutoTarget;
    // Logic: Volume and Pan, then a submenu per plug-in ("1 Channel EQ", by slot) with
    // its parameters, then the sends. A dot marks a lane with points.
    let mut picked = None;
    let all = automation::choices(t);
    let item = |ui: &mut egui::Ui, c: AutoTarget, text: String, picked: &mut Option<AutoTarget>| {
        let dot = if t.auto.lane(c).is_empty() {
            "   "
        } else {
            "• "
        };
        if ui
            .selectable_label(c == target, format!("{dot}{text}"))
            .clicked()
        {
            *picked = Some(c);
        }
    };
    for c in [AutoTarget::Volume, AutoTarget::Pan] {
        item(ui, c, automation::lane_label(t, c), &mut picked);
    }
    for (slot, ins) in t.inserts.iter().enumerate() {
        let params: Vec<AutoTarget> = all
            .iter()
            .copied()
            .filter(|c| matches!(c, AutoTarget::Fx { slot: s, .. } if *s as usize == slot))
            .collect();
        if params.is_empty() {
            continue;
        }
        let used = params.iter().any(|c| !t.auto.lane(*c).is_empty());
        let title = format!(
            "{}{} {}",
            if used { "• " } else { "" },
            slot + 1,
            ins.name()
        );
        ui.menu_button(title, |ui| {
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for c in params {
                        let label = automation::lane_label(t, c);
                        // The parameter's own name, without the plug-in's in front.
                        let short = label.rsplit(" · ").next().unwrap_or(&label).to_string();
                        item(ui, c, short, &mut picked);
                    }
                });
        });
    }
    let sends: Vec<AutoTarget> = all
        .iter()
        .copied()
        .filter(|c| matches!(c, AutoTarget::Send { .. }))
        .collect();
    if !sends.is_empty() {
        ui.separator();
        for c in sends {
            item(ui, c, automation::lane_label(t, c), &mut picked);
        }
    }
    picked
}

/// Logic: with automation shown, a track header has its automation mode and the parameter
/// its lane shows, in place of the M S R buttons.
fn auto_header(ui: &Ui, g: &Painter, p: &mut Project, i: usize, x: f32, y: f32, right: f32) {
    use crate::automation;
    use crate::model::{AutoMode, AutoTarget};
    let mode = p.tracks[i].auto.mode;
    let mr = Rect::from_min_size(pos2(x, y), vec2(60.0, 16.0));
    // Read: green text on grey with no data, white on green when the track has automation;
    // the writing modes and Off are filled with their colour.
    let has_data = p.tracks[i].auto.has_lane();
    let (ink, fill) = match mode {
        AutoMode::Read if !has_data => (auto_mode_color(mode), None),
        _ => (Color32::WHITE, Some(auto_mode_color(mode))),
    };
    let label = automation::mode_label(&p.tracks[i].auto);
    let resp = header_chip(ui, g, mr, (i, "mode"), &label, ink, fill);
    egui::Popup::menu(&resp).show(|ui| {
        for m in AutoMode::ALL {
            let label = egui::RichText::new(tr(m.label())).color(auto_mode_color(m));
            if ui.selectable_label(mode == m, label).clicked() {
                let at = p.position_beats;
                automation::set_mode(&mut p.tracks[i], m, at);
                ui.close();
            }
        }
        ui.separator();
        // Logic: Trim works with Touch and Latch.
        let can_trim = matches!(mode, AutoMode::Touch | AutoMode::Latch);
        let trim = p.tracks[i].auto.trim;
        if ui
            .add_enabled(can_trim, egui::Button::selectable(trim, tr("Trim")))
            .clicked()
        {
            p.tracks[i].auto.trim = !trim;
            ui.close();
        }
    });
    let mut target = p.tracks[i].auto.shown;
    if automation::lane_label(&p.tracks[i], target) == "?" {
        target = AutoTarget::Volume;
        p.tracks[i].auto.shown = target;
    }
    let pr = Rect::from_min_max(
        pos2(mr.right() + 4.0, y),
        pos2(right.max(mr.right() + 40.0), y + 16.0),
    );
    let label = automation::lane_label(&p.tracks[i], target);
    let resp = header_chip(
        ui,
        g,
        pr,
        (i, "param"),
        &label,
        palette::palette().text,
        None,
    );
    egui::Popup::menu(&resp).show(|ui| {
        let picked = param_menu(ui, &p.tracks[i], target);
        if let Some(c) = picked {
            p.tracks[i].auto.shown = c;
            ui.close();
        }
    });
}

/// Where the header's track name sits: the Q35 in-place editor and the name's hover text use
/// the same rect, so the picture and the field cannot drift apart.
fn header_name_rect(p: &Project, i: usize, hdr: Rect) -> Rect {
    let h = hdr.height();
    let icon_size = 30.0f32.min(h - 8.0);
    let indent = f32::from(p.tracks[i].indent) * INDENT_W;
    let folder = p.tracks[i].is_stack_parent();
    let content_x = hdr.left() + NUM_W + 6.0 + indent;
    let icon = Rect::from_min_size(
        pos2(
            content_x + if folder { 14.0 } else { 0.0 },
            hdr.center().y - icon_size / 2.0,
        ),
        vec2(icon_size, icon_size),
    );
    let name_x = icon.right() + 10.0;
    let name_w = hdr.right() - 106.0 - name_x;
    Rect::from_min_size(pos2(name_x, hdr.top()), vec2(name_w.max(20.0), h))
}

fn header(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    i: usize,
    hdr: Rect,
    state: HeaderState,
) -> egui::Response {
    let HeaderState {
        peaks,
        reduction,
        silenced,
        picked,
        auto,
    } = state;
    let selected = p.selected_track == i || picked;
    // Track > Configure Track Header: the parts the user hid are not drawn (their space stays).
    let (show_number, show_icon, show_name, show_buttons, show_volume, show_pan) = (
        !p.header_hidden.contains(&HeaderPart::Number),
        !p.header_hidden.contains(&HeaderPart::Icon),
        !p.header_hidden.contains(&HeaderPart::Name),
        !p.header_hidden.contains(&HeaderPart::Buttons),
        !p.header_hidden.contains(&HeaderPart::Volume),
        !p.header_hidden.contains(&HeaderPart::Pan),
    );
    g.rect_filled(hdr, 0.0, if selected { header_sel() } else { header_bg() });
    if !selected {
        // Hover fill (handoff §1: "Hover = `hover` fill"), for the header under the pointer.
        let hovered = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pt| hdr.contains(pt));
        if hovered {
            g.rect_filled(hdr, 0.0, palette::palette().hover);
        }
    }
    // The selected track's 3 px track-colour bar on the left edge (handoff §1).
    if selected {
        g.rect_filled(
            Rect::from_min_size(hdr.min, vec2(3.0, hdr.height())),
            0.0,
            p.tracks[i].color,
        );
    }
    g.line_segment(
        [hdr.left_bottom(), hdr.right_bottom()],
        Stroke::new(1.0, palette::palette().hair),
    );
    let num = Rect::from_min_size(hdr.min, vec2(NUM_W, hdr.height()));
    if show_number {
        g.text(
            num.center(),
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::monospace(crate::fonts::CONTROL),
            palette::palette().label,
        );
    }
    // The click that selects the track is handled by the caller, which knows the modifier keys.
    let resp = ui.interact(hdr, id(("hdr", i)), Sense::click_and_drag());

    let h = hdr.height();
    let icon_size = 30.0f32.min(h - 8.0);
    let indent = f32::from(p.tracks[i].indent) * INDENT_W;
    // A track stack's parent: the arrow folds its tracks, and its level and mute reach them.
    let folder = p.tracks[i].is_stack_parent();
    let content_x = hdr.left() + NUM_W + 6.0 + indent;
    if folder {
        // Fold arrow: click to hide or show the tracks inside.
        let arrow = Rect::from_center_size(pos2(content_x + 5.0, hdr.center().y), vec2(14.0, 20.0));
        if ui
            .interact(arrow, id(("fold", i)), Sense::click())
            .clicked()
        {
            p.tracks[i].folded = !p.tracks[i].folded;
        }
        disclosure_triangle(
            g,
            arrow.center(),
            !p.tracks[i].folded,
            palette::palette().label,
        );
    }
    if p.tracks[i].indent > 0 {
        // The tracks inside a stack are marked with a thin bar at the left of their block.
        let x = hdr.left() + NUM_W + 6.0 + f32::from(p.tracks[i].indent - 1) * INDENT_W + 5.0;
        g.line_segment(
            [pos2(x, hdr.top()), pos2(x, hdr.bottom())],
            Stroke::new(1.0, STACK_COLOR),
        );
    }
    let icon = Rect::from_min_size(
        pos2(
            content_x + if folder { 14.0 } else { 0.0 },
            hdr.center().y - icon_size / 2.0,
        ),
        vec2(icon_size, icon_size),
    );
    if show_icon && palette::black() {
        // Black Mode: the icon alone, in the track colour, no tile (the arrange board).
        draw_icon(g, icon.expand(2.0), track_icon(&p.tracks[i]));
    } else if show_icon {
        // 30 × 30 tile, radius 8, the track colour at 22 % with a 45 % ring (handoff §1).
        let col = p.tracks[i].color;
        let tile = Rect::from_center_size(icon.center(), vec2(icon_size, icon_size));
        g.rect_filled(
            tile,
            8.0,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 56),
        );
        g.rect_stroke(
            tile,
            8.0,
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 115),
            ),
            StrokeKind::Inside,
        );
        draw_icon(g, icon, track_icon(&p.tracks[i]));
    }

    let name_r = header_name_rect(p, i, hdr);
    let name_x = name_r.left();
    let compact = h < 46.0;
    let name_y = if compact {
        hdr.center().y
    } else {
        hdr.center().y - 9.0
    };
    let name_w = name_r.width();
    let name_font = FontId::proportional(if selected {
        crate::fonts::VALUE
    } else {
        crate::fonts::CONTROL
    });
    let name = p.tracks[i].name.clone();
    let shown = crate::mixer::elide(g, &name, &name_font, name_w.max(20.0));
    let name_galley = g.layout_no_wrap(shown.clone(), name_font, palette::palette().text);
    let clip = g.with_clip_rect(
        Rect::from_min_size(pos2(name_x, hdr.top()), vec2(name_w.max(20.0), h))
            .intersect(g.clip_rect()),
    );
    if show_name {
        clip.galley(
            pos2(name_x, name_y - name_galley.size().y / 2.0),
            name_galley,
            palette::palette().text,
        );
        if shown != name {
            // Narrow headers shorten the name; the pointer names the whole track.
            ui.interact(
                Rect::from_min_size(pos2(name_x, hdr.top()), vec2(name_w.max(20.0), h)),
                id(("hdr_name", i)),
                Sense::hover(),
            )
            .on_hover_text(name);
        }
    }

    // A folder only has M and S, which act on everything inside it, and no volume or pan.
    if folder {
        if !compact && show_buttons {
            folder_buttons(ui, g, p, i, name_x, hdr.center().y + 3.0, selected);
        }
        // A stack's level scales the tracks inside it; a Summing Stack is a strip, so it has a
        // pan knob too. A folder track has no pan.
        if show_volume {
            volume_slider(ui, g, &mut p.tracks[i], i, hdr, peaks, reduction, silenced);
        }
        if show_pan && p.tracks[i].kind == TrackKind::Aux {
            pan_knob(ui, g, &mut p.tracks[i], i, hdr);
        }
        return resp;
    }

    if auto && !compact {
        auto_header(
            ui,
            g,
            p,
            i,
            name_x,
            hdr.center().y + 3.0,
            hdr.right() - 126.0,
        );
    }
    // M S R (I) buttons under the name (compact tracks: hidden, like Logic at small heights).
    let audio = p.tracks[i].kind == TrackKind::Audio;
    let t = &mut p.tracks[i];
    if !compact && show_buttons && !auto {
        let by = hdr.center().y + 3.0;
        let mut bx = name_x;
        let size = vec2(20.0, 16.0);
        if header_button(
            ui,
            g,
            Rect::from_min_size(pos2(bx, by), size),
            (i, "m"),
            "M",
            t.mute,
            palette::MUTE,
            selected,
        ) {
            t.mute = !t.mute;
        }
        bx += 22.0;
        if header_button(
            ui,
            g,
            Rect::from_min_size(pos2(bx, by), size),
            (i, "s"),
            "S",
            t.solo,
            palette::SOLO,
            selected,
        ) {
            t.solo = !t.solo;
        }
        bx += 22.0;
        // Aux and Folder tracks hold no regions, so there is nothing to record into.
        if t.kind.has_regions()
            && header_button(
                ui,
                g,
                Rect::from_min_size(pos2(bx, by), size),
                (i, "r"),
                "R",
                t.rec,
                palette::ARM,
                selected,
            )
        {
            t.rec = !t.rec;
        }
        if audio {
            bx += 22.0;
            if header_button(
                ui,
                g,
                Rect::from_min_size(pos2(bx, by), size),
                (i, "i"),
                "I",
                t.monitor,
                palette::MONITOR,
                selected,
            ) {
                t.monitor = !t.monitor;
            }
        }
    }

    if show_volume {
        volume_slider(ui, g, t, i, hdr, peaks, reduction, silenced);
    }
    if show_pan {
        pan_knob(ui, g, t, i, hdr);
    }
    resp
}

// ------------------------------------------------------------------ main view

/// Height of the Master strip (Track > Show Master Track).
const MASTER_STRIP_H: f32 = 36.0;

/// The Master strip: its name and the master fader, the same control as the transport's.
fn master_strip(ui: &mut Ui, p: &mut Project, rect: Rect, meters: &crate::mixer::Meters) {
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 0.0, header_bg());
    g.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    g.text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        tr("Master"),
        FontId::proportional(13.0),
        palette::palette().text,
    );
    let slider = Rect::from_min_max(
        pos2(rect.left() + 96.0, rect.center().y - 11.0),
        pos2(rect.right() - 16.0, rect.center().y + 11.0),
    );
    crate::transport::master_volume(
        ui,
        &g,
        p,
        slider,
        Some(meters.master),
        id(("tracks", "master")),
    );
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, meters: &crate::mixer::Meters) {
    // Regions removed or moved by an undo or a track change are no longer selected.
    s.tracks.prune(p);
    let rec_targets: Vec<(usize, usize)> = s
        .rec
        .target()
        .into_iter()
        .chain(s.audio_rec.regions())
        .collect();
    let full = ui.available_rect_before_wrap();
    ui.allocate_rect(full, Sense::hover());
    // Track > Show Master Track: a strip along the bottom, outside the scrolling tracks.
    let master_h = if p.show_master_track {
        MASTER_STRIP_H
    } else {
        0.0
    };
    let area = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - master_h));
    if p.show_master_track {
        let strip = Rect::from_min_max(pos2(full.left(), area.bottom()), full.max);
        master_strip(ui, p, strip, meters);
    }
    let tb = Rect::from_min_size(area.min, vec2(area.width(), TOOLBAR_H));
    let ruler_y = tb.bottom();
    // Global tracks between the ruler and the tracks: Marker, then Tempo, as in Logic.
    let marker_h = if s.tracks.show_markers {
        crate::marker_track::HEIGHT
    } else {
        0.0
    };
    let tempo_h = if s.tracks.show_tempo {
        crate::tempo_track::HEIGHT
    } else {
        0.0
    };
    let signature_h = if s.tracks.show_signatures {
        crate::signature_track::HEIGHT
    } else {
        0.0
    };
    let tracks_y = ruler_y + RULER_H + marker_h + signature_h + tempo_h;
    let hint_rect = Rect::from_min_max(
        pos2(area.left(), area.bottom() - HINT_H),
        pos2(area.right(), area.bottom()),
    );
    let headers = Rect::from_min_max(
        pos2(area.left(), tracks_y),
        pos2(area.left() + HEADER_W, hint_rect.top()),
    );
    let lanes = Rect::from_min_max(
        pos2(area.left() + HEADER_W, tracks_y),
        pos2(area.right(), hint_rect.top()),
    );
    let ruler = Rect::from_min_max(
        pos2(lanes.left(), ruler_y),
        pos2(area.right(), ruler_y + RULER_H),
    );
    let corner = Rect::from_min_max(
        pos2(area.left(), ruler_y),
        pos2(headers.right(), ruler.bottom()),
    );

    toolbar(ui, p, s, tb, lanes.width());

    // Zoom is counted in pixels per bar of the first bar's length.
    let bpb = p.bar_len(0);
    let v = &mut s.tracks;
    v.lanes_w = lanes.width();

    // ---- wheel: scroll; Shift = horizontal; Ctrl/Cmd = horizontal zoom around the pointer
    let hover = ui.input(|i| i.pointer.hover_pos());
    // Only when nothing is in front of the Tracks area at the pointer: a plug-in window or menu
    // over it takes its own wheel (turning the EQ's Q no longer scrolls the tracks).
    let on_top = |pt: egui::Pos2| ui.ctx().layer_id_at(pt) == Some(ui.layer_id());
    if hover.is_some_and(|pt| on_top(pt) && (lanes.contains(pt) || headers.contains(pt) || ruler.contains(pt))) {
        let (delta, mods) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        if mods.command && delta.y != 0.0 {
            let pointer_x = hover.map_or(lanes.left(), |p| p.x);
            let beat_at = (pointer_x - lanes.left() + v.scroll_x) / (v.bar_w / bpb as f32);
            v.bar_w = (v.bar_w * (1.0 + delta.y * 0.003))
                .clamp(crate::view_prefs::MIN_BAR_W, crate::view_prefs::MAX_BAR_W);
            v.scroll_x = beat_at * (v.bar_w / bpb as f32) - (pointer_x - lanes.left());
            crate::view_prefs::remember_zoom(v.bar_w, v.row_h);
        } else if mods.shift {
            v.scroll_x -= delta.y + delta.x;
        } else {
            v.scroll_x -= delta.x;
            v.scroll_y -= delta.y;
        }
    }
    let rows = row_layout(p, v.row_h, v.show_auto);
    let content_h = rows.last().map_or(0.0, |(top, h)| top + h);
    v.scroll_y = v
        .scroll_y
        .clamp(0.0, (content_h - lanes.height() + 40.0).max(0.0));
    v.scroll_x = v.scroll_x.clamp(0.0, 1000.0 * v.bar_w);

    let beat_px = v.bar_w / bpb as f32;
    // ---- what a dragged file would do here: the row and bar under the pointer. This is what
    // the drop preview paints, and where a drop from the browser or from the desktop lands.
    v.drop_target = ui.input(|i| i.pointer.hover_pos()).and_then(|pt| {
        crate::drag_drop::target_at(p, &rows, lanes, vec2(v.scroll_x, v.scroll_y), beat_px, pt)
    });
    // The timeline's shape, for drawing every audio waveform at its true time scale.
    let tempo = p.tempo_map();
    // Catch: page the view when the playhead leaves it.
    if v.catch && p.playing {
        let px = p.position_beats as f32 * beat_px - v.scroll_x;
        if px > lanes.width() - 30.0 || px < 0.0 {
            v.scroll_x = (p.position_beats as f32 * beat_px - lanes.width() * 0.1).max(0.0);
        }
    }
    let (scroll_x, scroll_y) = (v.scroll_x, v.scroll_y);
    let x_of = |beat: f64| lanes.left() + beat as f32 * beat_px - scroll_x;
    let beat_of = |x: f32| ((x - lanes.left() + scroll_x) / beat_px).max(0.0) as f64;

    // ---- lanes background + grid
    let g = ui.painter_at(lanes);
    g.rect_filled(lanes, 0.0, lane_bg());
    let bars = p.bars_in(beat_of(lanes.left()), beat_of(lanes.right()));
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let y = lanes.top() + top - scroll_y;
        let row = Rect::from_min_size(pos2(lanes.left(), y), vec2(lanes.width(), row_h));
        if v.track_selected(p, i) {
            g.rect_filled(row, 0.0, lane_sel());
        } else {
            // Handoff §1: lanes alternate `lane` / `lane_alt`.
            g.rect_filled(row, 0.0, if i % 2 == 0 { lane_bg() } else { lane_alt_bg() });
        }
        if p.tracks[i].kind == TrackKind::Folder {
            g.rect_filled(row, 0.0, Color32::from_white_alpha(10));
        }
        // A stack's lane shows a band over the span its tracks use, named at both ends.
        if p.tracks[i].is_stack_parent() {
            if let Some((from, to)) = stack_band(p, i) {
                let band = Rect::from_min_max(
                    pos2(x_of(from), row.top() + 3.0),
                    pos2(x_of(to), row.bottom() - 3.0),
                )
                .intersect(lanes);
                if band.width() > 0.0 && band.height() > 0.0 {
                    g.rect_filled(band, 3.0, stack_band_colour());
                    let name = p.tracks[i].name.as_str();
                    g.text(
                        pos2(band.left() + 5.0, band.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    g.text(
                        pos2(band.right() - 5.0, band.center().y),
                        Align2::RIGHT_CENTER,
                        name,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
            }
        }
        g.line_segment(
            [row.left_bottom(), row.right_bottom()],
            Stroke::new(1.0, palette::palette().hair),
        );
    }
    for bar in &bars {
        let x = x_of(bar.start);
        g.line_segment(
            [pos2(x, lanes.top()), pos2(x, lanes.bottom())],
            Stroke::new(1.0, palette::palette().hair),
        );
        if beat_px * bar.unit as f32 >= 14.0 {
            for k in 1..bar.num {
                let xb = x_of(bar.start + k as f64 * bar.unit);
                g.line_segment(
                    [pos2(xb, lanes.top()), pos2(xb, lanes.bottom())],
                    Stroke::new(1.0, palette::palette().hair),
                );
            }
        }
    }

    // Click on an empty lane: select that track, deselect regions.
    // The Tracks area tool this click uses (Logic's Left-click / Command-click tool).
    let active_tool = v.active_tool(ui.input(|i| i.modifiers.command));
    let lane_resp = ui.interact(lanes, id("lanes"), Sense::click_and_drag());
    let mut picked: Option<CtxAction> = None;
    if lane_resp.clicked() || context_click(&lane_resp) {
        // Command- and Shift-clicks on empty space keep the selection (they can only add to
        // it); a plain click on empty space clears it.
        let keep = ui.input(|i| i.modifiers.command || i.modifiers.shift);
        // The Pencil tool on an empty stretch of a MIDI lane: a one-bar empty MIDI region.
        let pencil = !context_click(&lane_resp) && active_tool == TrackTool::Pencil;
        if let Some(pt) = lane_resp.interact_pointer_pos() {
            if let Some(row) = row_at(&rows, pt.y - lanes.top() + scroll_y) {
                if pencil {
                    let bar = p.beats_to_bar(beat_of(pt.x)).floor() as f32 + 1.0;
                    if let Some(ri) = crate::track_tools::pencil(p, row, bar) {
                        p.selected_track = row;
                        v.select_only(row, ri);
                    }
                } else {
                    p.selected_track = row;
                    if !keep {
                        v.clear_selection();
                    }
                }
                if context_click(&lane_resp) {
                    v.lane_menu = Some((
                        row,
                        p.beats_to_bar(beat_of(pt.x)).floor().max(0.0) as f32 + 1.0,
                    ));
                }
            } else if !pencil && !keep {
                v.clear_selection();
            }
        } else if !pencil && !keep {
            v.clear_selection();
        }
    }
    // Double-click on an empty stretch of a Drummer track: a Drummer region there, as in Logic.
    if lane_resp.double_clicked() {
        if let Some(pt) = lane_resp.interact_pointer_pos() {
            let drummer_row = row_at(&rows, pt.y - lanes.top() + scroll_y)
                .filter(|row| p.tracks[*row].kind == TrackKind::Drummer);
            if let Some(row) = drummer_row {
                let bar = p.beats_to_bar(beat_of(pt.x)).floor() as f32 + 1.0;
                if let Some(ri) = p.add_generated_region(row, true, bar) {
                    p.selected_track = row;
                    v.select_only(row, ri);
                }
            }
            // A MIDI lane (Studio One, FL Studio): an empty one-bar region, opened in the
            // Piano Roll.
            let midi_row = row_at(&rows, pt.y - lanes.top() + scroll_y)
                .filter(|row| p.tracks[*row].kind == TrackKind::Instrument);
            if let Some(row) = midi_row {
                let bar = p.beats_to_bar(beat_of(pt.x)).floor() as f32 + 1.0;
                let empty = !p.tracks[row].regions.iter().any(|r| {
                    let (a, b) = (p.region_start_beats(r), p.region_end_beats(r));
                    let at = beat_of(pt.x);
                    at >= a && at < b
                });
                if empty {
                    if let Some(ri) = crate::track_tools::pencil(p, row, bar) {
                        p.selected_track = row;
                        v.select_only(row, ri);
                        s.bottom = Bottom::PianoRoll;
                    }
                }
            }
        }
    }
    context_menu(&lane_resp, |ui| {
        if let Some((row, bar)) = v.lane_menu {
            if let Some(track) = p.tracks.get(row) {
                if track.kind.has_regions() && track.kind != TrackKind::Audio {
                    if ui.button("Create MIDI Region").clicked() {
                        picked = Some(CtxAction::CreateMidiRegion { track: row, bar });
                        ui.close();
                    }
                    if track.kind == TrackKind::Instrument
                        && ui.button("Create Pattern Region").clicked()
                    {
                        picked = Some(CtxAction::CreatePatternRegion { track: row, bar });
                        ui.close();
                    }
                    if track.kind == TrackKind::Drummer
                        && ui.button("Create Drummer Region").clicked()
                    {
                        picked = Some(CtxAction::CreateDrummerRegion { track: row, bar });
                        ui.close();
                    }
                    ui.separator();
                }
            }
        }
        new_track_items(ui, &mut picked);
        ui.separator();
        if ui.button(tr("Zoom to Fit")).clicked() {
            picked = Some(CtxAction::ZoomToFit);
        }
    });

    // ---- regions
    let step = snap_step(v.snap, beat_px, bpb, p.beat_unit_at(beat_of(lanes.left())));
    // Snapping to bars follows the signature, so it goes to the nearest bar line.
    let snap_bars = snaps_to_bars(v.snap, beat_px, p.beat_unit_at(beat_of(lanes.left())));
    let sig_owned = p.sigs().to_owned();
    let snap_pos = move |b: f64| -> f64 {
        if snap_bars {
            sig_owned.as_ref().nearest_bar_line(b)
        } else {
            snap_to(b, step)
        }
    };
    // ---- rubber-band selection from empty space (Logic)
    // A press on a region goes to the region (its Smart Tool zones own it); a press on a lane
    // where there is no region is the lanes' own, and a drag from there draws a band that
    // selects every region it touches, across tracks. Command and Shift at the press add to
    // what was already selected instead of replacing it. This is not the Command-marquee: the
    // Smart Tool's time selection still starts on the lower half of a region.
    let band_tool = match v.tool {
        // The dedicated tools keep their drag rectangles wherever they start.
        TrackTool::Zoom => Some(RectKind::Zoom),
        TrackTool::Marquee => Some(RectKind::Marquee),
        // Everywhere else, a drag on empty space is the rubber band.
        _ => Some(RectKind::Select),
    };
    if lane_resp.drag_started() {
        // Where the press began, not where the pointer is by the time the drag threshold was
        // crossed: the band is anchored at the press.
        let press_at = ui.input(|i| i.pointer.press_origin());
        if let (Some(kind), Some(pt)) = (band_tool, press_at) {
            let mods = ui.input(|i| i.modifiers);
            v.drag_tool = Some(match kind {
                RectKind::Zoom => TrackTool::Zoom,
                RectKind::Marquee => TrackTool::Marquee,
                RectKind::Select => TrackTool::Pointer,
            });
            v.select_base = if kind == RectKind::Select && (mods.command || mods.shift) {
                v.selection()
            } else {
                Vec::new()
            };
            v.rect_drag = Some(RectDrag {
                kind,
                beat: if kind == RectKind::Marquee {
                    snap_pos(beat_of(pt.x))
                } else {
                    beat_of(pt.x)
                },
                y: pt.y - lanes.top() + scroll_y,
            });
        }
    }
    // While the rubber band is dragged, the selection follows it: every region whose rectangle
    // the band touches, plus what Command or Shift added at the press.
    if let Some(rd) = v.rect_drag.filter(|rd| rd.kind == RectKind::Select) {
        if let Some(pt) = ui.ctx().pointer_latest_pos() {
            let cur_y = pt.y - lanes.top() + scroll_y;
            let band = Rect::from_two_pos(
                pos2(x_of(rd.beat), lanes.top() + rd.y - scroll_y),
                pos2(x_of(beat_of(pt.x)), lanes.top() + cur_y - scroll_y),
            );
            let mut hits = v.select_base.clone();
            for (ti, &(top, row_h)) in rows.iter().enumerate() {
                let Some(track) = p.tracks.get(ti) else {
                    continue;
                };
                if row_h <= 0.0 {
                    continue;
                }
                let base_h = row_h - extra_height(track, v.show_auto);
                let y = lanes.top() + top - scroll_y;
                for (ri, region) in track.regions.iter().enumerate() {
                    let x0 = x_of(p.region_start_beats(region));
                    let x1 = x_of(p.region_end_beats(region));
                    let region_rect = Rect::from_min_max(
                        pos2(x0.min(x1), y + 1.0),
                        pos2(x0.max(x1), y + base_h - 1.0),
                    );
                    if region_rect.intersects(band) {
                        hits.push((ti, ri));
                    }
                }
            }
            hits.sort_unstable();
            hits.dedup();
            v.select_many(&hits);
        }
    }
    let mut moved = false;
    // The tools' clicks are applied after every region is drawn (below), and the region the
    // Pointer hovers is painted last so its handles are on top.
    let mut tool_click: Option<ToolClick> = None;
    let mut hover: Option<HoverPaint> = None;
    let mut rename_rect: Option<Rect> = None;
    // Files dragged in from the browser (a `DragFile` payload, one or several), from the
    // desktop (the same kind of drag arrives as a list of hovered files), or a MIDI part from
    // the TrueMIDI dock (a `String`).
    let dragged_files = egui::DragAndDrop::payload::<crate::drag_drop::DragFile>(ui.ctx())
        .map(|f| f.paths.clone())
        .or_else(|| {
            let hovered: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
                i.raw
                    .hovered_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            (!hovered.is_empty()).then_some(hovered)
        });
    let dragging_part = egui::DragAndDrop::payload::<String>(ui.ctx()).is_some();
    let pointer = ui.ctx().pointer_latest_pos();
    // For a picture (`PROWAVE_SHOT_SCENE=drop`/`drops`): a drag frozen over the lanes, so one
    // `--screenshot` shows the animation without a pointer.
    let shot = v.shot_drag.clone();
    let preview = shot
        .as_ref()
        .map(|(track, bar, _)| crate::drag_drop::DropTarget {
            track: *track,
            bar: *bar,
            beat: p.bar_to_beats(f64::from(*bar) - 1.0),
        })
        .or(v.drop_target);
    let preview_files = shot
        .as_ref()
        .map(|(_, _, paths)| paths.clone())
        .or_else(|| dragged_files.clone());
    if let Some(files) = &preview_files {
        if let Some(t) = preview {
            let accent = Color32::from_rgb(0x7e, 0xf0, 0xc0);
            // The track they will land on is lit up ...
            if let Some(&(top, row_h)) = rows.get(t.track) {
                if row_h > 0.0 {
                    let row = Rect::from_min_size(
                        pos2(lanes.left(), lanes.top() + top - scroll_y),
                        vec2(lanes.width(), row_h),
                    )
                    .intersect(lanes);
                    g.rect_filled(
                        row,
                        0.0,
                        Color32::from_rgba_unmultiplied(0x7e, 0xf0, 0xc0, 30),
                    );
                    g.rect_stroke(row, 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
                }
            }
            // ... the insertion line shows the bar they will start on ...
            let x = x_of(t.beat);
            g.line_segment(
                [pos2(x, lanes.top()), pos2(x, lanes.bottom())],
                Stroke::new(2.0, accent),
            );
            // ... and the ghost: one file's name, or the count of a stem set, and the bar.
            drop_preview::ghost(&g, p, v, t, files, &rows, lanes, scroll_y, &x_of);
        }
    } else if dragging_part && pointer.is_some_and(|pt| lanes.contains(pt)) {
        // A MIDI part from the dock makes tracks, so there is no bar to show: only the area.
        g.rect_stroke(
            lanes,
            0.0,
            Stroke::new(1.5, Color32::from_rgb(0x7e, 0xf0, 0xc0)),
            StrokeKind::Inside,
        );
    }
    if ui.input(|i| i.pointer.any_released()) {
        if let Some(file) =
            egui::DragAndDrop::take_payload::<crate::drag_drop::DragFile>(ui.ctx())
        {
            let over = pointer.is_some_and(|pt| lanes.contains(pt));
            if over {
                match crate::drop_import::plan(p, &file.paths, v.drop_target) {
                    crate::drop_import::Plan::Ask { track } => {
                        if let Some(path) = file.single() {
                            s.quick_sampler_ask =
                                Some(crate::drop_import::QuickSamplerAsk::new(
                                    path.to_path_buf(),
                                    track,
                                ));
                        }
                    }
                    crate::drop_import::Plan::Import => {
                        let rate = s.audio_info.as_ref().map_or(48_000, |i| i.sample_rate);
                        // Q24: a stem set opens the import screen first; a single file keeps
                        // the old import path.
                        if crate::drop_import::open_stem_set(
                            &file.paths,
                            v.drop_target,
                            rate,
                            &mut s.stem_import,
                        ) {
                            s.status = Some(crate::i18n::tr("Import Stems").to_string());
                        } else if let Some(ask) =
                            crate::drop_import::begin(p, &file.paths, v.drop_target, rate)
                        {
                            s.import_ask = Some(ask);
                        } else {
                            let (status, select) = crate::drop_import::import_with(
                                p,
                                &file.paths,
                                v.drop_target,
                                rate,
                                crate::drop_import::remembered_options(),
                                ui.ctx(),
                            );
                            s.status = Some(status);
                            if !select.is_empty() {
                                v.select_many(&select);
                            }
                        }
                    }
                }
                moved = true;
            }
        } else if let Some(path) = egui::DragAndDrop::take_payload::<String>(ui.ctx()) {
            let over = pointer.is_some_and(|pt| lanes.contains(pt));
            if over {
                let file = std::path::Path::new(path.as_str());
                let paths = [file.to_path_buf()];
                let (status, select) = crate::drop_import::import(p, &paths, None, ui.ctx());
                s.status = Some(status);
                if !select.is_empty() {
                    v.select_many(&select);
                }
                moved = true;
            }
        }
    }
    for (ti, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let y = lanes.top() + top - scroll_y;
        if y + row_h < lanes.top() || y > lanes.bottom() {
            continue;
        }
        let base_h = row_h - extra_height(&p.tracks[ti], v.show_auto);
        for ri in 0..p.tracks[ti].regions.len() {
            let start_beat = p.region_start_beats(&p.tracks[ti].regions[ri]);
            let len_beats = p.region_len_beats(&p.tracks[ti].regions[ri]);
            let full = Rect::from_min_max(
                pos2(x_of(start_beat), y + 1.0),
                pos2(x_of(start_beat + len_beats), y + base_h - 1.0),
            );
            let rr = full.intersect(lanes);
            if rr.width() <= 0.0 || rr.height() <= 0.0 {
                continue;
            }
            let resp = ui.interact(rr, id(("region", ti, ri)), Sense::click_and_drag());
            let audio = p.tracks[ti].kind == TrackKind::Audio;
            let mods = ui.input(|i| i.modifiers);
            // The tool: the Command-click one while Command is held; a drag keeps the one it
            // began with.
            let tool = v.drag_tool.unwrap_or(v.active_tool(mods.command));
            // The waveform area (as `draw_region` lays it out), where the fade lines are.
            let head_h = 14.0f32.min(rr.height() * 0.4);
            let inner = Rect::from_min_max(
                pos2(full.left(), rr.top() + head_h + 2.0),
                pos2(full.right(), rr.bottom() - 2.0),
            );
            let (fin, fout) = p.effective_fades(ti, ri);
            let fades_px = (fin * beat_px, fout * beat_px);
            let handles = if audio {
                crate::track_tools::curve_handles(
                    full,
                    inner,
                    fades_px.0,
                    fades_px.1,
                    p.tracks[ti].regions[ri].params.fade_curve,
                )
            } else {
                [None, None]
            };
            // Logic: with the Marquee as the Command-click tool, the Pointer's lower half is a
            // marquee zone.
            let marquee_zone = v.cmd_tool == TrackTool::Marquee;
            let zone_at = |pt: Pos2| match tool {
                TrackTool::Pointer => {
                    crate::track_tools::pointer_zone(full, pt, audio, marquee_zone, handles)
                }
                TrackTool::Pencil => {
                    let zone = crate::track_tools::smart_zone(full, pt, false, false);
                    // The Smart Tool's gain and slice bands work with the Pointer only.
                    if matches!(zone, SmartZone::Gain | SmartZone::Slice) {
                        SmartZone::Move
                    } else {
                        zone
                    }
                }
                _ => SmartZone::Move,
            };
            // The Smart Tool's zone is decided where the mouse goes down and kept for the whole
            // gesture, so an edge press trims even after the pointer has travelled into the
            // body (and a press in the body moves even if the pointer drifts over an edge).
            let press_pos = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| resp.interact_pointer_pos());
            if resp.is_pointer_button_down_on() && v.press_zone.is_none() {
                if let Some(pt) = press_pos {
                    v.press_zone = Some((ti, ri, zone_at(pt)));
                }
            }
            let latched = v.press_zone.filter(|z| (z.0, z.1) == (ti, ri)).map(|z| z.2);
            // The pointer over the region (or where the layout pictures show it). While a
            // gesture holds this region its zone's handles keep being drawn under the pointer.
            let shot_pt = v.shot_hover.filter(|h| (h.0, h.1) == (ti, ri)).map(|h| {
                pos2(
                    full.left() + h.2 * full.width(),
                    rr.top() + h.3 * rr.height(),
                )
            });
            let gesture_pt = latched.and_then(|_| ui.ctx().pointer_latest_pos());
            let hover_pt = shot_pt
                .or(gesture_pt)
                .or_else(|| resp.hovered().then(|| resp.hover_pos()).flatten());
            let busy = v.flex_drag.is_some() || v.rect_drag.is_some();
            let flex_hover = if matches!(tool, TrackTool::Pointer | TrackTool::Flex) {
                // With Option down an edge shows the Flex time-stretch indicator, not a marker:
                // an Option+trim leaves a marker at the edge it stretched.
                let edge = hover_pt.is_some_and(|pt| {
                    (mods.alt || v.shot_stretch)
                        && matches!(zone_at(pt), SmartZone::TrimStart | SmartZone::TrimEnd)
                });
                if edge {
                    None
                } else {
                    hover_pt.and_then(|pt| flex_marker_under(p, ti, ri, full, pt.x))
                }
            } else {
                None
            };
            if let (Some(pt), false) = (hover_pt, busy) {
                let zone = latched.unwrap_or_else(|| zone_at(pt));
                // The slice band previews a cut: a snapped line at the project's Snap, or the
                // free pointer position while Option is held.
                let slice_x = (zone == SmartZone::Slice).then(|| {
                    let beat = beat_of(pt.x);
                    x_of(if mods.alt { beat } else { snap_pos(beat) })
                });
                // The value bubble a drag shows: the gain, or the edge's new bar/beat/tick.
                let bubble = if let Some((y0, db0)) = v.gain_drag {
                    let db = crate::track_tools::gain_after_drag(db0, y0, pt.y);
                    Some((pt, crate::track_tools::gain_text(db)))
                } else if let Some(d) = v.trim_drag {
                    if (d.track, d.region) != (ti, ri) {
                        None
                    } else {
                        let (edge, _) = trim_edge(p, d, snap_pos(beat_of(pt.x).max(0.0)), step);
                        Some((
                            pt,
                            crate::track_tools::position_text(p, p.bar_to_beats(f64::from(edge))),
                        ))
                    }
                } else {
                    None
                };
                if flex_hover.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                } else if tool == TrackTool::Pointer {
                    // The Smart Tool: the handles of the zone under the pointer, drawn over the
                    // region once every region is drawn (below).
                    hover = Some(HoverPaint {
                        track: ti,
                        region: ri,
                        full,
                        clip: rr,
                        zone,
                        audio,
                        fades: fades_px,
                        handles,
                        pointer: pt,
                        slice_x,
                        gain_db: p.tracks[ti].regions[ri].params.gain_db,
                        bubble,
                    });
                    tool_cursor(
                        ui.ctx(),
                        zone.os_cursor(),
                        zone.drawn_cursor(),
                        pt,
                        shot_pt.is_some(),
                    );
                } else if tool == TrackTool::Pencil
                    && matches!(
                        zone,
                        SmartZone::FadeIn
                            | SmartZone::FadeOut
                            | SmartZone::TrimStart
                            | SmartZone::TrimEnd
                    )
                {
                    tool_cursor(
                        ui.ctx(),
                        zone.os_cursor(),
                        zone.drawn_cursor(),
                        pt,
                        shot_pt.is_some(),
                    );
                } else {
                    let (lines, hot) = tool.icon();
                    tool_cursor(
                        ui.ctx(),
                        tool.os_cursor(),
                        (lines, hot),
                        pt,
                        shot_pt.is_some(),
                    );
                }
            }
            let press = press_pos;
            // The zone the gesture uses: the one latched at the press (the fallback only
            // matters for a drag that began before this frame's region was interacted with).
            let press_zone = latched.or_else(|| press.map(zone_at));
            // Shift-click adds to the selection (or takes the region out of it); Command-click
            // is the Command-click tool (Logic). A plain click or drag on a region that is
            // selected keeps the whole selection. The Glue, Zoom and Marquee tools, and the
            // Pointer's marquee zone, leave the selection to the tool.
            let selects = !matches!(tool, TrackTool::Glue | TrackTool::Zoom | TrackTool::Marquee)
                && !(resp.drag_started() && press_zone == Some(SmartZone::Marquee));
            // Shift-click extends from the anchor region; Command-click adds the region to the
            // selection or takes it out (the Mac way). The Command-click tool's Marquee zone
            // (the lower half of a region) keeps Logic's time selection; any other Command-click
            // tool keeps its own meaning.
            let command_toggle = mods.command
                && resp.clicked()
                && press_zone != Some(SmartZone::Marquee)
                && v.cmd_tool == TrackTool::Marquee;
            if resp.clicked() && mods.shift {
                v.extend_to(p, ti, ri);
                p.selected_track = ti;
            } else if command_toggle {
                v.toggle(ti, ri);
                p.selected_track = ti;
            } else if (selects && (resp.clicked() || resp.drag_started())) || context_click(&resp) {
                if !v.is_selected(ti, ri) {
                    v.select_only(ti, ri);
                } else if resp.clicked() {
                    v.make_primary(ti, ri);
                }
                p.selected_track = ti;
            }
            if resp.clicked() || resp.drag_started() {
                v.marquee = None;
            }
            if resp.double_clicked() && tool == TrackTool::Pointer {
                if press_zone == Some(SmartZone::Gain) {
                    // Studio One: a double-click on the gain resets the region to 0 dB (every
                    // selected region, like the gain band's drags).
                    crate::region_params::reset_gain(p, v);
                    moved = true;
                } else if !audio {
                    s.bottom = Bottom::PianoRoll;
                } else if let Some(pt) = resp.interact_pointer_pos() {
                    if let Some(message) = flex_double_click(p, ti, ri, full, pt.x) {
                        s.status = Some(tr(message).into());
                        moved = true;
                    }
                }
            }
            // The tools that act on a click (done once every region is drawn: some of them
            // change the regions of the track). A Shift-click and a Command-click that changed
            // the selection are selection gestures, not tool clicks.
            if resp.clicked() && !mods.shift && !command_toggle {
                let at = resp.interact_pointer_pos().map(|pt| beat_of(pt.x));
                tool_click = match (tool, at) {
                    // The Smart Tool's slice band: a click cuts the region at the snapped line
                    // (Option: without snapping), through the Scissors tool's own split.
                    (TrackTool::Pointer, Some(b)) if press_zone == Some(SmartZone::Slice) => Some(
                        ToolClick::Scissors(ti, ri, if mods.alt { b } else { snap_pos(b) }, false),
                    ),
                    (TrackTool::Eraser, _) => Some(ToolClick::Erase(ti, ri)),
                    (TrackTool::Mute, _) => Some(ToolClick::Mute(ti, ri)),
                    (TrackTool::Glue, _) => Some(ToolClick::Glue(ti, ri)),
                    (TrackTool::Text, _) => Some(ToolClick::Rename(ti, ri)),
                    (TrackTool::Scissors, Some(b)) => {
                        Some(ToolClick::Scissors(ti, ri, snap_pos(b), mods.alt))
                    }
                    (TrackTool::Zoom, _) => Some(ToolClick::ZoomBack),
                    (TrackTool::Marquee, Some(b)) => Some(ToolClick::MarqueeAt(ti, snap_pos(b))),
                    (TrackTool::Fade, Some(b)) if audio && mods.alt => Some(ToolClick::RemoveFade(
                        ti,
                        ri,
                        b < start_beat + len_beats / 2.0,
                    )),
                    (TrackTool::Flex, Some(_)) if audio && flex_hover.is_none() => resp
                        .interact_pointer_pos()
                        .map(|pt| ToolClick::FlexMarker(ti, ri, full, pt.x)),
                    _ => None,
                };
            }
            // The Solo tool: held, the region plays alone from there; a drag scrubs.
            if tool == TrackTool::Solo {
                if v.solo_hold.is_none() && resp.is_pointer_button_down_on() {
                    if let Some(pt) = press {
                        v.solo_hold = crate::track_tools::solo_start(p, ti, ri, beat_of(pt.x));
                    }
                }
                if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
                    if v.solo_hold.is_some() {
                        p.position_beats = beat_of(pt.x).clamp(start_beat, start_beat + len_beats);
                    }
                }
            }
            // A drag that draws a rectangle: the Marquee and Zoom tools, the Pointer's marquee
            // zone.
            if resp.drag_started() {
                let kind = match tool {
                    TrackTool::Marquee => Some(RectKind::Marquee),
                    TrackTool::Zoom => Some(RectKind::Zoom),
                    TrackTool::Pointer if press_zone == Some(SmartZone::Marquee) => {
                        Some(RectKind::Marquee)
                    }
                    _ => None,
                };
                if let (Some(kind), Some(pt)) = (kind, press) {
                    v.drag_tool = Some(tool);
                    v.rect_drag = Some(RectDrag {
                        kind,
                        beat: if kind == RectKind::Marquee {
                            snap_pos(beat_of(pt.x))
                        } else {
                            beat_of(pt.x)
                        },
                        y: pt.y - lanes.top() + scroll_y,
                    });
                }
            }
            // The Flex tool: a drag where there is no marker puts one there and drags it.
            if tool == TrackTool::Flex && audio && resp.drag_started() && v.flex_drag.is_none() {
                if let Some(pt) = press {
                    if crate::track_tools::flex_ready(p, ti, ri)
                        && flex_marker_under(p, ti, ri, full, pt.x).is_none()
                    {
                        flex_double_click(p, ti, ri, full, pt.x);
                    }
                }
            }
            let fade_tool = tool == TrackTool::Fade && audio;
            let moves = matches!(tool, TrackTool::Pointer | TrackTool::Pencil)
                || (tool == TrackTool::Fade && !audio);
            // A Flex marker under the pointer: grabbing it stretches the sound; it does not
            // move the region (Logic's Flex Time). On a region's edge the trim wins over a
            // marker: an Option+trim leaves a Flex marker at the edge it stretched.
            let edge_press = press
                .is_some_and(|pt| matches!(zone_at(pt), SmartZone::TrimStart | SmartZone::TrimEnd));
            let flex_hit = if matches!(tool, TrackTool::Pointer | TrackTool::Flex)
                && (tool == TrackTool::Flex || !edge_press)
            {
                press.and_then(|pt| flex_marker_under(p, ti, ri, full, pt.x))
            } else {
                None
            };
            if let (Some((marker, secs)), true) = (flex_hit, resp.drag_started()) {
                v.flex_drag = Some((ti, ri, marker, secs));
                s.flex.dragging = true;
            }
            let flex_own = v
                .flex_drag
                .is_some_and(|(dt, dr, _, _)| (dt, dr) == (ti, ri));
            if flex_own {
                // The dragged marker follows the pointer; the sound is made on release.
                if let (true, Some((_, _, marker, secs)), Some(pt)) =
                    (resp.dragged(), v.flex_drag, resp.interact_pointer_pos())
                {
                    if let Some(f) = p.tracks[ti].regions[ri]
                        .audio
                        .as_mut()
                        .and_then(|a| a.flex.as_mut())
                    {
                        let dst = f64::from((pt.x - full.left()) / full.width()) * secs;
                        crate::flex_edit::move_marker(&mut f.markers, marker, dst);
                    }
                }
                if resp.drag_stopped() {
                    v.flex_drag = None;
                    s.flex.dragging = false;
                    moved = true;
                }
            } else if fade_tool {
                // The Fade tool: the left half of the region gets a fade in, the right half a
                // fade out, as long as the pointer is dragged (in 1/16 notes, as the Inspector).
                if resp.drag_started() {
                    if let Some(pt) = press {
                        v.fade_drag = Some(beat_of(pt.x) < start_beat + len_beats / 2.0);
                    }
                }
                if let (true, Some(fade_in), Some(pt)) =
                    (resp.dragged(), v.fade_drag, resp.interact_pointer_pos())
                {
                    let beats = fade_for_drag(beat_of(pt.x), start_beat, len_beats, fade_in);
                    let region = &p.tracks[ti].regions[ri];
                    let before = if fade_in {
                        region.params.fade_in
                    } else {
                        region.params.fade_out
                    };
                    // Every selected region takes the same amount of fade (a multi-selection
                    // fades together); the dragged region is the one the pointer measures.
                    crate::region_params::add_fade_beats(p, v, fade_in, beats - before);
                }
                if resp.drag_stopped() {
                    v.fade_drag = None;
                    moved = true;
                }
            } else if moves && v.rect_drag.is_none() {
                if resp.drag_started() {
                    v.drag_tool = Some(tool);
                    if let Some(pt) = press {
                        v.grab_beats = beat_of(pt.x) - start_beat;
                    }
                    // The Pointer's click zones: an edge trims the region, an upper corner of
                    // an audio region sets a fade (and the handle on a fade bends it), the body
                    // moves. The fade reuses the Fade tool's own drag state.
                    let reg = &p.tracks[ti].regions[ri];
                    // The drag works in bars counted from the song's start (bar 1 = 0), while
                    // `start_bar` is 1-based: keep the region's end where it is when the start
                    // is trimmed, and its start where it is when the end is. An audio region's
                    // start trim also hides the beginning of its content instead of moving it
                    // (see `region_edit::audio_start_trim`).
                    let span = (reg.start_bar - 1.0, reg.start_bar - 1.0 + reg.len_bars);
                    v.trim_drag = None;
                    v.stretch_trim = None;
                    v.move_drag = false;
                    match press_zone {
                        Some(SmartZone::FadeIn) => v.fade_drag = Some(true),
                        Some(SmartZone::FadeOut) => v.fade_drag = Some(false),
                        Some(SmartZone::FadeCurveIn) => v.curve_drag = Some(true),
                        Some(SmartZone::FadeCurveOut) => v.curve_drag = Some(false),
                        Some(SmartZone::TrimStart) => {
                            // Option: stretch the region's sound to the new length with Flex
                            // (Logic's Flex Time) instead of hiding content.
                            let stretch = begin_stretch(p, v, ti, ri, mods.alt);
                            if stretch {
                                s.flex.dragging = true;
                            }
                            v.trim_drag = Some(TrimDrag {
                                track: ti,
                                region: ri,
                                start: span.0,
                                end: span.1,
                                at_start: true,
                                content_offset: p.tracks[ti].regions[ri]
                                    .audio
                                    .as_ref()
                                    .map_or(0, |a| a.content_offset),
                                stretch,
                            })
                        }
                        Some(SmartZone::TrimEnd) => {
                            let stretch = begin_stretch(p, v, ti, ri, mods.alt);
                            if stretch {
                                s.flex.dragging = true;
                            }
                            v.trim_drag = Some(TrimDrag {
                                track: ti,
                                region: ri,
                                start: span.0,
                                end: span.1,
                                at_start: false,
                                content_offset: 0,
                                stretch,
                            })
                        }
                        Some(SmartZone::Gain) => {
                            // Vertical: up raises the region's gain, down lowers it.
                            v.gain_drag = Some((
                                press.map_or(0.0, |p| p.y),
                                p.tracks[ti].regions[ri].params.gain_db,
                            ));
                        }
                        // The slice band is a click, not a drag.
                        Some(SmartZone::Slice) => {}
                        _ => v.move_drag = true,
                    }
                    // Every selected region moves with the one being dragged: each remembers
                    // where it started.
                    let mut group: Vec<(usize, usize, f64)> = v
                        .selection()
                        .into_iter()
                        .filter_map(|(gt, gr)| {
                            let reg = p.tracks.get(gt)?.regions.get(gr)?;
                            Some((gt, gr, p.region_start_beats(reg)))
                        })
                        .collect();
                    if !group.iter().any(|g| (g.0, g.1) == (ti, ri)) {
                        group.push((ti, ri, start_beat));
                    }
                    v.group_drag = group;
                }
                let pt = resp.interact_pointer_pos();
                if let (true, Some(pt)) = (resp.dragged(), pt) {
                    if let Some(fade_in) = v.fade_drag {
                        // A fade corner of the Pointer behaves exactly like the Fade tool.
                        let beats = fade_for_drag(beat_of(pt.x), start_beat, len_beats, fade_in);
                        let region = &p.tracks[ti].regions[ri];
                        let before = if fade_in {
                            region.params.fade_in
                        } else {
                            region.params.fade_out
                        };
                        crate::region_params::add_fade_beats(p, v, fade_in, beats - before);
                        moved = true;
                    } else if v.curve_drag.is_some() {
                        // The curve handle: the curve whose line passes nearest the pointer.
                        let level = (inner.bottom() - pt.y) / inner.height().max(1.0);
                        crate::region_params::set_fade_curve(
                            p,
                            v,
                            crate::track_tools::curve_for_level(level),
                        );
                        moved = true;
                    } else if let Some((y0, db0)) = v.gain_drag {
                        // Each region moves from its own gain by the same amount: the dragged
                        // one's target comes from the drag, the others follow its step.
                        let target = crate::track_tools::gain_after_drag(db0, y0, pt.y);
                        let current = p.tracks[ti].regions[ri].params.gain_db;
                        crate::region_params::add_gain_db(p, v, target - current);
                        moved = true;
                    } else if let Some(d) = v.trim_drag {
                        if (d.track, d.region) == (ti, ri) {
                            let (edge, offset) =
                                trim_edge(p, d, snap_pos(beat_of(pt.x).max(0.0)), step);
                            let min = p.beats_to_bar(step) as f32;
                            let (start, end) = if d.at_start {
                                (edge, d.end)
                            } else {
                                (d.start, edge)
                            };
                            // An Option drag time-stretches: the region's new length is the
                            // target the Flex edit stretches its sound to.
                            let target = d.stretch.then(|| {
                                let map = p.tempo_map();
                                (map.seconds_at(p.bar_to_beats(f64::from(end)))
                                    - map.seconds_at(p.bar_to_beats(f64::from(start))))
                                .max(1e-4)
                            });
                            if let Some(reg) = p.tracks[ti].regions.get_mut(ri) {
                                reg.start_bar = start + 1.0;
                                reg.len_bars = (end - start).max(min);
                                if d.at_start && !d.stretch {
                                    // An audio region's start trim hides the beginning; the
                                    // region starts later while its content stays put.
                                    if let Some(a) = reg.audio.as_mut() {
                                        a.content_offset = offset;
                                    }
                                }
                            }
                            if let Some(target) = target {
                                apply_stretch(p, v, ti, ri, target);
                            }
                            moved = true;
                        }
                    } else if v.move_drag {
                        let nb = snap_pos((beat_of(pt.x) - v.grab_beats).max(0.0));
                        let grabbed = v
                            .group_drag
                            .iter()
                            .find(|g| (g.0, g.1) == (ti, ri))
                            .map_or(start_beat, |g| g.2);
                        let delta = nb - grabbed;
                        let moves: Vec<(usize, usize, f32)> = v
                            .group_drag
                            .iter()
                            .map(|&(gt, gr, s0)| {
                                let bar = p.beats_to_bar((s0 + delta).max(0.0)) as f32 + 1.0;
                                (gt, gr, bar)
                            })
                            .collect();
                        for (gt, gr, bar) in moves {
                            if let Some(reg) = p.tracks[gt].regions.get_mut(gr) {
                                reg.start_bar = bar;
                            }
                        }
                    }
                }
                if resp.drag_stopped() {
                    let edited = v.trim_drag.is_some()
                        || v.fade_drag.is_some()
                        || v.curve_drag.is_some()
                        || v.gain_drag.is_some();
                    if v.stretch_trim.take().is_some() {
                        // The stretch is set: the sound can be made now.
                        s.flex.dragging = false;
                    }
                    v.trim_drag = None;
                    v.fade_drag = None;
                    v.curve_drag = None;
                    v.gain_drag = None;
                    v.move_drag = false;
                    v.group_drag.clear();
                    moved = true;
                    // Dropped on another audio region: X-Fade crossfades them, the other
                    // modes leave them overlapping.
                    if !edited && audio && overlaps_another(p, ti, ri) {
                        p.tracks[ti].regions[ri].params.crossfade = v.drag_mode == DragMode::XFade;
                    }
                }
            }
            if resp.drag_stopped() && v.rect_drag.is_none() {
                v.drag_tool = None;
            }
            if v.rename.as_ref().is_some_and(|r| (r.0, r.1) == (ti, ri)) {
                rename_rect = Some(
                    Rect::from_min_size(rr.min, vec2(rr.width().max(80.0), 18.0)).intersect(lanes),
                );
            }
            let (is_audio, muted) = (
                p.tracks[ti].kind == TrackKind::Audio,
                p.tracks[ti].regions[ri].params.mute,
            );
            let folder_open = p.tracks[ti].regions[ri].folder.as_ref().map(|f| f.open);
            let generated = p.tracks[ti].regions[ri].generated.is_some();
            let shown = v.shot_menu == Some((ti, Some(ri)));
            crate::widgets::context_menu_shown(&resp, shown, |ui| {
                region_items(
                    ui,
                    is_audio,
                    muted,
                    folder_open,
                    generated,
                    ti,
                    ri,
                    &mut picked,
                );
            });
            let selected = v.is_selected(ti, ri);
            if folder_open.is_some() {
                // The triangle opens and closes the folder; the rows of an opened one are
                // swiped to pick which take plays where.
                let tri = ui.interact(
                    folder_toggle_rect(full).intersect(lanes),
                    id(("take_toggle", ti, ri)),
                    Sense::click(),
                );
                if tri.clicked() {
                    picked = Some(CtxAction::ToggleTakeFolder(ti, ri));
                    v.select_only(ti, ri);
                }
                if folder_open == Some(true) {
                    let n = p.tracks[ti].regions[ri]
                        .folder
                        .as_ref()
                        .map_or(0, |f| f.takes.len());
                    for take in 0..n {
                        let row = take_row_rect(full, n, take).intersect(lanes);
                        if row.width() <= 0.0 || row.height() <= 0.0 {
                            continue;
                        }
                        let resp = ui.interact(
                            row,
                            id(("take_row", ti, ri, take)),
                            Sense::click_and_drag(),
                        );
                        let Some(region) = p.tracks[ti].regions.get_mut(ri) else {
                            continue;
                        };
                        let Some(folder) = region.folder.as_mut() else {
                            continue;
                        };
                        let grab =
                            |pt: egui::Pos2| snap_pos((beat_of(pt.x) - start_beat).max(0.0)) as f32;
                        if resp.drag_started() {
                            if let Some(pt) = resp.interact_pointer_pos() {
                                v.swipe = Some((folder.comp.clone(), grab(pt)));
                            }
                        }
                        if resp.dragged() {
                            if let (Some((orig, anchor)), Some(pt)) =
                                (v.swipe.as_ref(), resp.interact_pointer_pos())
                            {
                                folder.comp = orig.clone();
                                folder.swipe(take, *anchor, grab(pt));
                                folder.apply(&mut region.notes, &mut region.controls);
                            }
                        }
                        if resp.drag_stopped() {
                            v.swipe = None;
                            moved = true;
                        }
                        if resp.clicked() {
                            // A click picks the whole take.
                            let len = folder.len;
                            folder.swipe(take, 0.0, len);
                            folder.apply(&mut region.notes, &mut region.controls);
                            moved = true;
                        }
                    }
                }
                if let Some(folder) = p.tracks[ti].regions[ri].folder.as_ref() {
                    draw_take_folder(
                        &g,
                        full,
                        &p.tracks[ti],
                        &p.tracks[ti].regions[ri],
                        folder,
                        beat_px,
                        selected,
                        silenced_by_solo(p, ti),
                    );
                    continue;
                }
            }
            let tr = &p.tracks[ti];
            draw_region(
                &g,
                rr,
                full,
                p,
                tr,
                &tr.regions[ri],
                p.effective_fades(ti, ri),
                beat_px,
                &tempo,
                selected,
                rec_targets.contains(&(ti, ri)),
                silenced_by_solo(p, ti),
                ti as u32 * 77 + ri as u32 * 13 + 3,
            );
        }
    }
    // The latched Smart Tool zone lasts only as long as the press it was taken from.
    if !ui.input(|i| i.pointer.any_down()) {
        v.press_zone = None;
    }
    // ---- the tools' clicks, done once the regions are drawn (some of them change a track's
    // regions, which cannot happen while the regions are being walked)
    if let Some(click) = tool_click {
        match click {
            ToolClick::Erase(t, r) => {
                crate::track_tools::erase(p, v, t, r);
                v.prune(p);
                moved = true;
            }
            ToolClick::Mute(t, r) => {
                crate::track_tools::mute(p, v, t, r);
                moved = true;
            }
            ToolClick::Glue(t, r) => {
                if crate::track_tools::glue(p, v, t, r) {
                    moved = true;
                }
            }
            ToolClick::Rename(t, r) => {
                if let Some(name) = p
                    .tracks
                    .get(t)
                    .and_then(|tr| tr.regions.get(r))
                    .map(|reg| reg.name.clone())
                {
                    v.rename = Some((t, r, name));
                    v.rename_fresh = true;
                }
            }
            ToolClick::Scissors(t, r, at, repeat) => {
                if crate::track_tools::scissors(p, v, t, r, at, repeat) {
                    moved = true;
                }
            }
            ToolClick::RemoveFade(_, _, fade_in) => {
                // Option-click with the Fade tool: the fade goes from every selected region.
                crate::region_params::remove_fade(p, v, fade_in);
                moved = true;
            }
            ToolClick::MarqueeAt(_, at) => {
                // A click with the Marquee locates the playhead (Logic).
                v.marquee = None;
                p.position_beats = at;
            }
            ToolClick::ZoomBack => {
                if let Some((bar_w, row_h, sx, sy)) = v.zoom_back.pop() {
                    v.bar_w = bar_w;
                    v.row_h = row_h;
                    v.scroll_x = sx;
                    v.scroll_y = sy;
                }
            }
            ToolClick::FlexMarker(t, r, rect, x) => {
                if crate::track_tools::flex_ready(p, t, r)
                    && flex_double_click(p, t, r, rect, x).is_some()
                {
                    moved = true;
                }
            }
        }
    }
    // The Solo tool: letting go puts every track's Solo back and stops the scrub; it also ends
    // when the playhead runs past the region's end.
    if let Some(hold) = v.solo_hold.take() {
        let past_end = p.position_beats >= hold.end_beat;
        if ui.input(|i| i.pointer.any_down()) && !past_end {
            v.solo_hold = Some(hold);
        } else {
            if past_end {
                p.position_beats = hold.end_beat;
            }
            crate::track_tools::solo_end(p, hold);
            moved = true;
        }
    }
    // ---- what the Pointer would do on the region it hovers (Logic's Smart Tool, drawn)
    v.stretch_indicator = None;
    if let Some(h) = &hover {
        crate::track_tools::draw_hover(
            &g, h.full, h.clip, h.zone, h.audio, h.fades, h.handles, h.pointer, h.slice_x,
            h.gain_db,
        );
        if let Some((at, text)) = &h.bubble {
            crate::track_tools::draw_bubble(&g, lanes, *at, text);
        }
        // The Option+trim time stretch: the edge whose drag stretches the sound (or the edge
        // being dragged now) shows Logic's Flex indicator.
        let from_drag = v
            .trim_drag
            .filter(|d| d.stretch && (d.track, d.region) == (h.track, h.region))
            .map(|d| (d.track, d.region, d.at_start));
        let from_hover = (ui.input(|i| i.modifiers.alt) || v.shot_stretch)
            .then(|| match h.zone {
                SmartZone::TrimStart => Some(true),
                SmartZone::TrimEnd => Some(false),
                _ => None,
            })
            .flatten()
            .filter(|_| crate::flex_edit::stretchable_len(p, h.track, h.region).is_some())
            .map(|at_start| (h.track, h.region, at_start));
        if let Some((ti, ri, at_start)) = from_drag.or(from_hover) {
            v.stretch_indicator = Some((ti, ri, at_start));
            draw_stretch_indicator(&g, h.full, h.clip, at_start);
        }
    }
    // The marquee selection: a band over the tracks it covers; Delete removes what is inside.
    if let Some(m) = v.marquee {
        if m.has_length() {
            let top = rows
                .get(m.first_track)
                .map_or(lanes.top(), |(t, _)| lanes.top() + t - scroll_y);
            let bottom = rows
                .get(m.last_track)
                .map_or(lanes.bottom(), |(t, h)| lanes.top() + t + h - scroll_y);
            let band = Rect::from_min_max(pos2(x_of(m.from), top), pos2(x_of(m.to), bottom))
                .intersect(lanes);
            if band.width() > 0.0 && band.height() > 0.0 {
                g.rect_filled(band, 0.0, Color32::from_white_alpha(38));
                g.rect_stroke(
                    band,
                    0.0,
                    Stroke::new(1.0, Color32::from_white_alpha(170)),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    // A rectangle being dragged (the Marquee and Zoom tools, the Pointer's marquee zone):
    // drawn as it grows, applied when it is let go.
    if let Some(rd) = v.rect_drag {
        let now = ui.ctx().pointer_latest_pos();
        if let Some(pt) = now {
            let cur_beat = if rd.kind == RectKind::Marquee {
                snap_pos(beat_of(pt.x))
            } else {
                beat_of(pt.x)
            };
            let cur_y = pt.y - lanes.top() + scroll_y;
            let a = pos2(x_of(rd.beat), lanes.top() + rd.y - scroll_y);
            let b = pos2(x_of(cur_beat), lanes.top() + cur_y - scroll_y);
            let rect = Rect::from_two_pos(a, b).intersect(lanes);
            draw_rubber_band(&g, rect, rd.kind == RectKind::Select);
            if ui.input(|i| i.pointer.any_released()) {
                match rd.kind {
                    RectKind::Marquee => {
                        let first = row_at(&rows, rd.y).unwrap_or(0);
                        let last = row_at(&rows, cur_y).unwrap_or(first);
                        let m =
                            crate::track_tools::Marquee::new((first, rd.beat), (last, cur_beat));
                        if m.has_length() {
                            v.marquee = Some(m);
                            p.position_beats = m.from;
                        } else {
                            v.marquee = None;
                        }
                    }
                    // The rubber band's selection followed the band while it was dragged; the
                    // press's Command/Shift base is no longer needed.
                    RectKind::Select => {
                        v.select_base.clear();
                    }
                    RectKind::Zoom => {
                        let picked = Rect::from_min_max(
                            pos2((rd.beat * f64::from(beat_px)) as f32, rd.y),
                            pos2((cur_beat * f64::from(beat_px)) as f32, cur_y),
                        );
                        if picked.width() >= 4.0 && picked.height() >= 4.0 {
                            v.zoom_back.push((v.bar_w, v.row_h, v.scroll_x, v.scroll_y));
                            let (bar_w, row_h, sx, sy) = crate::track_tools::zoom_to_rect(
                                v.bar_w,
                                v.row_h,
                                picked,
                                lanes.size(),
                            );
                            v.bar_w = bar_w;
                            v.row_h = row_h;
                            v.scroll_x = sx;
                            v.scroll_y = sy;
                        }
                    }
                }
                v.rect_drag = None;
                v.drag_tool = None;
            }
        } else {
            v.rect_drag = None;
            v.drag_tool = None;
            v.select_base.clear();
        }
    }
    // The layout pictures' rubber band: the press-and-drag state of a selection would be gone
    // by the frame the picture is taken, so a scene can freeze one over the tracks.
    if let Some(((t0, b0), (t1, b1))) = v.shot_band {
        let row = |i: usize| rows.get(i).map_or((0.0, v.row_h), |&r| r);
        let (top0, _) = row(t0.min(t1));
        let (top1, h1) = row(t0.max(t1));
        let band = Rect::from_min_max(
            pos2(x_of(b0.min(b1)), lanes.top() + top0 - scroll_y),
            pos2(x_of(b0.max(b1)), lanes.top() + top1 + h1 - scroll_y),
        )
        .intersect(lanes);
        draw_rubber_band(&g, band, true);
    }
    // The Text tool's name field, over the region it renames. Enter keeps the new name, Escape
    // leaves it alone.
    if let Some(rect) = rename_rect {
        if let Some((ti, ri, mut name)) = v.rename.take() {
            let resp = ui.put(
                rect,
                egui::TextEdit::singleline(&mut name)
                    .id(id(("region_rename", ti, ri)))
                    .desired_width(rect.width()),
            );
            if v.rename_fresh {
                resp.request_focus();
                v.rename_fresh = false;
            }
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            // Enter, or a click on anything else, keeps the new name.
            if escape {
                v.rename = None;
            } else if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                if crate::track_tools::rename(p, ti, ri, &name) {
                    moved = true;
                }
            } else {
                v.rename = Some((ti, ri, name));
            }
        }
    }
    if moved {
        p.song_rev += 1;
    }

    if marker_h > 0.0 {
        let top = ruler_y + RULER_H;
        crate::marker_track::show(
            ui,
            p,
            Rect::from_min_max(
                pos2(area.left(), top),
                pos2(headers.right(), top + marker_h),
            ),
            Rect::from_min_max(pos2(lanes.left(), top), pos2(area.right(), top + marker_h)),
            x_of,
            beat_of,
            &snap_pos,
        );
    }
    if signature_h > 0.0 {
        let top = ruler_y + RULER_H + marker_h;
        crate::signature_track::show(
            ui,
            p,
            Rect::from_min_max(
                pos2(area.left(), top),
                pos2(headers.right(), top + signature_h),
            ),
            Rect::from_min_max(
                pos2(lanes.left(), top),
                pos2(area.right(), top + signature_h),
            ),
            x_of,
            beat_of,
        );
    }
    if tempo_h > 0.0 {
        let top = ruler_y + RULER_H + marker_h + signature_h;
        crate::tempo_track::show(
            ui,
            p,
            Rect::from_min_max(pos2(area.left(), top), pos2(headers.right(), tracks_y)),
            Rect::from_min_max(pos2(lanes.left(), top), pos2(area.right(), tracks_y)),
            x_of,
            beat_of,
            &snap_pos,
        );
    }

    // ---- Automation lanes over the tracks (View > Show Automation, A), registered after the
    // regions so a click goes to the lane.
    // The Automation Select and Automation Curve tools edit the lanes: the lane mode follows
    // the tool (Logic).
    let lane_mode = v
        .drag_tool
        .unwrap_or(v.active_tool(ui.input(|i| i.modifiers.command)))
        .lane_mode();
    if v.show_auto {
        let from = beat_of(lanes.left());
        let span = (lanes.width() / beat_px) as f64;
        let left_x = x_of(from);
        for (ti, &(top, row_h)) in rows.iter().enumerate() {
            let t = &p.tracks[ti];
            if row_h <= 0.0 || t.is_stack_parent() {
                continue;
            }
            let y = lanes.top() + top - scroll_y;
            let sub_h = sub_lanes_height(t, true);
            let base_h = row_h - extra_height(t, true);
            let main_target = if crate::automation::lane_label(t, t.auto.shown) == "?" {
                crate::model::AutoTarget::Volume
            } else {
                t.auto.shown
            };
            // The main lane over the regions, then the subtracks under the track.
            let mut lanes_of = vec![(
                0usize,
                main_target,
                Rect::from_min_size(pos2(left_x, y + 2.0), vec2(lanes.width(), base_h - 4.0)),
            )];
            if sub_h > 0.0 {
                for (k, target) in t.auto.sub_lanes.iter().enumerate() {
                    let ly = y + row_h - sub_h + k as f32 * SUB_LANE_H;
                    lanes_of.push((
                        k + 1,
                        *target,
                        Rect::from_min_size(
                            pos2(left_x, ly + 2.0),
                            vec2(lanes.width(), SUB_LANE_H - 4.0),
                        ),
                    ));
                }
            }
            for (key, target, rect) in lanes_of {
                let clip = rect.intersect(lanes);
                if clip.height() <= 4.0
                    || crate::automation::lane_label(&p.tracks[ti], target) == "?"
                {
                    continue;
                }
                if key > 0 {
                    let gl = ui.painter_at(lanes);
                    gl.rect_filled(clip.expand2(vec2(0.0, 2.0)), 0.0, Color32::from_gray(0x26));
                }
                let mine = v.auto_drag.as_ref().is_some_and(|d| d.0 == (ti, key));
                let mut edit = match v.auto_drag.take() {
                    Some((t, e)) if t == (ti, key) => e,
                    other => {
                        v.auto_drag = other;
                        Default::default()
                    }
                };
                let view = crate::automation::LaneView {
                    rect,
                    clip,
                    from,
                    span,
                    on_track: true,
                    key,
                    mode: lane_mode,
                };
                crate::automation::lane(ui, p, &mut edit, ti, target, view);
                // One lane at a time keeps a selection or a drag.
                if edit.drag.is_some() || !edit.sel.is_empty() {
                    v.auto_drag = Some(((ti, key), edit));
                } else if mine {
                    v.auto_drag = None;
                }
            }
        }
    }

    // ---- keyboard: Delete, Cmd/Ctrl+R and Escape
    if !ui.ctx().egui_wants_keyboard_input() && !s.piano_focus {
        let (del, rep, escape) = ui.input(|i| {
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.modifiers.command && i.key_pressed(Key::R),
                i.key_pressed(Key::Escape),
            )
        });
        // Escape clears the region selection (and a rubber band still in the air).
        if escape && v.rename.is_none() {
            v.clear_selection();
            v.rect_drag = None;
            v.select_base.clear();
            v.marquee = None;
        }
        if del {
            // A marquee selection deletes what is inside it (Logic); without one, the selected
            // regions go.
            match v.marquee.take() {
                Some(m) if crate::track_tools::marquee_delete(p, v, &m) => {}
                _ => delete_selected(p, v),
            }
        }
        if rep {
            repeat_selected(p, v);
        }
    }

    // ---- headers
    let gh = ui.painter_at(headers);
    gh.rect_filled(headers, 0.0, Color32::from_gray(0x3a));
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let y = headers.top() + top - scroll_y;
        if y + row_h < headers.top() || y > headers.bottom() {
            continue;
        }
        // The subtracks' headers go under the track's own.
        let sub_h = sub_lanes_height(&p.tracks[i], v.show_auto);
        let hdr = Rect::from_min_size(pos2(headers.left(), y), vec2(HEADER_W, row_h - sub_h));
        let peaks = meters.tracks.get(i).copied().unwrap_or((0.0, 0.0));
        let silenced = silenced_by_solo(p, i);
        let state = HeaderState {
            reduction: meters.reduction.get(i).copied().unwrap_or(0.0),
            peaks,
            silenced,
            picked: v.track_extra.contains(&i),
            auto: v.show_auto,
        };
        let resp = header(ui, &gh, p, i, hdr, state);
        // Q35: double-clicking the header's name edits the track in place, through the same
        // helper as the Mixer and the Inspector. Region names keep their own rename gesture.
        let name_r = header_name_rect(p, i, hdr);
        let same_name = s
            .mixer
            .track_rename
            .as_ref()
            .is_some_and(|r| r.track == i && r.origin == crate::mixer::RenameOrigin::Arrange);
        if resp.double_clicked()
            && !p.header_hidden.contains(&HeaderPart::Name)
            && !same_name
            && resp
                .interact_pointer_pos()
                .is_some_and(|pt| name_r.contains(pt))
        {
            crate::mixer::commit_pending_rename(p, &mut s.mixer.track_rename);
            s.mixer.track_rename = Some(crate::mixer::TrackRename {
                track: i,
                name: p.tracks[i].name.clone(),
                fresh: true,
                origin: crate::mixer::RenameOrigin::Arrange,
            });
        }
        if s.mixer
            .track_rename
            .as_ref()
            .is_some_and(|r| r.track == i && r.origin == crate::mixer::RenameOrigin::Arrange)
        {
            let field = Rect::from_center_size(name_r.center(), vec2(name_r.width(), 20.0));
            crate::mixer::track_rename_field(
                ui,
                field,
                i,
                crate::mixer::RenameOrigin::Arrange,
                p,
                &mut s.mixer.track_rename,
            );
        }
        if v.show_auto && !p.tracks[i].is_stack_parent() {
            sub_lane_headers(ui, &gh, p, i, hdr, sub_h);
        }
        // Q22: dragging a header reorders the list. The gap under the pointer is where the
        // track (with its children) would go; the model clamps a child inside its stack.
        if resp.drag_started() && s.mixer.track_rename.is_none() {
            v.track_drag = Some(i);
        }
        if v.track_drag.is_some() {
            if let Some(pt) = ui.ctx().pointer_latest_pos() {
                v.track_drop = Some(drop_gap(&rows, headers, scroll_y, pt.y));
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        // Shift and Command keep the other selected tracks; a right-click on an unselected
        // track selects it alone, as Logic does.
        if resp.clicked() && !crate::widgets::context_click(&resp) {
            let m = ui.input(|k| k.modifiers);
            v.click_track(p, i, m.shift, m.command);
        } else if crate::widgets::context_click(&resp) && !v.track_selected(p, i) {
            v.click_track(p, i, false, false);
        }
        let stackable = v.selected_tracks(p).len() >= 2;
        let t = &p.tracks[i];
        let info = TrackInfo {
            i,
            folder: t.is_stack_parent(),
            stackable,
            mute: t.mute,
            solo: t.solo,
            custom_height: t.height != 1.0,
            last: p.tracks.len() == 1,
            groove: t.params.groove,
            follow_groove: crate::groove::groove_track(p)
                .filter(|g| *g != i)
                .map(|_| t.params.follow_groove),
        };
        let shown = v.shot_menu == Some((i, None));
        crate::widgets::context_menu_shown(&resp, shown, |ui| track_items(ui, &info, &mut picked));
    }
    // Q22: the line where the dragged track would go, across the headers and the lanes.
    let drag = (v.track_drag, v.track_drop);
    if let (Some(_), Some(insert)) = drag {
        let y = gap_y(&rows, headers, scroll_y, insert);
        let accent = Color32::from_rgb(0x7e, 0xf0, 0xc0);
        ui.painter_at(Rect::from_min_max(
            pos2(headers.left(), headers.top()),
            pos2(lanes.right(), lanes.bottom()),
        ))
        .line_segment(
            [pos2(headers.left(), y), pos2(lanes.right(), y)],
            Stroke::new(2.0, accent),
        );
    }
    if let Some(action) = picked {
        apply_ctx(action, p, s, lanes.width());
    }
    let v = &mut s.tracks;
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        v.track_drag = None;
        v.track_drop = None;
    }
    if ui.input(|i| i.pointer.any_released()) {
        if let (Some(from), Some(insert)) = (v.track_drag.take(), v.track_drop.take()) {
            if let Some(new_from) = p.move_track(from, insert) {
                p.selected_track = new_from;
                v.track_extra.clear();
            }
        }
    }

    // ---- individual track height: drag the lower edge of a track (header or lane), as in
    // Logic. Registered after headers and regions so the edge wins over them.
    let edges = Rect::from_min_max(pos2(headers.left(), lanes.top()), lanes.right_bottom());
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let bottom = lanes.top() + top + row_h - scroll_y;
        if bottom < edges.top() || bottom > edges.bottom() {
            continue;
        }
        let edge = Rect::from_min_max(
            pos2(edges.left(), bottom - RESIZE_GRIP),
            pos2(edges.right(), bottom + RESIZE_GRIP),
        )
        .intersect(edges);
        let resp = ui
            .interact(edge, id(("track_edge", i)), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if resp.dragged() {
            if let (Some(pt), Some(t)) = (resp.interact_pointer_pos(), p.tracks.get_mut(i)) {
                let wanted = pt.y - (bottom - row_h) - extra_height(t, v.show_auto);
                t.height = (wanted / v.row_h).clamp(Track::MIN_HEIGHT, Track::MAX_HEIGHT);
            }
        }
        if resp.double_clicked() {
            if let Some(t) = p.tracks.get_mut(i) {
                t.height = 1.0;
            }
        }
    }
    gh.line_segment(
        [headers.right_top(), headers.right_bottom()],
        Stroke::new(1.0, palette::palette().hair),
    );

    // ---- corner above the headers: "+" (new track), duplicate track, global tracks
    let gc = ui.painter_at(corner);
    gc.rect_filled(corner, 0.0, Color32::from_gray(0x3a));
    gc.line_segment(
        [corner.left_bottom(), corner.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let plus = Rect::from_center_size(
        pos2(corner.left() + 18.0, corner.center().y),
        vec2(24.0, 18.0),
    );
    let pr = ui.interact(plus, id("plus"), Sense::click());
    gc.rect_filled(
        plus,
        4.0,
        if pr.hovered() {
            Color32::from_gray(0x66)
        } else {
            palette::palette().ctrl
        },
    );
    gc.line_segment(
        [
            plus.center() + vec2(-5.0, 0.0),
            plus.center() + vec2(5.0, 0.0),
        ],
        stroke(palette::palette().text),
    );
    gc.line_segment(
        [
            plus.center() + vec2(0.0, -5.0),
            plus.center() + vec2(0.0, 5.0),
        ],
        stroke(palette::palette().text),
    );
    if pr.clicked() {
        s.new_track.open();
    }
    let dup = Rect::from_center_size(
        pos2(plus.right() + 18.0, corner.center().y),
        vec2(24.0, 18.0),
    );
    let dr = ui.interact(dup, id("dup"), Sense::click());
    let dup_bg = if dr.hovered() {
        Color32::from_gray(0x66)
    } else {
        palette::palette().ctrl
    };
    gc.rect_filled(dup, 4.0, dup_bg);
    gc.rect_stroke(
        Rect::from_center_size(dup.center() + vec2(1.5, -1.5), vec2(8.0, 7.0)),
        1.0,
        stroke(palette::palette().text),
        StrokeKind::Middle,
    );
    gc.rect_filled(
        Rect::from_center_size(dup.center() + vec2(-1.5, 1.5), vec2(8.0, 7.0)),
        1.0,
        dup_bg,
    );
    gc.rect_stroke(
        Rect::from_center_size(dup.center() + vec2(-1.5, 1.5), vec2(8.0, 7.0)),
        1.0,
        stroke(palette::palette().text),
        StrokeKind::Middle,
    );
    if dr.clicked() {
        if let Some(t) = p.tracks.get(p.selected_track).cloned() {
            p.tracks.insert(p.selected_track + 1, t);
            p.vca_inserted(p.selected_track + 1);
            // The copy keeps its VCA (the shift above also moved the copy's own entry).
            let copy = p.selected_track + 1;
            let vca = p.tracks[p.selected_track].vca;
            p.tracks[copy].vca = vca;
            p.selected_track += 1;
            p.song_rev += 1;
        }
    }
    let gt = Rect::from_center_size(
        pos2(corner.right() - 18.0, corner.center().y),
        vec2(24.0, 18.0),
    );
    gc.rect_stroke(
        Rect::from_center_size(gt.center(), vec2(14.0, 10.0)),
        1.5,
        stroke(palette::palette().label),
        StrokeKind::Middle,
    );
    gc.line_segment(
        [
            gt.center() + vec2(-7.0, -1.5),
            gt.center() + vec2(7.0, -1.5),
        ],
        stroke(palette::palette().label),
    );

    // ---- ruler
    let gr = ui.painter_at(ruler);
    gr.rect_filled(ruler, 0.0, ruler_bg());
    gr.line_segment(
        [ruler.left_bottom(), ruler.right_bottom()],
        Stroke::new(1.0, palette::palette().hair2),
    );
    // The stretch of the ruler over the selected region turns gold, as in Logic.
    let selection = v
        .selected
        .and_then(|(t, r)| p.tracks.get(t)?.regions.get(r))
        .map(|r| (p.region_start_beats(r), p.region_end_beats(r)));
    if let Some((start, end)) = selection {
        let band = Rect::from_min_max(
            pos2(x_of(start).max(ruler.left()), ruler.top()),
            pos2(x_of(end).min(ruler.right()), ruler.bottom()),
        );
        if band.width() > 0.0 {
            gr.rect_filled(band, 0.0, RULER_SELECTION);
            gr.line_segment(
                [band.left_bottom(), band.right_bottom()],
                Stroke::new(1.0, RULER_SELECTION_EDGE),
            );
        }
    }
    if p.cycle {
        // Handoff §1: the cycle is a 9 px bar at 85 %, radius 3, at the ruler's top.
        let band = Rect::from_min_max(
            pos2(x_of(p.cycle_start), ruler.top() + 2.0),
            pos2(x_of(p.cycle_end), ruler.top() + 11.0),
        );
        gr.rect_filled(
            band,
            3.0,
            Color32::from_rgba_unmultiplied(
                palette::CYCLE.r(),
                palette::CYCLE.g(),
                palette::CYCLE.b(),
                217,
            ),
        );
    }
    let label_every = [1i64, 2, 4, 8, 16, 32]
        .into_iter()
        .find(|n| *n as f32 * v.bar_w >= 34.0)
        .unwrap_or(64);
    for bar in &bars {
        let b = bar.bar0 as i64;
        let x = x_of(bar.start);
        let beat = bar.start;
        let in_cycle = p.cycle && beat >= p.cycle_start && beat < p.cycle_end;
        let in_selection = selection.is_some_and(|(s0, s1)| beat >= s0 && beat < s1);
        let col = if in_cycle {
            Color32::from_gray(0x2a)
        } else if in_selection {
            Color32::WHITE
        } else {
            palette::palette().text
        };
        if b % label_every == 0 {
            gr.line_segment(
                [pos2(x, ruler.top() + 4.0), pos2(x, ruler.bottom())],
                Stroke::new(1.0, col.gamma_multiply(0.7)),
            );
            gr.text(
                pos2(x + 3.0, ruler.top() + 4.0),
                Align2::LEFT_TOP,
                (b + 1).to_string(),
                FontId::monospace(crate::fonts::LABEL),
                col,
            );
        } else {
            gr.line_segment(
                [pos2(x, ruler.bottom() - 7.0), pos2(x, ruler.bottom())],
                Stroke::new(1.0, col.gamma_multiply(0.6)),
            );
        }
        if beat_px * bar.unit as f32 >= 10.0 {
            for k in 1..bar.num {
                let xb = x_of(bar.start + k as f64 * bar.unit);
                gr.line_segment(
                    [pos2(xb, ruler.bottom() - 4.0), pos2(xb, ruler.bottom())],
                    Stroke::new(1.0, col.gamma_multiply(0.45)),
                );
            }
        }
    }
    // Upper half: click toggles cycle, drag sets it (snapped to bars). Lower half: locate.
    let upper = Rect::from_min_max(ruler.min, pos2(ruler.right(), ruler.center().y));
    let lower = Rect::from_min_max(pos2(ruler.left(), ruler.center().y), ruler.max);
    let up = ui.interact(upper, id("ruler_cycle"), Sense::click_and_drag());
    // The cycle covers whole bars: the bar pressed in, through the bar the mouse is in now
    // (Traven: hard to grab the right number of bars). The press point's bar is the anchor.
    let bar_floor = |b: f64| p.bar_to_beats(p.beats_to_bar(b.max(0.0) + 1e-9).floor());
    if up.drag_started() {
        v.cycle_anchor = ui.input(|i| i.pointer.press_origin()).map(|pt| bar_floor(beat_of(pt.x)));
    }
    if let (Some(anchor), true, Some(pt)) =
        (v.cycle_anchor, up.dragged(), up.interact_pointer_pos())
    {
        let here = bar_floor(beat_of(pt.x));
        let (start, end) = if here >= anchor {
            (anchor, p.bar_to_beats(p.beats_to_bar(here + 1e-9).floor() + 1.0))
        } else {
            (here, p.bar_to_beats(p.beats_to_bar(anchor + 1e-9).floor() + 1.0))
        };
        p.cycle_start = start;
        p.cycle_end = end;
        p.cycle = true;
        // How many bars, at the pointer, while dragging.
        let bars = (p.beats_to_bar(end - 1e-9) - p.beats_to_bar(start + 1e-9)).round() as i64 + 0;
        let bars = bars.max(1);
        let tag = Rect::from_min_size(pos2(pt.x + 10.0, ruler.top() + 1.0), vec2(62.0, 15.0));
        gr.rect_filled(tag, 4.0, Color32::from_rgb(0xf5, 0xb0, 0x2e));
        gr.text(
            tag.center(),
            Align2::CENTER_CENTER,
            format!("{bars} {}", if bars == 1 { tr("bar") } else { tr("bars") }),
            FontId::proportional(10.5),
            Color32::from_rgb(0x1a, 0x12, 0x00),
        );
    }
    if up.drag_stopped() {
        v.cycle_anchor = None;
    }
    if up.clicked() {
        p.cycle = !p.cycle;
    }
    let low = ui.interact(lower, id("ruler_locate"), Sense::click_and_drag());
    if let Some(pt) = low.interact_pointer_pos() {
        if low.clicked() || low.dragged() {
            p.position_beats = beat_of(pt.x);
        }
    }

    // ---- playhead
    let px = x_of(p.position_beats);
    // Grab the playhead's head in the ruler and drag it anywhere in the song (back to the
    // start, past the end of the view, ...). Registered after the ruler so the head wins over
    // the cycle area; kept alive while dragging even when the head leaves the view.
    let head_id = id("playhead_head");
    let visible = px >= lanes.left() && px <= lanes.right();
    if visible || ui.ctx().is_being_dragged(head_id) {
        let grab = Rect::from_min_max(
            pos2(px - PLAYHEAD_GRAB, ruler.top()),
            pos2(px + PLAYHEAD_GRAB, ruler.bottom()),
        );
        let resp = ui
            .interact(grab, head_id, Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if resp.dragged() {
            if let Some(pt) = resp.interact_pointer_pos() {
                p.position_beats = playhead_beat(pt.x, lanes.left(), scroll_x, beat_px);
            }
        }
    }
    if visible {
        let (line_c, head_c, edge_c) = playhead_colors(p.recording);
        let gp = ui.painter_at(Rect::from_min_max(
            ruler.min,
            pos2(area.right(), lanes.bottom()),
        ));
        gp.line_segment(
            [pos2(px, ruler.top() + 6.0), pos2(px, lanes.bottom())],
            Stroke::new(1.0, line_c),
        );
        let head = vec![
            pos2(px - 6.0, ruler.top() + 2.0),
            pos2(px + 6.0, ruler.top() + 2.0),
            pos2(px + 6.0, ruler.top() + 9.0),
            pos2(px, ruler.top() + 15.0),
            pos2(px - 6.0, ruler.top() + 9.0),
        ];
        gp.add(Shape::convex_polygon(
            head,
            head_c,
            Stroke::new(1.0, edge_c),
        ));
    }
    selection_hint(ui, &s.tracks, hint_rect);
}

/// The Tracks area's contextual hint line under the lanes: the selection gestures on the left,
/// and how many regions are selected (and that every edit reaches all of them) on the right.
/// Quick Help has the same list in full; this line is where the user meets it while working.
fn selection_hint(ui: &Ui, v: &TracksView, rect: Rect) {
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 0.0, palette::palette().panel);
    g.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, palette::palette().hair),
    );
    let font = FontId::proportional(10.5);
    let count = v.selection().len();
    let mut right = rect.right() - 8.0;
    if count > 1 {
        let count_text = trf(
            "{} regions selected — edits apply to all of them",
            &[&count],
        );
        let galley = g.layout_no_wrap(count_text, font.clone(), palette::palette().text);
        right -= galley.size().x;
        g.galley(
            pos2(right, rect.center().y - galley.size().y / 2.0),
            galley,
            palette::palette().text,
        );
        right -= 12.0;
    }
    let text = tr(
        "Click: select · ⌘-click: add/remove · Shift-click: extend · Drag empty space: marquee · Esc: clear · ⌘A: select all",
    );
    let galley = g.layout_no_wrap(text.to_owned(), font, palette::palette().dim);
    let at = pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0);
    // A narrow window drops the line rather than drawing it over the count; Quick Help has it.
    if at.x + galley.size().x < right {
        g.galley(at, galley, palette::palette().dim);
    }
}

#[cfg(test)]
mod row_tests {
    use super::*;

    #[test]
    fn volume_slider_round_trips_and_puts_unity_two_thirds_up() {
        assert_eq!(db_to_slider(0.0), SLIDER_UNITY);
        assert_eq!(db_to_slider(-60.0), 0.0);
        assert_eq!(db_to_slider(6.0), 1.0);
        for db in [-60.0, -30.0, -12.5, -0.1, 0.0, 2.0, 6.0] {
            assert!((slider_to_db(db_to_slider(db)) - db).abs() < 1e-3, "{db}");
        }
    }

    #[test]
    fn the_toolbar_drops_its_least_used_items_first_when_narrow() {
        let all = SNAP_W + DRAG_W + TOOLS_W + WAVE_W;
        let f = fit_toolbar(all);
        assert!(f.snap && f.drag && f.tools && f.wave);
        let f = fit_toolbar(all - 1.0);
        assert!(
            f.snap && f.drag && f.tools && !f.wave,
            "waveform buttons go first"
        );
        let f = fit_toolbar(SNAP_W + DRAG_W);
        assert!(f.snap && f.drag && !f.tools && !f.wave);
        let f = fit_toolbar(SNAP_W);
        assert!(f.snap && !f.drag);
        assert_eq!(
            fit_toolbar(-50.0),
            ToolbarFit {
                snap: false,
                drag: false,
                tools: false,
                wave: false
            }
        );
    }

    #[test]
    fn fake_waveforms_are_tied_to_the_region_not_the_screen() {
        // Same place in the region, same height, however the view is scrolled.
        assert_eq!(fake_level(7, 3.25), fake_level(7, 3.25));
        let levels: Vec<f32> = (0..64).map(|k| fake_level(7, k as f32 / 16.0)).collect();
        assert!(levels.iter().all(|l| (0.0..=1.0).contains(l)));
        assert!(
            levels.windows(2).any(|w| w[0] != w[1]),
            "the waveform varies"
        );
        assert_ne!(
            fake_level(5, 1.0),
            fake_level(6, 1.0),
            "each track has its own"
        );
    }

    #[test]
    fn rows_follow_each_tracks_height() {
        let mut p = Project::demo();
        p.tracks.truncate(3);
        p.tracks[1].height = 2.0;
        p.tracks[2].height = 0.5;
        let rows = row_layout(&p, 56.0, false);
        assert_eq!(rows, vec![(0.0, 56.0), (56.0, 112.0), (168.0, 28.0)]);
        assert_eq!(row_at(&rows, 0.0), Some(0));
        assert_eq!(row_at(&rows, 167.9), Some(1));
        assert_eq!(row_at(&rows, 168.0), Some(2));
        assert_eq!(row_at(&rows, 196.0), None);
        assert_eq!(row_at(&rows, -1.0), None);
    }

    #[test]
    fn a_hidden_track_takes_no_room_until_hidden_tracks_are_shown() {
        let mut p = Project::demo();
        p.tracks.truncate(3);
        p.tracks[1].hidden = true;
        let rows = row_layout(&p, 56.0, false);
        assert_eq!(rows[1].1, 0.0, "Logic's Hide: the track takes no room");
        assert_eq!(rows[2], (56.0, 56.0), "the next track moves up");
        p.show_hidden = true;
        let shown = row_layout(&p, 56.0, false);
        assert_eq!(shown[1], (56.0, 56.0), "Show Hidden Tracks brings it back");
    }

    #[test]
    fn the_tracks_of_a_folded_folder_take_no_room() {
        let mut p = Project::demo();
        p.tracks.truncate(4);
        let folder = p.create_track_stack(&[1], false); // wraps track 1: [t0, F, t1, t2, t3]
        assert_eq!(folder, Some(1));
        let open = row_layout(&p, 56.0, false);
        assert_eq!(open.len(), 5);
        assert!(open.iter().all(|&(_, h)| h == 56.0));

        p.tracks[1].folded = true;
        let folded = row_layout(&p, 56.0, false);
        assert_eq!(folded[2].1, 0.0, "the wrapped track is hidden");
        assert_eq!(
            folded[3],
            (112.0, 56.0),
            "the next track moves up under the folder"
        );
        assert_eq!(row_at(&folded, 100.0), Some(1));
        assert_eq!(row_at(&folded, 112.0), Some(3), "hidden rows are never hit");
    }

    #[test]
    fn dragging_the_playhead_follows_the_pointer_and_stops_at_the_start() {
        // Lanes start at x = 100, scrolled by 50 px, 20 px per beat.
        assert_eq!(playhead_beat(150.0, 100.0, 50.0, 20.0), 5.0);
        assert_eq!(playhead_beat(100.0, 100.0, 0.0, 20.0), 0.0);
        // Dragged left of the lanes: pinned to the beginning of the song.
        assert_eq!(playhead_beat(20.0, 100.0, 0.0, 20.0), 0.0);
    }

    #[test]
    fn solo_silences_every_other_track_until_released() {
        let mut p = Project::demo();
        assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
        p.tracks[2].solo = true;
        assert!(!silenced_by_solo(&p, 2));
        assert!((0..p.tracks.len())
            .filter(|&i| i != 2)
            .all(|i| silenced_by_solo(&p, i)));
        // Soloing a second track adds it to what plays.
        p.tracks[4].solo = true;
        assert!(!silenced_by_solo(&p, 4) && silenced_by_solo(&p, 0));
        p.tracks[2].solo = false;
        p.tracks[4].solo = false;
        assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
    }

    #[test]
    fn beat_snap_follows_the_signature_beat() {
        // 4/4: a beat is a quarter note, as before.
        assert_eq!(snap_step(Snap::Beat, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(snap_step(Snap::Smart, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(snap_step(Snap::Bar, 20.0, 4.0, 1.0), 4.0);
        // 6/8: a beat is an eighth (0.5 quarter notes), a bar 3 quarter notes.
        assert_eq!(snap_step(Snap::Beat, 20.0, 3.0, 0.5), 0.5);
        assert_eq!(snap_step(Snap::Bar, 20.0, 3.0, 0.5), 3.0);
        // Smart snaps to eighths once an eighth is at least 12 px wide, else to bars.
        assert_eq!(snap_step(Snap::Smart, 24.0, 3.0, 0.5), 0.5);
        assert_eq!(snap_step(Snap::Smart, 20.0, 3.0, 0.5), 3.0);
        // Divisions are 16th notes in any signature.
        assert_eq!(snap_step(Snap::Division, 20.0, 3.0, 0.5), 0.25);
        assert_eq!(snap_step(Snap::Smart, 60.0, 3.0, 0.5), 0.25);
    }

    /// A 0.5 s mono 16-bit 44.1 kHz WAV: a square wave at `amp` (0..1), or silence for 0.
    fn write_square_wav(path: &std::path::Path, amp: f32) {
        let n = 22_050u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&88_200u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let s = if (i / 50) % 2 == 0 { amp } else { -amp };
            b.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    /// Runs `poll_normalize` until the scan is over (it reads the file on another thread).
    fn wait_for_normalize(p: &mut Project, s: &mut UiState) {
        let ctx = egui::Context::default();
        let began = std::time::Instant::now();
        while !s.tracks.normalize_jobs.is_empty() {
            assert!(began.elapsed().as_secs() < 10, "the scan never finished");
            poll_normalize(&ctx, p, s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn project_with_wav(amp: f32) -> (Project, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("take.wav");
        write_square_wav(&wav, amp);
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &wav, &egui::Context::default()).unwrap();
        (p, dir)
    }

    #[test]
    fn normalize_reads_the_file_in_the_background_and_sets_the_gain() {
        let (mut p, _dir) = project_with_wav(0.25);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        assert_eq!(s.tracks.normalize_jobs.len(), 1);
        assert_eq!(s.status.as_deref(), Some("Normalizing…"));
        start_normalize(&p, &mut s, t, 0);
        assert_eq!(s.tracks.normalize_jobs.len(), 1, "one scan per region");
        wait_for_normalize(&mut p, &mut s);
        // A peak of 0.25 needs +12.04 dB to reach full scale.
        let gain = p.tracks[t].regions[0].params.gain_db;
        assert!((gain - 12.04).abs() < 0.05, "gain {gain}");
        assert_eq!(s.status, None, "the message goes away when it is done");
    }

    #[test]
    fn normalize_reports_silence_and_regions_without_audio() {
        let (mut p, _dir) = project_with_wav(0.0);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        wait_for_normalize(&mut p, &mut s);
        assert_eq!(p.tracks[t].regions[0].params.gain_db, 0.0);
        assert_eq!(s.status.as_deref(), Some("Normalize: the region is silent"));
        // A MIDI region has nothing to scan.
        let mut s = UiState::new();
        start_normalize(&Project::demo(), &mut s, 0, 0);
        assert!(s.tracks.normalize_jobs.is_empty());
        assert_eq!(
            s.status.as_deref(),
            Some("Normalize: this region has no recorded audio")
        );
    }

    #[test]
    fn a_scan_for_a_region_that_has_gone_changes_nothing() {
        let (mut p, _dir) = project_with_wav(0.25);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        // The user deletes the region while the file is being read.
        p.tracks[t].regions.clear();
        wait_for_normalize(&mut p, &mut s);
        assert!(p.tracks[t].regions.is_empty());
        assert_eq!(s.status, None);
    }

    #[test]
    fn the_fade_tool_measures_from_the_edge_in_sixteenths() {
        // A region from beat 8, 4 beats long.
        assert_eq!(fade_for_drag(9.0, 8.0, 4.0, true), 1.0);
        assert_eq!(
            fade_for_drag(9.1, 8.0, 4.0, true),
            1.0,
            "snaps to 1/16 notes"
        );
        assert_eq!(fade_for_drag(9.2, 8.0, 4.0, true), 1.25);
        assert_eq!(fade_for_drag(11.0, 8.0, 4.0, false), 1.0, "from the end");
        assert_eq!(
            fade_for_drag(7.0, 8.0, 4.0, true),
            0.0,
            "not before the start"
        );
        assert_eq!(
            fade_for_drag(13.0, 8.0, 4.0, false),
            0.0,
            "not past the end"
        );
        assert_eq!(
            fade_for_drag(30.0, 8.0, 4.0, true),
            4.0,
            "not longer than the region"
        );
        assert_eq!(fade_for_drag(-5.0, 8.0, 4.0, false), 4.0);
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn shift_click_adds_and_takes_out_and_the_primary_is_always_selected() {
        let mut v = TracksView::default();
        v.toggle(0, 0);
        assert_eq!(v.selected, Some((0, 0)), "the first one is primary");
        v.toggle(1, 2);
        v.toggle(0, 1);
        assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 2)]);
        // Taking the primary out makes the most recent one primary.
        v.toggle(0, 0);
        assert_eq!(v.selected, Some((0, 1)));
        assert_eq!(v.selection(), vec![(0, 1), (1, 2)]);
        v.toggle(0, 1);
        v.toggle(1, 2);
        assert_eq!(v.selected, None);
        assert!(v.selection().is_empty());
    }

    #[test]
    fn a_click_inside_a_selection_makes_that_region_primary_and_keeps_the_rest() {
        let mut v = TracksView::default();
        v.select_many(&[(0, 0), (0, 1), (1, 0)]);
        v.make_primary(1, 0);
        assert_eq!(v.selected, Some((1, 0)));
        assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 0)]);
        // A region that is not selected is ignored here (the caller selects it alone instead).
        v.make_primary(5, 5);
        assert_eq!(v.selected, Some((1, 0)));
    }

    #[test]
    fn select_many_keeps_the_first_as_primary_and_drops_repeats() {
        let mut v = TracksView::default();
        v.select_many(&[(2, 1), (0, 0), (2, 1)]);
        assert_eq!(v.selected, Some((2, 1)));
        assert_eq!(v.extra, vec![(0, 0)]);
        v.select_many(&[]);
        assert!(v.selected.is_none() && v.extra.is_empty());
    }

    #[test]
    fn select_all_selects_every_region_of_every_track() {
        let mut p = Project::demo();
        let count: usize = p.tracks.iter().map(|t| t.regions.len()).sum();
        let mut v = TracksView::default();
        v.select_all(&p);
        assert_eq!(v.selection().len(), count);
        assert!(count > 1, "the demo project has several regions");
        // An empty project selects nothing.
        p.tracks.iter_mut().for_each(|t| t.regions.clear());
        v.select_all(&p);
        assert!(v.selected.is_none());
    }

    #[test]
    fn prune_forgets_regions_that_are_gone() {
        let mut p = Project::demo();
        let mut v = TracksView::default();
        v.select_many(&[(0, 0), (1, 0), (99, 0)]);
        v.prune(&p);
        assert_eq!(
            v.selection(),
            vec![(0, 0), (1, 0)],
            "track 99 does not exist"
        );
        // The primary one goes: another selected region takes its place.
        p.tracks[0].regions.clear();
        v.prune(&p);
        assert_eq!(v.selected, Some((1, 0)));
        assert!(v.extra.is_empty());
    }

    #[test]
    fn a_selected_region_is_drawn_as_selected() {
        let mut v = TracksView::default();
        v.select_many(&[(0, 1), (2, 0)]);
        assert!(v.is_selected(0, 1) && v.is_selected(2, 0));
        assert!(!v.is_selected(0, 0));
    }
}

#[cfg(test)]
mod flex_marker_tests {
    use super::*;
    use crate::model::{AudioRegion, RegionParams};
    use crate::ui_test::Harness;
    use egui::PointerButton;
    use prowave_engine::{AudioFile, FlexMode, WarpPoint};
    use std::sync::{Arc, OnceLock};

    /// A project with one audio track: a two-second sound on a two-bar region at bar 1, with
    /// Flex Time on and one marker halfway (one second in).
    fn project_with_marker() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut track = Track::new("Audio 1", TrackKind::Audio);
        let file = AudioFile {
            path: "drums.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let mut flex = crate::flex_edit::FlexEdit::new(file.clone(), FlexMode::Rhythmic);
        flex.markers = vec![WarpPoint { src: 1.0, dst: 1.0 }];
        track.regions.push(Region {
            name: "drums".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion {
                flex: Some(flex),
                ..AudioRegion::whole(file, Arc::new(OnceLock::new()))
            }),
            params: RegionParams::default(),
            generated: None,
        });
        p.tracks.push(track);
        p
    }

    #[test]
    fn a_flex_marker_follows_the_pointer_and_leaves_the_region_alone() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The lanes start at HEADER_W (the track headers); at the default zoom a bar is 62
        // points wide, so the two-bar region runs to HEADER_W + 124 and the marker is halfway.
        let marker = pos2(HEADER_W + 62.0, 84.0);
        h.drag(
            &[marker, marker + vec2(15.0, 0.0), marker + vec2(30.0, 0.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let region = &p.tracks[0].regions[0];
        let flex = region.audio.as_ref().unwrap().flex.as_ref().unwrap();
        assert_eq!(flex.markers.len(), 1);
        assert_eq!(flex.markers[0].src, 1.0, "the recording moment stays put");
        let dst = flex.markers[0].dst;
        assert!((dst - 1.484).abs() < 0.02, "moved to {dst} seconds");
        assert_eq!(region.start_bar, 1.0, "the region itself does not move");
    }

    #[test]
    fn a_second_drag_and_a_double_click_use_the_result_length() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The region runs from HEADER_W to HEADER_W + 124 (two bars at the default zoom).
        let (left, width) = (HEADER_W, 124.0);
        let marker = pos2(left + width / 2.0, 84.0);
        h.drag(
            &[marker, marker + vec2(10.0, 0.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let (first, length) = {
            let f = p.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap();
            (f.markers[0].dst, f.length())
        };
        assert!((first - 1.161).abs() < 0.02, "moved to {first}");
        assert!((length - 2.161).abs() < 0.02, "result is {length} s long");

        // The marker is drawn on the result's scale now. Grabbing it there and dragging
        // again must move it, not the region.
        let at = pos2(left + (first / length) as f32 * width, 84.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        h.drag(&[at, at + vec2(10.0, 0.0)], PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let (second, length) = {
            let f = p.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap();
            (f.markers[0].dst, f.length())
        };
        assert!(second > first + 0.1, "{second} after {first}");
        assert_eq!(p.tracks[0].regions[0].start_bar, 1.0);

        // A double-click maps by the new length: half a second into the result.
        let spot = pos2(left + (0.5 / length) as f32 * width, 84.0);
        for _ in 0..30 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        for _ in 0..2 {
            h.click(spot, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let f = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert!(
            f.markers.iter().any(|m| (m.dst - 0.5).abs() < 0.02),
            "no marker at half a second: {:?}",
            f.markers.iter().map(|m| m.dst).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_double_click_adds_a_flex_marker_and_another_removes_it() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // A quarter into the region (half a second), away from the marker at one second.
        let empty = pos2(HEADER_W + 31.0, 84.0);
        for _ in 0..2 {
            h.click(empty, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let flex = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(flex.markers.len(), 2, "a marker was added");
        let added = flex
            .markers
            .iter()
            .find(|m| (m.dst - 0.5).abs() < 0.02)
            .expect("the new marker at half a second");
        assert_eq!(added.src, added.dst, "nothing is moved by adding it");
        // Long enough that the next two clicks are a new double-click.
        for _ in 0..30 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The same double-click on the marker takes it out.
        for _ in 0..2 {
            h.click(empty, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let flex = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(flex.markers.len(), 1, "the marker was removed");
    }
}

#[cfg(test)]
mod waveform_scale_tests {
    use super::display_amp;

    #[test]
    fn silence_stays_flat_and_full_scale_stays_full_height() {
        assert_eq!(display_amp(0.0), 0.0);
        assert!((display_amp(1.0) - 1.0).abs() < 1e-6);
        assert!((display_amp(-1.0) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_quiet_recording_is_drawn_tall_enough_to_see() {
        // A microphone that peaks at 0.05 used to be 5 % of the height (a flat line).
        assert!(display_amp(0.05) > 0.25, "{}", display_amp(0.05));
        assert!(display_amp(0.2) > 0.5);
        // Still in order: louder is taller, and the curve is symmetric.
        let mut last = 0.0;
        for i in 1..=100 {
            let v = display_amp(i as f32 / 100.0);
            assert!(v > last);
            last = v;
        }
        assert_eq!(display_amp(-0.3), -display_amp(0.3));
    }

    #[test]
    fn bad_values_draw_as_silence_and_boosted_regions_stay_finite() {
        assert_eq!(display_amp(f32::NAN), 0.0);
        assert_eq!(display_amp(f32::INFINITY), 0.0);
        assert!(display_amp(100.0).is_finite() && display_amp(100.0) > 1.0);
    }
}

#[cfg(test)]
mod smart_tool_tests {
    use crate::track_tools::{smart_zone, SmartZone};
    use egui::{pos2, vec2, Rect};

    fn region() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 40.0))
    }

    #[test]
    fn the_body_moves_and_the_edges_trim() {
        assert_eq!(
            smart_zone(region(), pos2(200.0, 70.0), false, false),
            SmartZone::Move
        );
        assert_eq!(
            smart_zone(region(), pos2(102.0, 70.0), false, false),
            SmartZone::TrimStart
        );
        assert_eq!(
            smart_zone(region(), pos2(298.0, 70.0), false, false),
            SmartZone::TrimEnd
        );
    }

    #[test]
    fn the_corners_of_an_audio_region_set_fades() {
        assert_eq!(
            smart_zone(region(), pos2(102.0, 53.0), true, false),
            SmartZone::FadeIn
        );
        assert_eq!(
            smart_zone(region(), pos2(298.0, 53.0), true, false),
            SmartZone::FadeOut
        );
        // MIDI has no fades, so the same corner trims.
        assert_eq!(
            smart_zone(region(), pos2(102.0, 53.0), false, false),
            SmartZone::TrimStart
        );
    }

    // ---------------------------------------------------------------- the gesture in the harness

    use super::*;
    use crate::model::{AudioRegion, Note, RegionParams};
    use crate::ui_test::Harness;
    use egui::PointerButton;
    use prowave_engine::AudioFile;
    use std::sync::{Arc, OnceLock};

    /// Where bar 3 starts on screen: the default zoom is 62 points a bar, four beats a bar.
    const BAR3_X: f32 = HEADER_W + 8.0 * 15.5;
    /// The top of the first track's lane (toolbar 34 + ruler 26 + the region's 1 point inset).
    const LANE_TOP: f32 = 61.0;

    /// A four-bar MIDI region at bar 3 on the first track, selected.
    fn midi_rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.add_empty_region(0, 3.0);
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.select_only(0, 0);
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.cmd_tool = TrackTool::Marquee;
        (p, s)
    }

    /// The same region on an audio track: a four-second recording in it, for the fade zones.
    fn audio_rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut track = Track::new("Audio 1", TrackKind::Audio);
        let file = AudioFile {
            path: "loop.wav".into(),
            sample_rate: 44_100,
            frames: 176_400,
            channels: 2,
        };
        track.regions.push(Region {
            name: "loop".into(),
            start_bar: 3.0,
            len_bars: 4.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion::whole(file, Arc::new(OnceLock::new()))),
            params: RegionParams::default(),
            generated: None,
        });
        p.tracks.push(track);
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.select_only(0, 0);
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.cmd_tool = TrackTool::Marquee;
        (p, s)
    }

    /// A one-bar audio region at bar 3 whose file is exactly its length: two seconds at
    /// 120 BPM, a clean 440 Hz tone. A region that plays its whole recording is what the
    /// Option+trim Flex stretch works on.
    fn stretch_rig(dir: &std::path::Path) -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let path = dir.join("tone.wav");
        let rate = 44_100u32;
        let frames = 88_200usize; // 2 s
        let mut v = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin() * 0.5;
            v.push(s);
            v.push(s);
        }
        prowave_engine::write_wav(&path, &v, rate).unwrap();
        let file = AudioFile::open(&path).unwrap();
        let mut track = Track::new("Audio 1", TrackKind::Audio);
        track.regions.push(Region {
            name: "tone".into(),
            start_bar: 3.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion::whole(file, Arc::new(OnceLock::new()))),
            params: RegionParams::default(),
            generated: None,
        });
        p.tracks.push(track);
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.select_only(0, 0);
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.snap = Snap::Beat;
        (p, s)
    }

    /// The frequency of a stereo sound, from the zero crossings of its left channel.
    fn frequency_hz(sound: &[f32], rate: f64) -> f64 {
        let left: Vec<f32> = sound.chunks(2).map(|c| c[0]).collect();
        let crossings = left
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        crossings as f64 * rate / (2.0 * left.len() as f64)
    }

    /// A drag with Option held down: press at `from`, one move to `to`, then the release.
    fn option_drag(
        h: &mut Harness,
        p: &mut Project,
        s: &mut UiState,
        from: Pos2,
        to: Pos2,
        between: impl FnOnce(&Project, &UiState),
    ) {
        let meters = crate::mixer::Meters::default();
        let alt = egui::Modifiers {
            alt: true,
            ..egui::Modifiers::NONE
        };
        h.frame(vec![egui::Event::ModifiersChanged(alt)], |ui| {
            show(ui, p, s, &meters)
        });
        h.press(from, PointerButton::Primary, |ui| show(ui, p, s, &meters));
        h.frame(vec![egui::Event::PointerMoved(to)], |ui| {
            show(ui, p, s, &meters)
        });
        between(p, s);
        h.release(to, PointerButton::Primary, |ui| show(ui, p, s, &meters));
        h.frame(
            vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
            |ui| show(ui, p, s, &meters),
        );
        h.frame(vec![], |ui| show(ui, p, s, &meters));
    }

    /// The engine's Flex output for the edit kept on region 0 (reading its recording): the
    /// length in seconds and the frequency heard.
    fn stretch_output(p: &Project) -> (f64, f64) {
        let a = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .expect("the region plays audio");
        let flex = a.flex.as_ref().expect("the region holds a Flex edit");
        let input = flex.original.read_stereo().expect("the recording is read");
        let out = prowave_engine::warp(&input, 44_100, &flex.markers, flex.mode);
        let secs = out.len() as f64 / 2.0 / 44_100.0;
        (secs, frequency_hz(&out, 44_100.0))
    }

    #[test]
    fn option_dragging_the_end_stretches_the_region_instead_of_trimming_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = stretch_rig(dir.path());
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // A plain drag on the end hides content: the region gets shorter, no Flex appears.
        h.drag(
            &[pos2(BAR3_X + 60.0, 84.0), pos2(BAR3_X + 31.0, 84.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let region = &p.tracks[0].regions[0];
        assert!((region.len_bars - 0.5).abs() < 0.01, "{}", region.len_bars);
        assert!(
            region.audio.as_ref().unwrap().flex.is_none(),
            "a plain trim hides, it does not stretch"
        );
        // Drag the end back out: the same recording plays again.
        h.drag(
            &[pos2(BAR3_X + 29.0, 84.0), pos2(BAR3_X + 60.0, 84.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let len = p.tracks[0].regions[0].len_bars;
        assert!((len - 1.0).abs() < 0.01, "{len}");

        // Option-drag the end in on the same region: it is time-stretched to half its length.
        let mut during = None;
        option_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 60.0, 84.0),
            pos2(BAR3_X + 31.0, 84.0),
            |p, s| during = Some((p.tracks[0].regions[0].clone(), s.tracks.stretch_indicator)),
        );
        let (region, indicator) = during.expect("the drag ran");
        assert_eq!(
            indicator,
            Some((0, 0, false)),
            "the dragged end shows the Flex indicator"
        );
        assert!((region.len_bars - 0.5).abs() < 0.01, "{}", region.len_bars);
        let flex = region
            .audio
            .as_ref()
            .and_then(|a| a.flex.as_ref())
            .expect("the stretch is a Flex edit, not a trim");
        assert!(
            (flex.length() - 1.0).abs() < 0.01,
            "the Flex edit is {} s",
            flex.length()
        );
        // The engine's own Flex output: one second long, still 440 Hz (stretched, not resampled).
        let (secs, hz) = stretch_output(&p);
        assert!(
            (secs - 1.0).abs() < 0.02,
            "the engine makes {secs} s, not 1"
        );
        assert!(
            (hz - 440.0).abs() < 10.0,
            "the stretch changed the pitch to {hz} Hz"
        );

        // Option-drag the end back out: twice the length, the pitch still kept.
        option_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 29.0, 84.0),
            pos2(BAR3_X + 60.0, 84.0),
            |_, _| {},
        );
        let region = &p.tracks[0].regions[0];
        assert!((region.len_bars - 1.0).abs() < 0.01, "{}", region.len_bars);
        let (secs, hz) = stretch_output(&p);
        assert!(
            (secs - 2.0).abs() < 0.03,
            "the engine makes {secs} s, not 2"
        );
        assert!(
            (hz - 440.0).abs() < 10.0,
            "the second stretch changed the pitch to {hz} Hz"
        );
    }

    #[test]
    fn an_option_drag_on_a_region_that_plays_part_of_its_recording_still_hides() {
        // A split piece cannot be Flex-rendered (the render is made from the whole recording),
        // so Option there trims by hiding instead of silently doing nothing.
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = stretch_rig(dir.path());
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // Split the region at its middle, then drag the right piece's end left with Option.
        p.position_beats = 10.0; // one second into the region (bar 3 starts at beat 8)
        let right = crate::region_edit::split_at(&mut p, 0, 0, 10.0).expect("the split");
        s.tracks.select_only(0, right);
        h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        p.tracks[0].regions[right].start_bar = 3.5;
        let before = p.tracks[0].regions[right].len_bars;
        option_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 60.0, 84.0),
            pos2(BAR3_X + 46.0, 84.0),
            |_, _| {},
        );
        let region = &p.tracks[0].regions[right];
        assert!(
            region.audio.as_ref().unwrap().flex.is_none(),
            "no Flex edit is made for a piece"
        );
        assert!(
            region.len_bars < before,
            "the piece is trimmed: {} from {before}",
            region.len_bars
        );
    }

    #[test]
    fn a_press_on_the_edge_trims_and_the_zone_holds_as_the_pointer_moves_in() {
        let (mut p, mut s) = midi_rig();
        s.tracks.snap = Snap::Beat;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // Press on the left edge of the region (two points in): the trim zone.
        h.press(pos2(BAR3_X + 2.0, 84.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::TrimStart)),
            "the press latches the edge zone"
        );
        // Drag well into the body: the zone is still the edge's, so this trims.
        for x in [BAR3_X + 20.0, BAR3_X + 60.0, BAR3_X + 120.0] {
            h.frame(vec![egui::Event::PointerMoved(pos2(x, 84.0))], |ui| {
                show(ui, &mut p, &mut s, &meters)
            });
            assert_eq!(
                s.tracks.press_zone,
                Some((0, 0, SmartZone::TrimStart)),
                "the zone holds at x {x}"
            );
        }
        h.release(pos2(BAR3_X + 120.0, 84.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(s.tracks.press_zone, None, "letting go forgets the zone");
        let r = &p.tracks[0].regions[0];
        // Bar 3 is 8 beats in; 120 points is 7.7 beats, snapped to beat 16 = bar 5.
        assert!(
            (r.start_bar - 5.0).abs() < 1e-3,
            "trimmed from the left: start {}",
            r.start_bar
        );
        assert!(
            (r.start_bar + r.len_bars - 7.0).abs() < 1e-3,
            "the end did not move: {} + {}",
            r.start_bar,
            r.len_bars
        );
    }

    /// Runs a trim drag on region 0 of track 0 from `from` to `to` (screen points) and lets go.
    fn trim_drag(h: &mut Harness, p: &mut Project, s: &mut UiState, from: Pos2, to: Pos2) {
        let meters = crate::mixer::Meters::default();
        h.press(from, PointerButton::Primary, |ui| show(ui, p, s, &meters));
        h.frame(vec![egui::Event::PointerMoved(to)], |ui| {
            show(ui, p, s, &meters)
        });
        h.release(to, PointerButton::Primary, |ui| show(ui, p, s, &meters));
        h.frame(vec![], |ui| show(ui, p, s, &meters));
    }

    /// A one-bar audio region at bar 3 whose waveform ramps up from silence to full over the
    /// file, so the height of a drawn column says which moment of the file it is. The file is
    /// exactly the region's length: two seconds at 120 BPM.
    fn ramp_rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let mut track = Track::new("Audio 1", TrackKind::Audio);
        let file = AudioFile {
            path: "ramp.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let peaks: Arc<OnceLock<Vec<(f32, f32)>>> = Arc::new(OnceLock::new());
        let _ = peaks.set(
            (0..200)
                .map(|i| {
                    let t = i as f32 / 199.0;
                    (-t, t)
                })
                .collect(),
        );
        let peaks_clone = peaks.clone();
        track.regions.push(Region {
            name: "ramp".into(),
            start_bar: 3.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion {
                peaks: peaks_clone,
                ..AudioRegion::whole(file, peaks)
            }),
            params: RegionParams::default(),
            generated: None,
        });
        p.tracks.push(track);
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.select_only(0, 0);
        s.tracks.tool = TrackTool::Pointer;
        (p, s)
    }

    /// The height in points of the waveform column drawn at screen x (0 when none is drawn).
    fn waveform_height(shapes: &[egui::Shape], x: f32) -> f32 {
        let mut best = 0.0f32;
        for s in shapes {
            if let egui::Shape::LineSegment { points, .. } = s {
                let (a, b) = (points[0], points[1]);
                // Waveform columns are one point wide and no taller than a track row.
                if (a.x - b.x).abs() > 0.01 || (a.x - x).abs() > 0.6 {
                    continue;
                }
                let h = (a.y - b.y).abs();
                if (1.0..=46.0).contains(&h) && h > best {
                    best = h;
                }
            }
        }
        best
    }

    #[test]
    fn a_trimmed_end_waveform_keeps_its_true_time_scale() {
        let (mut p, mut s) = ramp_rig();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The whole one-bar region (62 points at the default zoom) draws the two-second file.
        let before = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        let full = waveform_height(&before, BAR3_X + 61.0);
        assert!(full > 4.0, "the whole region draws a waveform ({full} pt)");
        // Trim the end in to half a bar: the region's width halves, and the file's first second
        // plays over it. Each point is now the same moment of the file as it was before (31
        // points a second before and after), so the columns must keep their heights — a render
        // that stretched the whole file across the shorter region would draw the ramp taller.
        p.tracks[0].regions[0].len_bars = 0.5;
        let after = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        for x in [8.0, 16.0, 24.0] {
            let at = BAR3_X + x;
            let (kept, now) = (waveform_height(&before, at), waveform_height(&after, at));
            assert!(kept > 1.0, "a column at +{x} before the trim");
            assert!(
                (now - kept).abs() < 1.6,
                "the waveform at +{x} moved: {now} pt after the trim, {kept} pt before"
            );
        }
        // The cut end shows the middle of the ramp, not its top: the old drawing stretched the
        // whole file into the shorter region and ended at full height.
        let cut = waveform_height(&after, BAR3_X + 24.0);
        assert!(
            cut < full * 0.8,
            "the end trim must hide the loud end, not squeeze it: {cut} of {full} pt"
        );
        // A start trim draws the file's second second where it really is: the region now starts
        // one bar's... half a bar later (31 points in), and its columns are the same moments of
        // the recording as the whole region had at the same screen positions.
        let region = &mut p.tracks[0].regions[0];
        region.start_bar = 3.5;
        region.len_bars = 0.5;
        region.audio.as_mut().unwrap().content_offset = 44_100;
        let started = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        for x in [8.0, 16.0, 24.0] {
            let at = BAR3_X + 31.0 + x;
            let (kept, now) = (waveform_height(&before, at), waveform_height(&started, at));
            assert!(kept > 1.0, "a column at +{x} in the second second");
            assert!(
                (now - kept).abs() < 1.6,
                "the start-trimmed waveform at +{x} is off: {now} pt, {kept} pt whole"
            );
        }
    }

    #[test]
    fn a_start_trim_of_an_audio_region_hides_the_beginning_and_reveals_it_again() {
        let (mut p, mut s) = audio_rig();
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let before = p.tracks[0].regions[0].audio_span();
        assert_eq!(before.unwrap().start, 0, "the whole file at first");
        // Drag the left edge one bar right: the start hides the first two seconds of the file
        // (one bar at 120 BPM), while the content stays where it was on the timeline.
        trim_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 2.0, 84.0),
            pos2(BAR3_X + 64.0, 84.0),
        );
        let region = &p.tracks[0].regions[0];
        assert!(
            (region.start_bar - 4.0).abs() < 1e-3,
            "start moved to bar {}",
            region.start_bar
        );
        assert!(
            (region.start_bar + region.len_bars - 7.0).abs() < 1e-3,
            "the end stayed: {} + {}",
            region.start_bar,
            region.len_bars
        );
        // One bar at 120 BPM is two seconds: 88 200 frames at the rig file's 44.1 kHz.
        let a = region.audio.as_ref().unwrap();
        assert_eq!(a.content_offset, 88_200, "the beginning is hidden");
        assert_eq!(a.file.frames, 176_400);
        assert_eq!(
            region.audio_span(),
            Some(prowave_engine::FileSpan {
                start: 88_200,
                len: Some(88_200),
            })
        );
        // Drag the start back to bar 3: the content is revealed exactly, so the region is the
        // same as before the trim.
        trim_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 64.0 + 2.0, 84.0),
            pos2(BAR3_X + 2.0, 84.0),
        );
        let region = &p.tracks[0].regions[0];
        assert!(
            (region.start_bar - 3.0).abs() < 1e-3,
            "{}",
            region.start_bar
        );
        assert!((region.len_bars - 4.0).abs() < 1e-3, "{}", region.len_bars);
        assert_eq!(region.audio.as_ref().unwrap().content_offset, 0);
        assert_eq!(region.audio_span(), before, "the same part as before");
    }

    #[test]
    fn trimming_an_audio_start_left_stops_where_the_hidden_content_runs_out() {
        let (mut p, mut s) = audio_rig();
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let before = p.tracks[0].regions[0].audio_span();
        // Trim one bar in, then drag the edge far to the left of the region's old start: it
        // stops at bar 3 (the first frame of the file), it does not run on to bar 1.
        trim_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 2.0, 84.0),
            pos2(BAR3_X + 64.0, 84.0),
        );
        trim_drag(
            &mut h,
            &mut p,
            &mut s,
            pos2(BAR3_X + 64.0 + 2.0, 84.0),
            pos2(BAR3_X - 100.0, 84.0),
        );
        let region = &p.tracks[0].regions[0];
        assert!(
            (region.start_bar - 3.0).abs() < 1e-3,
            "stopped at bar {}",
            region.start_bar
        );
        assert_eq!(region.audio.as_ref().unwrap().content_offset, 0);
        assert_eq!(region.audio_span(), before, "all of the audio is back");
    }

    #[test]
    fn a_press_in_the_body_moves_even_when_the_pointer_drifts_over_an_edge() {
        let (mut p, mut s) = midi_rig();
        s.tracks.snap = Snap::Beat;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // Press in the middle of the body: the move zone.
        h.press(pos2(BAR3_X + 124.0, 78.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::Move)),
            "the press latches the body zone"
        );
        // Drag left, far past the start edge: it moves, it does not trim.
        h.frame(
            vec![egui::Event::PointerMoved(pos2(BAR3_X + 10.0, 78.0))],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        h.release(pos2(BAR3_X + 10.0, 78.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let r = &p.tracks[0].regions[0];
        assert!(
            (r.len_bars - 4.0).abs() < 1e-4,
            "not trimmed: {} bars",
            r.len_bars
        );
        assert!(r.start_bar < 3.0, "moved left: start {}", r.start_bar);
    }

    #[test]
    fn a_press_on_a_fade_corner_sets_the_fade_and_leaves_the_region_alone() {
        let (mut p, mut s) = audio_rig();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The top-left corner of the region: the fade-in zone.
        h.press(
            pos2(BAR3_X + 3.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::FadeIn)),
            "the press latches the fade corner"
        );
        h.frame(
            vec![egui::Event::PointerMoved(pos2(
                BAR3_X + 80.0,
                LANE_TOP + 5.0,
            ))],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        h.release(
            pos2(BAR3_X + 80.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let r = &p.tracks[0].regions[0];
        // 80 points is a little over 5 beats of fade; fades move in 1/16 notes.
        assert!(
            (r.params.fade_in - 5.25).abs() < 0.3,
            "fade in {}",
            r.params.fade_in
        );
        assert_eq!(
            (r.start_bar, r.len_bars),
            (3.0, 4.0),
            "not moved or trimmed"
        );
    }

    // ---------------------------------------------------------------- the gain band

    #[test]
    fn a_gain_drag_changes_the_region_gain_and_not_its_position() {
        let (mut p, mut s) = audio_rig();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The top band, between the two fade corners: the gain zone.
        h.press(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::Gain)),
            "the press latches the gain band"
        );
        // Up 40 points is +10 dB (a quarter dB a point).
        h.frame(
            vec![egui::Event::PointerMoved(pos2(
                BAR3_X + 100.0,
                LANE_TOP + 5.0 - 40.0,
            ))],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        h.release(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0 - 40.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let r = &p.tracks[0].regions[0];
        assert!(
            (r.params.gain_db - 10.0).abs() < 0.2,
            "gain {} not +10 dB",
            r.params.gain_db
        );
        assert_eq!(
            (r.start_bar, r.len_bars),
            (3.0, 4.0),
            "not moved or trimmed"
        );
    }

    #[test]
    fn a_double_click_on_the_gain_band_puts_the_region_back_to_unity() {
        let (mut p, mut s) = audio_rig();
        p.tracks[0].regions[0].params.gain_db = -8.0;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let at = pos2(BAR3_X + 100.0, LANE_TOP + 5.0);
        for _ in 0..2 {
            h.click(at, |ui| show(ui, &mut p, &mut s, &meters));
        }
        assert_eq!(p.tracks[0].regions[0].params.gain_db, 0.0, "0 dB again");
    }

    #[test]
    fn a_midi_region_has_the_gain_band_too() {
        let (mut p, mut s) = midi_rig();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        h.press(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_eq!(s.tracks.press_zone, Some((0, 0, SmartZone::Gain)));
        h.frame(
            vec![egui::Event::PointerMoved(pos2(
                BAR3_X + 100.0,
                LANE_TOP + 5.0 - 20.0,
            ))],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        h.release(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0 - 20.0),
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let r = &p.tracks[0].regions[0];
        assert!(
            (r.params.gain_db - 5.0).abs() < 0.2,
            "MIDI gain {} not +5 dB",
            r.params.gain_db
        );
        assert_eq!((r.start_bar, r.len_bars), (3.0, 4.0), "not moved");
    }

    // ---------------------------------------------------------------- the slice band

    /// The y of the slice band of the rigs' region: the bottom quarter of the lane's region.
    const SLICE_Y: f32 = 100.0;

    /// Clicks the slice band at screen x `x` (the region under it is cut at the snapped line).
    fn slice_click(
        p: &mut Project,
        s: &mut UiState,
        h: &mut Harness,
        x: f32,
        modifiers: egui::Modifiers,
    ) {
        let meters = crate::mixer::Meters::default();
        if modifiers == egui::Modifiers::NONE {
            h.click(pos2(x, SLICE_Y), |ui| show(ui, p, s, &meters));
        } else {
            h.click_with(pos2(x, SLICE_Y), modifiers, |ui| show(ui, p, s, &meters));
        }
    }

    #[test]
    fn a_click_in_the_slice_band_cuts_the_audio_region_in_two_playing_pieces() {
        let (mut p, mut s) = audio_rig();
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        slice_click(&mut p, &mut s, &mut h, BAR3_X + 70.0, egui::Modifiers::NONE);
        let regions = &p.tracks[0].regions;
        assert_eq!(regions.len(), 2, "two pieces");
        let (left, right) = (&regions[0], &regions[1]);
        // Bar snap: the nearest bar line to beat 12.5 is beat 12 (bar 4).
        assert_eq!((left.start_bar, left.len_bars), (3.0, 1.0));
        assert_eq!((right.start_bar, right.len_bars), (4.0, 3.0));
        // The right piece plays on from where the left one stops (the existing splitter's
        // start_frame offset), so the two sound like the one region.
        let (ls, ll) = left.audio.as_ref().unwrap().part();
        let (rs, rl) = right.audio.as_ref().unwrap().part();
        assert_eq!(
            (ls, ll),
            (0, 88_200),
            "the left piece plays the first two seconds"
        );
        assert_eq!(
            (rs, rl),
            (88_200, 88_200),
            "the right one plays on from there"
        );
    }

    #[test]
    fn the_slice_follows_the_project_snap_setting_and_option_ignores_it() {
        // The same click (beat 10.5 of the region's bar) cuts at a different place for each
        // Snap setting: the slice inherits the project's Snap, it has no grid of its own.
        for (snap, expected_bar) in [
            (Snap::Bar, 4.0),
            (Snap::Beat, 3.75),
            (Snap::Division, 3.625),
        ] {
            let (mut p, mut s) = audio_rig();
            s.tracks.snap = snap;
            let mut h = Harness::new(1200.0, 600.0);
            let meters = crate::mixer::Meters::default();
            for _ in 0..2 {
                h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
            }
            let x = BAR3_X + 2.5 * 15.5; // beat 10.5, between the bar's beats
            slice_click(&mut p, &mut s, &mut h, x, egui::Modifiers::NONE);
            assert_eq!(p.tracks[0].regions.len(), 2, "{} did not cut", snap.label());
            assert!(
                (p.tracks[0].regions[1].start_bar - expected_bar).abs() < 1e-4,
                "{}: right piece at {} not {expected_bar}",
                snap.label(),
                p.tracks[0].regions[1].start_bar
            );
        }
        // Option: the same click, but where the pointer is.
        let (mut p, mut s) = audio_rig();
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let x = BAR3_X + 2.5 * 15.5;
        slice_click(&mut p, &mut s, &mut h, x, egui::Modifiers::ALT);
        assert!(
            (p.tracks[0].regions[1].start_bar - 3.625).abs() < 1e-4,
            "Option cuts where the pointer is: {}",
            p.tracks[0].regions[1].start_bar
        );
    }

    #[test]
    fn the_slice_band_cuts_midi_regions_through_their_notes() {
        let (mut p, mut s) = midi_rig();
        p.tracks[0].regions[0].notes = vec![
            Note {
                start: 0.5,
                len: 0.5,
                pitch: 60,
                vel: 90,
                muted: false,
            },
            // Crosses the cut at 4 beats into the region: it ends there.
            Note {
                start: 3.5,
                len: 1.0,
                pitch: 62,
                vel: 90,
                muted: false,
            },
            // Starts after the cut: it moves to the right piece's start.
            Note {
                start: 5.0,
                len: 0.5,
                pitch: 64,
                vel: 90,
                muted: false,
            },
        ];
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        slice_click(&mut p, &mut s, &mut h, BAR3_X + 70.0, egui::Modifiers::NONE);
        let regions = &p.tracks[0].regions;
        assert_eq!(regions.len(), 2, "the region split");
        let (left, right) = (&regions[0], &regions[1]);
        assert_eq!((left.start_bar, right.start_bar), (3.0, 4.0));
        assert_eq!(left.notes.len(), 2, "the notes before the cut");
        assert!(
            (left.notes[1].len - 0.5).abs() < 1e-5,
            "the note across the cut ends at it"
        );
        assert_eq!(right.notes.len(), 1, "the note after the cut");
        assert!(
            (right.notes[0].start - 1.0).abs() < 1e-5,
            "moved to the right piece's start: {}",
            right.notes[0].start
        );
    }

    #[test]
    fn the_slice_band_cuts_a_pattern_region_and_keeps_both_pieces_patterns() {
        let mut p = Project::empty();
        // A drum track gets the drum pattern (the melodic default starts with empty rows).
        p.tracks[0].instrument = Some("Drum Kit");
        let ri = p.add_generated_region(0, false, 3.0).expect("a pattern");
        let before = p.tracks[0].regions[ri].notes.len();
        assert!(before > 0, "the pattern made notes");
        let mut s = UiState::new();
        s.tracks.select_only(0, ri);
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.cmd_tool = TrackTool::Marquee;
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        slice_click(&mut p, &mut s, &mut h, BAR3_X + 70.0, egui::Modifiers::NONE);
        let regions = &p.tracks[0].regions;
        assert_eq!(regions.len(), 2, "the pattern region split");
        let (left, right) = (&regions[0], &regions[1]);
        assert_eq!((left.start_bar, right.start_bar), (3.0, 4.0));
        // Both pieces are still patterns, each with its cut share of the notes.
        assert!(
            left.generated.is_some() && right.generated.is_some(),
            "the pieces lost their pattern settings"
        );
        assert!(
            left.notes.len() + right.notes.len() == before,
            "the notes were split, not lost or doubled: {before} -> {} + {}",
            left.notes.len(),
            right.notes.len()
        );
        assert!(
            left.notes.iter().all(|n| n.start < 4.0),
            "the left piece keeps only the notes before its cut"
        );
        // The pieces keep their notes as they are: no regeneration is due for them.
        for r in regions {
            assert_eq!(
                r.generated.as_ref().unwrap().made_for,
                p.generated_key(r),
                "the cut notes would be made again from the settings"
            );
        }
    }

    #[test]
    fn dragging_a_header_reorders_the_tracks_and_the_selection_follows() {
        let mut p = Project::empty();
        p.tracks.clear();
        for n in ["A", "B", "C"] {
            let i = p.add_track(TrackKind::Audio);
            p.tracks[i].name = n.into();
        }
        let mut s = UiState::new();
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1200.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let center = |h: &Harness, i: usize| {
            h.ctx
                .read_response(id(("hdr", i)))
                .expect("the header is drawn")
                .rect
                .center()
        };
        let a = center(&h, 0);
        let c = center(&h, 2);
        let drop = pos2(a.x, c.y + 30.0);
        h.press(a, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let shapes = h.frame_shapes(vec![egui::Event::PointerMoved(drop)], |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        assert!(
            has_drop_line(&shapes),
            "the insertion line is drawn while the header is dragged"
        );
        h.release(drop, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "A"], "the dragged track moved to the end");
        assert_eq!(p.selected_track, 2, "the selection follows the track");
    }

    /// Q35: the region name's own rename gesture (the Text tool) still renames the region and
    /// never the track, now that track names have an in-place editor of their own.
    #[test]
    fn the_text_tool_still_renames_the_region_not_the_track() {
        let mut p = Project::empty();
        p.tracks.clear();
        let t = p.add_track(TrackKind::Audio);
        p.tracks[t].name = "Track".into();
        p.tracks[t].regions.push(Region {
            name: "Region".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
        });
        let mut s = UiState::new();
        s.tracks.tool = TrackTool::Text;
        s.tracks.cmd_tool = TrackTool::Text;
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1200.0, 600.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let at = pos2(HEADER_W + 62.0, 84.0);
        h.click(at, |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            s.tracks.rename.is_some(),
            "the Text tool opened the region's name field"
        );
        h.frame(vec![egui::Event::Text("X".into())], |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_ne!(
            p.tracks[0].regions[0].name, "Region",
            "the region was renamed"
        );
        assert!(
            p.tracks[0].regions[0].name.contains('X'),
            "the typed text reached the region name: {}",
            p.tracks[0].regions[0].name
        );
        assert_eq!(p.tracks[0].name, "Track", "the track name was not touched");
    }

    /// The first painted text in `text`, for finding a header name.
    fn text_pos(shapes: &[egui::Shape], text: &str) -> Option<Pos2> {
        shapes.iter().find_map(|shape| match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos),
            egui::Shape::Vec(v) => text_pos(v, text),
            _ => None,
        })
    }

    /// Q35: double-clicking a header's name edits the track in place, and the Mixer follows.
    #[test]
    fn double_clicking_a_header_name_renames_the_track() {
        let mut p = Project::empty();
        p.tracks.clear();
        for name in ["Arrange One", "Other"] {
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].name = name.into();
        }
        p.selected_track = 0;
        let mut s = UiState::new();
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1200.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        let at = text_pos(&shapes, "Arrange One").expect("the header shows the track name")
            + vec2(8.0, 5.0);
        h.click(at, |ui| show(ui, &mut p, &mut s, &meters));
        h.click(at, |ui| show(ui, &mut p, &mut s, &meters));
        assert!(s.mixer.track_rename.is_some(), "the name field opened");
        h.frame(vec![egui::Event::Text("Renamed".into())], |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_eq!(p.tracks[0].name, "Renamed");
        // The Mixer reads the same name.
        let mut mh = Harness::new(1400.0, 700.0);
        for _ in 0..2 {
            mh.frame(vec![], |ui| crate::mixer::show(ui, &mut p, &mut s, &meters));
        }
        let shapes = mh.frame_shapes(vec![], |ui| crate::mixer::show(ui, &mut p, &mut s, &meters));
        assert!(
            text_pos(&shapes, "Renamed").is_some(),
            "the Mixer strip shows the new name"
        );
    }

    /// The insertion line of Q22: a 2-point line across the area.
    fn has_drop_line(shapes: &[egui::Shape]) -> bool {
        shapes.iter().any(|shape| match shape {
            egui::Shape::LineSegment { stroke, .. } => stroke.width >= 1.8,
            egui::Shape::Vec(v) => has_drop_line(v),
            _ => false,
        })
    }

    #[test]
    fn a_body_press_in_the_slice_band_does_not_move_or_cut_the_region() {
        // A drag that begins in the slice band leaves the region alone: the slice is a click,
        // and the band is not the move zone.
        let (mut p, mut s) = audio_rig();
        s.tracks.snap = Snap::Bar;
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        h.drag(
            &[pos2(BAR3_X + 100.0, 100.0), pos2(BAR3_X + 200.0, 100.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert_eq!(p.tracks[0].regions.len(), 1, "no cut on a drag");
        let r = &p.tracks[0].regions[0];
        assert_eq!((r.start_bar, r.len_bars), (3.0, 4.0), "not moved");
    }
}

#[cfg(test)]
mod multiselect_tests {
    use super::*;
    use crate::model::{AudioRegion, Region, RegionParams, Track, TrackKind};
    use crate::track_tools::TrackTool;
    use crate::ui_test::Harness;
    use egui::{pos2, Event, Modifiers, PointerButton};
    use prowave_engine::AudioFile;
    use std::sync::{Arc, OnceLock};

    /// The left edge of a region at bar 3 at the default zoom (bar 62 points, 15.5 a beat).
    const BAR3_X: f32 = HEADER_W + 8.0 * 15.5;
    /// The top of the first track's lane.
    const LANE_TOP: f32 = 61.0;
    /// A y inside each of the three lanes of the rigs (track heights are 46).
    const LANE_Y: [f32; 3] = [LANE_TOP + 23.0, LANE_TOP + 69.0, LANE_TOP + 115.0];

    /// Three MIDI tracks, one four-bar region each at bar 3, plus one far region on the middle
    /// track that no pictured band reaches.
    fn midi_group_rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        for t in 0..3 {
            p.tracks
                .push(Track::new(&format!("Track {t}"), TrackKind::Instrument));
            p.add_empty_region(t, 3.0).expect("a region");
        }
        p.add_empty_region(1, 15.0).expect("the far region");
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.cmd_tool = TrackTool::Marquee;
        (p, s)
    }

    /// The same three tracks as audio tracks: fade and gain edits exist on audio regions.
    fn audio_group_rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        let file = AudioFile {
            path: "loop.wav".into(),
            sample_rate: 44_100,
            frames: 176_400,
            channels: 2,
        };
        for t in 0..3 {
            let mut track = Track::new(&format!("Audio {t}"), TrackKind::Audio);
            track.regions.push(Region {
                name: "loop".into(),
                start_bar: 3.0,
                len_bars: 4.0,
                notes: Vec::new(),
                controls: Vec::new(),
                folder: None,
                audio: Some(AudioRegion::whole(file.clone(), Arc::new(OnceLock::new()))),
                params: RegionParams::default(),
                generated: None,
            });
            p.tracks.push(track);
        }
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.tool = TrackTool::Pointer;
        s.tracks.cmd_tool = TrackTool::Marquee;
        s.tracks.select_many(&[(0, 0), (1, 0), (2, 0)]);
        (p, s)
    }

    fn settle(h: &mut Harness, p: &mut Project, s: &mut UiState) {
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, p, s, &meters));
        }
    }

    /// A left drag with `modifiers` held for the whole gesture.
    fn drag_with(
        h: &mut Harness,
        p: &mut Project,
        s: &mut UiState,
        path: &[egui::Pos2],
        modifiers: Modifiers,
    ) {
        let meters = crate::mixer::Meters::default();
        if modifiers != Modifiers::NONE {
            h.frame(vec![Event::ModifiersChanged(modifiers)], |ui| {
                show(ui, p, s, &meters)
            });
        }
        h.drag(path, PointerButton::Primary, |ui| show(ui, p, s, &meters));
        if modifiers != Modifiers::NONE {
            h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)], |ui| {
                show(ui, p, s, &meters)
            });
        }
    }

    // ---------------------------------------------------------------- rubber band

    #[test]
    fn a_drag_from_empty_space_selects_the_regions_the_band_touches() {
        let (mut p, mut s) = midi_group_rig();
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        assert!(s.tracks.selection().is_empty(), "nothing selected yet");
        // From empty space before the regions (bar 1) down across all three lanes, past the
        // regions' left edges: the band touches all three.
        drag_with(
            &mut h,
            &mut p,
            &mut s,
            &[
                pos2(280.0, LANE_Y[0]),
                pos2(360.0, LANE_Y[0] + 20.0),
                pos2(520.0, LANE_Y[2] - 20.0),
                pos2(605.0, LANE_Y[2]),
            ],
            Modifiers::NONE,
        );
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0), (1, 0), (2, 0)],
            "the three touched regions"
        );
        assert!(
            !s.tracks.is_selected(1, 1),
            "the far region is outside the band"
        );
        assert_eq!(s.tracks.selected, Some((0, 0)), "the first is primary");
    }

    #[test]
    fn a_band_over_empty_lanes_selects_nothing() {
        let (mut p, mut s) = midi_group_rig();
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        drag_with(
            &mut h,
            &mut p,
            &mut s,
            &[pos2(300.0, LANE_Y[0]), pos2(360.0, LANE_Y[1])],
            Modifiers::NONE,
        );
        assert!(s.tracks.selection().is_empty());
    }

    #[test]
    fn command_drag_adds_the_touched_regions_to_the_selection() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(1, 1)]);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // A band over the first track's region only, Command held: it adds to the far region.
        drag_with(
            &mut h,
            &mut p,
            &mut s,
            &[
                pos2(280.0, LANE_Y[0]),
                pos2(420.0, LANE_Y[0] + 10.0),
                pos2(520.0, LANE_Y[0] + 20.0),
            ],
            Modifiers::COMMAND,
        );
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0), (1, 1)],
            "the far region stays, the band's region is added"
        );
    }

    #[test]
    fn shift_drag_extends_the_selection_from_what_was_there() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0)]);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // A band over the middle and lower tracks: Shift keeps the first track's region.
        drag_with(
            &mut h,
            &mut p,
            &mut s,
            &[
                pos2(280.0, LANE_Y[1]),
                pos2(430.0, LANE_Y[1] + 20.0),
                pos2(520.0, LANE_Y[2]),
            ],
            Modifiers::SHIFT,
        );
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0), (1, 0), (2, 0)],
            "the old region plus the two the band touched"
        );
    }

    #[test]
    fn shift_click_extends_the_selection_to_the_clicked_region() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0)]);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // Shift-click the far region on the middle track: every region between the anchor and
        // it is added, as Logic extends a selection.
        h.click_with(pos2(BAR3_X + 800.0, LANE_Y[1]), Modifiers::SHIFT, |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0), (1, 0), (1, 1)],
            "the range from the anchor to the click"
        );
        assert_eq!(
            s.tracks.selected,
            Some((0, 0)),
            "the anchor stays the primary region"
        );
    }

    #[test]
    fn command_click_adds_and_removes_one_region() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0)]);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        let at = pos2(BAR3_X + 200.0, LANE_Y[2]);
        h.click_with(at, Modifiers::COMMAND, |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0), (2, 0)],
            "Command-click adds a region"
        );
        h.click_with(at, Modifiers::COMMAND, |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.selection(),
            vec![(0, 0)],
            "a second Command-click takes it out again"
        );
    }

    #[test]
    fn escape_clears_the_selection() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0), (2, 0)]);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        let meters = crate::mixer::Meters::default();
        h.frame(
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        assert!(s.tracks.selection().is_empty(), "Escape clears");
    }

    #[test]
    fn the_band_and_the_selected_regions_outlines_are_drawn() {
        let (mut p, mut s) = midi_group_rig();
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        let meters = crate::mixer::Meters::default();
        h.press(pos2(280.0, LANE_Y[0]), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let shapes = h.frame_shapes(vec![Event::PointerMoved(pos2(520.0, LANE_Y[1]))], |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        // The band: a filled rectangle from the press to the pointer.
        let band = Rect::from_min_max(pos2(280.0, LANE_Y[0]), pos2(520.0, LANE_Y[1]));
        let rects: Vec<egui::epaint::RectShape> = shapes
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::Rect(rect) => Some(rect.clone()),
                _ => None,
            })
            .collect();
        let near: Vec<_> = rects
            .iter()
            .filter(|r| r.rect.min.distance(band.min) < 4.0 && r.rect.max.distance(band.max) < 4.0)
            .map(|r| (r.rect, r.fill, r.stroke.width))
            .collect();
        assert!(
            rects.iter().any(|r| r.rect.min.distance(band.min) < 2.0
                && r.rect.max.distance(band.max) < 2.0
                && r.fill.a() > 10),
            "the rubber band is drawn: {band:?}; selection {:?}; rects near {:?}",
            s.tracks.selection(),
            near
        );
        // The selected regions' outline: the first track's region rect with the thick stroke.
        let region = Rect::from_min_max(
            pos2(BAR3_X, LANE_TOP),
            pos2(BAR3_X + 4.0 * 62.0, LANE_TOP + 44.0),
        );
        assert!(
            rects.iter().any(|r| r.rect.min.distance(region.min) < 2.0
                && r.rect.max.distance(region.max) < 2.0
                && r.stroke.width >= 1.5),
            "the selected region has its outline: {region:?}"
        );
        h.release(pos2(520.0, LANE_Y[1]), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
    }

    // ---------------------------------------------------------------- grouped edits

    /// The gain of the three regions of an audio rig.
    fn gains(p: &Project) -> [f32; 3] {
        [0, 1, 2].map(|t| p.tracks[t].regions[0].params.gain_db)
    }

    #[test]
    fn a_gain_drag_on_one_selected_region_changes_all_three_and_undo_is_one_step() {
        let (mut p, mut s) = audio_group_rig();
        let mut history = crate::undo::History::new(&p);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // Press the gain band of the first region and drag up 40 points = +10 dB.
        h.press(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::Gain)),
            "the press latches the gain band"
        );
        h.frame(
            vec![Event::PointerMoved(pos2(
                BAR3_X + 100.0,
                LANE_TOP + 5.0 - 40.0,
            ))],
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        h.release(
            pos2(BAR3_X + 100.0, LANE_TOP + 5.0 - 40.0),
            PointerButton::Primary,
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert!(history.record(&p), "the gesture is one undo step");
        for (t, gain) in gains(&p).into_iter().enumerate() {
            assert!((gain - 10.0).abs() < 0.2, "region {t} is at {gain} dB");
        }
        assert_eq!(history.depths().0, 1, "one step, not one per region");
        assert!(history.undo(&mut p));
        for (t, gain) in gains(&p).into_iter().enumerate() {
            assert_eq!(gain, 0.0, "one undo put region {t} back");
        }
    }

    #[test]
    fn a_fade_corner_drag_changes_all_three_and_undo_is_one_step() {
        let (mut p, mut s) = audio_group_rig();
        let mut history = crate::undo::History::new(&p);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        let at = pos2(BAR3_X + 3.0, LANE_TOP + 5.0);
        h.press(at, PointerButton::Primary, |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(
            s.tracks.press_zone,
            Some((0, 0, SmartZone::FadeIn)),
            "the press latches the fade corner"
        );
        h.frame(
            vec![Event::PointerMoved(pos2(BAR3_X + 80.0, LANE_TOP + 5.0))],
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        h.release(
            pos2(BAR3_X + 80.0, LANE_TOP + 5.0),
            PointerButton::Primary,
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert!(history.record(&p), "the gesture is one undo step");
        let fades: Vec<f32> = (0..3)
            .map(|t| p.tracks[t].regions[0].params.fade_in)
            .collect();
        assert!(fades[0] > 4.0, "the dragged fade is {fades:?}");
        for (t, fade) in fades.iter().enumerate() {
            assert!(
                (fade - fades[0]).abs() < 1e-5,
                "region {t} has the same fade: {fades:?}"
            );
        }
        assert!(history.undo(&mut p));
        for t in 0..3 {
            assert_eq!(p.tracks[t].regions[0].params.fade_in, 0.0);
        }
    }

    #[test]
    fn the_mute_tool_mutes_all_three_and_undo_is_one_step() {
        let (mut p, mut s) = audio_group_rig();
        let mut history = crate::undo::History::new(&p);
        let mut h = Harness::new(1200.0, 600.0);
        s.tracks.tool = TrackTool::Mute;
        settle(&mut h, &mut p, &mut s);
        h.click(pos2(BAR3_X + 100.0, LANE_Y[0]), |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert!(history.record(&p), "the click is one undo step");
        for t in 0..3 {
            assert!(p.tracks[t].regions[0].params.mute, "region {t} is muted");
        }
        assert!(history.undo(&mut p));
        for t in 0..3 {
            assert!(!p.tracks[t].regions[0].params.mute, "region {t} is back");
        }
    }

    #[test]
    fn the_inspector_region_gain_reaches_all_three() {
        // The Inspector edits a copy of the primary region's parameters; `region_params` copies
        // the changed fields onto every selected region. The frame path is checked here through
        // the same function the Inspector calls.
        let (mut p, s) = audio_group_rig();
        let base = p.tracks[0].regions[0].params;
        let mut edited = base;
        edited.gain_db = -6.0;
        assert!(crate::region_params::apply_inspector_edit(
            &mut p, &s.tracks, &base, &edited
        ));
        for t in 0..3 {
            assert_eq!(p.tracks[t].regions[0].params.gain_db, -6.0, "track {t}");
        }
    }

    // ---------------------------------------------------------------- grouped moves and cuts

    #[test]
    fn dragging_one_of_three_selected_regions_moves_all_three_and_undo_is_one_step() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0), (1, 0), (2, 0)]);
        s.tracks.snap = Snap::Bar;
        let mut history = crate::undo::History::new(&p);
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // Press the body of the first region and drag two bars to the right.
        h.press(
            pos2(BAR3_X + 100.0, LANE_TOP + 18.0),
            PointerButton::Primary,
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert_eq!(
            s.tracks.press_zone.map(|z| z.2),
            Some(SmartZone::Move),
            "the press latches the move zone"
        );
        h.frame(
            vec![Event::PointerMoved(pos2(
                BAR3_X + 100.0 + 2.0 * 62.0,
                LANE_TOP + 18.0,
            ))],
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert!(
            s.tracks.rect_drag.is_none(),
            "not a rubber band: {:?}",
            s.tracks.rect_drag
        );
        h.release(
            pos2(BAR3_X + 100.0 + 2.0 * 62.0, LANE_TOP + 18.0),
            PointerButton::Primary,
            |ui| {
                let meters = crate::mixer::Meters::default();
                show(ui, &mut p, &mut s, &meters)
            },
        );
        assert!(
            history.record(&p),
            "the drag changed the project: starts {:?}",
            (0..3)
                .map(|t| p.tracks[t].regions[0].start_bar)
                .collect::<Vec<_>>()
        );
        for t in 0..3 {
            assert!(
                (p.tracks[t].regions[0].start_bar - 5.0).abs() < 1e-3,
                "track {t} moved to bar {}",
                p.tracks[t].regions[0].start_bar
            );
        }
        assert!(history.undo(&mut p));
        for t in 0..3 {
            assert!((p.tracks[t].regions[0].start_bar - 3.0).abs() < 1e-3);
        }
    }

    #[test]
    fn slicing_one_of_three_selected_regions_cuts_all_three() {
        let (mut p, mut s) = midi_group_rig();
        s.tracks.select_many(&[(0, 0), (1, 0), (2, 0)]);
        s.tracks.snap = Snap::Bar;
        s.tracks.tool = TrackTool::Scissors;
        let mut h = Harness::new(1200.0, 600.0);
        settle(&mut h, &mut p, &mut s);
        // Scissors-click one bar into the first region.
        h.click(pos2(BAR3_X + 62.0, LANE_Y[0]), |ui| {
            let meters = crate::mixer::Meters::default();
            show(ui, &mut p, &mut s, &meters)
        });
        assert_eq!(p.tracks[0].regions.len(), 2, "the clicked region is cut");
        assert_eq!(p.tracks[1].regions.len(), 3, "the far region + two pieces");
        assert_eq!(
            p.tracks[2].regions.len(),
            2,
            "the third selected region is cut"
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod drop_tests {
    use super::*;
    use crate::ui_test::Harness;
    use egui::PointerButton;

    /// The tracks area's lane top (toolbar 34 + ruler 26) and the first row's middle.
    const LANE_TOP: f32 = 60.0;
    const ROW_MID: f32 = 23.0;

    fn rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        (p, UiState::new())
    }

    /// A real 0.1 s stereo 48 kHz WAV, so an audio-track drop really imports.
    fn wav_file(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("kick.wav");
        let frames = 4_800usize;
        let mut v = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * 0.4;
            v.push(s);
            v.push(s);
        }
        prowave_engine::write_wav(&path, &v, 48_000).expect("write");
        path
    }

    /// Drags `file` from the browser and lets go on track `row`.
    fn drag_file(
        h: &mut Harness,
        p: &mut Project,
        s: &mut UiState,
        file: &std::path::Path,
        row: usize,
    ) {
        let meters = crate::mixer::Meters::default();
        let at = pos2(
            HEADER_W + 2.0 * 62.0 + 5.0,
            LANE_TOP + row as f32 * 46.0 + ROW_MID,
        );
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, p, s, &meters));
        }
        h.move_to(at, |ui| show(ui, p, s, &meters));
        egui::DragAndDrop::set_payload(&h.ctx, crate::drag_drop::DragFile::new(file));
        h.frame(vec![], |ui| show(ui, p, s, &meters));
        h.release(at, PointerButton::Primary, |ui| show(ui, p, s, &meters));
    }

    #[test]
    fn a_sample_dragged_onto_an_instrument_track_asks_before_becoming_its_quick_sampler() {
        let dir = tempfile::tempdir().unwrap();
        let file = wav_file(dir.path());
        let (mut p, mut s) = rig();
        let mut h = Harness::new(1200.0, 600.0);
        drag_file(&mut h, &mut p, &mut s, &file, 0);
        assert_eq!(
            s.quick_sampler_ask.as_ref().map(|a| (a.track, a.path.clone())),
            Some((0, file.clone())),
            "the question is asked, on the track under the pointer"
        );
        assert!(
            p.tracks[0].sampler.is_none(),
            "the track is untouched until the question is answered"
        );
    }

    #[test]
    fn a_sample_dropped_on_an_audio_track_lands_at_the_bar_it_was_dropped_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = wav_file(dir.path());
        let (mut p, mut s) = rig();
        p.tracks[0].kind = TrackKind::Audio;
        p.tempo = 120.0;
        let mut h = Harness::new(1200.0, 600.0);
        drag_file(&mut h, &mut p, &mut s, &file, 0);
        assert!(s.quick_sampler_ask.is_none(), "no question on an audio track");
        assert_eq!(p.tracks.len(), 1, "it landed on the track, not a new one");
        let region = p.tracks[0].regions.first().expect("a region was placed");
        assert_eq!(region.start_bar, 3.0, "dropped at bar 3");
        assert_eq!(
            s.tracks.selected,
            Some((0, 0)),
            "the new region is selected, as a drop does"
        );
        assert!(
            s.status.as_deref().is_some_and(|t| t.contains("bar 3")),
            "the status names the bar: {:?}",
            s.status
        );
    }

    /// Every text a frame painted, including inside grouped shapes.
    fn drawn_texts(shapes: &[egui::Shape]) -> Vec<String> {
        let mut out = Vec::new();
        for shape in shapes {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => out.extend(drawn_texts(v)),
                _ => {}
            }
        }
        out
    }

    /// A 4-second stereo 48 kHz tone: two bars at 120 BPM, for the ghost's width.
    fn long_wav_file(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("tone.wav");
        let frames = 4 * 48_000usize;
        let mut v = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * 0.4;
            v.push(s);
            v.push(s);
        }
        prowave_engine::write_wav(&path, &v, 48_000).expect("write");
        path
    }

    #[test]
    fn a_drag_shows_the_ghost_with_the_file_name_and_the_bar_it_will_land_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = long_wav_file(dir.path());
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.tempo = 120.0;
        let mut s = UiState::new();
        s.tracks.shot_drag = Some((0, 3, vec![file]));
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1200.0, 600.0);
        let mut shapes = Vec::new();
        for _ in 0..2 {
            shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let texts = drawn_texts(&shapes);
        assert!(
            texts.iter().any(|t| t == "tone.wav · Bar 3"),
            "the ghost carries the name and the bar: {texts:?}"
        );
        // The ghost is the region's shape: two bars long, starting on bar 3's line.
        let ghost_fill = egui::Color32::from_rgba_unmultiplied(0x7e, 0xf0, 0xc0, 44);
        let ghost = shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Rect(r) if r.fill == ghost_fill => Some(r.rect),
                egui::Shape::Vec(v) => v.iter().find_map(|shape| match shape {
                    egui::Shape::Rect(r) if r.fill == ghost_fill => Some(r.rect),
                    _ => None,
                }),
                _ => None,
            })
            .expect("the ghost's rectangle");
        assert!(
            (ghost.left() - (HEADER_W + 2.0 * 62.0)).abs() < 1.5,
            "the ghost starts on bar 3: {}",
            ghost.left()
        );
        assert!(
            (ghost.width() - 2.0 * 62.0).abs() < 2.0,
            "the ghost is the file's two bars long: {}",
            ghost.width()
        );
    }

    #[test]
    fn a_three_file_drag_shows_one_ghost_counting_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = std::fs::read(long_wav_file(dir.path())).unwrap();
        let mut files = Vec::new();
        for name in ["kick.wav", "snare.wav", "bass.wav"] {
            let path = dir.path().join(name);
            std::fs::write(&path, &bytes).unwrap();
            files.push(path);
        }
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.tempo = 120.0;
        let mut s = UiState::new();
        s.tracks.shot_drag = Some((0, 3, files));
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(1200.0, 600.0);
        let mut shapes = Vec::new();
        for _ in 0..2 {
            shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let texts = drawn_texts(&shapes);
        assert!(
            texts.iter().any(|t| t == "3 files · Bar 3"),
            "one ghost, counting the stem set before the drop: {texts:?}"
        );
    }
}

/// Logic's drag-and-drop ghost: a translucent copy of the region under the pointer, carrying its
/// name and the bar it will start on, drawn where it will land on the track it will land on.
mod drop_preview {
    use super::*;

    /// Draws the ghost of `file` in `target`. The file's length is measured once per drag by
    /// [`TracksView::ghost_for`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ghost(
        g: &Painter,
        p: &Project,
        v: &mut TracksView,
        target: crate::drag_drop::DropTarget,
        files: &[std::path::PathBuf],
        rows: &[(f32, f32)],
        lanes: Rect,
        scroll_y: f32,
        x_of: &impl Fn(f64) -> f32,
    ) {
        let Some(&(top, row_h)) = rows.get(target.track) else {
            return;
        };
        let Some(track) = p.tracks.get(target.track) else {
            return;
        };
        if row_h <= 0.0 {
            return;
        }
        let (name, len_bars) = v.ghost_for(p, files);
        let base_h = row_h - extra_height(track, v.show_auto);
        let y = lanes.top() + top - scroll_y;
        // The length is in bars; the timeline is in quarter notes, and bars can change length.
        let bar0 = (target.bar.saturating_sub(1)) as f64;
        let len_beats = p.bar_to_beats(bar0 + len_bars) - p.bar_to_beats(bar0);
        // The ghost glides to the slot under the mouse (Traven: a smoother drop that shows
        // where the file lines up), rather than jumping row to row.
        let ctx = g.ctx();
        let x0_snap = x_of(target.beat);
        let w = x_of(target.beat + len_beats).max(x0_snap + 2.0) - x0_snap;
        let x0 = ctx.animate_value_with_time(egui::Id::unique("drop_ghost_x"), x0_snap, 0.07);
        let y = ctx.animate_value_with_time(egui::Id::unique("drop_ghost_y"), y, 0.07);
        let x1 = x0 + w;
        let accent = Color32::from_rgb(0x7e, 0xf0, 0xc0);
        // The whole target row lit faintly, and a line down the lanes at the bar it lands on,
        // with the bar number at the top.
        let band = Rect::from_min_size(pos2(lanes.left(), y), vec2(lanes.width(), base_h)).intersect(lanes);
        g.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(0x7e, 0xf0, 0xc0, 14));
        if (lanes.left()..=lanes.right()).contains(&x0_snap) {
            g.line_segment(
                [pos2(x0_snap, lanes.top()), pos2(x0_snap, lanes.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x7e, 0xf0, 0xc0, 150)),
            );
            let tag = Rect::from_min_size(pos2(x0_snap + 2.0, lanes.top() + 2.0), vec2(44.0, 16.0));
            g.rect_filled(tag, 3.0, accent);
            g.text(tag.center(), Align2::CENTER_CENTER, format!("{} {}", tr("Bar"), target.bar), FontId::proportional(10.0), Color32::from_rgb(0x06, 0x24, 0x18));
        }
        let rect =
            Rect::from_min_max(pos2(x0, y + 1.0), pos2(x1, y + base_h - 1.0)).intersect(lanes);
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        g.rect_filled(
            rect,
            3.0,
            Color32::from_rgba_unmultiplied(0x7e, 0xf0, 0xc0, 44),
        );
        g.rect_stroke(rect, 3.0, Stroke::new(1.5, accent), StrokeKind::Inside);
        // The file's name and the bar. Clipped to the lit track, not to the ghost: a short
        // region would cut off the very bar the drop is about.
        let label = format!("{name} · {} {}", tr("Bar"), target.bar);
        let row_rect = Rect::from_min_size(pos2(lanes.left(), y), vec2(lanes.width(), base_h))
            .intersect(lanes);
        g.with_clip_rect(row_rect).text(
            pos2(rect.left() + 6.0, rect.top() + 3.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(11.5),
            Color32::WHITE,
        );
    }
}
