//! Mixer (Logic Pro: Mixer in the main window): local toolbar, row labels and channel strips
//! with Setting, Gain Reduction, EQ, Input, Audio FX, Sends, Output, Group, Automation, Pan,
//! dB readouts, fader with scale, stereo meter, M/S and the coloured name label.
//!
//! Works today: fader, pan, mute, solo (all reach the engine), real post-fader meters with
//! peak hold, strip selection, Single/Tracks/All, the strip-type filters, scrolling; the Audio
//! FX slots (pick an effect, open its window, bypass, reorder), the Gain Reduction meter and
//! the EQ curve, Sends to buses (with Sends on Faders) and the Aux strips that play them, and
//! the Automation modes (Read, Touch, Latch, Write) with the Automation editor. Groups are
//! drawn but not functional yet.
//!
//! [`channel_strip`] is also used by the Inspector's two strips.
use crate::channel_format::ChannelFormat;
use crate::i18n::{tr, trf};
use crate::model::{
    AutoMode, AutoTarget, Automation, Insert, Project, SendSlot, TrackKind, MAX_SENDS,
};
use crate::palette;
use crate::widgets::{back_chevron, menu_title, popup_button, stroke, todo_item};
use crate::UiState;
use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use prowave_engine::FxKind;
use std::collections::HashMap;

const TOOLBAR_H: f32 = 32.0;
/// The buses the Output menu lists. The engine takes up to [`prowave_engine::MAX_BUSES`] (256);
/// Traven asked for at least 200, and the menu scrolls, so this is how many it offers.
const MENU_BUSES: u16 = 200;
/// The Audio FX rows a strip shows at once. A strip can hold [`prowave_engine::MAX_INSERTS`]
/// (50) effects; drawing all of them would push the fader off the Mixer, so the rack shows this
/// many and scrolls with the wheel. Eight rows still leave a whole strip on a 700-point window.
const MAX_FX_ROWS: usize = 8;
/// The row-label column and the strip gap (handoff §1: labels 64 px, strips 72 + 4 gap).
const LABEL_W: f32 = 64.0;
const GAP: f32 = 4.0;
/// The id of the Instrument slot's search field. Fixed, not an auto id: the rows above the list
/// (Pro Wave's own instruments) disappear when the search stops being empty, and an auto id
/// would shift with them and take the keyboard's focus out of the field after the first
/// character.
const INSTRUMENT_SEARCH_ID: &str = "prowave.mixer.instrument_search";
/// The strip's bottom block: the 2-point inset, the channel-format button, the M/S buttons
/// and the name label (22 points).
const STRIP_FOOTER_H: f32 = 68.0;
/// The shortest fader that still shows its scale and has a useful travel. A shorter one is
/// what a too-short Mixer panel left on screen (see [`min_panel_height`]).
const MIN_FADER_H: f32 = 72.0;
/// The strip at the very top of the Mixer that drags the panel taller or shorter. The toolbar's
/// own buttons start 6 points down, so the strip overlaps nothing.
const RESIZE_HANDLE_H: f32 = 6.0;
/// The strip's read-out block: VOL · GR over PK · RMS, two 14 px rows and a 2 px gap.
const READOUT_H: f32 = 30.0;

fn toolbar_bg() -> Color32 {
    palette::palette().bar
}
/// The mixer's backdrop (the palette's `app`).
fn mixer_bg() -> Color32 {
    palette::palette().app
}
/// A strip's body when the coloured mixer is off.
fn strip_bg() -> Color32 {
    palette::palette().raise_
}
fn slot_empty() -> Color32 {
    palette::palette().slot_e
}
pub(crate) fn slot_gray() -> Color32 {
    palette::palette().ctrl
}
fn plugin_blue() -> Color32 {
    palette::palette().slot
}

/// Ink on a plug-in/send slot: Logic's white on the dark palettes, the palette's text on the
/// light one, where the slot is a pale blue.
fn slot_ink() -> Color32 {
    if crate::palette::light() {
        palette::palette().text
    } else {
        Color32::WHITE
    }
}
/// A plug-in in a project that is not installed here: its slot keeps its name and passes the
/// sound through, and the orange says so.
pub const PLUGIN_NOT_FOUND: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x1c);
/// A strip that makes no sound (muted, or another track is soloed): instruments, plug-ins
/// and sends turn grey, and so do the meters.
const PLUGIN_OFF: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
/// A **disabled** slot is darker than a bypassed one: the plug-in is not in memory at all, and
/// the slot says so at a glance (Q17).
pub const PLUGIN_DISABLED: Color32 = Color32::from_rgb(0x35, 0x35, 0x36);
const METER_OFF: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);
fn read_green() -> Color32 {
    palette::palette().read_text
}
fn mute_on() -> Color32 {
    palette::MUTE
}
fn solo_on() -> Color32 {
    palette::SOLO
}
fn out_purple() -> Color32 {
    palette::OUT
}
fn master_pink() -> Color32 {
    palette::MASTER
}

/// Fader scale marks in dB, top to bottom (handoff §1: 6, 0, −6, −12, −24, −40, −60).
const SCALE: [f32; 7] = [6.0, 0.0, -6.0, -12.0, -24.0, -40.0, -60.0];
pub(crate) const FILTERS: [&str; 8] = [
    "Audio",
    "Inst",
    "Aux",
    "Bus",
    "Input",
    "Output",
    "Master/VCA",
    "MIDI",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MixerMode {
    Single,
    Tracks,
    All,
}

pub struct MixerView {
    pub mode: MixerMode,
    /// Visibility per strip type, in `FILTERS` order.
    pub filters: [bool; 8],
    pub wide: bool,
    pub scroll_x: f32,
    /// The strip a send or an output slot click asked for: selected and scrolled into view by
    /// the next `show` (see [`destination`]). Taken once.
    pub scroll_to: Option<StripKey>,
    /// A strip's Freeze button was pressed: the track and what to do. Taken once by the app,
    /// which owns the engine the render is made with.
    pub freeze_cmd: Option<(usize, crate::freeze::FreezeCmd)>,
    /// How many Audio FX rows of a strip's rack are scrolled off the top. A strip can hold 50
    /// effects but the mixer shows [`MAX_FX_ROWS`]; the wheel over the rack moves this.
    pub fx_scroll: HashMap<StripKey, usize>,
    /// The routing change the Mixer last refused (a bus loop, or a bus another Aux already
    /// plays), for the status line: refused rather than built, and said rather than silent.
    pub notice: Option<String>,
    /// The strips a multi-strip gesture moves (Q23), in track order. `Project::selected_track`
    /// stays the single strip the Inspector follows.
    pub selected_strips: Vec<usize>,
    /// The track strips in the order the Mixer shows them (for Shift-click ranges).
    pub(crate) strip_order: Vec<usize>,
    /// The strip a Shift-click extends the selection from.
    pub(crate) selection_anchor: usize,
    /// The multi-strip drag in progress, if any.
    pub(crate) drag: Option<MultiDrag>,
    /// A send knob's drag, waiting for the strip's send list to stop being borrowed.
    pub(crate) send_drag: Option<SendDrag>,
    /// The track-name field being edited in place (Q35): its surface, track and text.
    pub(crate) track_rename: Option<TrackRename>,
    /// The track whose strip is being dragged to reorder (Q35), and the gap it would go in.
    pub(crate) strip_drag: Option<StripKey>,
    pub(crate) strip_drop: Option<usize>,
    /// Peak hold per strip (linear), shared with the Inspector strips.
    pub peak_hold: HashMap<StripKey, f32>,
    /// Auto Gain's measured level per track: the loudest block RMS seen since the project
    /// opened, in dBFS, with a slow release. The strip's Auto button turns it into a region
    /// gain change so the track sits at 0 VU (−18 dBFS).
    pub auto_hold_db: Vec<f32>,
    /// Auto Gain presses still listening: each measures the track's RMS over a few seconds of
    /// playback, then sets the gain once (`auto_gain_feed`).
    pub auto_listen: Vec<AutoListen>,
    /// Set when a listening press changed the gain (the caller records undo).
    pub auto_gain_applied: bool,
    /// The effect whose window is open: (track, slot).
    pub fx_window: Option<(usize, usize)>,
    /// The Automation editor window.
    pub auto_editor: crate::automation::AutoEditor,
    /// Sends on Faders: the bus whose send levels the faders set.
    pub sends_on_faders: Option<u16>,
    /// The toolbar's Mute All / Solo All toggles and the patterns they restore.
    pub all: AllStrips,
    /// Edit > Copy Channel Strip.
    pub copied: Option<CopiedStrip>,
    /// The audio input device that the Input slots choose from.
    pub inputs: crate::audio_rec::InputChoice,
    /// Our DAW: the search typed in an Instrument slot's plug-in menu.
    pub instrument_search: String,
    /// The text in the Audio FX plug-in picker's search field (see `plugin_picker`).
    pub picker_search: String,
    /// The Quick Sampler window, while it is open (see `quick_sampler_ui`).
    pub quick_sampler: Option<crate::quick_sampler_ui::QuickSamplerWindow>,
    /// The Auto Sampler window, while it is open (see `auto_sampler`).
    pub auto_sampler: Option<crate::auto_sampler::Window>,
    /// The read-only Sampler zone viewer, while it is open (see `sampler_view`).
    pub sampler_view: Option<crate::sampler_view::SamplerView>,
    /// The text in a hosted plug-in window's parameter search field (see `fx_ui`).
    pub plugin_search: String,
    /// A hosted plug-in is shown as its Controls (the sliders) and not in its own window:
    /// Logic's View > Controls instead of View > Editor.
    pub plugin_controls: bool,
    /// The hosted plug-in whose own window was asked for (see `fx_ui`).
    pub plugin_editor: Option<crate::fx_ui::EditorWindow>,
    /// A plug-in being dragged to another slot (Logic: drag = move, Option-drag = copy).
    pub fx_drag: Option<FxDrag>,
    /// Where it would land: (strip, the slot it goes in before, when this was seen).
    pub fx_drop: Option<(usize, usize, f64)>,
    /// A swipe from a Bypass button: the strip and the bypass state the swept slots take.
    pub fx_sweep: Option<(usize, bool)>,
    /// A `--layout-shots` scene keeps this insert menu open: (strip, slot). Never set by the app.
    pub shot_menu: Option<(usize, usize)>,
    /// The Mixer panel's height the user dragged it to, in points, or `None` for the automatic
    /// height (about half the room under the control bar). The top edge above the toolbar is
    /// the drag handle (Logic: the Mixer is a resizable bottom panel); double-clicking it goes
    /// back to the automatic height. Kept across sessions — see [`panel_prefs`].
    pub height: Option<f32>,
    /// The room the panel may take this frame, in points: set by the window layout before the
    /// panel is shown, so the drag handle can stop at the full window. 0 when the Mixer has not
    /// been laid out yet.
    pub room: f32,
    /// The drag handle changed the height; the app saves it when the pointer is released.
    pub height_dirty: bool,
    /// Whether the channel-format button shows Logic's symbol (Q14, the default) or the words
    /// `Mono`/`Stereo`. The app reads the preference into it each frame; tests set it directly.
    pub format_symbols: bool,
}

/// A plug-in being dragged: from (strip, slot), and whether it is copied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxDrag {
    pub from: (usize, usize),
    pub copy: bool,
}

/// A channel strip's effects, sends, level and pan, as Copy Channel Strip keeps them.
#[derive(Clone)]
pub struct CopiedStrip {
    inserts: Vec<Insert>,
    sends: Vec<SendSlot>,
    volume_db: f32,
    pan: f32,
}

/// The toolbar's Mute All / Solo All toggles (Q29). While a button is on it holds the per-strip
/// pattern it overrode; pressing it again puts that pattern back, except for strips the user
/// changed meanwhile (that change is the new pattern). Never saved with the project: these are
/// mixer actions, not a mix state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AllStrips {
    /// Mute All is on: every strip is held muted.
    pub mute_all: bool,
    /// Solo All is on: every strip is held soloed and unmuted (the engine lets a mute win over
    /// another strip's solo, so soloing alone would leave a muted strip silent).
    pub solo_all: bool,
    /// The per-track mutes when Mute All was pressed.
    mute_before: Vec<bool>,
    /// The per-track solos and mutes when Solo All was pressed.
    solo_before: Vec<bool>,
    mute_before_solo: Vec<bool>,
}

impl AllStrips {
    /// Mute All: mute every strip now; pressed again, put back the mutes that were there before,
    /// keeping any strip the user changed while it was on.
    pub fn toggle_mute_all(&mut self, p: &mut Project) {
        if self.mute_all {
            self.restore_mute_all(p);
        } else {
            // The two buttons are exclusive: Solo All cannot leave anything muted, so it is
            // released (its own pattern returns) before Mute All takes the mutes.
            if self.solo_all {
                self.restore_solo_all(p);
            }
            self.mute_before = p.tracks.iter().map(|t| t.mute).collect();
            for t in &mut p.tracks {
                t.mute = true;
            }
            self.mute_all = true;
        }
    }

    /// Solo All: solo every strip and clear the mutes that would win over those solos, so
    /// everything is audible; pressed again, put back the solos and mutes that were there
    /// before, keeping any strip the user changed while it was on.
    pub fn toggle_solo_all(&mut self, p: &mut Project) {
        if self.solo_all {
            self.restore_solo_all(p);
        } else {
            if self.mute_all {
                self.restore_mute_all(p);
            }
            self.solo_before = p.tracks.iter().map(|t| t.solo).collect();
            self.mute_before_solo = p.tracks.iter().map(|t| t.mute).collect();
            for t in &mut p.tracks {
                t.solo = true;
                t.mute = false;
            }
            self.solo_all = true;
        }
    }

    fn restore_mute_all(&mut self, p: &mut Project) {
        for (i, t) in p.tracks.iter_mut().enumerate() {
            // A strip still at the forced value was not touched; one the user moved is the new
            // pattern and is kept.
            if t.mute && i < self.mute_before.len() {
                t.mute = self.mute_before[i];
            }
        }
        self.mute_before.clear();
        self.mute_all = false;
    }

    fn restore_solo_all(&mut self, p: &mut Project) {
        for (i, t) in p.tracks.iter_mut().enumerate() {
            if t.solo && i < self.solo_before.len() {
                t.solo = self.solo_before[i];
            }
            if !t.mute && i < self.mute_before_solo.len() {
                t.mute = self.mute_before_solo[i];
            }
        }
        self.solo_before.clear();
        self.mute_before_solo.clear();
        self.solo_all = false;
    }
}

/// What a multi-strip drag moves (Q23).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DragKind {
    Volume,
    Pan,
    Send(usize),
}

/// A drag that moves every selected strip by the same relative amount (Q23). Values are taken
/// when the press begins; each frame the pointer's travel is applied from those starts, so
/// strips that began apart keep their offsets and one that reaches an end stops there while the
/// others continue.
pub(crate) struct MultiDrag {
    kind: DragKind,
    /// The strip whose control the pointer grabbed.
    from: usize,
    /// The strips it started on, with their values then (dB, -1..1, or a send level).
    start: Vec<(usize, f32)>,
    /// The grabbed strip's value then.
    from_value: f32,
    /// Its fader fraction then (the volume fader's travel is not linear in dB).
    from_frac: f32,
    /// Pointer travel since the press, in the control's travel unit: a fader *fraction* for the
    /// volume, the control's own value for pan and a send.
    travel: f32,
}

/// A send-level knob drag, waiting until the strip's send list is no longer borrowed before it
/// becomes (or feeds) a multi-strip drag.
pub(crate) struct SendDrag {
    from: usize,
    slot: usize,
    travel: f32,
    started: bool,
    stopped: bool,
}

/// Where a track name is being edited in place (Q35). One helper draws the field for every
/// surface; a fourth place that shows a track name should call it too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RenameOrigin {
    Mixer,
    /// The Inspector panel's own Track name field.
    Inspector,
    /// The channel strip the Inspector also draws (a different field, same track).
    InspectorStrip,
    Arrange,
}

/// The in-place track-name edit in progress.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TrackRename {
    pub track: usize,
    pub name: String,
    /// The next frame puts the keyboard in the field.
    pub fresh: bool,
    pub origin: RenameOrigin,
}

/// The one in-place track-name field (Q35): Enter or losing focus commits through the same
/// rules as Track > Rename Track…, Escape leaves the name alone. `rect` is where the field is
/// drawn on the surface that calls this; only the field's own origin draws it, so a track shown
/// in the Mixer and the Inspector at once has one editor.
pub(crate) fn track_rename_field(
    ui: &mut Ui,
    rect: Rect,
    track: usize,
    origin: RenameOrigin,
    p: &mut Project,
    rename: &mut Option<TrackRename>,
) -> bool {
    let Some(mut r) = rename.take() else {
        return false;
    };
    if r.track != track || r.origin != origin {
        *rename = Some(r);
        return false;
    }
    if track >= p.tracks.len() {
        return false;
    }
    let mut name = std::mem::take(&mut r.name);
    let resp = ui.put(
        rect,
        egui::TextEdit::singleline(&mut name)
            .id(egui::Id::unique(("track_rename", origin, track)))
            .font(FontId::proportional(10.5))
            .char_limit(crate::track_dialogs::MAX_TRACK_NAME)
            .desired_width(rect.width()),
    );
    if r.fresh {
        resp.request_focus();
        // Select the whole name, so typing replaces it and Escape still leaves it alone.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all_str(&name)));
            egui::TextEdit::store_state(ui.ctx(), resp.id, state);
        }
        r.fresh = false;
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if escape {
        false
    } else if enter || resp.lost_focus() {
        crate::track_dialogs::rename_track(p, track, &name)
    } else {
        r.name = name;
        *rename = Some(r);
        false
    }
}

/// Commits the edit in flight, if any, before another surface starts its own (a click on a
/// second name commits the first rather than losing it).
pub(crate) fn commit_pending_rename(p: &mut Project, rename: &mut Option<TrackRename>) {
    if let Some(r) = rename.take() {
        if r.track < p.tracks.len() {
            crate::track_dialogs::rename_track(p, r.track, &r.name);
        }
    }
}

impl MixerView {
    /// A strip was clicked: plain click selects only it, Cmd/Ctrl-click adds or drops it, Shift
    /// extends from the anchor. The single `Project::selected_track` (what the Inspector shows)
    /// follows the click; the multi-selection is what a drag moves.
    fn click_strip(
        &mut self,
        p: &mut Project,
        i: usize,
        modifiers: egui::Modifiers,
        ordered: bool,
    ) {
        let command = modifiers.command;
        let shift = modifiers.shift;
        if ordered && shift && !self.strip_order.is_empty() {
            let at = |x: usize| self.strip_order.iter().position(|&j| j == x);
            let anchor = at(self.selection_anchor)
                .or_else(|| at(p.selected_track))
                .unwrap_or(0);
            let to = at(i).unwrap_or(anchor);
            let (lo, hi) = if anchor <= to {
                (anchor, to)
            } else {
                (to, anchor)
            };
            self.selected_strips = self.strip_order[lo..=hi].to_vec();
            p.selected_track = i;
        } else if ordered && command {
            if let Some(k) = self.selected_strips.iter().position(|&j| j == i) {
                self.selected_strips.remove(k);
                // The Inspector keeps following a strip that is still chosen. Dropping the
                // focused strip moves the focus to the next chosen one, if there is one.
                if p.selected_track == i {
                    if let Some(&j) = self.selected_strips.last() {
                        p.selected_track = j;
                    }
                }
            } else {
                self.selected_strips.push(i);
                self.selection_anchor = i;
                p.selected_track = i;
            }
        } else {
            self.selected_strips = vec![i];
            self.selection_anchor = i;
            p.selected_track = i;
        }
    }

    /// Whether the strip `i` is leading a multi-drag of `kind`.
    fn leading(&self, i: usize, kind: DragKind) -> bool {
        matches!(&self.drag, Some(d) if d.from == i && d.kind == kind)
    }

    /// Starts a multi-drag on strip `i`'s `kind` control when the selection it belongs to has
    /// more than one strip with that control. Returns whether one started.
    fn begin_multi_drag(&mut self, p: &Project, kind: DragKind, i: usize) -> bool {
        if !self.selected_strips.contains(&i) || !multi_eligible(p, i, kind) {
            return false;
        }
        let start: Vec<(usize, f32)> = self
            .selected_strips
            .iter()
            .copied()
            .filter(|&j| multi_eligible(p, j, kind))
            .filter_map(|j| multi_value(p, j, kind).map(|v| (j, v)))
            .collect();
        if start.len() < 2 {
            return false;
        }
        let from_value = multi_value(p, i, kind).unwrap_or_default();
        self.drag = Some(MultiDrag {
            kind,
            from: i,
            start,
            from_value,
            from_frac: db_to_frac(from_value),
            travel: 0.0,
        });
        true
    }

    /// Moves every strip the multi-drag still covers by the same relative amount. Returns true
    /// when a drag of `kind` was running (the single-strip path must not also move the strip).
    fn apply_multi_drag(&mut self, p: &mut Project, kind: DragKind, travel: f32) -> bool {
        let Some(d) = self.drag.as_mut() else {
            return false;
        };
        if d.kind != kind {
            return false;
        }
        d.travel += travel;
        let total_db = frac_to_db_unclamped(d.from_frac + d.travel) - d.from_value;
        let chosen = self.selected_strips.clone();
        for (j, start) in d.start.clone() {
            // A strip deselected during the gesture is let go: it stops moving from here on.
            if !chosen.contains(&j) || !multi_eligible(p, j, kind) {
                continue;
            }
            let to = match kind {
                DragKind::Volume => (start + total_db).clamp(-60.0, 6.0),
                DragKind::Pan => (start + d.travel).clamp(-1.0, 1.0),
                DragKind::Send(_) => (start + d.travel).clamp(0.0, 1.0),
            };
            crate::automation::moved(&mut p.tracks[j], auto_target(kind), to);
        }
        true
    }

    /// Ends a multi-drag: every strip it moved lets go of its control (Touch returns to its lane).
    fn stop_multi_drag(&mut self, p: &mut Project, kind: DragKind) -> bool {
        let Some(d) = self.drag.take_if(|d| d.kind == kind) else {
            return false;
        };
        let (beat, playing) = (p.position_beats, p.playing);
        for (j, _) in d.start {
            if let Some(t) = p.tracks.get_mut(j) {
                crate::automation::released(t, auto_target(kind), beat, playing);
            }
        }
        true
    }
}

/// The control `kind` moves on a track.
fn auto_target(kind: DragKind) -> AutoTarget {
    match kind {
        DragKind::Volume => AutoTarget::Volume,
        DragKind::Pan => AutoTarget::Pan,
        DragKind::Send(slot) => AutoTarget::Send { slot: slot as u8 },
    }
}

/// A strip's value for the control `kind`, before a drag.
fn multi_value(p: &Project, i: usize, kind: DragKind) -> Option<f32> {
    let t = p.tracks.get(i)?;
    match kind {
        DragKind::Volume => Some(t.volume_db),
        DragKind::Pan => Some(t.pan),
        DragKind::Send(slot) => t.sends.get(slot).map(|s| s.level),
    }
}

/// Whether a strip takes part in a multi-strip drag of `kind`: a muted, frozen or
/// automation-controlled strip, or one with no such control, is skipped silently.
fn multi_eligible(p: &Project, i: usize, kind: DragKind) -> bool {
    let Some(t) = p.tracks.get(i) else {
        return false;
    };
    if p.is_muted(i) || t.freeze.is_some() {
        return false;
    }
    let target = auto_target(kind);
    match kind {
        DragKind::Volume => {
            !crate::automation::trimming(t, target) && crate::automation::editable(t, target)
        }
        // A VCA strip has no pan knob (it is a fader with Mute and Solo).
        DragKind::Pan => {
            t.kind != TrackKind::Vca
                && !crate::automation::trimming(t, target)
                && crate::automation::editable(t, target)
        }
        // An Aux strip and a VCA have no sends of their own.
        DragKind::Send(slot) => {
            !matches!(t.kind, TrackKind::Aux | TrackKind::Vca)
                && t.sends.get(slot).is_some()
                && crate::automation::editable(t, target)
        }
    }
}

impl Default for MixerView {
    fn default() -> Self {
        Self {
            mode: MixerMode::Tracks,
            filters: [true; 8],
            wide: false,
            scroll_x: 0.0,
            scroll_to: None,
            freeze_cmd: None,
            fx_scroll: HashMap::new(),
            notice: None,
            selected_strips: Vec::new(),
            strip_order: Vec::new(),
            selection_anchor: 0,
            drag: None,
            send_drag: None,
            track_rename: None,
            strip_drag: None,
            strip_drop: None,
            peak_hold: HashMap::new(),
            auto_hold_db: Vec::new(),
            auto_listen: Vec::new(),
            auto_gain_applied: false,
            fx_window: None,
            auto_editor: Default::default(),
            sends_on_faders: None,
            all: AllStrips::default(),
            copied: None,
            inputs: crate::audio_rec::InputChoice::default(),
            picker_search: String::new(),
            plugin_search: String::new(),
            instrument_search: String::new(),
            plugin_controls: false,
            plugin_editor: None,
            fx_drag: None,
            quick_sampler: None,
            auto_sampler: None,
            sampler_view: None,
            fx_drop: None,
            fx_sweep: None,
            shot_menu: None,
            height: None,
            room: 0.0,
            height_dirty: false,
            format_symbols: true,
        }
    }
}

/// Live meter values handed in by the app each frame.
#[derive(Default)]
pub struct Meters {
    pub tracks: Vec<(f32, f32)>,
    /// Post-fader RMS of each track over the last block (linear), for Auto Gain.
    pub track_rms: Vec<(f32, f32)>,
    /// Gain reduction in dB of each track's compressors.
    pub reduction: Vec<f32>,
    /// Level going into each track's Space Designer (linear).
    pub fx_input: Vec<f32>,
    /// Gain reduction in dB and Space Designer input level of the Stereo Out strip's effects.
    pub master_reduction: f32,
    pub master_fx_input: f32,
    pub master: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StripKey {
    Track(usize),
    StereoOut,
    Master,
}

fn id(ns: &'static str, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique((ns, key))
}

thread_local! {
    /// The track colour a coloured strip's parts are tinted with (handoff §2: slots at 30 %
    /// fill with a 55 % ring, the fader cap line and the read-outs at full strength). Set by
    /// [`channel_strip`] around its own drawing; `None` in the plain mixer.
    static STRIP_TINT: std::cell::Cell<Option<Color32>> = const { std::cell::Cell::new(None) };
}

fn strip_tint() -> Option<Color32> {
    STRIP_TINT.with(|c| c.get())
}

/// `colour` at `pct` % opacity.
fn alpha(colour: Color32, pct: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        colour.r(),
        colour.g(),
        colour.b(),
        (u16::from(pct) * 255 / 100) as u8,
    )
}

/// 0 (bottom, -60 dB and below) .. 1 (top, +6 dB), on the design's power taper
/// `y = top + h·((6 − dB)/66)^0.62` (handoff §1).
pub(crate) fn db_to_frac(db: f32) -> f32 {
    let t = ((6.0 - db.clamp(-60.0, 6.0)) / 66.0).clamp(0.0, 1.0);
    1.0 - t.powf(0.62)
}

pub(crate) fn frac_to_db(f: f32) -> f32 {
    let t = (1.0 - f.clamp(0.0, 1.0)).powf(1.0 / 0.62);
    6.0 - 66.0 * t
}

/// The fader's dB at a fraction that may run past either end. A multi-strip drag uses it so the
/// other strips keep moving after the grabbed strip has reached its stop.
fn frac_to_db_unclamped(f: f32) -> f32 {
    let t = (1.0 - f).max(0.0).powf(1.0 / 0.62);
    6.0 - 66.0 * t
}

pub(crate) fn lin_to_db(x: f32) -> f32 {
    if x <= 1e-6 {
        -120.0
    } else {
        20.0 * x.log10()
    }
}

/// Shortens `text` with a trailing "…" so it fits in `max_w` (Logic truncates strip names).
pub fn elide(g: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |t: &str| {
        g.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if width(&candidate) <= max_w {
            return candidate;
        }
    }
    String::new()
}

/// The word for a format (the tooltip names it even when the button shows the symbol).
fn format_label(format: ChannelFormat) -> &'static str {
    match format {
        ChannelFormat::Mono => tr("Mono"),
        ChannelFormat::Stereo => tr("Stereo"),
    }
}

/// The footer button's tooltip: always names the format, then what a click does (Q14: the
/// symbol is never the only explanation).
fn format_tooltip(format: ChannelFormat) -> String {
    trf(
        "{} · Click to switch this strip between mono and stereo.",
        &[&format_label(format)],
    )
}

/// Logic's channel-format symbol: one circle for mono, two linked circles for stereo. With the
/// preference off, the words `Mono`/`Stereo` instead (Q14).
fn draw_format_face(
    g: &Painter,
    r: Rect,
    format: ChannelFormat,
    symbols: bool,
    ink: Color32,
) {
    if symbols {
        let radius = 4.5;
        let c = r.center();
        match format {
            ChannelFormat::Mono => {
                g.circle_stroke(c, radius, Stroke::new(1.4, ink));
            }
            ChannelFormat::Stereo => {
                // Two circles overlapping: the linked pair Logic draws for a stereo channel.
                let d = 3.6;
                g.circle_stroke(pos2(c.x - d, c.y), radius, Stroke::new(1.4, ink));
                g.circle_stroke(pos2(c.x + d, c.y), radius, Stroke::new(1.4, ink));
            }
        }
    } else {
        let label = format_label(format);
        let size = crate::fonts::fit_size(
            g,
            label,
            egui::FontFamily::Proportional,
            9.5,
            7.0,
            r.width() - 6.0,
        );
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(size),
            ink,
        );
    }
}

fn slot(g: &Painter, r: Rect, text: &str, fill: Color32, color: Color32) {
    slot_shaded(g, r, text, fill, color, true);
}

/// [`slot`], with the coloured mixer's track tint optional. An **off** slot (bypassed,
/// disabled, frozen, or on a silenced strip) passes `false`: it has to stay grey so a
/// disabled plug-in reads as disabled at a glance, even with colour strips on — which is the
/// default in the Black palette, and was hiding the grey.
fn slot_shaded(g: &Painter, r: Rect, text: &str, fill: Color32, color: Color32, tint: bool) {
    // In the coloured mixer a slot with a plug-in is the track colour at 30 % with a 55 % ring
    // and the palette's text (handoff §2: "Slots in coloured mode").
    let tinted = strip_tint().filter(|_| tint && !text.is_empty());
    let (fill, color) = match tinted {
        Some(t) => (alpha(t, 30), palette::palette().text),
        None => (fill, color),
    };
    g.rect_filled(r, 3.0, fill);
    let ring = match tinted {
        Some(t) => Some(alpha(t, 55)),
        None if !text.is_empty() => Some(palette::palette().slot_bd),
        None => None,
    };
    if let Some(ring) = ring {
        g.rect_stroke(r, 3.0, Stroke::new(1.0, ring), StrokeKind::Inside);
    }
    if !text.is_empty() {
        let size = crate::fonts::fit_size(
            g,
            text,
            egui::FontFamily::Proportional,
            10.5,
            8.5,
            r.width() - 6.0,
        );
        let font = FontId::proportional(size);
        let shown = elide(g, text, &font, r.width() - 6.0);
        g.text(r.center(), Align2::CENTER_CENTER, shown, font, color);
    }
}

/// A read-out that changes (the fader's dB, the peak hold): JetBrains Mono digits, so a
/// changing number does not wobble, shrunk until it fits so a value is never cut short.
fn value_slot(g: &Painter, r: Rect, text: &str, fill: Color32, color: Color32) {
    g.rect_filled(r, 3.0, fill);
    if !text.is_empty() {
        let size = crate::fonts::fit_size(
            g,
            text,
            egui::FontFamily::Monospace,
            10.5,
            7.5,
            r.width() - 3.0,
        );
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::monospace(size),
            color,
        );
    }
}

/// The amber of the gain-reduction meter column and its read-out.
const GR_AMBER: Color32 = Color32::from_rgb(0xe6, 0xa0, 0x2a);

/// A strip read-out (round 3): [`value_slot`] with a 2 px key mark down its left edge in the
/// colour of the meter it belongs to, so VOL, GR, PK and RMS are told apart without labels.
fn readout(g: &Painter, r: Rect, text: &str, fill: Color32, color: Color32, key: Color32) {
    value_slot(g, r, text, fill, color);
    let mark = Rect::from_min_max(
        pos2(r.left() + 1.0, r.top() + 3.0),
        pos2(r.left() + 3.0, r.bottom() - 3.0),
    );
    g.rect_filled(mark, 1.0, key);
}

/// Quiet until touched: an interactive slot gets the palette's hover wash and the pointing
/// hand under the pointer, so a slot that opens something says so before it is clicked.
fn hover_wash(ui: &Ui, r: Rect, resp: &egui::Response) {
    if resp.hovered() {
        ui.painter().rect_filled(r, 3.0, palette::palette().hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// The name of an empty slot, as Logic writes it in the inspector's channel strips ("Audio FX",
/// "Sends", "Group"): the Mixer has these in its label column, the inspector has no column.
fn caption(g: &Painter, r: Rect, text: &str) {
    // Fit the text to its slot: "Audio FX" at 10 pt is wider than a narrow strip, so it used to
    // spill over the slot's edge (Traven: "hanging kind of over").
    let max = (r.width() - 6.0).max(8.0);
    let mut size = 10.0;
    let fits = |size: f32| {
        g.layout_no_wrap(
            text.to_string(),
            FontId::proportional(size),
            palette::palette().text,
        )
        .size()
        .x <= max
    };
    while size > 6.0 && !fits(size) {
        size -= 0.5;
    }
    let font = FontId::proportional(size);
    let shown = elide(g, text, &font, max);
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        shown,
        font,
        palette::palette().label,
    );
}

fn small_button(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
    on_col: Color32,
) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    if let Some(text) = crate::tooltips::button_tip(label) {
        resp.clone().on_hover_text(tr(text));
    }
    let base = if on { on_col } else { slot_gray() };
    g.rect_filled(
        r,
        3.0,
        if resp.hovered() {
            base.gamma_multiply(1.25)
        } else {
            base
        },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let txt = if on && on_col == solo_on() {
        Color32::BLACK
    } else if on {
        Color32::WHITE
    } else {
        palette::palette().text
    };
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        txt,
    );
    resp.clicked()
}

/// Whether a plug-in parameter name looks like a gain-reduction meter. Hosts have no standard
/// way to ask an AU/VST3/CLAP compressor for its reduction, but most publish it as a meter
/// parameter ("GR", "Gain Reduction", "Reduction dB", "Compression").
fn is_reduction_param(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == "gr"
        || n.starts_with("gr ")
        || n.contains("gain red")
        || n.contains("gainred")
        || n.contains("reduction")
}

/// What a candidate gain-reduction parameter has done so far. A plug-in's parameter list often
/// holds a *switch* whose name looks like a meter ("GR" on an optical leveler is usually the
/// mode, sitting at full scale), so a name alone cannot be trusted: a real meter moves while
/// audio plays. Until a parameter has shown two different values it is not a meter and reads 0.
#[derive(Clone, Copy, Default)]
struct ReductionTrack {
    last: f32,
    moved: bool,
    /// How many times the value has changed. A switch toggled once must not become a meter
    /// for good (QC P2), so a meter has to keep changing to be believed.
    changes: u8,
    /// The first reading only sets the baseline; it cannot be a move, or a switch that sits at
    /// full scale would look like a meter the moment it loads.
    seeded: bool,
}

fn reduction_tracks(
) -> &'static std::sync::Mutex<std::collections::HashMap<(u32, usize), ReductionTrack>> {
    static TRACKS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(u32, usize), ReductionTrack>>,
    > = std::sync::OnceLock::new();
    TRACKS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// The reduction in dB to show for `norm`, given what this parameter has done before.
fn reduction_from(track: &mut ReductionTrack, norm: f32) -> Option<f32> {
    if !track.seeded {
        track.seeded = true;
        track.last = norm;
        return None;
    }
    if (norm - track.last).abs() > 1e-4 {
        track.changes = track.changes.saturating_add(1);
        track.moved = track.changes >= 3;
        track.last = norm;
    }
    // A full-scale meter is taken as 30 dB: the only reading available without a per-plug-in
    // table, since a hosted parameter is a 0..=1 position and nothing more.
    track.moved.then_some(norm * 30.0)
}

/// Gain reduction reported by a hosted compressor, in dB.
pub(crate) fn hosted_reduction(p: &Project, i: usize) -> Option<f32> {
    let track = p.tracks.get(i)?;
    for fx in &track.inserts {
        if fx.hosted == 0 || fx.bypass {
            continue;
        }
        let count = crate::hosted_plugins::param_count(fx.hosted);
        let mut best: Option<f32> = None;
        for k in 0..count {
            if is_reduction_param(&crate::hosted_plugins::param_name(fx.hosted, k)) {
                // Read it from the plug-in: a meter parameter is changed by the plug-in alone,
                // so the host's cached value would sit at whatever was last written (or 0).
                let norm = crate::hosted_plugins::param_live(fx.hosted, k).clamp(0.0, 1.0);
                let mut tracks = reduction_tracks().lock().ok()?;
                let entry = tracks.entry((fx.hosted, k)).or_default();
                // Look at every candidate: the first name match is often a switch, and the real
                // meter can be further down the parameter list (QC P2).
                if let Some(db) = reduction_from(entry, norm) {
                    best = Some(best.map_or(db, |b: f32| b.max(db)));
                }
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// The strip's EQ thumbnail: the curve of its Channel EQ (`params`), or just "EQ" without one.
fn eq_thumb(
    g: &Painter,
    r: Rect,
    eq: Option<(prowave_engine::FxKind, [f32; prowave_engine::MAX_FX_PARAMS])>,
) {
    g.rect_filled(r, 3.0, palette::palette().well);
    g.rect_stroke(
        r,
        3.0,
        Stroke::new(1.0, palette::palette().hair),
        StrokeKind::Inside,
    );
    if let Some((kind, params)) = eq {
        let n = 24;
        let freqs: Vec<f32> = (0..=n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / n as f32))
            .collect();
        let curve = prowave_engine::response_db(kind, params, &freqs, 48_000.0);
        let pts: Vec<_> = curve
            .iter()
            .enumerate()
            .map(|(i, db)| {
                pos2(
                    r.left() + 3.0 + i as f32 / n as f32 * (r.width() - 6.0),
                    r.center().y - db.clamp(-18.0, 18.0) / 18.0 * (r.height() / 2.0 - 3.0),
                )
            })
            .collect();
        g.add(Shape::line(
            pts,
            Stroke::new(1.2, palette::palette().accent),
        ));
    } else {
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            "EQ",
            FontId::proportional(10.0),
            palette::palette().label,
        );
    }
}

/// What a fader or knob did this frame.
#[derive(Default, Clone, Copy)]
struct Moved {
    /// The new value, when it was dragged or double-clicked.
    value: Option<f32>,
    /// The pointer's travel this frame, in the control's travel unit: a fader *fraction* for
    /// the volume (its travel is not linear in dB), the control's own value for a pan or send.
    travel: f32,
    /// The gesture began / ended (a double click is both).
    started: bool,
    stopped: bool,
}

/// The pan knob at `c` showing `value` (-1..1); drag it, or double-click for the centre. Not
/// moved when `editable` is false (the strip plays its automation, or has no pan).
fn pan_knob(
    ui: &Ui,
    g: &Painter,
    c: egui::Pos2,
    id: egui::Id,
    value: f32,
    editable: bool,
) -> Moved {
    let r = Rect::from_center_size(c, vec2(26.0, 26.0));
    let mut out = Moved::default();
    let mut hovered = false;
    if editable {
        let resp = ui.interact(r, id, Sense::click_and_drag());
        hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        if resp.dragged() {
            let speed = if shift { 0.002 } else { 0.01 };
            out.travel = -resp.drag_delta().y * speed;
            out.value = Some((value + out.travel).clamp(-1.0, 1.0));
        }
        // Logic: Option-click centres the pan (double-click does too).
        if resp.double_clicked() || (resp.clicked() && alt) {
            out.value = Some(0.0);
            out.started = true;
            out.stopped = true;
        }
        out.started |= resp.drag_started();
        out.stopped |= resp.drag_stopped();
    }
    crate::widgets::draw_knob(g, c, 12.0, value);
    if hovered {
        g.circle_stroke(c, 13.5, Stroke::new(1.0, palette::palette().hair2));
    }
    out
}

/// Logic-style meter colour for a level in dB: green, yellow from -6 dB, red above 0 dB.
pub(crate) fn meter_colour(db: f32) -> Color32 {
    // Handoff §1: green to 72 % of the meter, #ffb547 at 86 %, red at the top. On Logic's
    // meter scale (frac from -60 dB) 72 % is about -6 dB and 86 % about -3 dB.
    if db > -3.0 {
        palette::ARM
    } else if db > -6.0 {
        palette::MONITOR
    } else {
        palette::METER_OK
    }
}

/// Fader (scale + slot + cap) and stereo meter with peak-hold lines, laid out like Logic's
/// channel strip: fader scale on the left, the cap, the meter scale numbers, then L/R bars.
/// Returns the new fader value in dB when it was dragged or double-clicked.
#[allow(clippy::too_many_arguments)]
fn fader_and_meter(
    ui: &Ui,
    g: &Painter,
    area: Rect,
    id: egui::Id,
    db: f32,
    editable: bool,
    peaks: (f32, f32),
    reduction: f32,
    inactive: bool,
    mono: bool,
) -> Moved {
    let top = area.top() + 8.0;
    let bottom = area.bottom() - 6.0;
    let h = (bottom - top).max(1.0);
    let y_of = |f: f32| bottom - f * h;
    let w = area.width();
    let scale_col = strip_tint().unwrap_or(Color32::from_gray(0x8e));
    // Scale numbers: two columns, drawn after the meter well so it cannot cover them.
    let mut left_marks: Vec<(f32, f32)> = Vec::new();
    let mut meter_marks: Vec<(f32, f32)> = Vec::new();

    // Columns, proportional to the strip width (Logic: fader left of centre, meter right).
    let fader_x = area.left() + (w * 0.30).max(22.0);
    let bar_w = 4.0;
    let meter_left = (area.left() + w * 0.66).min(area.right() - 2.0 * bar_w - 6.0);

    // Fader scale: tick marks with small numbers, left of the slot.
    for mark in SCALE {
        let y = y_of(db_to_frac(mark));
        let tick_len = if mark == 0.0 { 6.0 } else { 4.0 };
        let tx = fader_x - 13.0;
        g.line_segment(
            [pos2(tx - tick_len, y), pos2(tx, y)],
            Stroke::new(1.0, scale_col),
        );
        if w >= 74.0 {
            // Room for the left scale: draw it once the meter well is down (below).
            left_marks.push((y, mark));
        }
        meter_marks.push((y, mark));
    }

    // Fader slot.
    // Handoff §1: the groove is 5 px wide, in the palette's well.
    let slot_r = Rect::from_min_max(pos2(fader_x - 2.5, top), pos2(fader_x + 2.5, bottom));
    g.rect_filled(slot_r, 2.5, palette::palette().well);
    g.line_segment(
        [slot_r.right_top(), slot_r.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x50)),
    );

    // Meter bars with peak-hold lines (hold falls back at 12 dB/s).
    let hold_id = id.with("hold");
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let mut hold: (f32, f32) = ui
        .ctx()
        .data(|d| d.get_temp(hold_id).unwrap_or((-120.0, -120.0)));
    let levels = (lin_to_db(peaks.0), lin_to_db(peaks.1));
    hold.0 = levels.0.max(hold.0 - 12.0 * dt);
    hold.1 = levels.1.max(hold.1 - 12.0 * dt);
    ui.ctx().data_mut(|d| d.insert_temp(hold_id, hold));
    // One dark housing holds both bars (Logic draws L and R side by side in one well).
    let housing = Rect::from_min_max(
        pos2(meter_left - 12.0, top - 1.0),
        pos2(meter_left + 2.0 * bar_w + 3.0, bottom + 1.0),
    );
    g.rect_filled(housing, 2.5, palette::palette().well);
    g.rect_stroke(
        housing,
        2.5,
        Stroke::new(1.0, palette::palette().hair),
        StrokeKind::Inside,
    );
    // Gain reduction is part of the meter well, left of L/R: inside the strip (to its right it
    // overflowed into the next strip) and clear of the dB scale.
    // Round 3: set 5 px apart from L/R so the GR, L and R names over the columns can be read.
    let gr = Rect::from_min_max(pos2(meter_left - 10.0, top), pos2(meter_left - 5.0, bottom));
    g.rect_filled(gr, 0.5, palette::palette().well);
    if reduction > 0.05 && !inactive {
        let f = crate::fx_look::GrBallistics::fraction(reduction);
        let h = (bottom - top) * f;
        g.rect_filled(
            Rect::from_min_max(pos2(gr.left(), top), pos2(gr.right(), top + h)),
            0.5,
            GR_AMBER,
        );
    }
    // Round 3: the columns are named over the meter — GR, then L and R, or GR and M on a mono
    // channel, which has one meter as wide as the pair.
    let col_label = |x: f32, t: &str, c: Color32| {
        g.text(
            pos2(x, area.top() + 3.5),
            Align2::CENTER_CENTER,
            t,
            FontId::proportional(6.5),
            c,
        );
    };
    col_label(gr.center().x, "GR", GR_AMBER);
    if mono {
        col_label(meter_left + bar_w + 0.5, "M", scale_col);
    } else {
        col_label(meter_left + bar_w / 2.0 - 0.5, "L", scale_col);
        col_label(meter_left + bar_w * 1.5 + 1.5, "R", scale_col);
    }
    let bars: &[(f32, f32)] = if mono {
        &[(levels.0.max(levels.1), hold.0.max(hold.1))]
    } else {
        &[(levels.0, hold.0), (levels.1, hold.1)]
    };
    let one_w = if mono { 2.0 * bar_w + 1.0 } else { bar_w };
    for (i, &(lvl, hd)) in bars.iter().enumerate() {
        let bar_w = one_w;
        let x0 = meter_left + i as f32 * (bar_w + 1.0);
        let bar = Rect::from_min_max(pos2(x0, top), pos2(x0 + bar_w, bottom));
        g.rect_filled(bar, 0.5, palette::palette().well);
        let f = db_to_frac(lvl);
        if f > 0.0 {
            let bands = [(-120.0f32, -6.0f32), (-6.0, 0.0), (0.0, 12.0)];
            for (lo, hi) in bands {
                let (fa, fb) = (db_to_frac(lo), db_to_frac(hi).min(f));
                if fb > fa {
                    let seg =
                        Rect::from_min_max(pos2(bar.left(), y_of(fb)), pos2(bar.right(), y_of(fa)));
                    let col = if inactive {
                        alpha(meter_colour((lo + hi) * 0.5), 45)
                    } else {
                        meter_colour((lo + hi) * 0.5)
                    };
                    g.rect_filled(seg, 0.0, col);
                    // Lit left edge, like the LED column in Logic.
                    g.rect_filled(
                        Rect::from_min_max(seg.min, pos2(seg.left() + bar_w * 0.4, seg.bottom())),
                        0.0,
                        col.lerp_to_gamma(Color32::WHITE, 0.28),
                    );
                }
            }
            // Thin dark gaps every few pixels make the bar look segmented.
            let mut y = bottom - 2.0;
            while y > y_of(f) {
                g.line_segment(
                    [pos2(bar.left(), y), pos2(bar.right(), y)],
                    Stroke::new(0.8, Color32::from_black_alpha(110)),
                );
                y -= 2.5;
            }
        }
        if hd > -60.0 {
            let y = y_of(db_to_frac(hd));
            g.line_segment(
                [pos2(bar.left(), y), pos2(bar.right(), y)],
                Stroke::new(
                    1.5,
                    if inactive {
                        METER_OFF
                    } else {
                        meter_colour(hd)
                    }
                    .lerp_to_gamma(Color32::WHITE, 0.4),
                ),
            );
        }
    }
    if levels.0 > -60.0 || levels.1 > -60.0 || hold.0 > -60.0 || hold.1 > -60.0 {
        ui.ctx().request_repaint();
    }

    // Scale numbers, once the meter well and bars are down: between the fader and the meter
    // (and, in a wide enough strip, left of the fader). JetBrains Mono at one size for every
    // mark, so the scale reads as a column and the digits never wobble.
    let gap_l = fader_x + 3.0;
    let gap_w = (meter_left - 13.0 - gap_l).max(0.0);
    for (y, mark) in meter_marks {
        let text = format!("{}", mark.abs() as i32);
        let size = crate::fonts::fit_size(g, &text, egui::FontFamily::Monospace, 9.0, 7.0, gap_w);
        g.text(
            pos2(gap_l + gap_w / 2.0, y),
            Align2::CENTER_CENTER,
            text,
            FontId::monospace(size),
            scale_col,
        );
    }
    for (y, mark) in left_marks {
        let text = format!("{}", mark.abs() as i32);
        let tick_len = if mark == 0.0 { 6.0 } else { 4.0 };
        let right = fader_x - 13.0 - tick_len - 2.0;
        let room = (right - (area.left() + 1.0)).max(0.0);
        let size = crate::fonts::fit_size(g, &text, egui::FontFamily::Monospace, 9.0, 6.5, room);
        g.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            text,
            FontId::monospace(size),
            scale_col,
        );
    }

    // Round 3: a console fader cap — a dark, ridged block with a white index line, like a
    // modern desk's long-throw fader (our own drawing). 20 × 24 so that at +6 dB it stays
    // inside the 4 px between the read-outs and the fader.
    let cap_y = y_of(db_to_frac(db));
    let cap = Rect::from_center_size(pos2(fader_x, cap_y), vec2(20.0, 24.0));
    let mut out = Moved::default();
    if editable {
        let hit = Rect::from_min_max(
            pos2(fader_x - 14.0, top - 17.0),
            pos2(fader_x + 14.0, bottom + 17.0),
        );
        let resp = ui.interact(hit, id, Sense::click_and_drag());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        if resp.dragged() {
            // Logic: Shift-drag moves the fader in finer steps.
            let fine = if shift { 0.2 } else { 1.0 };
            out.travel = -resp.drag_delta().y / h * fine;
            let f = db_to_frac(db) + out.travel;
            out.value = Some(frac_to_db(f).clamp(-60.0, 6.0));
        }
        // Logic: Option-click sets 0 dB (double-click does too).
        if resp.double_clicked() || (resp.clicked() && alt) {
            out.value = Some(0.0);
            out.started = true;
            out.stopped = true;
        }
        out.started |= resp.drag_started();
        out.stopped |= resp.drag_stopped();
    }
    draw_console_cap(g, cap, strip_tint());
    out
}

/// The console fader cap (round 3): a drop shadow, a near-black body with lit top and bottom
/// bevels, fine grip ridges, and the white index line across its middle. In the coloured mixer
/// a 2 px track-colour stripe sits at the cap's top edge.
pub(crate) fn draw_console_cap(g: &Painter, cap: Rect, tint: Option<Color32>) {
    g.rect_filled(
        cap.translate(vec2(0.5, 2.0)),
        3.5,
        Color32::from_black_alpha(140),
    );
    g.rect_filled(cap, 3.5, Color32::from_rgb(0x15, 0x16, 0x1a));
    let bevel = 5.0;
    g.rect_filled(
        Rect::from_min_max(cap.min, pos2(cap.right(), cap.top() + bevel)),
        3.5,
        Color32::from_rgb(0x3a, 0x3d, 0x44),
    );
    g.rect_filled(
        Rect::from_min_max(pos2(cap.left(), cap.bottom() - bevel), cap.max),
        3.5,
        Color32::from_rgb(0x2b, 0x2e, 0x34),
    );
    let ridge = Stroke::new(1.0, Color32::from_white_alpha(16));
    for dy in [-7.0, -4.5, 4.5, 7.0] {
        let y = cap.center().y + dy;
        g.line_segment([pos2(cap.left() + 3.0, y), pos2(cap.right() - 3.0, y)], ridge);
    }
    g.rect_stroke(
        cap,
        3.5,
        Stroke::new(1.0, Color32::from_black_alpha(230)),
        StrokeKind::Inside,
    );
    g.line_segment(
        [
            pos2(cap.left() + 2.0, cap.center().y),
            pos2(cap.right() - 2.0, cap.center().y),
        ],
        Stroke::new(2.0, Color32::from_rgb(0xf4, 0xf5, 0xf7)),
    );
    if let Some(t) = tint {
        g.rect_filled(
            Rect::from_min_max(
                pos2(cap.left() + 3.0, cap.top() + 1.0),
                pos2(cap.right() - 3.0, cap.top() + 3.0),
            ),
            1.0,
            t,
        );
    }
}

/// Vertical positions of the strip rows (shared by every strip so rows line up).
pub struct Rows {
    setting: f32,
    eq: f32,
    comp: f32,
    input: f32,
    fx: f32,
    fx_rows: usize,
    sends: f32,
    send_rows: usize,
    output: f32,
    group: f32,
    automation: f32,
    pan: f32,
    db: f32,
    fader_top: f32,
}

pub fn rows(top: f32, fx_rows: usize, send_rows: usize) -> Rows {
    let fx_rows = fx_rows.max(2);
    let send_rows = send_rows.clamp(1, MAX_SENDS);
    let setting = top + 6.0;
    // Round 3: no GR mini bar under Setting any more; the meter's GR column and the GR
    // read-out under the strip show it.
    let eq = setting + 20.0;
    let comp = eq + 28.0;
    let input = comp + 20.0;
    let fx = input + 22.0;
    let sends = fx + fx_rows as f32 * 17.0 + 4.0;
    let output = sends + send_rows as f32 * 17.0 + 3.0;
    let group = output + 20.0;
    let automation = group + 20.0;
    let pan = automation + 22.0;
    let db = pan + 30.0;
    Rows {
        setting,
        eq,
        comp,
        input,
        fx,
        fx_rows,
        sends,
        send_rows,
        output,
        group,
        automation,
        pan,
        db,
        // The read-outs are two rows now (VOL · GR over PK · RMS).
        fader_top: db + READOUT_H + 4.0,
    }
}

/// Audio FX rows needed so every strip in `keys` fits (inserts + one empty slot), up to
/// [`MAX_FX_ROWS`]; a strip with more scrolls its rack instead of growing the panel.
pub fn fx_rows_for(p: &Project, keys: &[StripKey]) -> usize {
    (keys
        .iter()
        .map(|k| match k {
            StripKey::Track(i) => p.tracks.get(*i).map_or(0, |t| t.inserts.len()),
            StripKey::StereoOut => p.master_inserts.len(),
            StripKey::Master => 0,
        })
        .max()
        .unwrap_or(0)
        + 1)
    .min(MAX_FX_ROWS)
}

/// Send slots needed so every strip in `keys` fits (its sends + one empty slot).
pub fn send_rows_for(p: &Project, keys: &[StripKey]) -> usize {
    keys.iter()
        .map(|k| match k {
            StripKey::Track(i) => p.tracks.get(*i).map_or(0, |t| t.sends.len()),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// The strips the mixer shows, in Logic's signal-flow order: the tracks in arrange order, then
/// the Aux strips by bus (one strip per bus — an Aux strip is the strip that plays its bus, so a
/// bus is never shown twice), then Stereo Out, then the Master. A track's destination is the
/// strip to its right. `Single` shows only the selected strip.
fn strip_keys(p: &Project, v: &MixerView) -> Vec<StripKey> {
    if p.tracks.is_empty() {
        let mut keys = Vec::new();
        if v.filters[5] {
            keys.push(StripKey::StereoOut);
        }
        if v.filters[6] {
            keys.push(StripKey::Master);
        }
        return keys;
    }
    if v.mode == MixerMode::Single {
        let mut keys = vec![StripKey::Track(
            p.selected_track.min(p.tracks.len() - 1),
        )];
        // The Stereo Out stays beside the one strip, as it always has; the Master does not.
        if v.filters[5] {
            keys.push(StripKey::StereoOut);
        }
        return keys;
    }
    // The project's own strip order (every strip can be dragged anywhere, Bus/Aux and the
    // Stereo Out included), filtered by what the strip's buttons show. A bus is drawn once: a
    // second Aux on the same bus is not a second strip beside it.
    let mut keys: Vec<StripKey> = Vec::new();
    let mut buses_seen: Vec<u16> = Vec::new();
    for slot in p.mixer_slots() {
        match slot {
            crate::model::MixerSlot::Track(i) => {
                let Some(t) = p.tracks.get(i) else { continue };
                if t.kind == TrackKind::Aux {
                    if !v.filters[2] {
                        continue;
                    }
                    let bus = p.aux_bus_of(i);
                    if bus != 0 {
                        if buses_seen.contains(&bus) {
                            continue;
                        }
                        buses_seen.push(bus);
                    }
                } else if !strip_visible(t.kind, &v.filters) {
                    continue;
                }
                keys.push(StripKey::Track(i));
            }
            crate::model::MixerSlot::StereoOut if v.filters[5] => keys.push(StripKey::StereoOut),
            crate::model::MixerSlot::Master if v.filters[6] => keys.push(StripKey::Master),
            _ => {}
        }
    }
    keys
}

/// The strip a click on a routing slot goes to: Stereo Out for bus 0, else the Aux strip that
/// listens to that bus. `None` when no strip listens to it (the click then opens the menu, so
/// the slot is never dead).
fn destination(p: &Project, bus: u16) -> Option<StripKey> {
    if bus == 0 {
        return Some(StripKey::StereoOut);
    }
    (0..p.tracks.len())
        .find(|&i| p.tracks[i].kind == TrackKind::Aux && p.aux_bus_of(i) == bus)
        .map(StripKey::Track)
}

/// Whether giving Aux `i` the input `bus_in` and the output `output` would close a bus loop:
/// the signal would come back to a strip it had already left. The engine breaks such a loop by
/// clearing the onward output **and** the input of the strips in it (`Engine::sort_strips`, so a
/// looped Aux does not keep playing into Stereo Out); the Mixer refuses the change instead, so
/// what it shows is what the audio path plays.
fn closes_aux_loop(p: &Project, i: usize, bus_in: u16, output: u16) -> bool {
    /// Walks the bus the changing strip feeds: every Aux listening to it, then what each of them
    /// feeds, until the walk comes back to the strip that changed (a cycle through it).
    fn reaches(p: &Project, i: usize, bus_in: u16, bus: u16, seen: &mut Vec<usize>) -> bool {
        if bus == 0 {
            return false;
        }
        for k in 0..p.tracks.len() {
            if p.tracks[k].kind != TrackKind::Aux {
                continue;
            }
            // Only the strip being changed has a proposed route; the others keep theirs.
            let listens = if k == i { bus_in } else { p.aux_bus_of(k) };
            if listens != bus {
                continue;
            }
            if k == i {
                return true;
            }
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            if reaches(p, i, bus_in, p.tracks[k].output, seen) {
                return true;
            }
        }
        false
    }
    reaches(p, i, bus_in, output, &mut vec![i])
}

/// How tall the Mixer's bottom panel must be for its channel strips to be whole: the toolbar,
/// the rows from Setting to dB, a fader of at least [`MIN_FADER_H`], and the M/S buttons and
/// name label at the bottom. A shorter panel cuts the fader off (issue #36).
pub fn min_panel_height(p: &Project, v: &MixerView) -> f32 {
    let keys = strip_keys(p, v);
    let r = rows(0.0, fx_rows_for(p, &keys), send_rows_for(p, &keys));
    TOOLBAR_H + r.fader_top + STRIP_FOOTER_H + MIN_FADER_H
}

/// The height of the Mixer's bottom panel when `room` points are left under the control bar:
/// the height the user dragged the panel to, or about half the room, 500 at most (a taller
/// panel would only stretch the faders and meters). It is never less than a whole strip needs
/// nor more than the room there is — so the panel can be a piece of the view or the whole view,
/// and the Tracks area under it reflows to whatever is left.
pub fn panel_height(room: f32, p: &Project, v: &MixerView) -> f32 {
    let usual = (room * 0.48).clamp(160.0, 500.0);
    let wanted = v.height.unwrap_or(usual);
    wanted
        .max(min_panel_height(p, v))
        .min(room.max(0.0))
}

/// The Mixer's top-edge drag handle: drag it up for a taller panel (down for a shorter one),
/// from a whole strip to the whole window; the Tracks area under it reflows through the layout
/// in `main.rs`, which lays the panel out from [`panel_height`]. Double-click goes back to the
/// automatic height. The user's height is saved by the app to `mixer.txt` when the pointer is
/// released ([`panel_prefs`]), so the next session opens the same layout.
fn resize_handle(ui: &Ui, area: Rect, p: &Project, v: &mut MixerView) {
    let h = RESIZE_HANDLE_H.min(area.height()).max(1.0);
    let strip = Rect::from_min_size(area.min, vec2(area.width(), h));
    let resp = ui.interact(strip, id("mixer", "resize"), Sense::click_and_drag());
    let min = min_panel_height(p, v);
    // The whole window: everything under the control bar that the other panels leave. When the
    // app has not told the panel its room (`room` 0), the panel's own height is the most it can
    // grow to.
    let max = v.room.max(area.height()).max(min);
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        // Per-frame pointer movement, so the top edge stays under the pointer while the panel
        // is re-laid out under it every frame.
        let dy = ui.input(|i| i.pointer.delta().y);
        let want = (area.height() - dy).clamp(min, max);
        if v.height != Some(want) {
            v.height = Some(want);
            v.height_dirty = true;
            ui.ctx().request_repaint();
        }
    }
    if resp.double_clicked() {
        v.height = None;
        v.height_dirty = true;
    }
    // The grip: two short lines at the panel's top edge, in the label ink so they read as a
    // handle on the dark bar, and in the accent while the pointer is on them (or dragging).
    let g = ui.painter_at(strip);
    let c = pos2(strip.center().x, strip.top() + h / 2.0);
    let col = if resp.hovered() || resp.dragged() {
        palette::palette().accent
    } else {
        palette::palette().label
    };
    for d in [-1.5f32, 1.5] {
        g.line_segment(
            [pos2(c.x - 20.0, c.y + d), pos2(c.x + 20.0, c.y + d)],
            Stroke::new(1.0, col),
        );
    }
    resp.on_hover_text(tr(
        "Drag the top edge to resize the Mixer; double-click for the default height.",
    ));
}

/// The Mixer panel's height across sessions: `<config folder>/prowave/mixer.txt`, one
/// `height=<points>` line when the user has dragged the panel (no line: the automatic height).
pub mod panel_prefs {
    use std::path::PathBuf;

    /// The height the user dragged the Mixer panel to, in points; `None` for the automatic
    /// height (about half the room under the control bar).
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct PanelPrefs {
        pub height: Option<f32>,
    }

    /// The saved height's bounds. The real bounds come from the window — the strips' minimum and
    /// the room under the control bar — so this only keeps a damaged or hand-edited `mixer.txt`
    /// from asking for something absurd; [`super::panel_height`] clamps to the window anyway.
    pub const MIN_HEIGHT: f32 = 160.0;
    pub const MAX_HEIGHT: f32 = 4000.0;

    impl PanelPrefs {
        /// The saved height, or the automatic one when nothing is saved (or the file is bad).
        pub fn load() -> Self {
            let text = file()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .unwrap_or_default();
            Self::parse(&text)
        }

        /// Best effort: a height that cannot be saved is not worth interrupting the user for.
        pub fn save(&self) {
            let Some(file) = file() else { return };
            let result = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, self.to_text()));
            if let Err(e) = result {
                tracing::warn!("could not save the Mixer panel height: {e}");
            }
        }

        /// Reads `height=<points>` lines. Other lines, a missing number and a non-finite one are
        /// ignored; a number outside [`MIN_HEIGHT`]..=[`MAX_HEIGHT`] is clamped.
        pub fn parse(text: &str) -> Self {
            let mut prefs = Self::default();
            for line in text.lines() {
                let line = line.trim_end_matches('\r');
                if let Some(v) = line.strip_prefix("height=") {
                    if let Ok(v) = v.trim().parse::<f32>() {
                        if v.is_finite() && v > 0.0 {
                            prefs.height = Some(v.clamp(MIN_HEIGHT, MAX_HEIGHT));
                        }
                    }
                }
            }
            prefs
        }

        /// The file's text: the height line, or nothing for the automatic height.
        pub fn to_text(&self) -> String {
            match self.height {
                Some(h) if h.is_finite() && h > 0.0 => format!("height={h:.1}\n"),
                _ => String::new(),
            }
        }
    }

    /// `<config folder>/prowave/mixer.txt`.
    fn file() -> Option<PathBuf> {
        Some(crate::recent_files::config_dir()?.join("mixer.txt"))
    }
}

/// The strip's send slots, one per row: the sends it has, then one empty slot to add another.
/// `x`, `w` and `top` place the rows (see [`Rows`]).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn send_slots(
    ui: &Ui,
    g: &Painter,
    area: Rect,
    top: f32,
    rows: usize,
    sends: &mut Vec<SendSlot>,
    i: usize,
    v: &mut MixerView,
    uid: egui::Id,
    inactive: bool,
    aux_buses: &[u16],
    nav: &mut Option<u16>,
) {
    let mut remove = None;
    for k in 0..rows {
        let r = Rect::from_min_size(
            pos2(area.left(), top + k as f32 * 17.0),
            vec2(area.width(), 16.0),
        );
        if k < sends.len() {
            if !send_slot(
                ui,
                g,
                r,
                &mut sends[k],
                i,
                k,
                v,
                uid.with(k),
                inactive,
                aux_buses,
                nav,
            ) {
                remove = Some(k);
            }
        } else if k == sends.len() && sends.len() < MAX_SENDS {
            let resp = ui.interact(r, uid.with(("empty", k)), Sense::click());
            slot(g, r, "", slot_empty(), palette::palette().text);
            hover_wash(ui, r, &resp);
            let mut picked = None;
            // Send destinations are the same 200 buses as the Output menu (Q12): scrolling,
            // and pinned where the list fits.
            let popup = fit_bus_menu(egui::Popup::menu(&resp), ui.ctx(), r.left());
            popup.show(|ui| {
                ui.set_min_width(110.0);
                crate::plugin_picker::scrollable_list(ui, "new-send-buses", |ui| {
                    for b in 1..=MENU_BUSES {
                        if ui.button(trf("Bus {}", &[&b])).clicked() {
                            picked = Some(b);
                            ui.close();
                        }
                    }
                });
            });
            if let Some(bus) = picked {
                sends.push(SendSlot {
                    bus: Some(bus),
                    level: 0.5,
                    pre: false,
                });
            }
        }
    }
    if let Some(k) = remove {
        sends.remove(k);
    }
}

/// Logic's send slot: a blue "Bus N" button with a round level knob beside it, and the eye that
/// marks a pre-fader send. A plain click on the name takes you to the Aux strip that plays the
/// bus; the eye is its own click (pre/post) and the knob stays a drag, so the send is still
/// edited here. Option-click or right-click opens the menu that changes its destination, which
/// the hover text says. The engine copies the strip's signal to the bus, where the Aux strip
/// that listens to it plays it. Returns false when the user chose "No Send".
fn send_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    send: &mut crate::model::SendSlot,
    i: usize,
    index: usize,
    v: &mut MixerView,
    uid: egui::Id,
    inactive: bool,
    aux_buses: &[u16],
    nav: &mut Option<u16>,
) -> bool {
    let Some(bus) = send.bus else {
        return false;
    };
    let mut keep = true;
    let knob_c = pos2(r.right() - 8.0, r.center().y);
    let slot_r = Rect::from_min_max(r.min, pos2(r.right() - 19.0, r.bottom()));
    // The eye is its own hit area on the left of the slot; the rest of the name navigates.
    let eye_r = Rect::from_min_size(slot_r.min, vec2(18.0, slot_r.height()));
    let label_r = Rect::from_min_max(pos2(slot_r.left() + 18.0, slot_r.top()), slot_r.max);
    let eye = ui.interact(eye_r, uid.with("pre"), Sense::click());
    let resp = ui.interact(label_r, uid, Sense::click());
    slot(
        g,
        slot_r,
        &trf("Bus {}", &[&bus]),
        if inactive { PLUGIN_OFF } else { plugin_blue() },
        if inactive {
            palette::palette().label
        } else {
            slot_ink()
        },
    );
    // Logic's eye marks a pre-fader send; drawn dim when the send is post-fader so the control
    // is visible in both states (and can be switched in both).
    let eye_c = eye_r.center();
    g.circle_stroke(
        eye_c,
        4.5,
        Stroke::new(
            1.0,
            if send.pre {
                slot_ink()
            } else {
                palette::palette().label
            },
        ),
    );
    if send.pre {
        g.circle_filled(eye_c, 1.6, slot_ink());
    }
    hover_wash(ui, label_r, &resp);
    if eye.clicked() {
        send.pre = !send.pre;
    }
    if eye.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // A plain click on the name takes you to the bus; the menu is the modifier path, or the
    // only way when no Aux strip listens to the bus (so the click is never dead).
    let has_strip = aux_buses.contains(&bus);
    let alt = ui.input(|i| i.modifiers.alt);
    if resp.clicked() && !alt && has_strip {
        *nav = Some(bus);
    }
    let want_menu = resp.secondary_clicked()
        || eye.secondary_clicked()
        || (resp.clicked() && (alt || !has_strip));
    let pre_hint = if send.pre {
        tr("Pre Fader")
    } else {
        tr("Post Fader")
    };
    eye.on_hover_text(pre_hint);
    let mut popup = egui::Popup::menu(&resp);
    if want_menu {
        popup = popup.open_memory(Some(egui::SetOpenCommand::Toggle));
    } else if resp.clicked() {
        popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(false)));
    }
    popup = fit_bus_menu(popup, ui.ctx(), r.left());
    popup.show(|ui| {
        ui.set_min_width(130.0);
        // The same 200 buses as the Output menu (Q12), so a send is not stuck at Bus 8.
        crate::plugin_picker::scrollable_list(ui, "send-buses", |ui| {
            for b in 1..=MENU_BUSES {
                if ui
                    .selectable_label(send.bus == Some(b), trf("Bus {}", &[&b]))
                    .clicked()
                {
                    send.bus = Some(b);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.selectable_label(send.pre, tr("Pre Fader")).clicked() {
            send.pre = !send.pre;
            ui.close();
        }
        if ui.button(tr("No Send")).clicked() {
            keep = false;
            ui.close();
        }
    });
    resp.on_hover_text(tr(
        "Click to show the bus this send feeds; Option-click or right-click to change it.",
    ));
    // Level knob: drag vertically; the indicator sweeps like a pan knob.
    let kresp = ui.interact(
        Rect::from_center_size(knob_c, vec2(16.0, 16.0)),
        uid.with("level"),
        Sense::click_and_drag(),
    );
    // Q23: the knob's travel is queued here and applied by `channel_strip` once the strip's
    // send list is no longer borrowed (a multi-strip drag needs to reach the other strips).
    if kresp.drag_started() || kresp.dragged() || kresp.drag_stopped() {
        if !matches!(&v.send_drag, Some(d) if d.from == i && d.slot == index) {
            v.send_drag = Some(SendDrag {
                from: i,
                slot: index,
                travel: 0.0,
                started: false,
                stopped: false,
            });
        }
        if let Some(d) = v.send_drag.as_mut() {
            if kresp.drag_started() {
                d.started = true;
            }
            if kresp.dragged() {
                d.travel += -kresp.drag_delta().y * 0.01;
            }
            if kresp.drag_stopped() {
                d.stopped = true;
            }
        }
    }
    if kresp.double_clicked() {
        send.level = 0.0;
    }
    // Logic's send knob has a green ring that grows with the amount: without it you cannot see
    // whether a send is actually up (Traven, 2026-11-20).
    if send.level > 0.005 {
        const STEPS: usize = 18;
        let from = -std::f32::consts::FRAC_PI_2 - 2.3;
        let pts: Vec<egui::Pos2> = (0..=STEPS)
            .map(|k| {
                let a = from + send.level * 4.6 * k as f32 / STEPS as f32;
                knob_c + vec2(a.cos(), a.sin()) * 7.6
            })
            .collect();
        g.add(egui::Shape::line(pts, Stroke::new(2.0, read_green())));
    }
    g.circle_filled(knob_c, 6.5, Color32::from_gray(0x5e));
    g.circle_stroke(knob_c, 6.5, Stroke::new(1.0, Color32::from_gray(0x26)));
    let a = -std::f32::consts::FRAC_PI_2 - 2.3 + send.level * 4.6;
    g.line_segment(
        [
            knob_c + vec2(a.cos(), a.sin()) * 2.0,
            knob_c + vec2(a.cos(), a.sin()) * 5.5,
        ],
        Stroke::new(1.4, Color32::WHITE),
    );
    keep
}

/// What the user chose in an Audio FX slot's menu.
enum InsertAct {
    Add(Insert),
    Replace(Insert),
    Remove,
    Bypass,
    /// Q17: unload the plug-in (or stand the effect down) without losing the slot.
    Disable,
    Open,
    /// A hosted plug-in as its sliders (Logic: View > Controls) instead of its own window.
    Controls,
    Move(isize),
}

/// The number the effect window and the Audio FX menus use for the Stereo Out strip (no track
/// has it): its effects are `Project::master_inserts`.
pub const MASTER_STRIP: usize = usize::MAX;

/// The effects of strip `i` (a track, or [`MASTER_STRIP`]).
fn strip_inserts(p: &Project, i: usize) -> &[Insert] {
    if i == MASTER_STRIP {
        &p.master_inserts
    } else {
        p.tracks.get(i).map_or(&[], |t| &t.inserts)
    }
}

/// The fill of a filled Audio FX slot. Bypass or silence wins over a missing plug-in: a slot
/// that makes no sound is grey whether or not its plug-in is installed. A disabled slot is the
/// darkest of them, and says so with a slash across it (see `insert_slot`).
fn insert_fill(off: bool, missing: bool, disabled: bool) -> Color32 {
    if disabled {
        PLUGIN_DISABLED
    } else if off {
        PLUGIN_OFF
    } else if missing {
        PLUGIN_NOT_FOUND
    } else {
        plugin_blue()
    }
}

/// What the hover text of a slot whose plug-in is not installed says: that, and what the
/// project knows of the plug-in (its manufacturer and format).
fn missing_note(plugin: u32) -> String {
    let mut note = tr("Plug-in not found").to_string();
    if let Some(info) = crate::hosted_plugins::info(plugin) {
        let known: Vec<&str> = [info.vendor.as_str(), info.format.name()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        note.push('\n');
        note.push_str(&known.join(" \u{b7} "));
    }
    note
}

/// What the hover text of a slot whose plug-in's process ended says: that, which plug-in it is,
/// and that its place (and its state) is kept.
fn crashed_note(plugin: u32) -> String {
    let mut note = tr("Plug-in stopped working").to_string();
    if let Some(info) = crate::hosted_plugins::info(plugin) {
        let known: Vec<&str> = [info.name.as_str(), info.vendor.as_str(), info.format.name()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        note.push('\n');
        note.push_str(&known.join(" \u{b7} "));
    }
    note
}

/// Auto Gain: set the track's region gain so its loudest measured block RMS sits at 0 VU,
/// which is −18 dBFS (Logic's meters read 0 VU at −18 dBFS, +4 dBu). It rides the *region*
/// gain rather than the fader: that is a real gain stage for MIDI regions too, it leaves the
/// fader free for mixing, and the arrangement's waveforms show the change (a thicker or
/// thinner clip). Measured while playing; the app's meters carry the RMS.
/// One Auto Gain press listening to its track: the mean power of the meter's RMS while the
/// track sounds, and how long it has heard it.
#[derive(Clone, Debug)]
pub struct AutoListen {
    pub track: usize,
    sum: f64,
    n: u32,
    heard: f32,
    last: Option<std::time::Instant>,
}

/// How much sound Auto Gain hears before it sets the gain: long enough for the RMS of a
/// phrase, not just its loudest hit.
pub(crate) const AUTO_LISTEN_SECS: f32 = 3.0;

/// The Auto button: start listening to track `i` (a second press restarts it, so pressing
/// again never stacks a change on the old measurement).
pub(crate) fn auto_gain(p: &mut Project, v: &mut MixerView, i: usize) {
    let Some(track) = p.tracks.get(i) else {
        return;
    };
    if track.regions.is_empty() {
        v.notice = Some(trf(
            "{}: nothing to measure — give the track a region, or play and record into it.",
            &[&track.name],
        ));
        return;
    }
    v.auto_listen.retain(|l| l.track != i);
    v.auto_listen.push(AutoListen { track: i, sum: 0.0, n: 0, heard: 0.0, last: None });
    v.notice = Some(trf(
        "{}: Auto Gain is listening — play the track for a few seconds.",
        &[&track.name],
    ));
}

/// Whether track `i` has an Auto Gain press still listening (the strip's A lights).
pub(crate) fn auto_listening(v: &MixerView, i: usize) -> bool {
    v.auto_listen.iter().any(|l| l.track == i)
}

/// Each frame's meter RMS (linear, per track) to the listening presses; a press that has
/// heard enough sets the gain. Silence and stopped playback do not count toward the time.
pub(crate) fn auto_gain_feed(p: &mut Project, v: &mut MixerView, rms: &[(f32, f32)]) {
    if v.auto_listen.is_empty() {
        return;
    }
    let now = std::time::Instant::now();
    let playing = p.playing;
    let mut done = Vec::new();
    v.auto_listen.retain_mut(|l| {
        if l.track >= p.tracks.len() {
            return false;
        }
        let (a, b) = rms.get(l.track).copied().unwrap_or((0.0, 0.0));
        let lvl = a.max(b);
        let sounding = playing && lin_to_db(lvl) > -60.0;
        if sounding {
            if let Some(t) = l.last {
                l.heard += now.duration_since(t).as_secs_f32().min(0.1);
            }
            l.last = Some(now);
            l.sum += (lvl as f64) * (lvl as f64);
            l.n += 1;
        } else {
            l.last = None;
        }
        if l.heard >= AUTO_LISTEN_SECS && l.n > 0 {
            done.push((l.track, (10.0 * (l.sum / l.n as f64).log10()) as f32));
            return false;
        }
        true
    });
    for (i, db) in done {
        apply_auto_gain(p, v, i, db);
    }
}

/// Set track `i`'s region gain so a measured RMS of `measured` dBFS sits at 0 VU.
pub(crate) fn apply_auto_gain(p: &mut Project, v: &mut MixerView, i: usize, measured: f32) {
    /// 0 VU, Logic's reference level.
    const TARGET_DB: f32 = -18.0;
    /// The most one press moves a track: enough for a quiet stem, not enough to wreck it.
    const MOST_DB: f32 = 24.0;
    let Some(track) = p.tracks.get_mut(i) else {
        return;
    };
    if !measured.is_finite() || measured < -70.0 {
        v.notice = Some(trf(
            "{}: no level measured yet — play the track for a few seconds, then press Auto Gain.",
            &[&track.name],
        ));
        return;
    }
    let delta = (TARGET_DB - measured).clamp(-MOST_DB, MOST_DB);
    if delta.abs() < 0.25 {
        v.notice = Some(trf(
            "{}: already at 0 VU ({} dBFS).",
            &[&track.name, &format!("{measured:.1}")],
        ));
        return;
    }
    for region in &mut track.regions {
        region.params.gain_db = (region.params.gain_db + delta).clamp(
            crate::model::MIN_REGION_GAIN,
            crate::model::MAX_REGION_GAIN,
        );
    }
    let name = track.name.clone();
    v.notice = Some(trf(
        "{}: region gain {} dB, so it sits at 0 VU (−18 dBFS).",
        &[&name, &format!("{delta:+.1}")],
    ));
    v.auto_gain_applied = true;
}

/// What the hover text of a slot whose plug-in refused to start says: that, which plug-in it is,
/// and the reason the host gave. A plug-in that cannot start used to be invisible: the slot kept
/// its name and passed the sound through, and nothing said it had been tried and refused.
fn refused_note(plugin: u32) -> String {
    let mut note = tr("Plug-in could not start").to_string();
    if let Some(info) = crate::hosted_plugins::info(plugin) {
        let known: Vec<&str> = [info.name.as_str(), info.vendor.as_str(), info.format.name()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        note.push('\n');
        note.push_str(&known.join(" \u{b7} "));
    }
    if let Some(reason) = crate::hosted_plugins::error(plugin) {
        note.push('\n');
        note.push_str(&reason);
    }
    if crate::hosted_plugins::loading(plugin) {
        note.push('\n');
        note.push_str(tr("Still running in the background; it may be using a CPU core."));
    }
    note
}

/// What the hover text of a **disabled** slot says (Q17): that it is off, that its memory is
/// free, and — when it is a plug-in — which one it is.
fn disabled_note(plugin: u32) -> String {
    let mut note = tr("Disabled: the plug-in is not loaded, so it takes no memory; its settings are kept.")
        .to_string();
    if plugin != 0 {
        if let Some(info) = crate::hosted_plugins::info(plugin) {
            let known: Vec<&str> = [info.name.as_str(), info.vendor.as_str()]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect();
            note.push('\n');
            note.push_str(&known.join(" \u{b7} "));
        }
    }
    note
}

/// One Audio FX slot of strip `i`, as in Logic: the effect in it (blue, grey when bypassed or
/// silenced), or the empty slot after the last (half height). Pointing at a filled slot shows
/// the Bypass button on its left and the menu arrows on its right. Clicking a filled slot opens
/// the plug-in's window; its menu is the arrows, Option-click (outside the Bypass button) or
/// right-click (Q32). The Bypass button (or Option-click on it) bypasses; swipe up or down from
/// it to set the slots passed over the same way. Drag the plug-in to another place or strip (a
/// line shows where it goes); Option-drag copies.
#[allow(clippy::too_many_arguments)]
fn insert_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    k: usize,
    uid: egui::Id,
    inactive: bool,
) {
    let have = strip_inserts(p, i).get(k).copied();
    let count = strip_inserts(p, i).len();
    if k > count || (have.is_none() && count >= prowave_engine::MAX_INSERTS) {
        return;
    }
    let state = crate::freeze::strip_state(p, i);
    let frozen = !state.controls_live();
    let disabled = have.is_some_and(|fx| fx.disabled);
    let off = have.is_some_and(|fx| inactive || fx.bypass || fx.disabled || frozen);
    let missing =
        have.is_some_and(|fx| fx.hosted != 0 && crate::hosted_plugins::missing(fx.hosted));
    let refused =
        have.is_some_and(|fx| fx.hosted != 0 && crate::hosted_plugins::refused(fx.hosted));
    let crashed =
        have.is_some_and(|fx| fx.hosted != 0 && crate::hosted_plugins::crashed(fx.hosted));
    let ink = if off {
        palette::palette().label
    } else {
        slot_ink()
    };
    // Logic draws the empty slot after the last plug-in at half height.
    let shown = if have.is_none() {
        Rect::from_min_size(r.min, vec2(r.width(), (r.height() / 2.0).max(7.0)))
    } else {
        r
    };
    // A frozen strip's effects are in the rendered file: they are dimmed and answer nothing.
    let resp = if frozen {
        ui.interact(shown, uid, Sense::hover())
    } else {
        ui.interact(shown, uid, Sense::click_and_drag())
    };
    let (alt, pointer, down, frame) = ui.input(|inp| {
        (
            inp.modifiers.alt,
            inp.pointer.hover_pos(),
            inp.pointer.primary_down(),
            inp.time,
        )
    });
    let power = Rect::from_min_size(r.min, vec2(14.0, r.height()));
    let arrows = Rect::from_min_max(pos2(r.right() - 13.0, r.top()), r.max);
    let hover = resp.hovered() && v.fx_drag.is_none();
    match have {
        Some(fx) => {
            slot_shaded(
                g,
                r,
                fx.name(),
                insert_fill(off, missing || refused || crashed, disabled),
                ink,
                !off,
            );
            if disabled {
                // Q17: a disabled slot is not merely bypassed — the plug-in is not in memory.
                // A slash across it and the power glyph below say so at a glance.
                g.line_segment(
                    [
                        pos2(r.left() + 2.0, r.bottom() - 2.0),
                        pos2(r.right() - 2.0, r.top() + 2.0),
                    ],
                    Stroke::new(1.0, palette::palette().label.gamma_multiply(0.8)),
                );
            }
            if hover || fx.bypass || disabled {
                // The Bypass (power) button.
                let c = power.center();
                let col = if fx.bypass || disabled {
                    palette::palette().label
                } else {
                    Color32::WHITE
                };
                g.rect_filled(power, 3.0, Color32::from_black_alpha(60));
                g.circle_stroke(c + vec2(0.0, 0.5), 3.6, Stroke::new(1.2, col));
                g.line_segment(
                    [c + vec2(0.0, -4.6), c + vec2(0.0, -0.4)],
                    Stroke::new(1.2, col),
                );
            }
            if hover {
                // The menu arrows.
                let c = arrows.center();
                g.rect_filled(arrows, 3.0, Color32::from_black_alpha(60));
                for dir in [-1.0f32, 1.0] {
                    g.add(egui::Shape::convex_polygon(
                        vec![
                            c + vec2(-2.8, dir * 1.2),
                            c + vec2(2.8, dir * 1.2),
                            c + vec2(0.0, dir * 4.0),
                        ],
                        Color32::WHITE,
                        Stroke::NONE,
                    ));
                }
            }
        }
        None => slot(g, shown, "", slot_empty(), palette::palette().text),
    }
    if let (true, Some(fx)) = (disabled, have) {
        resp.clone().on_hover_text(disabled_note(fx.hosted));
    } else if let (true, Some(fx)) = (missing, have) {
        resp.clone().on_hover_text(missing_note(fx.hosted));
    } else if let (true, Some(fx)) = (crashed, have) {
        resp.clone().on_hover_text(crashed_note(fx.hosted));
    } else if let (true, Some(fx)) = (refused, have) {
        resp.clone().on_hover_text(refused_note(fx.hosted));
    }
    let pos = resp.interact_pointer_pos().or(pointer);
    let in_power = |pt: Option<egui::Pos2>| pt.is_some_and(|q| power.contains(q));
    let in_arrows = |pt: Option<egui::Pos2>| pt.is_some_and(|q| arrows.contains(q));
    let mut act = None;
    let mut open_menu = false;

    // Drag: from the Bypass button it sweeps the bypass state; from the name it moves.
    if resp.drag_started() && have.is_some() {
        let origin = ui.input(|inp| inp.pointer.press_origin());
        if in_power(origin) {
            let state = !have.is_some_and(|fx| fx.bypass);
            v.fx_sweep = Some((i, state));
        } else {
            v.fx_drag = Some(FxDrag {
                from: (i, k),
                copy: alt,
            });
            v.fx_drop = None;
        }
    }
    if let (Some((si, state)), true, Some(fx)) = (v.fx_sweep, down, have) {
        if si == i && pointer.is_some_and(|q| r.contains(q)) && fx.bypass != state {
            act = Some(InsertAct::Bypass);
        }
    }
    // Where a dragged plug-in would land: before this slot (upper half) or after it.
    if let (Some(drag), Some(q), true) = (v.fx_drag, pointer, down) {
        if r.contains(q) {
            let before = have.is_none() || q.y < r.center().y;
            let at = if before { k } else { k + 1 };
            v.fx_drop = Some((i, at, frame));
            let y = if before {
                r.top() - 1.0
            } else {
                r.bottom() + 1.0
            };
            let col = if drag.copy || alt {
                Color32::from_rgb(0x5c, 0xd6, 0x6e)
            } else {
                Color32::from_rgb(0x4c, 0x9c, 0xff)
            };
            g.line_segment(
                [pos2(r.left() - 2.0, y), pos2(r.right() + 2.0, y)],
                Stroke::new(2.0, col),
            );
        }
    }
    if resp.dragged() && v.fx_drag.is_some_and(|d| d.from == (i, k)) {
        if let (Some(q), Some(fx)) = (pointer, have) {
            // The plug-in follows the pointer while it is dragged.
            let ghost = Rect::from_center_size(q + vec2(0.0, -10.0), r.size());
            let layer = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("fx_drag_ghost"),
            ));
            layer.rect_filled(ghost, 3.0, plugin_blue().gamma_multiply(0.85));
            let font = FontId::proportional(10.5);
            let label = if alt {
                format!("+ {}", fx.name())
            } else {
                fx.name().to_string()
            };
            layer.text(
                ghost.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                Color32::WHITE,
            );
        }
    }
    if resp.drag_stopped() {
        if let Some(drag) = v.fx_drag.take().filter(|d| d.from == (i, k)) {
            // The drop place is from this frame or the one before (slots after this one in
            // the frame have not been drawn yet).
            if let Some((t, at, when)) = v.fx_drop.take() {
                if frame - when < 0.25 {
                    move_insert(p, v, drag.from, (t, at), drag.copy || alt);
                }
            }
        }
        v.fx_sweep = None;
        return;
    }
    if !down {
        v.fx_sweep = None;
    }

    if resp.clicked() {
        match have {
            // The Bypass button keeps its click (and its Option-click); everywhere else a
            // filled slot's click opens the plug-in, and its menu is Option-click or the
            // arrows (right-click is below, Q32).
            Some(_) if in_power(pos) => act = Some(InsertAct::Bypass),
            Some(_) if alt || in_arrows(pos) => open_menu = true,
            Some(_) => act = Some(InsertAct::Open),
            None => open_menu = true,
        }
    }
    if resp.secondary_clicked() {
        open_menu = true;
    }
    // The insert menu holds the picker's search field: a plain `Popup::menu` closes on the
    // click that focuses the field, which is "the whole window disappears when I try to use the
    // search bar". `search_menu` keeps it open on clicks inside (and still closes on a click
    // outside or on Escape).
    let shot_open = v.shot_menu == Some((i, k));
    let menu = crate::plugin_picker::search_menu(&resp).open_memory(if open_menu {
        Some(egui::SetOpenCommand::Toggle)
    } else if shot_open {
        // A picture of the open menu, for `--layout-shots` (see `shot_mixer_scene`).
        Some(egui::SetOpenCommand::Bool(true))
    } else {
        None
    });
    menu.show(|ui| {
        ui.set_min_width(170.0);
        if let Some(fx) = have {
            // Logic's slot menu: No Plug-in, then the plug-ins to replace it with.
            if ui.button(tr("No Plug-in")).clicked() {
                act = Some(InsertAct::Remove);
                ui.close();
            }
            ui.separator();
            if ui.button(tr("Open")).clicked() {
                act = Some(InsertAct::Open);
                ui.close();
            }
            if fx.hosted != 0 && ui.button(tr("Controls")).clicked() {
                act = Some(InsertAct::Controls);
                ui.close();
            }
            if ui.selectable_label(fx.bypass, tr("Bypass")).clicked() {
                act = Some(InsertAct::Bypass);
                ui.close();
            }
            // Q17: disable, so the plug-in leaves memory — a different thing from bypass.
            let label = if fx.disabled {
                tr("Enable Plug-in")
            } else {
                tr("Disable Plug-in")
            };
            if ui.button(label).clicked() {
                act = Some(InsertAct::Disable);
                ui.close();
            }
            ui.add_enabled_ui(k > 0, |ui| {
                if ui.button(tr("Move Up")).clicked() {
                    act = Some(InsertAct::Move(-1));
                    ui.close();
                }
            });
            ui.add_enabled_ui(k + 1 < count, |ui| {
                if ui.button(tr("Move Down")).clicked() {
                    act = Some(InsertAct::Move(1));
                    ui.close();
                }
            });
            ui.separator();
            ui.menu_button(tr("Replace With"), |ui| {
                if let Some(pick) = crate::plugin_picker::show(ui, &mut v.picker_search) {
                    act = Some(InsertAct::Replace(pick_insert(pick)));
                    v.picker_search.clear();
                    ui.close();
                }
            });
            if ui.button(tr("Remove")).clicked() {
                act = Some(InsertAct::Remove);
                ui.close();
            }
        } else if let Some(pick) = crate::plugin_picker::show(ui, &mut v.picker_search) {
            act = Some(InsertAct::Add(pick_insert(pick)));
            v.picker_search.clear();
            ui.close();
        }
    });
    if let Some(act) = act {
        apply_insert(p, v, i, k, act);
    }
}

/// The effects of strip `i` (a track, or the Stereo Out) and its automation (the Stereo Out has
/// none).
fn strip_parts(p: &mut Project, i: usize) -> Option<(&mut Vec<Insert>, Option<&mut Automation>)> {
    if i == MASTER_STRIP {
        Some((&mut p.master_inserts, None))
    } else {
        p.tracks
            .get_mut(i)
            .map(|t| (&mut t.inserts, Some(&mut t.auto)))
    }
}

/// A copy of an effect: a hosted plug-in gets an instance of its own with the same settings.
fn duplicate_insert(fx: &Insert) -> Insert {
    let mut copy = *fx;
    if fx.hosted != 0 {
        if let Some(info) = crate::hosted_plugins::info(fx.hosted) {
            copy.hosted =
                crate::hosted_plugins::add(&info, crate::hosted_plugins::state(fx.hosted));
        }
    }
    copy
}

/// Logic: drag a plug-in to another place in its strip or to another strip (Option: a copy).
/// `to` is (strip, the slot it goes in before). Its automation lanes go with it within a strip;
/// the open plug-in window follows it. Returns where it ended up.
pub(crate) fn move_insert(
    p: &mut Project,
    v: &mut MixerView,
    from: (usize, usize),
    to: (usize, usize),
    copy: bool,
) -> Option<(usize, usize)> {
    let fx = *strip_parts(p, from.0)?.0.get(from.1)?;
    let room = strip_parts(p, to.0)?.0.len() < prowave_engine::MAX_INSERTS;
    if from.0 == to.0 && !copy {
        let (inserts, auto) = strip_parts(p, from.0)?;
        // Dropping it just above or below itself leaves it where it is.
        let dest = if to.1 > from.1 { to.1 - 1 } else { to.1 }.min(inserts.len() - 1);
        if dest == from.1 {
            return Some(from);
        }
        let moved = inserts.remove(from.1);
        inserts.insert(dest, moved);
        if let Some(a) = auto {
            a.insert_moved(from.1, dest);
        }
        v.fx_window = match v.fx_window {
            Some((t, k)) if t == from.0 && k == from.1 => Some((t, dest)),
            Some((t, _)) if t == from.0 => None,
            other => other,
        };
        return Some((from.0, dest));
    }
    if !room {
        return None;
    }
    let new = if copy { duplicate_insert(&fx) } else { fx };
    let (inserts, auto) = strip_parts(p, to.0)?;
    let dest = to.1.min(inserts.len());
    inserts.insert(dest, new);
    if let Some(a) = auto {
        a.insert_added(dest);
    }
    let mut from_slot = from.1;
    if from.0 == to.0 && dest <= from.1 {
        from_slot += 1;
    }
    if !copy {
        let (inserts, auto) = strip_parts(p, from.0)?;
        inserts.remove(from_slot);
        if let Some(a) = auto {
            a.insert_removed(from_slot);
        }
    }
    let was_open = v.fx_window == Some(from);
    if v.fx_window.is_some_and(|(t, _)| t == from.0 || t == to.0) {
        v.fx_window = None;
    }
    if was_open && !copy {
        v.fx_window = Some((to.0, dest));
    }
    Some((to.0, dest))
}

/// A new effect for a picker choice: one of Pro Wave's own, or a hosted plug-in, which joins
/// the session's rack (`crate::hosted_plugins`).
fn pick_insert(pick: crate::plugin_picker::Pick) -> Insert {
    match pick {
        crate::plugin_picker::Pick::Effect(kind) => Insert::new(kind),
        crate::plugin_picker::Pick::Face(kind, face) => Insert { face, ..Insert::new(kind) },
        crate::plugin_picker::Pick::Plugin(id) => Insert::new_plugin(id),
        crate::plugin_picker::Pick::Hosted(info) => {
            Insert::new_hosted(crate::hosted_plugins::add(&info, None))
        }
    }
}

/// Logic's channel strip: clicking the EQ slot opens the Channel EQ, inserting the stock one when
/// the strip has none. The Compressor slot opens any single-band compressor the strip has: the
/// digital Compressor and the analog circuits are the one "Compressor" plug-in with a model menu,
/// so a strip with, say, a FET 76 does not grow a second compressor. Returns nothing; the window
/// is opened through `MixerView::fx_window`.
fn open_or_insert(p: &mut Project, v: &mut MixerView, i: usize, kind: FxKind) {
    let same = |k: FxKind| {
        k == kind
            || (kind == FxKind::ChannelEq && k == FxKind::MultiEq)
            || (kind == FxKind::Compressor && crate::model::is_compressor(k))
    };
    let existing = p
        .tracks
        .get(i)
        .and_then(|t| t.inserts.iter().position(|fx| same(fx.kind)));
    match existing {
        Some(k) => v.fx_window = Some((i, k)),
        None => {
            let k = p.tracks.get(i).map_or(0, |t| t.inserts.len());
            apply_insert(p, v, i, k, InsertAct::Add(Insert::new(kind)));
        }
    }
}

/// Carries out what the user chose in the menu of Audio FX slot `k` of track `i`. Choices that
/// do not fit (a slot that is not there) do nothing.
fn apply_insert(p: &mut Project, v: &mut MixerView, i: usize, k: usize, act: InsertAct) {
    // The Stereo Out strip has effects but no automation lanes.
    let (inserts, mut auto) = if i == MASTER_STRIP {
        (&mut p.master_inserts, None)
    } else {
        let Some(t) = p.tracks.get_mut(i) else {
            return;
        };
        (&mut t.inserts, Some(&mut t.auto))
    };
    let filled = k < inserts.len();
    match act {
        InsertAct::Add(insert) => {
            if inserts.len() < prowave_engine::MAX_INSERTS {
                inserts.push(insert);
                v.fx_window = Some((i, inserts.len() - 1));
            }
        }
        InsertAct::Replace(insert) if filled => {
            inserts[k] = insert;
            if let Some(a) = auto.as_mut() {
                a.insert_replaced(k);
            }
            // Changing a plug-in opens the new one's window, exactly as adding one does: he reported
            // that replacing left him looking at a strip with no window (Q32).
            v.fx_window = Some((i, k));
            v.plugin_controls = false;
        }
        InsertAct::Remove if filled => {
            inserts.remove(k);
            if let Some(a) = auto.as_mut() {
                a.insert_removed(k);
            }
            v.fx_window = match v.fx_window {
                Some((t, s)) if t == i && s == k => None,
                Some((t, s)) if t == i && s > k => Some((t, s - 1)),
                other => other,
            };
        }
        InsertAct::Bypass if filled => inserts[k].bypass = !inserts[k].bypass,
        InsertAct::Disable if filled => {
            let disabled = !inserts[k].disabled;
            inserts[k].disabled = disabled;
            if inserts[k].hosted != 0 {
                // A hosted plug-in is unloaded so its memory goes back; enabling it lets the
                // next chain build load it again with the state `disable` kept (Q17).
                if disabled {
                    crate::hosted_plugins::disable(inserts[k].hosted);
                } else {
                    crate::hosted_plugins::enable(inserts[k].hosted);
                }
            }
            if disabled && v.fx_window == Some((i, k)) {
                v.fx_window = None;
                v.plugin_controls = false;
            }
        }
        InsertAct::Open | InsertAct::Controls if filled && inserts[k].disabled => {
            // Its window would need the plug-in loaded, which is the one thing a disabled slot
            // does not do (Q17); say so instead of silently loading it back.
            v.notice = Some(
                tr("That plug-in is disabled; enable it to open its window.").to_string(),
            );
        }
        InsertAct::Open | InsertAct::Controls if filled => {
            v.fx_window = Some((i, k));
            v.plugin_controls = matches!(act, InsertAct::Controls);
        }
        InsertAct::Move(d) if filled => {
            let to = k as isize + d;
            if to < 0 || to as usize >= inserts.len() {
                return;
            }
            let to = to as usize;
            inserts.swap(k, to);
            if let Some(a) = auto.as_mut() {
                a.insert_swapped(k, to);
            }
            if v.fx_window == Some((i, k)) {
                v.fx_window = Some((i, to));
            } else if v.fx_window == Some((i, to)) {
                v.fx_window = Some((i, k));
            }
        }
        _ => {}
    }
}

/// The colour of an automation mode's label in the strip.
fn mode_colour(mode: AutoMode, held: bool) -> Color32 {
    match mode {
        AutoMode::Off => palette::palette().label,
        AutoMode::Read => read_green(),
        // Logic: Touch mustard, Latch orange, Write purple (brighter while a control is held).
        AutoMode::Touch | AutoMode::Latch if held => {
            crate::tracks_area::auto_mode_color(mode).gamma_multiply(1.3)
        }
        AutoMode::Touch | AutoMode::Latch | AutoMode::Write => {
            crate::tracks_area::auto_mode_color(mode)
        }
    }
}

/// The strip's Automation slot: the mode, in its colour. Click to pick the mode or open the
/// Automation editor.
pub(crate) fn automation_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    uid: egui::Id,
) {
    let (mode, held) = (p.tracks[i].auto.mode, p.tracks[i].auto.held.is_some());
    let label = crate::automation::mode_label(&p.tracks[i].auto);
    slot(g, r, &label, slot_empty(), mode_colour(mode, held));
    let has_lane = !p.tracks[i].auto.volume.is_empty() || !p.tracks[i].auto.pan.is_empty();
    if has_lane {
        // A small dot: this strip has automation.
        g.circle_filled(
            pos2(r.left() + 7.0, r.center().y),
            2.0,
            mode_colour(mode, held),
        );
    }
    let resp = ui.interact(r, uid, Sense::click());
    hover_wash(ui, r, &resp);
    let mut picked = None;
    let mut open_editor = false;
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        for m in AutoMode::ALL {
            if ui.selectable_label(m == mode, tr(m.label())).clicked() {
                picked = Some(m);
                ui.close();
            }
        }
        ui.separator();
        let can_trim = matches!(mode, AutoMode::Touch | AutoMode::Latch);
        let trim = p.tracks[i].auto.trim;
        if ui
            .add_enabled(can_trim, egui::Button::selectable(trim, tr("Trim")))
            .clicked()
        {
            p.tracks[i].auto.trim = !trim;
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Show Automation")).clicked() {
            open_editor = true;
            ui.close();
        }
    });
    if let Some(m) = picked {
        let beat = p.position_beats;
        crate::automation::set_mode(&mut p.tracks[i], m, beat);
    }
    if open_editor {
        v.auto_editor.track = Some(i);
    }
}

/// How the strip's name is shown at the bottom.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NameStyle {
    /// Coloured label (Mixer).
    Coloured,
    /// Plain text (Inspector).
    Plain,
}

/// Draws one channel strip in `strip` and applies its edits to the project.
/// `ns` keeps widget ids unique when the same strip is shown in two places.
#[allow(clippy::too_many_arguments)]
pub fn channel_strip(
    ui: &mut Ui,
    g: &Painter,
    strip: Rect,
    key: StripKey,
    p: &mut Project,
    v: &mut MixerView,
    meters: &Meters,
    r: &Rows,
    ns: &'static str,
    name_style: NameStyle,
) {
    let inactive = matches!(key, StripKey::Track(i)
        if p.is_muted(i) || crate::tracks_area::silenced_by_solo(p, i));
    let (plug, plug_text) = if inactive {
        (PLUGIN_OFF, palette::palette().label)
    } else {
        (plugin_blue(), palette::palette().text)
    };
    // Whole-strip click selects (registered first so the controls on top win). In the Mixer a
    // Cmd/Ctrl-click adds or drops the strip from the multi-selection and Shift-click takes a
    // range (Q23); the Inspector only ever follows the single strip.
    if let StripKey::Track(i) = key {
        let strip_resp = ui.interact(strip, id(ns, (key, "strip")), Sense::click_and_drag());
        if strip_resp.clicked() {
            let modifiers = ui.input(|i| i.modifiers);
            v.click_strip(p, i, modifiers, ns == "mixer");
        }
        // Q35: a press-and-move on the strip (outside its controls) drags its track.
        if strip_resp.drag_started() && ns == "mixer" {
            v.strip_drag = Some(key);
        }
    }
    let selected = matches!(key, StripKey::Track(i) if i == p.selected_track);
    let multi_selected = matches!(key, StripKey::Track(i)
        if i != p.selected_track && v.selected_strips.contains(&i));
    let inner_w = strip.width() - 8.0;
    let sx = strip.left() + 4.0;
    let row = |y: f32, h: f32| Rect::from_min_size(pos2(sx, y), vec2(inner_w, h));

    let (name, color, inserts, kind, instrument) = match key {
        StripKey::Track(i) => {
            let t = &p.tracks[i];
            (
                t.name.clone(),
                t.color,
                t.inserts
                    .iter()
                    .map(|x| (x.name(), x.bypass))
                    .collect::<Vec<_>>(),
                Some(t.kind),
                t.instrument,
            )
        }
        StripKey::StereoOut => (
            tr("Stereo Out").to_string(),
            out_purple(),
            p.master_inserts
                .iter()
                .map(|x| (x.name(), x.bypass))
                .collect(),
            None,
            None,
        ),
        StripKey::Master => (tr("Master").to_string(), master_pink(), vec![], None, None),
    };
    // The strip's body: the track colour at 13 % over `app` in the coloured mixer (handoff §2),
    // else the palette's raised surface. Radius 8, as the design's strips.
    let coloured = palette::colour_strips() && name_style == NameStyle::Coloured;
    STRIP_TINT.with(|c| c.set(if coloured { Some(color) } else { None }));
    let bg = if coloured {
        palette::strip_body(color)
    } else {
        strip_bg()
    };
    g.rect_filled(strip, 8.0, bg);
    if !coloured {
        g.rect_stroke(
            strip,
            8.0,
            Stroke::new(1.0, palette::palette().hair),
            StrokeKind::Inside,
        );
    }
    let beat = p.position_beats;
    let eq_params = match key {
        StripKey::Track(i) => p.tracks[i]
            .inserts
            .iter()
            .find(|x| {
                matches!(
                    x.kind,
                    prowave_engine::FxKind::ChannelEq | prowave_engine::FxKind::MultiEq
                ) && !x.bypass
            })
            .map(|x| (x.kind, x.params)),
        _ => None,
    };
    let raw_reduction = match key {
        StripKey::Track(i) => {
            // Round 3: the strip's GR is the whole chain's — the stock compressors the engine
            // reports plus any third-party one read from its meter parameter (a third-party
            // compressor does not report to the engine). In series, reductions in dB add.
            let stock = meters.reduction.get(i).copied().unwrap_or(0.0).max(0.0);
            stock + hosted_reduction(p, i).unwrap_or(0.0).max(0.0)
        }
        _ => 0.0,
    };
    // The GR meters move too fast to read at the engine's rate (Traven: "the GR meters move too
    // fast"), so both of the strip's GR indicators (the meter well's column and the bar under
    // Setting) show the shared ballistics: 8 ms attack, 350 ms release, 200 ms peak hold. Kept
    // per strip in egui's memory, so the columns of two strips never share a value.
    let reduction = {
        let meter_id = id(ns, (key, "gr_ballistics"));
        let mut ballistics = ui
            .ctx()
            .data(|d| d.get_temp::<crate::fx_look::GrBallistics>(meter_id))
            .unwrap_or_default();
        let dt = ui.input(|i| i.stable_dt);
        let level = ballistics.update(raw_reduction, dt).level;
        ui.ctx().data_mut(|d| d.insert_temp(meter_id, ballistics));
        level
    };

    // A VCA strip is a fader with Mute and Solo: none of the channel strip's slots.
    let vca_strip = kind == Some(TrackKind::Vca);
    if vca_strip {
        g.text(
            pos2(strip.center().x, r.setting + 8.0),
            Align2::CENTER_CENTER,
            tr("VCA"),
            FontId::proportional(12.0),
            palette::palette().label,
        );
    }
    if !vca_strip {
        // The Setting slot, with Auto Gain's button at its right (18 px): Auto measures the
        // track while it plays and sets its region gain so the material sits at 0 VU, which is
        // −18 dBFS (the strip has no separate input-trim stage to move).
        let setting_full = row(r.setting, 16.0);
        let auto_r = Rect::from_min_size(
            pos2(setting_full.right() - 18.0, setting_full.top()),
            vec2(18.0, 16.0),
        );
        let setting_r = Rect::from_min_max(
            setting_full.min,
            pos2(auto_r.left() - 2.0, setting_full.bottom()),
        );
        slot(
            g,
            setting_r,
            tr("Setting"),
            slot_gray(),
            palette::palette().text,
        );
        if let StripKey::Track(i) = key {
            setting_menu(ui, setting_r, p, v, i, id(ns, (key, "setting")));
        }
        if let StripKey::Track(i) = key {
            let hover = ui.interact(auto_r, id(ns, (key, "auto_gain")), Sense::click());
            slot(
                g,
                auto_r,
                "A",
                if auto_listening(v, i) {
                    palette::palette().accent
                } else if hover.hovered() {
                    palette::mix_over(slot_gray(), 0.12, palette::palette().text)
                } else {
                    slot_gray()
                },
                palette::palette().text,
            );
            hover.clone().on_hover_text(tr(
                "Auto Gain: listens to a few seconds of this track while it plays, then sets its gain so its RMS sits at 0 VU (−18 dBFS).",
            ));
            if hover.clicked() {
                auto_gain(p, v, i);
            }
        }
        let eq_r = row(r.eq, 24.0);
        eq_thumb(g, eq_r, eq_params);
        if let StripKey::Track(i) = key {
            // The slot was painted but never interactive, so clicking it did nothing.
            let resp = ui.interact(eq_r, id(ns, (key, "eq")), Sense::click());
            hover_wash(ui, eq_r, &resp);
            if resp.clicked() {
                open_or_insert(p, v, i, FxKind::ChannelEq);
            }
            // The Compressor slot Logic puts under the EQ: same behaviour. The slot the user
            // actually clicks is any insert of the merged compressor family (the digital
            // compressor or the FET/opto/VCA variants behind its model menu), as in Logic,
            // where every compressor model is the one "Compressor" plug-in.
            let comp_r = row(r.comp, 16.0);
            let comp_name = p
                .tracks
                .get(i)
                .and_then(|t| {
                    t.inserts
                        .iter()
                        .find(|fx| crate::model::is_compressor(fx.kind))
                })
                .map(|fx| fx.name().to_string());
            match &comp_name {
                Some(name) => slot(g, comp_r, name, slot_gray(), palette::palette().text),
                None => {
                    // An empty slot is blank in Logic, which is why nobody found the
                    // compressor (Traven, 2026-11-23). Name it in the caption ink the mixer's
                    // other empty slot labels use ("Audio FX", "Sends").
                    slot(g, comp_r, "", slot_empty(), palette::palette().text);
                    caption(g, comp_r, tr("Compressor"));
                }
            }
            let comp_resp = ui.interact(comp_r, id(ns, (key, "comp")), Sense::click());
            hover_wash(ui, comp_r, &comp_resp);
            if comp_resp.clicked() {
                open_or_insert(p, v, i, FxKind::Compressor);
            }
        }
        let input_r = row(r.input, 16.0);
        match (kind, instrument) {
            // Our DAW: a software instrument's slot picks an instrument plug-in (click) and
            // shows its window.
            (Some(TrackKind::Instrument), _) => {
                if let StripKey::Track(i) = key {
                    let state = crate::freeze::strip_state(p, i);
                    if !state.controls_live() {
                        // The instrument is in the frozen file: it is dimmed and its editor
                        // does not open (there is nothing on the strip left to change).
                        let text = instrument.unwrap_or("Instrument");
                        slot(g, input_r, text, slot_empty(), palette::palette().label);
                        ui.interact(input_r, id(ns, (key, "instrument")), Sense::hover())
                            .on_hover_text(state.note().unwrap_or("Frozen"));
                    } else {
                        let slot_id = id(ns, (key, "instrument"));
                        instrument_slot(
                            ui,
                            g,
                            input_r,
                            p,
                            &mut v.instrument_search,
                            &mut v.quick_sampler,
                            &mut v.auto_sampler,
                            &mut v.sampler_view,
                            i,
                            slot_id,
                            plug,
                            plug_text,
                            &mut v.notice,
                        );
                    }
                }
            }
            (Some(TrackKind::Drummer), Some(inst)) => slot(g, input_r, inst, plug, plug_text),
            // An Aux strip's input is the bus it listens to: Aux 1 takes Bus 1, and so on. A
            // plain click changes it (Q12), unless the bus is taken or would close a loop.
            (Some(TrackKind::Aux), _) => {
                if let StripKey::Track(i) = key {
                    aux_input_slot(
                        ui,
                        g,
                        input_r,
                        p,
                        v,
                        i,
                        id(ns, (key, "aux_input")),
                        plug,
                        plug_text,
                    );
                }
            }
            // An external MIDI strip shows where its notes go: the port and the channel.
            (Some(TrackKind::ExternalMidi), _) => {
                let text = match key {
                    StripKey::Track(i) => {
                        let t = &p.tracks[i];
                        let port = t
                            .midi_port
                            .clone()
                            .unwrap_or_else(|| tr("No Port").to_string());
                        format!("{port} · {}", t.midi_channel)
                    }
                    _ => String::new(),
                };
                let fitted = elide(g, &text, &FontId::proportional(10.5), input_r.width() - 8.0);
                slot(g, input_r, &fitted, plug, plug_text);
            }
            (Some(TrackKind::Audio), _) => {
                if let StripKey::Track(i) = key {
                    let slot_id = id(ns, (key, "input"));
                    input_slot(ui, g, input_r, p, &mut v.inputs, i, slot_id);
                }
            }
            _ => slot(g, input_r, "", slot_empty(), palette::palette().text),
        }
        // The Audio FX rack: a strip can hold 50 effects (Q12) but the Mixer shows at most
        // MAX_FX_ROWS, so the wheel over the rack scrolls the rest into view instead of pushing
        // the fader off the panel.
        let count = inserts.len();
        let content = count + usize::from(count < prowave_engine::MAX_INSERTS);
        let max_offset = content.saturating_sub(r.fx_rows);
        if max_offset > 0 {
            let rack = Rect::from_min_size(pos2(sx, r.fx), vec2(inner_w, r.fx_rows as f32 * 17.0));
            if ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pt| rack.contains(pt) && ui.ctx().layer_id_at(pt) == Some(ui.layer_id()))
            {
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 {
                    // One row per 17 points of wheel; a notch that rounds to nothing still
                    // moves one row, so a slow wheel is never dead.
                    let rows = (-dy / 17.0).round() as isize;
                    let step = if rows == 0 {
                        if dy < 0.0 {
                            1
                        } else {
                            -1
                        }
                    } else {
                        rows
                    };
                    let at = v.fx_scroll.get(&key).copied().unwrap_or(0) as isize;
                    let next = (at + step).clamp(0, max_offset as isize) as usize;
                    v.fx_scroll.insert(key, next);
                }
            }
        }
        let offset = v.fx_scroll.get(&key).copied().unwrap_or(0).min(max_offset);
        if offset > 0 {
            v.fx_scroll.insert(key, offset);
        }
        for k in 0..r.fx_rows {
            let n = offset + k;
            let rr = row(r.fx + k as f32 * 17.0, 15.0);
            match key {
                StripKey::Track(i) => {
                    insert_slot(ui, g, rr, p, v, i, n, id(ns, (key, "fx", n)), inactive)
                }
                StripKey::StereoOut => insert_slot(
                    ui,
                    g,
                    rr,
                    p,
                    v,
                    MASTER_STRIP,
                    n,
                    id(ns, (key, "fx", n)),
                    inactive,
                ),
                _ => match inserts.get(n) {
                    Some((fx, _)) => slot(g, rr, fx, plug, plug_text),
                    None if n == inserts.len() => {
                        slot(g, rr, "", slot_empty(), palette::palette().text)
                    }
                    None => {}
                },
            }
        }
        let captions = name_style == NameStyle::Plain;
        let last = offset + inserts.len();
        if captions && last < r.fx_rows && !matches!(key, StripKey::Master) {
            // The empty slot is drawn at half height; the caption must sit in that half, or its
            // baseline lands below the slot ("hanging over the edge").
            let empty = row(r.fx + last as f32 * 17.0, 15.0);
            let half = Rect::from_min_size(empty.min, vec2(empty.width(), empty.height() / 2.0));
            caption(g, half, tr("Audio FX"));
        }
        // A send click, or an Option-click on an output slot, asks for the strip it feeds (a
        // bus, or Stereo Out). The buses that have an Aux strip are read first, before the send
        // list is borrowed.
        let mut nav_bus: Option<u16> = None;
        let aux_buses: Vec<u16> = (0..p.tracks.len())
            .filter(|&j| p.tracks[j].kind == TrackKind::Aux)
            .map(|j| p.aux_bus_of(j))
            .collect();
        match key {
            // An Aux strip takes its signal from a bus: it has no sends of its own.
            StripKey::Track(i) if p.tracks[i].kind != TrackKind::Aux => {
                let area = row(r.sends, 16.0);
                send_slots(
                    ui,
                    g,
                    area,
                    r.sends,
                    r.send_rows,
                    &mut p.tracks[i].sends,
                    i,
                    v,
                    id(ns, (key, "send")),
                    inactive,
                    &aux_buses,
                    &mut nav_bus,
                );
                // The send knob's drag could not reach the other strips while `sends` was
                // borrowed; apply it now, as a multi-strip drag when more than one strip is
                // selected (Q23).
                if v.send_drag.as_ref().is_some_and(|d| d.from == i) {
                    if let Some(d) = v.send_drag.take() {
                        if d.started {
                            v.begin_multi_drag(p, DragKind::Send(d.slot), d.from);
                        }
                        if v.leading(d.from, DragKind::Send(d.slot)) {
                            v.apply_multi_drag(p, DragKind::Send(d.slot), d.travel);
                        } else if let Some(send) = p.tracks[i].sends.get_mut(d.slot) {
                            send.level = (send.level + d.travel).clamp(0.0, 1.0);
                        }
                        if d.stopped {
                            v.stop_multi_drag(p, DragKind::Send(d.slot));
                        }
                    }
                }
            }
            StripKey::StereoOut => slot(
                g,
                row(r.sends, 16.0),
                "",
                slot_empty(),
                palette::palette().text,
            ),
            _ => {}
        }
        if captions {
            match key {
                StripKey::Track(i) if p.tracks[i].kind != TrackKind::Aux => {
                    let used = p.tracks[i].sends.len();
                    if used < r.send_rows {
                        caption(g, row(r.sends + used as f32 * 17.0, 16.0), tr("Sends"));
                    }
                }
                // Logic's output strip has a Group slot too; it stays empty here (the Stereo
                // Out strip belongs to no group).
                StripKey::StereoOut => {
                    slot(
                        g,
                        row(r.group, 16.0),
                        "",
                        slot_empty(),
                        palette::palette().text,
                    );
                    caption(g, row(r.group, 16.0), tr("Group"));
                }
                _ => {}
            }
        }
        if let StripKey::Track(_) = key {
            let out = if name_style == NameStyle::Plain {
                tr("Stereo Out")
            } else {
                tr("St Out")
            };
            if let StripKey::Track(i) = key {
                output_slot(
                    ui,
                    g,
                    row(r.output, 16.0),
                    p,
                    v,
                    i,
                    out,
                    id(ns, (key, "output")),
                    &mut nav_bus,
                );
                group_slot(ui, g, row(r.group, 16.0), p, i, id(ns, (key, "vca")));
                let grouped =
                    p.tracks[i].group.is_some_and(|g| g < p.groups.len()) || p.vca_of(i).is_some();
                if name_style == NameStyle::Plain && !grouped {
                    caption(g, row(r.group, 16.0), tr("Group"));
                }
            }
        }
        if let Some(bus) = nav_bus {
            if let Some(target) = destination(p, bus) {
                v.scroll_to = Some(target);
            }
        }
        if matches!(key, StripKey::StereoOut | StripKey::Master) {
            let rr = row(r.automation, 16.0);
            slot(
                g,
                rr,
                tr("Read"),
                slot_empty(),
                Color32::from_rgb(0xa8, 0x9c, 0xf2),
            );
            g.rect_stroke(
                rr,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(0x6a, 0x5a, 0xc0)),
                StrokeKind::Inside,
            );
        } else if let StripKey::Track(i) = key {
            automation_slot(
                ui,
                g,
                row(r.automation, 16.0),
                p,
                v,
                i,
                id(ns, (key, "auto")),
            );
        }
    }
    let pan_c = pos2(strip.center().x, r.pan + 12.0);
    match key {
        _ if vca_strip => {}
        StripKey::Track(i) => {
            let t = &p.tracks[i];
            // Trim: the knob shows the offset (centre = no change).
            let trim = crate::automation::trimming(t, AutoTarget::Pan);
            let shown = if trim {
                if t.auto.held == Some(AutoTarget::Pan) {
                    t.auto.trim_offset
                } else {
                    0.0
                }
            } else {
                crate::automation::shown_value(t, AutoTarget::Pan, beat)
            };
            let editable = trim || crate::automation::editable(t, AutoTarget::Pan);
            let m = pan_knob(ui, g, pan_c, id(ns, (key, "pan")), shown, editable);
            // Q23: the same relative pan move on every selected strip, as for the fader.
            let mut pan_multi = !trim && v.leading(i, DragKind::Pan);
            if pan_multi {
                v.apply_multi_drag(p, DragKind::Pan, m.travel);
            } else if !trim
                && m.started
                && m.travel != 0.0
                && v.begin_multi_drag(p, DragKind::Pan, i)
            {
                v.apply_multi_drag(p, DragKind::Pan, m.travel);
                pan_multi = true;
            }
            if !pan_multi {
                if let (true, Some(value)) = (trim, m.value) {
                    crate::automation::trim_moved(&mut p.tracks[i], AutoTarget::Pan, value);
                    for j in p.group_mates(i, |g| g.pan) {
                        crate::automation::trim_moved(&mut p.tracks[j], AutoTarget::Pan, value);
                    }
                } else if let Some(value) = m.value {
                    let delta = value - shown;
                    crate::automation::moved(&mut p.tracks[i], AutoTarget::Pan, value);
                    for j in p.group_mates(i, |g| g.pan) {
                        let to = p.tracks[j].pan + delta;
                        crate::automation::moved(&mut p.tracks[j], AutoTarget::Pan, to);
                    }
                }
            }
            if m.stopped && !v.stop_multi_drag(p, DragKind::Pan) {
                let playing = p.playing;
                for j in std::iter::once(i).chain(p.group_mates(i, |g| g.pan)) {
                    crate::automation::released(&mut p.tracks[j], AutoTarget::Pan, beat, playing);
                }
            }
        }
        _ => {
            pan_knob(ui, g, pan_c, id(ns, (key, "pan")), 0.0, false);
        }
    }

    // Volume (dB) and peak-hold readouts.
    // Sends on Faders: the fader sets the strip's send to that bus instead of its level.
    let send_bus = match key {
        StripKey::Track(i) if !matches!(p.tracks[i].kind, TrackKind::Aux | TrackKind::Vca) => {
            v.sends_on_faders
        }
        _ => None,
    };
    let send_db = |sends: &[SendSlot], bus: u16| {
        let level = sends
            .iter()
            .find(|s| s.bus == Some(bus))
            .map_or(0.0, |s| s.level);
        lin_to_db(prowave_engine::send_gain(level)).max(-60.0)
    };
    let vol_db = match key {
        StripKey::Track(i) => match send_bus {
            Some(bus) => send_db(&p.tracks[i].sends, bus),
            // Trim: the fader shows the offset, 0 dB (unity) = no change, as Logic centres it.
            None if crate::automation::trimming(&p.tracks[i], AutoTarget::Volume) => {
                let a = &p.tracks[i].auto;
                if a.held == Some(AutoTarget::Volume) {
                    a.trim_offset
                } else {
                    0.0
                }
            }
            None => crate::automation::shown_value(&p.tracks[i], AutoTarget::Volume, beat),
        },
        StripKey::StereoOut => lin_to_db(p.master_vol).max(-60.0),
        StripKey::Master => 0.0,
    };
    let peaks = match key {
        StripKey::Track(i) => meters.tracks.get(i).copied().unwrap_or((0.0, 0.0)),
        _ => meters.master,
    };
    let hold = v.peak_hold.entry(key).or_insert(0.0);
    *hold = hold.max(peaks.0.max(peaks.1));
    // Round 3 read-outs: VOL · GR over PK · RMS, each keyed to its meter by colour (GR amber
    // like the meter's GR column, PK the meter's green or red, RMS the quiet label colour), so
    // the four numbers are told apart at a glance. Click PK to clear the hold.
    let half = (inner_w - 2.0) / 2.0;
    let vol_r = Rect::from_min_size(pos2(sx, r.db), vec2(half, 14.0));
    let gr_r = Rect::from_min_size(pos2(sx + half + 2.0, r.db), vec2(half, 14.0));
    let pk_r = Rect::from_min_size(pos2(sx, r.db + 16.0), vec2(half, 14.0));
    let rms_r = Rect::from_min_size(pos2(sx + half + 2.0, r.db + 16.0), vec2(half, 14.0));
    let well = if coloured {
        palette::strip_well()
    } else {
        palette::palette().well
    };
    readout(
        g,
        vol_r,
        &format!("{vol_db:.1}"),
        well,
        palette::palette().text,
        palette::palette().text,
    );
    let gr_text = if reduction > 0.05 {
        format!("-{reduction:.1}")
    } else {
        "0.0".to_owned()
    };
    readout(g, gr_r, &gr_text, well, GR_AMBER, GR_AMBER);
    let hold_db = lin_to_db(*hold);
    let pk_text = if *hold <= 1e-5 {
        String::new()
    } else {
        format!("{hold_db:.1}")
    };
    let pk_col = if hold_db > 0.0 {
        Color32::from_rgb(0xff, 0x5a, 0x4a)
    } else {
        read_green()
    };
    readout(g, pk_r, &pk_text, well, pk_col, read_green());
    let rms = match key {
        StripKey::Track(i) => meters.track_rms.get(i).map(|(l, r)| l.max(*r)),
        _ => None,
    };
    let rms_text = match rms {
        Some(x) if x > 1e-5 => format!("{:.1}", lin_to_db(x)),
        _ => String::new(),
    };
    readout(
        g,
        rms_r,
        &rms_text,
        well,
        palette::palette().label,
        palette::palette().label,
    );
    let _ = ui
        .interact(gr_r, id(ns, (key, "gr_readout")), Sense::hover())
        .on_hover_text(tr("Gain Reduction"));
    let _ = ui
        .interact(vol_r, id(ns, (key, "vol_readout")), Sense::hover())
        .on_hover_text(tr("Volume"));
    let _ = ui
        .interact(rms_r, id(ns, (key, "rms_readout")), Sense::hover())
        .on_hover_text("RMS");
    let pk_resp = ui.interact(pk_r, id(ns, (key, "peak")), Sense::click());
    if pk_resp.clicked() {
        *hold = 0.0;
    }
    let _ = pk_resp.on_hover_text(tr("Peak"));

    // Fader + scale + meter.
    let name_h = 22.0;
    let fader_area = Rect::from_min_max(
        pos2(sx, r.fader_top),
        pos2(strip.right() - 4.0, strip.bottom() - 44.0 - name_h),
    );
    let fader_free = match key {
        StripKey::Track(i) => {
            send_bus.is_some()
                || crate::automation::trimming(&p.tracks[i], AutoTarget::Volume)
                || crate::automation::editable(&p.tracks[i], AutoTarget::Volume)
        }
        StripKey::StereoOut => true,
        StripKey::Master => false,
    };
    let strip_is_mono = match key {
        StripKey::Track(i) => p.tracks[i].channel_format() == Some(ChannelFormat::Mono),
        _ => false,
    };
    let moved = fader_and_meter(
        ui,
        g,
        fader_area,
        id(ns, (key, "fader")),
        vol_db,
        fader_free,
        peaks,
        reduction,
        inactive,
        strip_is_mono,
    );
    // Q23: a fader drag that began on a strip in a multi-selection moves the whole selection,
    // each strip by the same relative dB. Sends-on-Faders and trim drags keep their own rules;
    // a double-click still resets just this strip.
    let volume_multi = match key {
        StripKey::Track(i) => {
            let plain = send_bus.is_none()
                && !crate::automation::trimming(&p.tracks[i], AutoTarget::Volume);
            let mut running = plain && v.leading(i, DragKind::Volume);
            if running {
                v.apply_multi_drag(p, DragKind::Volume, moved.travel);
            } else if plain
                && moved.started
                && moved.travel != 0.0
                && v.begin_multi_drag(p, DragKind::Volume, i)
            {
                v.apply_multi_drag(p, DragKind::Volume, moved.travel);
                running = true;
            }
            running
        }
        _ => false,
    };
    if !volume_multi {
        if let Some(db) = moved.value {
            match key {
                StripKey::Track(i) => match send_bus {
                    Some(bus) => set_send_level(&mut p.tracks[i].sends, bus, db),
                    None if crate::automation::trimming(&p.tracks[i], AutoTarget::Volume) => {
                        crate::automation::trim_moved(&mut p.tracks[i], AutoTarget::Volume, db);
                        for j in p.group_mates(i, |g| g.volume) {
                            crate::automation::trim_moved(&mut p.tracks[j], AutoTarget::Volume, db);
                        }
                    }
                    None => {
                        let delta = db - vol_db;
                        crate::automation::moved(&mut p.tracks[i], AutoTarget::Volume, db);
                        for j in p.group_mates(i, |g| g.volume) {
                            let to = p.tracks[j].volume_db + delta;
                            crate::automation::moved(&mut p.tracks[j], AutoTarget::Volume, to);
                        }
                    }
                },
                StripKey::StereoOut => p.master_vol = 10f32.powf(db / 20.0).min(2.0),
                StripKey::Master => {}
            }
        }
    }
    if moved.stopped && !v.stop_multi_drag(p, DragKind::Volume) {
        if let (StripKey::Track(i), None) = (key, send_bus) {
            let playing = p.playing;
            for j in std::iter::once(i).chain(p.group_mates(i, |g| g.volume)) {
                crate::automation::released(&mut p.tracks[j], AutoTarget::Volume, beat, playing);
            }
        }
    }

    // The channel format (Logic's Mono/Stereo at the foot of the strip), above M/S.
    let by = strip.bottom() - 22.0 - name_h;
    let f_r = Rect::from_min_size(pos2(sx, by - 18.0), vec2(inner_w, 16.0));
    match key {
        StripKey::Track(i) => match p.tracks[i].channel_format() {
            Some(format) => {
                let mono = format == ChannelFormat::Mono;
                let resp = ui.interact(f_r, id(ns, (key, "format")), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let base = if mono {
                    palette::palette().accent.gamma_multiply(0.45)
                } else {
                    slot_gray()
                };
                g.rect_filled(
                    f_r,
                    3.0,
                    if resp.hovered() {
                        base.gamma_multiply(1.25)
                    } else {
                        base
                    },
                );
                draw_format_face(g, f_r, format, v.format_symbols, palette::palette().text);
                let clicked = resp.clicked();
                resp.on_hover_text(format_tooltip(format));
                if clicked {
                    p.tracks[i].format = Some(match format {
                        ChannelFormat::Mono => ChannelFormat::Stereo,
                        ChannelFormat::Stereo => ChannelFormat::Mono,
                    });
                }
            }
            // A kind with no channel strip (a VCA or an External MIDI track): the row stays
            // empty, like the other slots of those strips.
            None => slot(g, f_r, "", slot_empty(), palette::palette().text),
        },
        // Q28: the Stereo Out switches Mono / Stereo — one click folds the whole mix (the
        // engine's output stage does the fold, so the meters carry what leaves the app).
        StripKey::StereoOut => {
            let format = p.master_format();
            let mono = format == ChannelFormat::Mono;
            let resp = ui.interact(f_r, id(ns, (key, "format")), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let base = if mono {
                palette::palette().accent.gamma_multiply(0.45)
            } else {
                slot_gray()
            };
            g.rect_filled(
                f_r,
                3.0,
                if resp.hovered() {
                    base.gamma_multiply(1.25)
                } else {
                    base
                },
            );
            draw_format_face(g, f_r, format, v.format_symbols, palette::palette().text);
            let clicked = resp.clicked();
            resp.on_hover_text(format_tooltip(format));
            if clicked {
                p.output_format = Some(match format {
                    ChannelFormat::Mono => ChannelFormat::Stereo,
                    ChannelFormat::Stereo => ChannelFormat::Mono,
                });
            }
        }
        // The Master sits after the Stereo Out and does not fold again (that would be two
        // folds in a row with one invisible).
        _ => {
            slot(g, f_r, "", slot_gray(), palette::palette().label);
            draw_format_face(
                g,
                f_r,
                ChannelFormat::Stereo,
                v.format_symbols,
                palette::palette().label,
            );
            ui.interact(f_r, id(ns, (key, "format")), Sense::hover())
                .on_hover_text(tr("Stereo"));
        }
    }
    // M / S
    let bw = (inner_w - 6.0) / 2.0;
    let m_r = Rect::from_min_size(pos2(sx, by), vec2(bw, 16.0));
    let s_r = Rect::from_min_size(pos2(sx + bw + 6.0, by), vec2(bw, 16.0));
    match key {
        StripKey::Track(i) => {
            let t = &mut p.tracks[i];
            if small_button(ui, g, m_r, id(ns, (key, "m")), "M", t.mute, mute_on()) {
                t.mute = !t.mute;
            }
            if small_button(ui, g, s_r, id(ns, (key, "s")), "S", t.solo, solo_on()) {
                t.solo = !t.solo;
            }
        }
        _ => {
            slot(g, m_r, "M", slot_gray(), palette::palette().label);
            if key == StripKey::StereoOut {
                slot(g, s_r, tr("Bnc"), slot_gray(), palette::palette().label);
            }
        }
    }

    // Name, and the strip's own Freeze control: a track that can be frozen has its button on
    // the name plate, where the strip is found. Dim when it is not frozen, lit with the mode
    // when it is, amber when the track changed under the render (it plays its live chain then).
    let freeze_state = match key {
        StripKey::Track(i) => Some(crate::freeze::strip_state(p, i)),
        _ => None,
    };
    let freeze_button = matches!(kind, Some(TrackKind::Instrument) | Some(TrackKind::Drummer));
    let name_r = Rect::from_min_max(pos2(strip.left(), strip.bottom() - name_h), strip.max);
    let name_w = name_r.width() - 6.0 - if freeze_button { 16.0 } else { 0.0 };
    let size = crate::fonts::fit_size(g, &name, egui::FontFamily::Proportional, 10.5, 9.0, name_w);
    let font = FontId::proportional(size);
    let shown = elide(g, &name, &font, name_w);
    match name_style {
        NameStyle::Coloured if coloured => {
            // Handoff §2: the name plate is the track colour at 25 % with a 2 px top edge at
            // full strength, and the text stays the palette's (≥ 7:1 on every plate).
            g.rect_filled(name_r, 0.0, palette::strip_plate(color));
            g.rect_filled(
                Rect::from_min_size(name_r.min, vec2(name_r.width(), 2.0)),
                0.0,
                color,
            );
            g.text(
                name_r.center(),
                Align2::CENTER_CENTER,
                &shown,
                font,
                palette::palette().text,
            );
        }
        NameStyle::Coloured => {
            g.rect_filled(name_r, 2.0, color);
            let ink = if palette::relative_luminance(color) > 0.25 {
                Color32::from_rgb(0x06, 0x09, 0x0d)
            } else {
                Color32::WHITE
            };
            g.text(name_r.center(), Align2::CENTER_CENTER, &shown, font, ink);
        }
        NameStyle::Plain => {
            g.text(
                name_r.center(),
                Align2::CENTER_CENTER,
                &shown,
                font,
                palette::palette().text,
            );
        }
    }
    if let (StripKey::Track(i), true) = (key, freeze_button) {
        let state = freeze_state.unwrap_or_default();
        let btn = Rect::from_min_max(
            pos2(name_r.right() - 16.0, name_r.top() + 3.0),
            pos2(name_r.right() - 3.0, name_r.bottom() - 3.0),
        );
        let (fill, ink) = if state.frozen {
            (
                palette::palette().accent,
                Color32::from_rgb(0x06, 0x09, 0x0d),
            )
        } else if state.stale {
            (
                Color32::from_rgb(0xd9, 0xaa, 0x2a),
                Color32::from_rgb(0x06, 0x09, 0x0d),
            )
        } else {
            (slot_gray(), palette::palette().label)
        };
        g.rect_filled(btn, 3.0, fill);
        g.text(
            btn.center(),
            Align2::CENTER_CENTER,
            "F",
            FontId::proportional(9.5),
            ink,
        );
        let resp = ui.interact(btn, id(ns, (key, "freeze")), Sense::click());
        if resp.clicked() {
            v.freeze_cmd = Some((i, crate::freeze::FreezeCmd::Toggle));
        }
        let note = state
            .note()
            .unwrap_or("Click to freeze this track (Full) — Track > Freeze Track");
        resp.on_hover_text(note);
    }
    if shown != name {
        // The strip is too narrow for the whole name: the picture keeps the ellipsis and the
        // pointer says the rest.
        ui.interact(name_r, id(ns, (key, "name_tip")), Sense::hover())
            .on_hover_text(name.clone());
    }
    // Every strip moves, not only the tracks: the Stereo Out and Master strips (and a busy
    // Aux) are dragged by their name area too.
    if !matches!(key, StripKey::Track(_)) && ns == "mixer" {
        let resp = ui.interact(name_r, id(ns, (key, "strip_grab")), Sense::click_and_drag());
        if resp.drag_started() {
            v.strip_drag = Some(key);
        }
        resp.on_hover_text(tr("Drag to move this strip"));
    }
    // Q35: the name is one implementation shared with the arrange header and the Inspector.
    // A double-click (without movement) edits it; a press-and-move still drags the track.
    if let StripKey::Track(i) = key {
        let origin = if ns == "inspector" {
            RenameOrigin::InspectorStrip
        } else {
            RenameOrigin::Mixer
        };
        // The freeze button keeps its own corner of the plate.
        let edit_r = if freeze_button {
            Rect::from_min_max(name_r.min, pos2(name_r.right() - 16.0, name_r.max.y))
        } else {
            name_r
        };
        let name_resp = ui.interact(edit_r, id(ns, (key, "name_edit")), Sense::click_and_drag());
        if name_resp.clicked() {
            let modifiers = ui.input(|k| k.modifiers);
            v.click_strip(p, i, modifiers, ns == "mixer");
        }
        if name_resp.drag_started() && ns == "mixer" {
            v.strip_drag = Some(key);
        }
        if name_resp.double_clicked() {
            let same = v
                .track_rename
                .as_ref()
                .is_some_and(|r| r.track == i && r.origin == origin);
            if !same {
                commit_pending_rename(p, &mut v.track_rename);
                v.track_rename = Some(TrackRename {
                    track: i,
                    name: p.tracks[i].name.clone(),
                    fresh: true,
                    origin,
                });
            }
        }
        if v.track_rename
            .as_ref()
            .is_some_and(|r| r.track == i && r.origin == origin)
        {
            let field = Rect::from_center_size(
                edit_r.center(),
                vec2(edit_r.width() - 4.0, edit_r.height().min(20.0)),
            );
            track_rename_field(ui, field, i, origin, p, &mut v.track_rename);
        }
    }
    if key == StripKey::StereoOut && name_style == NameStyle::Coloured && !coloured {
        g.rect_stroke(
            strip,
            8.0,
            Stroke::new(1.5, palette::OUT),
            StrokeKind::Inside,
        );
    }
    if selected && name_style == NameStyle::Coloured {
        // Handoff §2: the selected strip gets a 1.5 px accent inner ring.
        g.rect_stroke(
            strip,
            8.0,
            Stroke::new(1.5, palette::palette().accent),
            StrokeKind::Inside,
        );
    } else if multi_selected && name_style == NameStyle::Coloured {
        // A strip chosen for a multi-strip gesture (but not the one the Inspector follows) gets
        // the same ring dimmed, so the group reads at a glance without fighting the focus.
        g.rect_stroke(
            strip,
            8.0,
            Stroke::new(1.5, palette::palette().accent.gamma_multiply(0.55)),
            StrokeKind::Inside,
        );
    }
    // A muted strip is the whole strip at 62 % opacity (handoff §2).
    if inactive && coloured {
        let app = palette::palette().app;
        g.rect_filled(
            strip,
            8.0,
            Color32::from_rgba_unmultiplied(app.r(), app.g(), app.b(), 97),
        );
    }
    STRIP_TINT.with(|c| c.set(None));
}

/// Sets the send to `bus` from a fader position in dB (a new send is made when needed, and
/// one turned right down is taken away).
fn set_send_level(sends: &mut Vec<SendSlot>, bus: u16, db: f32) {
    let level = if db <= -59.5 {
        0.0
    } else {
        (10f32.powf(db / 20.0) / 2.0).sqrt().clamp(0.0, 1.0)
    };
    match sends.iter().position(|s| s.bus == Some(bus)) {
        Some(k) => sends[k].level = level,
        None if level > 0.0 && sends.len() < MAX_SENDS => sends.push(SendSlot {
            bus: Some(bus),
            level,
            pre: false,
        }),
        None => {}
    }
}

/// The strip's Group slot: the mix group of the track, else the VCA track that moves its level
/// (empty for none). Click to pick a mix group, make a new one, change what the group moves
/// together, or pick one of the project's VCA tracks.
/// A strip's Setting slot: copy, paste or clear what is on the strip.
pub(crate) fn setting_menu(ui: &Ui, r: Rect, p: &mut Project, v: &mut MixerView, i: usize, id: egui::Id) {
    let resp = ui.interact(r, id, Sense::click());
    hover_wash(ui, r, &resp);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(170.0);
        let t = &mut p.tracks[i];
        if ui.button(tr("Copy Channel Strip")).clicked() {
            v.copied = Some(CopiedStrip {
                inserts: t.inserts.clone(),
                sends: t.sends.clone(),
                volume_db: t.volume_db,
                pan: t.pan,
            });
            ui.close();
        }
        let paste = egui::Button::new(tr("Paste Channel Strip"));
        if ui.add_enabled(v.copied.is_some(), paste).clicked() {
            if let Some(c) = v.copied.clone() {
                // A hosted plug-in in the copied strip becomes an instance of its own: two
                // strips sharing one instance share its buffers and its state, and a GPU-drawn
                // one (Cymatics Quake) crackles as soon as both are fed (item 3).
                t.inserts = c.inserts.iter().map(duplicate_insert).collect();
                t.sends = c.sends;
                t.volume_db = c.volume_db;
                t.pan = c.pan;
            }
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Reset Channel Strip")).clicked() {
            t.inserts.clear();
            t.sends.clear();
            t.volume_db = 0.0;
            t.pan = 0.0;
            ui.close();
        }
    });
}

/// A 200-bus list is taller than the space below a slot in the middle of the panel. Pin the
/// menu where it fits (its bottom near the window's, still aligned with the slot) instead of
/// letting egui re-choose a side as its measured size changes: that walk moved the menu up a
/// row every frame, so the row under the pointer changed under it.
fn fit_bus_menu<'a>(popup: egui::Popup<'a>, ctx: &egui::Context, left: f32) -> egui::Popup<'a> {
    let list_h = crate::plugin_picker::list_max_height(ctx);
    let screen = ctx.content_rect();
    let y = (screen.bottom() - list_h - 96.0).max(screen.top() + 4.0);
    popup
        .at_position(pos2(left, y))
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
}

/// A strip's Output slot: Stereo Out or a bus (an Aux strip plays that bus, and can feed one).
/// A plain click opens the destination menu; Option-click or right-click takes you to the strip
/// this output runs into (the bus's Aux strip, or Stereo Out), which the hover text says. This
/// is the inverse of the send slot on purpose (Q12): Traven clicked Output expecting a choice,
/// not a jump. With no strip listening to the bus a navigation click opens the menu too, so the
/// slot is never dead. An Aux can now feed a bus as well as listen to one; a change that would
/// close a bus loop is refused and the status line says so, instead of building a loop the
/// engine would silently clear.
pub(crate) fn output_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    stereo_out: &str,
    id: egui::Id,
    nav: &mut Option<u16>,
) {
    let current = p.tracks[i].output;
    let text = if current == 0 {
        stereo_out.to_string()
    } else {
        trf("Bus {}", &[&current])
    };
    slot(g, r, &text, slot_gray(), palette::palette().text);
    let resp = ui.interact(r, id, Sense::click());
    hover_wash(ui, r, &resp);
    let dest = destination(p, current);
    let alt = ui.input(|i| i.modifiers.alt);
    // The plain click chooses; Option-click or right-click navigates (Q12's split by slot).
    let navigate = (resp.clicked() && alt) || resp.secondary_clicked();
    if navigate && dest.is_some() {
        *nav = Some(current);
    }
    let want_menu = (resp.clicked() && !alt) || (navigate && dest.is_none());
    let mut popup = egui::Popup::menu(&resp);
    if want_menu {
        popup = popup.open_memory(Some(egui::SetOpenCommand::Toggle));
    } else if resp.clicked() {
        popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(false)));
    }
    popup = fit_bus_menu(popup, ui.ctx(), r.left());
    let mut picked: Option<u16> = None;
    let mut new_bus = false;
    popup.show(|ui| {
        ui.set_min_width(120.0);
        if ui
            .selectable_label(current == 0, tr("Stereo Out"))
            .clicked()
        {
            picked = Some(0);
            ui.close();
        }
        // The buses are many (200) and a menu is not: the same scrolling list as every hosted
        // plug-in list, so the tail is reachable instead of running off the window (Q12).
        crate::plugin_picker::scrollable_list(ui, "output-buses", |ui| {
            for bus in 1..=MENU_BUSES {
                if ui
                    .selectable_label(current == bus, trf("Bus {}", &[&bus]))
                    .clicked()
                {
                    picked = Some(bus);
                    ui.close();
                }
            }
        });
        ui.separator();
        // Logic's way to a bus that does not exist yet: make it, with the Aux strip that plays
        // it, so the destination is a strip and not a number that goes nowhere.
        if ui.button(tr("New Bus")).clicked() {
            new_bus = true;
            ui.close();
        }
    });
    if new_bus {
        if let Some(bus) = p.free_bus() {
            let at = p.add_track(TrackKind::Aux);
            p.tracks[at].aux_bus = bus;
            p.tracks[at].name = format!("Bus {bus}");
            p.tracks[i].output = bus;
            p.selected_track = i;
        }
    } else if let Some(bus) = picked {
        if p.tracks[i].kind == TrackKind::Aux && closes_aux_loop(p, i, p.aux_bus_of(i), bus) {
            v.notice = Some(tr("This would make a bus loop, so it was not changed.").to_string());
        } else {
            p.tracks[i].output = bus;
        }
    }
    resp.on_hover_text(tr(
        "Click to choose where this output goes; Option-click or right-click to show the strip it feeds.",
    ));
}

/// An audio strip's Input slot: which inputs the track records, and from which device.
/// Our DAW: the Instrument slot of a software instrument strip. It shows the track's
/// instrument (a plug-in's name when one is chosen); a click opens a menu with a search field:
/// the plug-in's window, the installed instrument plug-ins by maker, and back to the built-in
/// instrument.
#[allow(clippy::too_many_arguments)]
pub(crate) fn instrument_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    search: &mut String,
    quick_sampler: &mut Option<crate::quick_sampler_ui::QuickSamplerWindow>,
    auto_sampler: &mut Option<crate::auto_sampler::Window>,
    sampler_view: &mut Option<crate::sampler_view::SamplerView>,
    i: usize,
    id: egui::Id,
    fill: Color32,
    text: Color32,
    notice: &mut Option<String>,
) {
    let plugin = p.tracks[i].plugin_instrument;
    let off = p.tracks[i].instrument_off;
    let label = match plugin {
        Some(n) => crate::hosted_plugins::name(n).to_string(),
        None => p.tracks[i].instrument.unwrap_or("").to_string(),
    };
    let fitted = elide(g, &label, &FontId::proportional(10.5), r.width() - 8.0);
    slot_shaded(
        g,
        r,
        &fitted,
        if off { PLUGIN_OFF } else { fill },
        if off {
            palette::palette().label
        } else {
            text
        },
        !off,
    );
    if off {
        // Q18: off is not bypassed — the instrument is not loaded and plays nothing.
        g.line_segment(
            [
                pos2(r.left() + 2.0, r.bottom() - 2.0),
                pos2(r.right() - 2.0, r.top() + 2.0),
            ],
            Stroke::new(1.0, palette::palette().label.gamma_multiply(0.8)),
        );
    }
    let resp = ui.interact(r, id, Sense::click());
    hover_wash(ui, r, &resp);
    // The power switch (Q18), at the left of the slot like an effect's Bypass button.
    let power = Rect::from_min_size(r.min, vec2(14.0, r.height()));
    let power_resp = ui.interact(power, id.with("power"), Sense::click());
    if off || power_resp.hovered() {
        let c = power.center();
        let col = if off {
            palette::palette().label
        } else {
            Color32::WHITE
        };
        g.rect_filled(power, 3.0, Color32::from_black_alpha(60));
        g.circle_stroke(c + vec2(0.0, 0.5), 3.6, Stroke::new(1.2, col));
        g.line_segment(
            [c + vec2(0.0, -4.6), c + vec2(0.0, -0.4)],
            Stroke::new(1.2, col),
        );
    }
    power_resp.clone().on_hover_text(if off {
        tr("Turn the instrument on")
    } else {
        tr("Turn the instrument off, so it leaves memory")
    });
    let power_clicked = power_resp.clicked();
    let mut toggle_power = false;
    if power_clicked {
        // The editor goes with the instrument: there is nothing loaded to draw. Its settings
        // stay in the project (a hosted instrument keeps its own state in the rack).
        if let Some(old) = plugin.and_then(crate::hosted_plugins::instance) {
            old.close_editor();
        }
        if let Some(old) = plugin {
            crate::hosted_plugins::cancel_pending_editor(old);
        }
        p.tracks[i].instrument_off = !off;
        return;
    }
    if resp.double_clicked() {
        if off {
            // Q18: a disabled instrument has no player to draw.
            *notice = Some(tr("That instrument is off; turn it on to open its editor.").to_string());
            return;
        }
        // A hosted instrument opens its own window; a Quick Sampler opens its editor, which had
        // no window at all before (Traven: "there's not even a window that shows it").
        if let Some(plugin) = plugin {
            crate::hosted_plugins::open_editor(plugin, &p.tracks[i].name, false);
        } else if let Some(window) = crate::quick_sampler_ui::open_for(p, i) {
            *quick_sampler = Some(window);
        } else if let Some(viewer) = crate::sampler_view::open_for(p, i) {
            *sampler_view = Some(viewer);
        }
    }
    if resp.clicked() {
        crate::hosted_plugins::scan(false);
    }
    let mut picked: Option<Option<crate::hosted_plugins::PluginInfo>> = None;
    let mut show_window = false;
    let mut quick_sampler_picked = false;
    // The search field stays at the top of the menu and the list below it scrolls, so the whole
    // menu fits on screen and the tail of a long instrument list is reachable (with the wheel
    // and with the arrow keys, which the list follows).
    crate::plugin_picker::search_menu(&resp).show(|ui| {
        ui.set_min_width(220.0);
        if plugin.is_some() {
            ui.add_enabled_ui(!off, |ui| {
                if ui.button(tr("Show Plug-in Window")).clicked() {
                    show_window = true;
                    ui.close();
                }
            });
            if ui.button(tr("No Plug-in (built-in instrument)")).clicked() {
                picked = Some(None);
                ui.close();
            }
        }
        // Disable: the instrument leaves memory and takes no CPU; its settings stay.
        let label = if off { tr("Enable Instrument") } else { tr("Disable Instrument") };
        if ui.button(label).clicked() {
            toggle_power = true;
            ui.close();
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(search)
                // A fixed id: the rows above the list (Pro Wave's own instruments) go away when
                // the search stops being empty, and an auto id would shift with them and take
                // the keyboard's focus out of the field after the first character.
                .id(ui.make_persistent_id(INSTRUMENT_SEARCH_ID))
                .hint_text(tr("Search instruments"))
                .desired_width(f32::INFINITY),
        );
        let query = search.trim().to_lowercase();
        // One entry per product, with the format the menus load: a maker that installs the same
        // instrument as an Audio Unit and a VST3 does not list it twice (unless the switch at the
        // foot of this menu is off).
        let found = crate::plugin_products::instruments(&query);
        let found_empty = found.is_empty();
        crate::plugin_picker::scrollable_list(ui, "instrument-picker", |ui| {
            if query.is_empty() {
                // Pro Wave's own instruments, in the same menu as the hosted ones: a Quick
                // Sampler starts empty and asks for a sample in its window.
                ui.label(egui::RichText::new("Pro Wave").size(9.5).weak());
                if crate::plugin_picker::row(ui, "Quick Sampler").clicked() {
                    quick_sampler_picked = true;
                    ui.close();
                }
                if crate::plugin_picker::row(ui, "Auto Sample…").clicked() {
                    *auto_sampler = Some(crate::auto_sampler::Window::new(i));
                    ui.close();
                }
                ui.separator();
            }
            if found_empty && !query.is_empty() {
                ui.label(tr("No instrument plug-ins found"));
            } else if query.is_empty() {
                // By maker, like Logic's Instrument slot menu; the makers' own lists scroll
                // too, since one maker can have more instruments than a menu is tall.
                let mut vendors: Vec<String> = found.iter().map(|f| f.vendor.clone()).collect();
                vendors.dedup();
                for vendor in vendors {
                    let shown = if vendor.is_empty() {
                        tr("Other").to_string()
                    } else {
                        vendor.clone()
                    };
                    crate::plugin_picker::submenu_row(ui, shown, |ui| {
                        crate::plugin_picker::scrollable_list(ui, "instrument-vendor", |ui| {
                            for info in found.iter().filter(|f| f.vendor == vendor) {
                                // The format is on the row: one entry per product still says
                                // which format of it this is.
                                let text = format!(
                                    "{} ({})",
                                    info.name,
                                    crate::plugin_products::tag(info.format)
                                );
                                if crate::plugin_picker::row(ui, text).clicked() {
                                    picked = Some(Some(info.clone()));
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            } else {
                for info in &found {
                    let text = format!(
                        "{} — {} ({})",
                        info.name,
                        info.vendor,
                        crate::plugin_products::tag(info.format)
                    );
                    if crate::plugin_picker::row(ui, text).clicked() {
                        picked = Some(Some(info.clone()));
                        ui.close();
                    }
                }
            }
        });
        // The switch is here, at the foot of the Instrument menu, beside the list it changes.
        ui.separator();
        crate::plugin_products::toggle(ui);
    });
    if toggle_power {
        if let Some(old) = plugin.and_then(crate::hosted_plugins::instance) {
            old.close_editor();
        }
        if let Some(old) = plugin {
            crate::hosted_plugins::cancel_pending_editor(old);
        }
        p.tracks[i].instrument_off = !off;
        return;
    }
    if show_window {
        if let Some(plugin) = plugin {
            crate::hosted_plugins::open_editor(plugin, &p.tracks[i].name, false);
        }
    }
    if quick_sampler_picked {
        if let Some(old) = plugin {
            crate::hosted_plugins::cancel_pending_editor(old);
        }
        if let Some(old) = plugin.and_then(crate::hosted_plugins::instance) {
            old.close_editor();
        }
        let t = &mut p.tracks[i];
        t.plugin_instrument = None;
        t.instrument = Some("Quick Sampler");
        t.sampler = Some(crate::model::SamplerUse::new(
            crate::sampler_load::SamplerSource::Audio {
                // No sample yet: the window asks for one.
                path: std::path::PathBuf::new(),
                root: 60,
                looped: false,
            },
        ));
        *quick_sampler = crate::quick_sampler_ui::open_for(p, i);
    }
    match picked {
        Some(Some(info)) => {
            if let Some(old) = plugin {
                crate::hosted_plugins::cancel_pending_editor(old);
            }
            if let Some(old) = plugin.and_then(crate::hosted_plugins::instance) {
                old.close_editor();
            }
            let n = crate::hosted_plugins::add(&info, None);
            let t = &mut p.tracks[i];
            t.plugin_instrument = Some(n);
            t.instrument = Some(crate::hosted_plugins::name(n));
            if t.name.starts_with("Inst") || t.name.starts_with(tr("Inst")) {
                t.name = info.name.clone();
            }
            search.clear();
            // Q32: choosing an instrument opens its editor, as choosing an effect opens its
            // window. The plug-in may not be loaded yet; the request waits for it.
            crate::hosted_plugins::open_editor(n, &p.tracks[i].name, false);
        }
        Some(None) => {
            if let Some(old) = plugin {
                crate::hosted_plugins::cancel_pending_editor(old);
            }
            if let Some(old) = plugin.and_then(crate::hosted_plugins::instance) {
                old.close_editor();
            }
            p.tracks[i].plugin_instrument = None;
            p.tracks[i].instrument = None;
        }
        None => {}
    }
}

/// The other format on the same channel: what a click on the format ring does.
pub(crate) fn toggled_format(source: prowave_engine::InputSource) -> prowave_engine::InputSource {
    match source {
        prowave_engine::InputSource::Mono(c) => prowave_engine::InputSource::Stereo(c),
        prowave_engine::InputSource::Stereo(c) => prowave_engine::InputSource::Mono(c),
        // "No Input" has no other format.
        prowave_engine::InputSource::None => prowave_engine::InputSource::None,
    }
}

pub(crate) fn input_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    inputs: &mut crate::audio_rec::InputChoice,
    i: usize,
    id: egui::Id,
) {
    use crate::audio_rec::input_label;
    use prowave_engine::InputSource;
    let source = p.tracks[i].input;
    slot(
        g,
        r,
        &input_label(source),
        slot_gray(),
        palette::palette().text,
    );
    // One ring for a mono input, two for a stereo pair; no ring for "No Input".
    if source != InputSource::None {
        let ring = pos2(r.left() + 8.0, r.center().y);
        g.circle_stroke(ring, 3.5, stroke(palette::palette().text));
        if matches!(source, InputSource::Stereo(_)) {
            g.circle_stroke(ring + vec2(3.0, 0.0), 3.5, stroke(palette::palette().text));
        }
    }
    // Logic's format ring: one click switches between mono and stereo on the same channel,
    // instead of digging through the menu for it.
    let ring_r = Rect::from_min_size(r.min, vec2(18.0, r.height()));
    let menu_r = Rect::from_min_max(pos2(r.left() + 18.0, r.top()), r.max);
    let ring_resp = ui.interact(ring_r, id.with("format"), Sense::click());
    if ring_resp.clicked() && source != InputSource::None {
        p.tracks[i].input = toggled_format(source);
    }
    if source != InputSource::None {
        ring_resp.on_hover_text("Click to switch between mono and stereo");
    }
    let resp = ui.interact(menu_r, id, Sense::click());
    hover_wash(ui, menu_r, &resp);
    if resp.clicked() {
        inputs.refresh();
    }
    let channels = inputs.channels();
    let (mut picked, mut device) = (None, None);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        let mut item = |ui: &mut Ui, s: InputSource| {
            if ui.selectable_label(s == source, input_label(s)).clicked() {
                picked = Some(s);
                ui.close();
            }
        };
        // Q27: a stem track that never records is not bound to an interface channel.
        item(ui, InputSource::None);
        ui.separator();
        for c in 0..channels {
            item(ui, InputSource::Mono(c));
        }
        ui.separator();
        for c in (0..channels.saturating_sub(1)).step_by(2) {
            item(ui, InputSource::Stereo(c));
        }
        ui.separator();
        ui.menu_button(tr("Input Device"), |ui| {
            if ui
                .selectable_label(inputs.device.is_none(), tr("System Default"))
                .clicked()
            {
                device = Some(None);
                ui.close();
            }
            for d in &inputs.devices {
                let on = inputs.device.as_deref() == Some(d.id.as_str());
                if ui.selectable_label(on, &d.name).clicked() {
                    device = Some(Some(d.id.clone()));
                    ui.close();
                }
            }
            if inputs.devices.is_empty() {
                ui.label(tr("No audio input found"));
            }
        });
    });
    if let Some(s) = picked {
        p.tracks[i].input = s;
    }
    if let Some(d) = device {
        inputs.pick(d);
    }
}

/// An Aux strip's Input slot: the bus it listens to. A plain click opens a scrolling list of the
/// buses (Q12); a bus another Aux already plays is refused, because the Mixer draws one strip per
/// bus and this strip would vanish, and so is a change that would close a loop. The status line
/// says which, instead of the routing changing silently.
fn aux_input_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    id: egui::Id,
    fill: Color32,
    text: Color32,
) {
    let current = p.aux_bus_of(i);
    let label = if current == 0 {
        String::new()
    } else {
        trf("Bus {}", &[&current])
    };
    slot(g, r, &label, fill, text);
    let resp = ui.interact(r, id, Sense::click());
    hover_wash(ui, r, &resp);
    let mut picked: Option<u16> = None;
    let popup = fit_bus_menu(egui::Popup::menu(&resp), ui.ctx(), r.left());
    popup.show(|ui| {
        ui.set_min_width(120.0);
        crate::plugin_picker::scrollable_list(ui, "aux-input-buses", |ui| {
            for bus in 1..=MENU_BUSES {
                if ui
                    .selectable_label(current == bus, trf("Bus {}", &[&bus]))
                    .clicked()
                {
                    picked = Some(bus);
                    ui.close();
                }
            }
        });
    });
    if let Some(bus) = picked {
        let taken = (0..p.tracks.len()).any(|j| j != i && p.aux_bus_of(j) == bus);
        if taken {
            v.notice = Some(trf("Bus {} already has an Aux strip.", &[&bus]));
        } else if closes_aux_loop(p, i, bus, p.tracks[i].output) {
            v.notice = Some(tr("This would make a bus loop, so it was not changed.").to_string());
        } else {
            p.tracks[i].aux_bus = bus;
        }
    }
    resp.on_hover_text(tr("Click to choose the bus this Aux listens to."));
}

pub(crate) fn group_slot(ui: &Ui, g: &Painter, r: Rect, p: &mut Project, i: usize, id: egui::Id) {
    let group = p.tracks[i].group.filter(|g| *g < p.groups.len());
    let name = match group {
        Some(g) => p.groups[g].name.clone(),
        None => p.vca_of(i).map(|v| v.name.clone()).unwrap_or_default(),
    };
    let fill = if name.is_empty() {
        slot_empty()
    } else {
        slot_gray()
    };
    slot(
        g,
        r,
        &elide(g, &name, &FontId::proportional(10.5), r.width() - 8.0),
        fill,
        palette::palette().text,
    );
    let vcas: Vec<(usize, String)> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Vca)
        .map(|(j, t)| (j, t.name.clone()))
        .collect();
    let resp = ui.interact(r, id, Sense::click());
    hover_wash(ui, r, &resp);
    let current = p.tracks[i].vca;
    let mut picked = None;
    let mut group_pick: Option<Option<usize>> = None;
    let mut new_group = false;
    let mut delete = None;
    let names: Vec<String> = p.groups.iter().map(|g| g.name.clone()).collect();
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        if ui
            .selectable_label(group.is_none(), tr("No Group"))
            .clicked()
        {
            group_pick = Some(None);
            ui.close();
        }
        for (k, name) in names.iter().enumerate() {
            if ui.selectable_label(group == Some(k), name).clicked() {
                group_pick = Some(Some(k));
                ui.close();
            }
        }
        if ui.button(tr("New Group")).clicked() {
            new_group = true;
            ui.close();
        }
        if let Some(k) = group {
            ui.menu_button(tr("Group Settings"), |ui| {
                let grp = &mut p.groups[k];
                ui.checkbox(&mut grp.volume, tr("Volume"));
                ui.checkbox(&mut grp.pan, tr("Pan"));
                ui.checkbox(&mut grp.mute, tr("Mute"));
                ui.checkbox(&mut grp.solo, tr("Solo"));
            });
            if ui.button(tr("Delete Group")).clicked() {
                delete = Some(k);
                ui.close();
            }
        }
        if !vcas.is_empty() {
            ui.separator();
            if ui
                .selectable_label(current.is_none(), tr("No VCA"))
                .clicked()
            {
                picked = Some(None);
                ui.close();
            }
            for (j, name) in &vcas {
                if ui.selectable_label(current == Some(*j), name).clicked() {
                    picked = Some(Some(*j));
                    ui.close();
                }
            }
        }
    });
    if let Some(vca) = picked {
        p.assign_vca(i, vca);
    }
    if let Some(pick) = group_pick {
        p.assign_group(i, pick);
    }
    if new_group {
        let n = p.groups.len() + 1;
        if let Some(k) = p.add_group(&format!("Group {n}")) {
            p.assign_group(i, Some(k));
        }
    }
    if let Some(k) = delete {
        p.delete_group(k);
    }
}

fn toolbar(ui: &Ui, p: &mut Project, s: &mut UiState, bar: Rect) {
    const NS: &str = "mixer_toolbar";
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, toolbar_bg());
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;
    back_chevron(&g, pos2(bar.left() + 16.0, cy));
    let (can_undo, can_redo) = (s.can_undo, s.can_redo);
    let mut undo_pick = None;
    let v = &mut s.mixer;

    let mut x = bar.left() + 32.0;
    let (edit, w) = menu_title(ui, &g, x, cy, tr("Edit"), id(NS, "Edit"));
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(220.0);
        crate::widgets::undo_items(ui, can_undo, can_redo, &mut undo_pick);
        if ui.button(tr("Copy Channel Strip")).clicked() {
            if let Some(t) = p.tracks.get(p.selected_track) {
                v.copied = Some(CopiedStrip {
                    inserts: t.inserts.clone(),
                    sends: t.sends.clone(),
                    volume_db: t.volume_db,
                    pan: t.pan,
                });
            }
            ui.close();
        }
        let can_paste = v.copied.is_some() && !p.tracks.is_empty();
        if ui
            .add_enabled(can_paste, egui::Button::new(tr("Paste Channel Strip")))
            .clicked()
        {
            if let (Some(c), Some(t)) = (v.copied.clone(), p.tracks.get_mut(p.selected_track)) {
                t.inserts = c.inserts;
                t.sends = c.sends;
                t.volume_db = c.volume_db;
                t.pan = c.pan;
            }
            ui.close();
        }
        todo_item(ui, tr("Select Audio Channel Strips"));
    });
    if undo_pick.is_some() {
        s.undo_cmd = undo_pick;
    }
    let (options, w) = menu_title(ui, &g, x, cy, tr("Options"), id(NS, "Options"));
    x += w + 2.0;
    egui::Popup::menu(&options).show(|ui| {
        ui.set_min_width(220.0);
        if ui
            .button(tr("Create New Auxiliary Channel Strip"))
            .clicked()
        {
            p.add_track(TrackKind::Aux);
            ui.close();
        }
        todo_item(ui, tr("Create New Output Channel Strip"));
        if ui.button(tr("Create New VCA")).clicked() {
            p.add_track(TrackKind::Vca);
            ui.close();
        }
        if ui.button(tr("Create Group…")).clicked() {
            let n = p.groups.len() + 1;
            if let Some(k) = p.add_group(&format!("Group {n}")) {
                let sel = p.selected_track;
                p.assign_group(sel, Some(k));
            }
            ui.close();
        }
    });
    let (view, w) = menu_title(ui, &g, x, cy, tr("View"), id(NS, "View"));
    x += w + 12.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(220.0);
        if ui
            .selectable_label(v.wide, tr("Wide Channel Strips"))
            .clicked()
        {
            v.wide = !v.wide;
            ui.close();
        }
        todo_item(ui, tr("Show Signal Flow Channel Strips"));
    });

    let menus_end = x;
    // Right-hand side first (strip width buttons, then filters), so the rest can be fitted
    // into what is left.
    let mut rx = bar.right() - 8.0;
    for (wide, key) in [(true, "wide"), (false, "narrow")] {
        let r = Rect::from_min_size(pos2(rx - 26.0, cy - 10.0), vec2(26.0, 20.0));
        let resp = ui.interact(r, id(NS, key), Sense::click());
        if v.wide == wide {
            g.rect_filled(r, 4.0, Color32::from_gray(0x5a));
        }
        let c = r.center();
        let iw = if wide { 13.0 } else { 9.0 };
        g.rect_stroke(
            Rect::from_center_size(c, vec2(iw, 11.0)),
            1.5,
            stroke(palette::palette().text),
            StrokeKind::Middle,
        );
        g.line_segment(
            [c + vec2(0.0, -5.5), c + vec2(0.0, 5.5)],
            stroke(palette::palette().text),
        );
        if resp.clicked() {
            v.wide = wide;
        }
        rx = r.left() - 4.0;
    }
    rx -= 10.0;
    let filter_widths: Vec<f32> = FILTERS
        .iter()
        .map(|label| {
            g.layout_no_wrap(
                tr(label).into(),
                FontId::proportional(12.5),
                palette::palette().text,
            )
            .size()
            .x + 16.0
        })
        .collect();
    let filters_w = filter_widths.iter().map(|w| w + 3.0).sum::<f32>();
    // Q29's two buttons are required, so their width goes to the fit before Sends on Faders'.
    let all_labels = [tr("Mute All"), tr("Solo All")];
    let all_widths: Vec<f32> = all_labels
        .iter()
        .map(|label| {
            g.layout_no_wrap(
                (*label).into(),
                FontId::proportional(12.5),
                palette::palette().text,
            )
            .size()
            .x + 16.0
        })
        .collect();
    let all_w = all_widths.iter().map(|w| w + 3.0).sum::<f32>();
    let fit = fit_toolbar(menus_end, bar.center().x, rx, filters_w, all_w);

    if fit.filters_inline {
        for (i, label) in FILTERS.iter().enumerate().rev() {
            let w = filter_widths[i];
            let r = Rect::from_min_size(pos2(rx - w, cy - 10.0), vec2(w, 20.0));
            let resp = ui.interact(r, id(NS, ("filter", i)), Sense::click());
            let on = v.filters[i];
            g.rect_filled(
                r,
                4.0,
                if on {
                    palette::palette().accent
                } else {
                    Color32::from_gray(0x50)
                },
            );
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                tr(label),
                FontId::proportional(12.5),
                if on {
                    Color32::WHITE
                } else {
                    palette::palette().label
                },
            );
            if resp.clicked() {
                v.filters[i] = !v.filters[i];
            }
            rx = r.left() - 3.0;
        }
    } else {
        // Not enough room for a button per strip type: one menu with a check for each.
        let r = Rect::from_min_size(
            pos2(rx - FILTER_MENU_W, cy - 10.0),
            vec2(FILTER_MENU_W, 20.0),
        );
        let resp = popup_button(ui, &g, r, id(NS, "filters_menu"), tr("Show"));
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(160.0);
            for (i, label) in FILTERS.iter().enumerate() {
                if ui.checkbox(&mut v.filters[i], tr(label)).clicked() {
                    ui.close();
                }
            }
        });
    }

    if fit.show_sends {
        draw_sends_on_faders(ui, &g, menus_end, cy, &mut v.sends_on_faders);
    }
    // Q29: Mute All / Solo All, beside Sends on Faders. Both are required, so a narrow toolbar
    // drops Sends on Faders first and keeps these.
    let mut ax = if fit.show_sends {
        menus_end + SENDS_W + TOOLBAR_GAP
    } else {
        menus_end
    };
    for (k, (label, w)) in all_labels.iter().zip(&all_widths).enumerate() {
        let r = Rect::from_min_size(pos2(ax, cy - 10.0), vec2(*w, 20.0));
        let on = if k == 0 {
            v.all.mute_all
        } else {
            v.all.solo_all
        };
        let hint = if k == 0 {
            tr("Mute every strip; click again to restore the mutes that were set before.")
        } else {
            tr("Solo every strip, including muted ones; click again to restore the solos that were set before.")
        };
        if toolbar_toggle(ui, &g, r, id(NS, ("all", k)), *label, on, hint) {
            if k == 0 {
                v.all.toggle_mute_all(p);
            } else {
                v.all.toggle_solo_all(p);
            }
        }
        ax += w + 3.0;
    }
    let left = fit.modes_left;

    // Single | Tracks | All
    let modes = [
        (MixerMode::Single, tr("Single")),
        (MixerMode::Tracks, tr("Tracks")),
        (MixerMode::All, tr("All")),
    ];
    let seg_w = MODE_W / 3.0;
    for (i, (m, label)) in modes.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(left + i as f32 * seg_w, cy - 10.0),
            vec2(seg_w - 2.0, 20.0),
        );
        let resp = ui.interact(r, id(NS, ("mode", *label)), Sense::click());
        let on = v.mode == *m;
        if on {
            g.rect_filled(r, 4.0, palette::palette().accent);
        } else if resp.hovered() {
            g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
        }
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.5),
            if on {
                Color32::WHITE
            } else {
                palette::palette().text
            },
        );
        if resp.clicked() {
            v.mode = *m;
        }
    }
}

/// Width of the Single | Tracks | All switch, of the "Sends on Faders" group and of the
/// "Show" menu that replaces the filter buttons when they do not fit.
const MODE_W: f32 = 174.0;
const SENDS_W: f32 = 236.0;
const FILTER_MENU_W: f32 = 70.0;
const TOOLBAR_GAP: f32 = 10.0;

/// Where the Mixer toolbar's groups go so that none overlaps another: the mode switch at the
/// centre when there is room, else just left of the filters; the filters as buttons when they
/// fit, else as one menu; "Sends on Faders" only in the room left over. The Mute All / Solo All
/// pair is required (Q29), so it takes the space after the menus first.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ToolbarFit {
    modes_left: f32,
    filters_inline: bool,
    show_sends: bool,
}

fn fit_toolbar(
    menus_end: f32,
    center: f32,
    right_end: f32,
    filters_w: f32,
    all_w: f32,
) -> ToolbarFit {
    let required_end = menus_end + all_w + TOOLBAR_GAP;
    let place = |filters_left: f32| {
        let centred = center - MODE_W / 2.0 + 60.0;
        centred.min(filters_left - TOOLBAR_GAP - MODE_W)
    };
    let mut filters_inline = true;
    let mut modes_left = place(right_end - filters_w);
    if modes_left < required_end {
        filters_inline = false;
        modes_left = place(right_end - FILTER_MENU_W);
    }
    // When even that is too tight, the modes stay just after the menus (the panel has a
    // minimum width, so this only happens in very narrow windows).
    modes_left = modes_left.max(required_end);
    let show_sends = menus_end + SENDS_W + TOOLBAR_GAP + all_w + TOOLBAR_GAP <= modes_left;
    ToolbarFit {
        modes_left,
        filters_inline,
        show_sends,
    }
}

fn draw_sends_on_faders(ui: &Ui, g: &egui::Painter, x: f32, cy: f32, bus: &mut Option<u16>) {
    const NS: &str = "mixer_toolbar";
    // Sends on Faders: the faders set the sends to a bus.
    g.text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        tr("Sends on Faders:"),
        FontId::proportional(12.5),
        palette::palette().label,
    );
    let pw = pos2(x + 112.0, cy + 1.0);
    g.circle_stroke(pw, 5.5, stroke(palette::palette().label));
    g.line_segment(
        [pw + vec2(0.0, -7.5), pw + vec2(0.0, -1.5)],
        Stroke::new(3.0, toolbar_bg()),
    );
    g.line_segment(
        [pw + vec2(0.0, -7.0), pw + vec2(0.0, -2.0)],
        stroke(palette::palette().label),
    );
    let sof = Rect::from_min_size(pos2(x + 126.0, cy - 10.0), vec2(110.0, 20.0));
    let label = match bus {
        Some(b) => trf("Bus {}", &[b]),
        None => tr("Off").to_string(),
    };
    let resp = popup_button(ui, g, sof, id(NS, "sends_on_faders"), &label);
    let popup = fit_bus_menu(egui::Popup::menu(&resp), ui.ctx(), sof.left());
    popup.show(|ui| {
        if ui.selectable_label(bus.is_none(), tr("Off")).clicked() {
            *bus = None;
            ui.close();
        }
        // A send can feed any of the 200 buses (Q12), so this picker reaches them all too.
        crate::plugin_picker::scrollable_list(ui, "sends-on-faders-buses", |ui| {
            for b in 1..=MENU_BUSES {
                if ui
                    .selectable_label(*bus == Some(b), trf("Bus {}", &[&b]))
                    .clicked()
                {
                    *bus = Some(b);
                    ui.close();
                }
            }
        });
    });
}

/// A toolbar toggle (Q29's Mute All / Solo All): lit in the accent while on, with its state in
/// the widget info so the accessibility tree (and the tests) can read it. Returns whether it
/// was clicked.
fn toolbar_toggle(
    ui: &Ui,
    g: &egui::Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
    hint: &str,
) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    g.rect_filled(
        r,
        4.0,
        if on {
            palette::palette().accent
        } else if resp.hovered() {
            Color32::from_gray(0x5e)
        } else {
            Color32::from_gray(0x50)
        },
    );
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        if on {
            Color32::WHITE
        } else {
            palette::palette().text
        },
    );
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let clicked = resp.clicked();
    resp.on_hover_text(hint);
    clicked
}

/// Whether a strip of `kind` is shown with the toolbar's filter buttons set as `filters`
/// (Audio, Inst, Aux, Bus, Input, Output, Master/VCA, MIDI).
fn strip_visible(kind: TrackKind, filters: &[bool; 8]) -> bool {
    match kind {
        TrackKind::Audio => filters[0],
        TrackKind::Instrument | TrackKind::Drummer => filters[1],
        TrackKind::Aux => filters[2],
        TrackKind::Bus => filters[3],
        TrackKind::Output => filters[5],
        TrackKind::Vca => filters[6],
        TrackKind::ExternalMidi => filters[7],
        // A folder is only a way to group tracks; it has no channel strip.
        TrackKind::Folder => false,
    }
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, meters: &Meters) {
    // Q32: a window asked for before its plug-in loaded opens as soon as the instance exists.
    crate::hosted_plugins::poll_pending_editors();
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let bar = Rect::from_min_size(area.min, vec2(area.width(), TOOLBAR_H));
    toolbar(ui, p, s, bar);
    let v = &mut s.mixer;
    // Auto Gain's measurement: the loudest block RMS per track, released slowly so a pause
    // between phrases does not wipe it. The strip's Auto button reads it.
    v.auto_hold_db.resize(p.tracks.len(), -120.0);
    for (i, &(l, r)) in meters.track_rms.iter().enumerate().take(p.tracks.len()) {
        let db = lin_to_db(l.max(r));
        let hold = &mut v.auto_hold_db[i];
        *hold = (*hold - 0.02).max(db);
    }
    auto_gain_feed(p, v, &meters.track_rms);

    let body = Rect::from_min_max(pos2(area.left(), bar.bottom()), area.max);
    let labels = Rect::from_min_max(body.min, pos2(body.left() + LABEL_W, body.bottom()));
    let strips_area = Rect::from_min_max(pos2(labels.right(), body.top()), body.max);
    let g = ui.painter_at(body);
    g.rect_filled(body, 0.0, mixer_bg());

    // Which strips, in order. `strip_order` is the tracks among them, which a Shift-click
    // range in the Mixer walks.
    let keys = strip_keys(p, v);
    v.strip_order = keys
        .iter()
        .filter_map(|key| match key {
            StripKey::Track(i) => Some(*i),
            _ => None,
        })
        .collect();

    // Handoff §1: strips are 72 px wide, 4 px apart; the wide view keeps the old 96.
    let strip_w = if v.wide { 96.0 } else { 72.0 };
    let total_w = keys.len() as f32 * (strip_w + GAP);
    let r = rows(body.top(), fx_rows_for(p, &keys), send_rows_for(p, &keys));
    // The wheel over an Audio FX rack scrolls the rack (Q12: a strip can hold 50 effects);
    // anywhere else over the strips it scrolls them sideways, as before. While a menu is open
    // the wheel belongs to the menu (the bus list scrolls, the strips behind it do not).
    let menu_open = egui::Popup::is_any_open(ui.ctx());
    let over_rack = ui.input(|i| i.pointer.hover_pos()).is_some_and(|pt| {
        strips_area.contains(pt)
            && pt.y >= body.top() + r.fx
            && pt.y < body.top() + r.fx + r.fx_rows as f32 * 17.0
            && keys.iter().any(|k| {
                let inserts = match k {
                    StripKey::Track(i) => p.tracks.get(*i).map_or(0, |t| t.inserts.len()),
                    StripKey::StereoOut => p.master_inserts.len(),
                    StripKey::Master => 0,
                };
                inserts + 1 > r.fx_rows
            })
    });
    if !over_rack
        && !menu_open
        && ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| strips_area.contains(pt) && ui.ctx().layer_id_at(pt) == Some(ui.layer_id()))
    {
        let d = ui.input(|i| i.smooth_scroll_delta);
        v.scroll_x -= d.x + d.y;
    }
    v.scroll_x = v
        .scroll_x
        .clamp(0.0, (total_w - strips_area.width() + 8.0).max(0.0));
    // A send or output slot click asked for a strip: select it and bring it into view. In
    // `Single` the selection alone is the navigation: that pane shows the selected strip.
    if let Some(target) = v.scroll_to.take() {
        if let StripKey::Track(i) = target {
            if i < p.tracks.len() {
                p.selected_track = i;
            }
        }
        if let Some(n) = keys.iter().position(|k| *k == target) {
            let x = 4.0 + n as f32 * (strip_w + GAP);
            let view = strips_area.width();
            if x - v.scroll_x < 0.0 || x + strip_w - v.scroll_x > view {
                v.scroll_x = (x - (view - strip_w) / 2.0).max(0.0);
            }
        }
        v.scroll_x = v
            .scroll_x
            .clamp(0.0, (total_w - strips_area.width() + 8.0).max(0.0));
    }

    // Row labels.
    let gl = ui.painter_at(labels);
    let lx = labels.right() - 6.0;
    // The label column is 64 px (handoff §1), so a long label is elided to fit it.
    let label_at = |y: f32, h: f32, t: &str| {
        let font = FontId::proportional(10.0);
        let shown = elide(&gl, t, &font, labels.width() - 6.0);
        gl.text(
            pos2(lx, y + h / 2.0),
            Align2::RIGHT_CENTER,
            shown,
            font,
            palette::palette().label,
        );
    };
    label_at(r.setting, 16.0, tr("Setting"));
    label_at(r.eq, 24.0, "EQ");
    label_at(r.input, 16.0, tr("Input"));
    label_at(r.fx, 15.0, tr("Audio FX"));
    label_at(r.sends, 16.0, tr("Sends"));
    label_at(r.output, 16.0, tr("Output"));
    label_at(r.group, 16.0, tr("Group"));
    label_at(r.automation, 16.0, tr("Automation"));
    label_at(r.pan, 24.0, tr("Pan"));
    label_at(r.db, READOUT_H, "dB");

    let gs = ui.painter_at(strips_area);
    for (n, key) in keys.iter().enumerate() {
        let x = strips_area.left() + 4.0 + n as f32 * (strip_w + GAP) - v.scroll_x;
        let strip = Rect::from_min_max(
            pos2(x, body.top() + 2.0),
            pos2(x + strip_w, body.bottom() - 2.0),
        );
        if strip.right() < strips_area.left() || strip.left() > strips_area.right() {
            continue;
        }
        channel_strip(
            ui,
            &gs,
            strip,
            *key,
            p,
            v,
            meters,
            &r,
            "mixer",
            NameStyle::Coloured,
        );
    }
    // Q35: a strip drag reorders its track in the arrange order; the arrange area follows
    // because it reads the same list.
    strip_reorder(ui, p, v, &keys, body, strips_area, strip_w);
    // The drag handle goes last, so it sits above the toolbar's buttons at the panel's top edge.
    resize_handle(ui, area, &*p, v);
    // A drag whose strip was not drawn on the mouse-up frame must not linger and move a strip
    // on the next gesture.
    if !ui.input(|i| i.pointer.any_down()) {
        v.send_drag = None;
        v.drag = None;
    }
    // A routing change the Mixer refused is said in the status line, like its other notices.
    if let Some(note) = s.mixer.notice.take() {
        s.status = Some(note);
    }
}

/// A strip dragged left or right:
///
/// - dragged **between two track strips**, it moves its track with `Project::move_track`, so
///   the arrangement follows the Mixer (Q35) and a stack moves as a block;
/// - dragged anywhere else — past the buses, or the strip itself is a Bus/Aux, the Stereo Out
///   or the Master — it takes its place in the Mixer's own strip order
///   (`Project::mixer_slots`). Every strip can be moved now, which is what was asked: "any
///   strip around in the mixer even Bus/Aux tracks and the stereo".
///
/// The line between the strips shows the gap it will go in.
fn strip_reorder(
    ui: &Ui,
    p: &mut Project,
    v: &mut MixerView,
    keys: &[StripKey],
    body: Rect,
    strips_area: Rect,
    strip_w: f32,
) {
    // Every strip drawn is a drop position, so a Bus, the Stereo Out and the Master are as
    // movable as a track.
    let visible: Vec<StripKey> = keys.to_vec();
    // The track strips only, in the same order: the arrangement move's destinations.
    let tracks: Vec<usize> = visible
        .iter()
        .filter_map(|key| match key {
            StripKey::Track(i) => Some(*i),
            _ => None,
        })
        .filter(|&i| p.tracks.get(i).is_some_and(|t| t.kind != TrackKind::Aux))
        .collect();
    if v.strip_drag.is_some() {
        if let Some(pt) = ui.ctx().pointer_latest_pos() {
            let n = visible.len();
            let rel = (pt.x - (strips_area.left() + 4.0) + v.scroll_x) / (strip_w + GAP);
            v.strip_drop = Some((rel.round() as isize).clamp(0, n as isize) as usize);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if let (Some(_), Some(gap)) = (v.strip_drag, v.strip_drop) {
        let x = strips_area.left() + 4.0 + gap as f32 * (strip_w + GAP) - v.scroll_x;
        ui.painter_at(strips_area).rect_filled(
            Rect::from_min_size(pos2(x - 1.0, body.top()), vec2(2.0, body.height())),
            0.0,
            Color32::from_rgb(0x7e, 0xf0, 0xc0),
        );
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        v.strip_drag = None;
        v.strip_drop = None;
    }
    if ui.input(|i| i.pointer.any_released()) {
        let (from, gap) = (v.strip_drag.take(), v.strip_drop.take());
        let (Some(from), Some(gap)) = (from, gap) else {
            return;
        };
        // What the gap is in front of (None: past the last strip).
        let before = visible.get(gap).copied();
        // The arrangement move, when a track strip is dropped among the track strips.
        let from_track = match from {
            StripKey::Track(i) if p.tracks.get(i).is_some_and(|t| t.kind != TrackKind::Aux) => {
                Some(i)
            }
            _ => None,
        };
        // The track strips are the first block of the Mixer; a drop anywhere in it (including
        // the gap just before the first Bus or the Stereo Out, which is "after the last
        // track") moves the arrangement. A drop past that block — among the buses, between the
        // buses and the Stereo Out, or beside the Master — is the Mixer's own order.
        let first_other = visible.iter().position(|k| {
            !matches!(k, StripKey::Track(j)
                if p.tracks.get(*j).is_some_and(|t| t.kind != TrackKind::Aux))
        });
        let among_tracks =
            from_track.is_some() && gap <= first_other.unwrap_or(visible.len());
        if let (Some(i), true) = (from_track, among_tracks) {
            let to = match before {
                Some(StripKey::Track(j)) => j,
                _ => tracks.last().map_or(i, |&last| p.folder_end(last)),
            };
            if let Some(new_from) = p.move_track(i, to) {
                p.selected_track = new_from;
                v.selected_strips = vec![new_from];
            }
            return;
        }
        let slot = match from {
            StripKey::Track(i) => crate::model::MixerSlot::Track(i),
            StripKey::StereoOut => crate::model::MixerSlot::StereoOut,
            StripKey::Master => crate::model::MixerSlot::Master,
        };
        let before = match before {
            Some(StripKey::Track(i)) => Some(crate::model::MixerSlot::Track(i)),
            Some(StripKey::StereoOut) => Some(crate::model::MixerSlot::StereoOut),
            Some(StripKey::Master) => Some(crate::model::MixerSlot::Master),
            None => None,
        };
        p.move_mixer_slot_before(slot, before);
    }
}

#[cfg(test)]
mod format_toggle_tests {
    use super::toggled_format;
    use prowave_engine::InputSource;

    /// Logic's input format ring: one click flips mono/stereo on the same channel.
    #[test]
    fn the_ring_switches_between_mono_and_stereo_on_the_same_channel() {
        assert_eq!(toggled_format(InputSource::Mono(0)), InputSource::Stereo(0));
        assert_eq!(toggled_format(InputSource::Stereo(0)), InputSource::Mono(0));
        assert_eq!(toggled_format(InputSource::Mono(3)), InputSource::Stereo(3));
        assert_eq!(toggled_format(InputSource::None), InputSource::None);
    }
}

#[cfg(test)]
mod reduction_name_tests {
    use super::is_reduction_param;

    #[test]
    fn gain_reduction_parameters_are_recognised() {
        for name in [
            "GR",
            "gr",
            "GR dB",
            "Gain Reduction",
            "GainRed",
            "Reduction dB",
        ] {
            assert!(is_reduction_param(name), "{name}");
        }
        for name in ["Threshold", "Ratio", "Makeup", "Attack", "Program"] {
            assert!(!is_reduction_param(name), "{name}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton};

    /// A project with an audio-style track and an Aux track, and its mixer drawn in a window
    /// 1400 by 700 points.
    fn mixer_project() -> Project {
        let mut p = Project::empty();
        p.add_track(TrackKind::Aux);
        p.selected_track = 0;
        p
    }

    /// Three audio strips at `levels`: the multi-strip tests' project.
    fn three_strips(levels: [f32; 3]) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        for level in levels {
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].volume_db = level;
        }
        p.selected_track = 0;
        p
    }

    /// A Cmd/Ctrl click (the command key, as egui reports it on each platform).
    fn command_click() -> egui::Modifiers {
        egui::Modifiers {
            command: true,
            ..egui::Modifiers::NONE
        }
    }

    /// Auto Gain: a measured level below the 0 VU target raises the track's region gain by the
    /// difference, so the material sits at −18 dBFS; it rides the regions, not the fader.
    #[test]
    fn auto_gain_sets_the_region_gain_to_zero_vu() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        p.tracks[0].regions.push(crate::model::Region {
            name: "clip".into(),
            start_bar: 1.0,
            len_bars: 4.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            audio: None,
            params: crate::model::RegionParams {
                gain_db: 2.0,
                ..Default::default()
            },
        });
        let mut s = UiState::new();
        s.mixer.auto_hold_db = vec![-24.0, -30.0, -12.0];
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let r = rows_for(&p);
        let auto = pos2(strip_left_at(0) + 4.0 + (72.0 - 8.0) - 9.0, r.setting + 8.0);
        h.click(auto, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert!(auto_listening(&s.mixer, 0), "the press listens first");
        apply_auto_gain(&mut p, &mut s.mixer, 0, -24.0);
        // −24 dBFS measured, target −18: +6 dB of region gain on top of the region's own 2.
        assert!(
            (p.tracks[0].regions[0].params.gain_db - 8.0).abs() < 0.01,
            "region gain {}",
            p.tracks[0].regions[0].params.gain_db
        );
        assert_eq!(p.tracks[0].volume_db, 0.0, "the fader was not moved");
        assert_eq!(p.tracks[1].regions.len(), 0, "only that track changed");
    }

    /// The left of strip `n` as `show` places it (the tests do not scroll the Mixer).
    fn strip_left_at(n: usize) -> f32 {
        LABEL_W + 4.0 + n as f32 * (72.0 + GAP)
    }

    /// The strip's background, left of every control (where a click selects the strip).
    fn strip_body(n: usize) -> egui::Pos2 {
        pos2(strip_left_at(n) + 2.0, 420.0)
    }

    /// The fader cap's x in strip `n`.
    fn fader_x(n: usize) -> f32 {
        strip_left_at(n) + 4.0 + 22.0
    }

    /// The fader cap's y for `db` in the 700-point window the tests draw.
    fn fader_y(r: &Rows, db: f32) -> f32 {
        let top = r.fader_top + 8.0;
        let bottom = (700.0 - 2.0) - 44.0 - 22.0 - 6.0;
        bottom - db_to_frac(db) * (bottom - top)
    }

    fn rows_for(p: &Project) -> Rows {
        let keys: Vec<StripKey> = (0..p.tracks.len())
            .map(StripKey::Track)
            .chain([StripKey::StereoOut, StripKey::Master])
            .collect();
        rows(TOOLBAR_H, fx_rows_for(p, &keys), send_rows_for(p, &keys))
    }

    /// Whether a strip-wide ring in `colour` is painted around `strip`.
    fn has_ring(shapes: &[egui::Shape], strip: Rect, colour: Color32) -> bool {
        shapes.iter().any(|shape| match shape {
            egui::Shape::Rect(r) => {
                (r.rect.center() - strip.center()).length() < 0.5
                    && (r.rect.width() - strip.width()).abs() < 0.5
                    && r.stroke.width > 0.0
                    && r.stroke.color == colour
            }
            _ => false,
        })
    }

    fn strip_rect(n: usize) -> Rect {
        Rect::from_min_max(
            pos2(strip_left_at(n), TOOLBAR_H + 2.0),
            pos2(strip_left_at(n) + 72.0, 700.0 - 2.0),
        )
    }

    /// Where the fader cap of the first strip sits at `db`, and the rows of the mixer.
    fn fader_at(p: &Project, db: f32) -> egui::Pos2 {
        let keys: Vec<StripKey> = (0..p.tracks.len())
            .map(StripKey::Track)
            .chain([StripKey::StereoOut, StripKey::Master])
            .collect();
        let r = rows(TOOLBAR_H, fx_rows_for(p, &keys), send_rows_for(p, &keys));
        let strip_bottom = 700.0 - 2.0;
        let top = r.fader_top + 8.0;
        let bottom = strip_bottom - 44.0 - 22.0 - 6.0;
        let sx = LABEL_W + 4.0 + 4.0;
        pos2(sx + 22.0, bottom - db_to_frac(db) * (bottom - top))
    }

    fn run(h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState, n: usize) {
        for _ in 0..n {
            h.frame(vec![], |ui| show(ui, p, s, &Meters::default()));
        }
    }

    #[test]
    fn the_fader_moves_the_level_unless_the_strip_plays_its_automation() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        run(&mut h, &mut p, &mut s, 2);
        let cap = fader_at(&p, 0.0);
        let up = cap - vec2(0.0, 40.0);
        let frame = |h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState| {
            h.drag(
                &[cap, cap - vec2(0.0, 20.0), up],
                PointerButton::Primary,
                |ui| show(ui, p, s, &Meters::default()),
            )
        };
        frame(&mut h, &mut p, &mut s);
        assert!(p.tracks[0].volume_db > 0.5, "{}", p.tracks[0].volume_db);

        // Read mode with a lane: the fader shows the lane and cannot be moved.
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
        let cap = fader_at(&p, -6.0);
        h.drag(
            &[cap, cap - vec2(0.0, 40.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(p.tracks[0].volume_db, -6.0);

        // Touch: the same drag holds the control for its length and lets go after.
        p.tracks[0].auto.mode = AutoMode::Touch;
        h.press(cap, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(
            vec![egui::Event::PointerMoved(cap - vec2(0.0, 30.0))],
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Volume));
        assert!(p.tracks[0].volume_db > -6.0);
        h.release(cap - vec2(0.0, 30.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(p.tracks[0].auto.held, None);
    }

    #[test]
    fn sends_on_faders_set_the_send_to_the_bus_and_a_fader_at_the_bottom_takes_it_away() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        s.mixer.sends_on_faders = Some(2);
        run(&mut h, &mut p, &mut s, 2);
        let bottom = fader_at(&p, -60.0);
        let top = fader_at(&p, 0.0);
        h.drag(
            &[bottom, bottom - vec2(0.0, 20.0), top],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        let sends = &p.tracks[0].sends;
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].bus, Some(2));
        assert!(sends[0].level > 0.3, "{}", sends[0].level);
        // The track's own level was not touched.
        assert_eq!(p.tracks[0].volume_db, 0.0);
        // The conversions agree both ways, and the bottom of the scale removes the send.
        let mut list = vec![];
        set_send_level(&mut list, 3, 0.0);
        assert!((prowave_engine::send_gain(list[0].level) - 1.0).abs() < 0.01);
        set_send_level(&mut list, 3, -60.0);
        assert_eq!(list[0].level, 0.0);
        set_send_level(&mut list, 4, -60.0);
        assert_eq!(list.len(), 1, "nothing to add for a silent send");
    }

    #[test]
    fn a_fader_moves_its_whole_group_by_the_same_amount() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        // Track 0 (the instrument) and a new second track are one group; the aux is not.
        let second = p.add_track(TrackKind::Instrument);
        let g = p.add_group("Keys").unwrap_or(0);
        p.assign_group(0, Some(g));
        p.assign_group(second, Some(g));
        p.tracks[second].volume_db = -10.0;
        run(&mut h, &mut p, &mut s, 2);
        let cap = fader_at(&p, 0.0);
        let up = cap - vec2(0.0, 30.0);
        h.drag(
            &[cap, cap - vec2(0.0, 15.0), up],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        let moved = p.tracks[0].volume_db;
        assert!(moved > 0.5, "{moved}");
        assert!(
            (p.tracks[second].volume_db - (-10.0 + moved)).abs() < 0.01,
            "{} vs {}",
            p.tracks[second].volume_db,
            moved
        );
        assert_eq!(
            p.tracks[1].volume_db, 0.0,
            "the Aux strip is not in the group"
        );
        // With Volume off in the group the others stay.
        p.groups[g].volume = false;
        let cap = fader_at(&p, moved);
        let before = p.tracks[second].volume_db;
        h.drag(
            &[cap, cap + vec2(0.0, 10.0), cap + vec2(0.0, 20.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(p.tracks[0].volume_db < moved);
        assert_eq!(p.tracks[second].volume_db, before);
    }

    #[test]
    fn plug_ins_move_and_copy_like_logic_and_their_lanes_follow() {
        let mut p = mixer_project();
        let mut v = MixerView::default();
        for kind in [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb] {
            apply_insert(&mut p, &mut v, 0, 99, InsertAct::Add(Insert::new(kind)));
        }
        let kinds = |p: &Project, t: usize| {
            p.tracks[t]
                .inserts
                .iter()
                .map(|x| x.kind)
                .collect::<Vec<_>>()
        };
        // A lane on the compressor's first setting.
        let comp = AutoTarget::Fx { slot: 1, param: 0 };
        p.tracks[0].auto.set_point(comp, 1.0, 0.4);
        v.fx_window = Some((0, 1));
        // Drag the compressor below the reverb (drop before slot 3 = the end).
        assert_eq!(
            move_insert(&mut p, &mut v, (0, 1), (0, 3), false),
            Some((0, 2))
        );
        assert_eq!(
            kinds(&p, 0),
            [FxKind::ChannelEq, FxKind::Reverb, FxKind::Compressor]
        );
        assert_eq!(
            p.tracks[0]
                .auto
                .lane(AutoTarget::Fx { slot: 2, param: 0 })
                .len(),
            1,
            "lane went with it"
        );
        assert_eq!(v.fx_window, Some((0, 2)), "its window follows it");
        // Dropping it right next to itself leaves it there.
        assert_eq!(
            move_insert(&mut p, &mut v, (0, 2), (0, 2), false),
            Some((0, 2))
        );
        // Drag it to the top.
        move_insert(&mut p, &mut v, (0, 2), (0, 0), false);
        assert_eq!(
            kinds(&p, 0),
            [FxKind::Compressor, FxKind::ChannelEq, FxKind::Reverb]
        );
        assert_eq!(
            p.tracks[0]
                .auto
                .lane(AutoTarget::Fx { slot: 0, param: 0 })
                .len(),
            1
        );
        // Option-drag copies, to the same strip or to another one.
        move_insert(&mut p, &mut v, (0, 0), (0, 3), true);
        assert_eq!(kinds(&p, 0).len(), 4);
        assert_eq!(kinds(&p, 0)[3], FxKind::Compressor);
        if p.tracks.len() > 1 {
            move_insert(&mut p, &mut v, (0, 2), (1, 0), false);
            assert_eq!(kinds(&p, 1)[0], FxKind::Reverb);
            assert_eq!(
                kinds(&p, 0),
                [FxKind::Compressor, FxKind::ChannelEq, FxKind::Compressor]
            );
        }
    }

    /// The EQ slot used to be painted with no `ui.interact`, so clicking it did nothing at all.
    /// Logic's behaviour: the stock Channel EQ is inserted and its window opens.
    #[test]
    fn the_eq_slot_inserts_the_stock_channel_eq_and_opens_it() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let mut v = MixerView::default();
        open_or_insert(&mut p, &mut v, t, FxKind::ChannelEq);
        assert_eq!(p.tracks[t].inserts.len(), 1, "one Channel EQ inserted");
        assert_eq!(p.tracks[t].inserts[0].kind, FxKind::ChannelEq);
        assert_eq!(v.fx_window, Some((t, 0)), "and its window opened");
        // Clicking again opens the EQ that is there instead of stacking another one.
        open_or_insert(&mut p, &mut v, t, FxKind::ChannelEq);
        assert_eq!(p.tracks[t].inserts.len(), 1);
        // The Compressor slot under it behaves the same way.
        open_or_insert(&mut p, &mut v, t, FxKind::Compressor);
        assert_eq!(p.tracks[t].inserts.len(), 2);
        assert_eq!(p.tracks[t].inserts[1].kind, FxKind::Compressor);
        assert_eq!(v.fx_window, Some((t, 1)));
        open_or_insert(&mut p, &mut v, t, FxKind::Compressor);
        assert_eq!(p.tracks[t].inserts.len(), 2, "no duplicate compressor");
        // A strip whose Compressor slot holds one of the merged analog models opens that
        // model's window instead of stacking a digital Compressor on top of it.
        p.tracks[t].inserts[1] = Insert::new(FxKind::Fet76);
        open_or_insert(&mut p, &mut v, t, FxKind::Compressor);
        assert_eq!(p.tracks[t].inserts.len(), 2, "the FET 76 is the compressor");
        assert_eq!(v.fx_window, Some((t, 1)));
    }

    /// Q18: the Instrument slot has a power switch. Clicking it turns the instrument off
    /// without opening the menu, and its editor is refused while it is off.
    #[test]
    fn the_instrument_slots_power_switch_turns_it_off_and_opens_no_menu() {
        let mut p = Project::empty();
        let t = 0;
        p.selected_track = t;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        let slot = Rect::from_min_size(pos2(LABEL_W + 4.0 + 4.0, r.input), vec2(72.0 - 8.0, 16.0));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        // The power glyph is the first 14 points of the slot.
        let power = pos2(slot.left() + 7.0, slot.center().y);
        h.click(power, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        assert!(
            p.tracks[t].instrument_off,
            "the power switch turned the instrument off"
        );
        assert!(
            !egui::Popup::is_any_open(&h.ctx),
            "and the Instrument menu did not open"
        );
        // A second click turns it back on.
        h.click(power, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        assert!(!p.tracks[t].instrument_off, "and on again");
    }

    /// The Instrument slot's menu holds a search field. Clicking the field must not close the
    /// menu (Traven: "the whole window disappears when I try to use the search bar"), the field
    /// must keep the keyboard while the rows around it change, and the narrowed list is live.
    #[test]
    fn the_instrument_menu_keeps_its_search_field_open_and_narrows_live() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let instrument = |name: &str, vendor: &str| PluginInfo {
            format: Format::Clap,
            id: format!("org.test.{}", name.to_lowercase().replace(' ', "-")),
            name: name.to_string(),
            vendor: vendor.to_string(),
            path: "/plug-ins/instruments.clap".into(),
            instrument: true,
        };
        let _guard = install_catalog_for_menu_tests(vec![
            instrument("Zeta One", "Zeta Audio"),
            instrument("Zeta Two", "Zeta Audio"),
            instrument("Beta Pad", "Beta DSP"),
        ]);
        let mut p = Project::empty();
        // The empty project's first track is an instrument strip ("Inst 1"), and the first
        // strip of the Mixer is that track's.
        let t = 0;
        p.selected_track = t;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        // The first strip is the instrument track's: its Input row is the Instrument slot.
        let slot = Rect::from_min_size(pos2(LABEL_W + 4.0 + 4.0, r.input), vec2(72.0 - 8.0, 16.0));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        h.click(slot.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the Instrument menu opened"
        );
        let field = h
            .find_hint_rect("Search instruments")
            .expect("the Instrument menu holds its search field");
        h.click(field.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "clicking the search field closed the Instrument menu"
        );
        assert_eq!(
            h.ctx.memory(|m| m.focused()),
            Some(field.0),
            "the search field has the keyboard"
        );
        for c in ["z", "e", "t", "a"] {
            h.frame(vec![egui::Event::Text(c.to_string())], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        assert_eq!(
            s.mixer.instrument_search, "zeta",
            "every keystroke reached the field: the rows around it changed and the focus stayed"
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the search narrowed the list without closing the menu"
        );
        let result = h
            .find_label_rect("Zeta Two — Zeta Audio (CLAP)")
            .expect("the narrowed list shows the matching instrument");
        h.click(result.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            p.tracks[t].plugin_instrument.is_some(),
            "the matching instrument was chosen"
        );
        assert_eq!(p.tracks[t].instrument.as_deref(), Some("Zeta Two"));
    }

    /// Q10: an instrument installed as both an Audio Unit and a VST3 is **one** entry in the
    /// Instrument slot's menu, tagged with the format the menu will load; the switch at the
    /// foot of the menu lists every format when it is turned off, and a row loads the format
    /// its tag names.
    #[test]
    fn the_instrument_menu_lists_an_instrument_installed_twice_once() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        use crate::plugin_products::{prefs_for_tests, set_hide_duplicates, Prefs};
        let _prefs = prefs_for_tests(Prefs::default());
        let pad = |format: Format, id: &str| PluginInfo {
            format,
            id: id.to_string(),
            name: "Zeta Pad".to_string(),
            vendor: "Zeta Audio".to_string(),
            path: "/plug-ins/instruments.clap".into(),
            instrument: true,
        };
        let _guard = install_catalog_for_menu_tests(vec![
            pad(Format::AudioUnit, "au-zeta-pad"),
            pad(Format::Vst3, "vst-zeta-pad"),
        ]);
        let expected = if cfg!(target_os = "macos") {
            Format::AudioUnit
        } else {
            Format::Vst3
        };
        let other = if expected == Format::AudioUnit {
            Format::Vst3
        } else {
            Format::AudioUnit
        };
        let label = |format: Format| {
            format!(
                "Zeta Pad — Zeta Audio ({})",
                crate::plugin_products::tag(format)
            )
        };

        let mut p = Project::empty();
        let t = 0;
        p.selected_track = t;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        let slot = Rect::from_min_size(pos2(LABEL_W + 4.0 + 4.0, r.input), vec2(72.0 - 8.0, 16.0));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        h.click(slot.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the Instrument menu opened"
        );
        let field = h
            .find_hint_rect("Search instruments")
            .expect("the Instrument menu holds its search field");
        h.click(field.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for c in ["z", "e", "t", "a"] {
            h.frame(vec![egui::Event::Text(c.to_string())], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        assert!(
            h.find_label_rect(&label(expected)).is_some(),
            "the instrument is listed once, tagged with the format the menu loads"
        );
        assert!(
            h.find_label_rect(&label(other)).is_none(),
            "and not again in its other format"
        );

        // The switch at the foot of the Instrument menu is where he meets this list.
        let switch = h
            .find_label_rect("Hide duplicate plug-ins")
            .expect("the switch is in the Instrument menu");
        h.click(switch.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        let other_row = h
            .find_label_rect(&label(other))
            .expect("with the switch off the other format is listed too");
        h.click(other_row.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let chosen = p.tracks[t].plugin_instrument.expect("the instrument was chosen");
        assert_eq!(
            crate::hosted_plugins::info(chosen).map(|i| i.format),
            Some(other),
            "the row loaded the format its tag names"
        );
        set_hide_duplicates(true);
    }

    /// Q17: the slot menu's Disable takes the effect out of the sound and the slot keeps its
    /// place and settings; Enable puts it back. A disabled plug-in's window does not open.
    #[test]
    fn the_slot_menu_disables_and_enables_without_losing_the_slot() {
        let mut p = mixer_project();
        let mut v = MixerView::default();
        apply_insert(&mut p, &mut v, 0, 99, InsertAct::Add(Insert::new(FxKind::Fet76)));
        let opened = v.fx_window;
        let settings = p.tracks[0].inserts[0];
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Disable);
        assert!(p.tracks[0].inserts[0].disabled, "it is disabled");
        assert_eq!(
            v.fx_window, None,
            "its window closes: a disabled effect is not in memory"
        );
        assert_eq!(p.tracks[0].inserts.len(), 1, "the slot stays");
        assert_ne!(opened, None);

        // Its window would need it loaded: refused, with a reason on the status line.
        v.notice = None;
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Open);
        assert_eq!(v.fx_window, None, "a disabled effect does not open");
        assert!(v.notice.is_some(), "and the status line says why");

        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Disable);
        assert!(!p.tracks[0].inserts[0].disabled, "enabled again");
        assert_eq!(
            p.tracks[0].inserts[0].params, settings.params,
            "its settings came back untouched"
        );
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Open);
        assert_eq!(v.fx_window, Some((0, 0)), "and it opens again");
    }

    #[test]
    fn the_slot_menus_add_replace_move_bypass_and_remove_effects() {
        let mut p = mixer_project();
        let mut v = MixerView::default();
        for kind in [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb] {
            apply_insert(&mut p, &mut v, 0, 99, InsertAct::Add(Insert::new(kind)));
        }
        let kinds = |p: &Project| {
            p.tracks[0]
                .inserts
                .iter()
                .map(|x| x.kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(&p),
            [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb]
        );
        assert_eq!(v.fx_window, Some((0, 2)), "a new effect opens its window");
        apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(-1));
        assert_eq!(
            kinds(&p),
            [FxKind::ChannelEq, FxKind::Reverb, FxKind::Compressor]
        );
        assert_eq!(v.fx_window, Some((0, 1)), "the window follows its effect");
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Move(-1));
        apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(1));
        assert_eq!(kinds(&p).len(), 3, "moving past an end does nothing");
        apply_insert(&mut p, &mut v, 0, 1, InsertAct::Bypass);
        assert!(p.tracks[0].inserts[1].bypass);
        v.fx_window = None;
        apply_insert(
            &mut p,
            &mut v,
            0,
            1,
            InsertAct::Replace(Insert::new(FxKind::Delay)),
        );
        assert_eq!(p.tracks[0].inserts[1], Insert::new(FxKind::Delay));
        assert_eq!(
            v.fx_window,
            Some((0, 1)),
            "Q32: changing the plug-in in a slot opens its window"
        );
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
        assert_eq!(
            v.fx_window,
            Some((0, 0)),
            "the window moved up with the others"
        );
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
        assert_eq!(v.fx_window, None, "its effect is gone");
        apply_insert(&mut p, &mut v, 0, 5, InsertAct::Remove);
        apply_insert(&mut p, &mut v, 9, 0, InsertAct::Open);
        // Q12 raised the cap to 50: fill the strip to it, then one more must be refused.
        for _ in 0..prowave_engine::MAX_INSERTS {
            apply_insert(
                &mut p,
                &mut v,
                0,
                0,
                InsertAct::Add(Insert::new(FxKind::Chorus)),
            );
        }
        assert_eq!(p.tracks[0].inserts.len(), prowave_engine::MAX_INSERTS);
    }

    /// Q12: a strip takes 50 inserts; the rack keeps the strip on the panel and the wheel
    /// scrolls to the last one, which still opens its window (the rack is scrolled, not clipped).
    #[test]
    fn a_strip_takes_fifty_inserts_and_the_rack_scrolls_to_the_last() {
        let mut p = mixer_project();
        for k in 0..prowave_engine::MAX_INSERTS {
            let kind = if k % 2 == 0 {
                FxKind::ChannelEq
            } else {
                FxKind::Compressor
            };
            p.tracks[0].inserts.push(Insert::new(kind));
        }
        assert_eq!(
            p.tracks[0].inserts.len(),
            50,
            "the strip holds fifty inserts"
        );
        let cols = [StripKey::Track(0), StripKey::StereoOut];
        assert_eq!(
            fx_rows_for(&p, &cols),
            MAX_FX_ROWS,
            "the rack no longer grows the strip with every insert"
        );
        // The strip (eight rack rows, fader included) still fits the 700-point window.
        let mut s = UiState::new();
        assert!(
            min_panel_height(&p, &s.mixer) < 700.0,
            "fifty inserts left no room for the fader: {}",
            min_panel_height(&p, &s.mixer)
        );
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &cols), send_rows_for(&p, &cols));
        let rack = pos2(LABEL_W + 4.0 + 4.0 + 20.0, r.fx + 8.0);
        h.move_to(rack, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        for _ in 0..60 {
            h.frame(
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                }],
                |ui| show(ui, &mut p, &mut s, &Meters::default()),
            );
        }
        // The last visible row is insert 50 (index 49) once the rack is at its end.
        let last = pos2(
            LABEL_W + 4.0 + 4.0 + 20.0,
            r.fx + (MAX_FX_ROWS as f32 - 1.0) * 17.0 + 8.0,
        );
        h.click(last, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert_eq!(
            s.mixer.fx_window,
            Some((0, 49)),
            "the last insert was reached and opened"
        );
    }

    /// Q32: a filled insert slot's plain click opens the plug-in's window; the add/replace menu
    /// is Option-click and right-click (the chevron beside the name is the visible affordance).
    #[test]
    fn clicking_a_filled_insert_opens_its_window_and_option_click_opens_the_menu() {
        let mut p = mixer_project();
        p.tracks[0].inserts = vec![Insert::new(FxKind::ChannelEq)];
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        let slot = Rect::from_min_size(pos2(LABEL_W + 4.0 + 4.0, r.fx), vec2(72.0 - 8.0, 15.0));
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }

        h.click(slot.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(
            s.mixer.fx_window,
            Some((0, 0)),
            "a plain click opens the plug-in window"
        );
        assert!(
            !egui::Popup::is_any_open(&h.ctx),
            "a plain click does not open the insert menu"
        );

        // The menu is Option-click and right-click.
        s.mixer.fx_window = None;
        h.click_with(
            slot.center(),
            egui::Modifiers {
                alt: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "Option-click opens the insert menu"
        );
        assert_eq!(
            s.mixer.fx_window, None,
            "Option-click did not open the plug-in instead"
        );
        h.click(pos2(20.0, 20.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.right_click(slot.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "right-click opens the insert menu too"
        );
    }

    /// Q32: the hosted picker's change path opens the new plug-in's window.
    #[test]
    fn changing_an_insert_to_a_hosted_pick_opens_its_window() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let info = PluginInfo {
            format: Format::Clap,
            id: "org.test.replacer".into(),
            name: "Replacer".into(),
            vendor: "Test Audio".into(),
            path: "/plug-ins/replacer.clap".into(),
            instrument: false,
        };
        let _guard = install_catalog_for_menu_tests(vec![info.clone()]);
        let mut p = mixer_project();
        p.tracks[0].inserts = vec![Insert::new(FxKind::ChannelEq)];
        let mut v = MixerView::default();
        apply_insert(
            &mut p,
            &mut v,
            0,
            0,
            InsertAct::Replace(pick_insert(crate::plugin_picker::Pick::Hosted(info))),
        );
        assert_ne!(
            p.tracks[0].inserts[0].hosted, 0,
            "the hosted plug-in is in the slot"
        );
        assert_eq!(
            v.fx_window,
            Some((0, 0)),
            "the hosted plug-in's window opens when it replaces the effect"
        );
    }

    /// Q32: choosing an instrument through the Instrument slot's picker opens its editor. The
    /// plug-in may load later; the window request survives until it does.
    #[test]
    fn choosing_an_instrument_opens_its_editor() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let info = PluginInfo {
            format: Format::Clap,
            id: "org.test.picker-inst".into(),
            name: "Picker Inst".into(),
            vendor: "Test Audio".into(),
            path: "/plug-ins/picker.clap".into(),
            instrument: true,
        };
        let _guard = install_catalog_for_menu_tests(vec![info]);
        // The empty project's first track is an instrument strip.
        let mut p = Project::empty();
        p.selected_track = 0;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        let slot = Rect::from_min_size(pos2(LABEL_W + 4.0 + 4.0, r.input), vec2(72.0 - 8.0, 16.0));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        h.click(slot.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        }
        // Narrow the list, then pick the row.
        let field = h
            .find_hint_rect("Search instruments")
            .expect("the Instrument menu has its search field");
        h.click(field.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for c in "picker".chars() {
            h.frame(vec![egui::Event::Text(c.to_string())], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let row = h
            .find_label_rect("Picker Inst — Test Audio (CLAP)")
            .expect("the picker lists the instrument");
        h.click(row.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let plugin = p.tracks[0]
            .plugin_instrument
            .expect("the picker chose the instrument");
        assert_eq!(crate::hosted_plugins::name(plugin), "Picker Inst");
        assert!(
            crate::hosted_plugins::editor_pending(plugin),
            "the instrument's editor was asked for; it opens when the plug-in loads"
        );
    }

    /// Q32: opening a project must not open the insert windows it carries.
    #[test]
    fn opening_a_project_with_inserts_opens_no_plugin_windows() {
        let mut p = mixer_project();
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ];
        p.master_inserts = vec![Insert::new(FxKind::Reverb)];
        let (doc, _) = crate::project_io::to_doc(&p);
        let (mut loaded, _) = crate::project_io::from_doc(
            &doc,
            std::path::Path::new("/tmp"),
            &egui::Context::default(),
        );
        assert_eq!(loaded.tracks[0].inserts.len(), 2, "the inserts loaded");
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                show(ui, &mut loaded, &mut s, &Meters::default())
            });
        }
        assert_eq!(
            s.mixer.fx_window, None,
            "a project open leaves every insert window closed"
        );
    }

    #[test]
    fn the_stereo_out_strip_takes_the_audio_fx_menu_like_a_track() {
        let mut p = Project::empty();
        let mut v = MixerView::default();
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            0,
            InsertAct::Add(Insert::new(FxKind::Reverb)),
        );
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            1,
            InsertAct::Add(Insert::new(FxKind::Compressor)),
        );
        assert_eq!(p.master_inserts.len(), 2);
        assert!(p.tracks[0].inserts.is_empty(), "no track was touched");
        assert_eq!(
            v.fx_window,
            Some((MASTER_STRIP, 1)),
            "the new effect's window opens"
        );
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Bypass);
        assert!(p.master_inserts[0].bypass);
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Move(1));
        assert_eq!(p.master_inserts[1].kind, FxKind::Reverb);
        assert_eq!(
            v.fx_window,
            Some((MASTER_STRIP, 0)),
            "the window follows its effect"
        );
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            0,
            InsertAct::Replace(Insert::new(FxKind::Delay)),
        );
        assert_eq!(p.master_inserts[0], Insert::new(FxKind::Delay));
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Remove);
        assert_eq!(p.master_inserts.len(), 1);
        assert_eq!(
            fx_rows_for(&p, &[StripKey::StereoOut]),
            2,
            "one effect and an empty slot"
        );
    }

    #[test]
    fn rows_make_room_for_every_send_and_the_strip_draws_with_all_of_it() {
        let mut p = mixer_project();
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(1),
                level: 0.5,
                pre: true,
            },
            SendSlot {
                bus: Some(2),
                level: 0.7,
                pre: false,
            },
        ];
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ];
        p.tracks[0].auto.mode = AutoMode::Latch;
        p.tracks[0].auto.set_point(AutoTarget::Pan, 0.0, 0.5);
        let keys = [StripKey::Track(0), StripKey::Track(1)];
        assert_eq!(send_rows_for(&p, &keys), 3);
        assert_eq!(send_rows_for(&Project::empty(), &[StripKey::Track(0)]), 1);
        let r = rows(0.0, 3, 3);
        assert!(r.output - r.sends >= 3.0 * 17.0);
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let meters = Meters {
            tracks: vec![(0.5, 0.4), (0.0, 0.0)],
            track_rms: vec![(0.35, 0.3), (0.0, 0.0)],
            reduction: vec![6.0, 0.0],
            fx_input: vec![],
            master_reduction: 0.0,
            master_fx_input: 0.0,
            master: (0.3, 0.3),
        };
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
    }

    #[test]
    fn the_mixer_panel_keeps_a_whole_strip_visible_on_a_short_screen() {
        let mut p = mixer_project();
        let s = UiState::new();

        // A 768-point screen leaves about 600 points under the control bar. Half of it (288)
        // cut the fader off: only the Pan knob and the top of the fader showed (issue #36).
        let room = 600.0;
        let height = panel_height(room, &p, &s.mixer);
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(0.0, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        assert!(
            height - TOOLBAR_H - STRIP_FOOTER_H - r.fader_top >= MIN_FADER_H,
            "a {height}-point panel left no fader"
        );
        // It never takes more than the room there is, however short the window.
        assert!(panel_height(300.0, &p, &s.mixer) <= 300.0);
        // A tall window keeps the familiar half-the-room panel, 500 at most.
        assert_eq!(panel_height(2000.0, &p, &s.mixer), 500.0);
        // More sends make the strips taller, and the panel grows with them.
        let before = min_panel_height(&p, &s.mixer);
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(1),
                level: 0.5,
                pre: false,
            },
            SendSlot {
                bus: Some(2),
                level: 0.5,
                pre: false,
            },
        ];
        assert!(min_panel_height(&p, &s.mixer) > before);
    }

    /// The caption painted inside the strip's Compressor slot, or `None` when the slot is
    /// filled. The caption is painted ink, not a widget, so the test reads the shapes.
    fn painted_text(
        shapes: &[egui::Shape],
        text: &str,
        within: Rect,
    ) -> Option<egui::Pos2> {
        for shape in shapes {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text && within.contains(t.pos) => {
                    return Some(t.pos);
                }
                egui::Shape::Vec(inner) => {
                    if let Some(pos) = painted_text(inner, text, within) {
                        return Some(pos);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The slot under the EQ used to be blank, so nobody found the compressor there (Traven,
    /// 2026-11-23). It now says "Compressor" — translated, like the other empty-slot captions.
    #[test]
    fn the_empty_compressor_slot_says_compressor_in_the_interface_language() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 700.0);
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(TOOLBAR_H, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        // The first strip: 72 wide, 4 in from the strip column's left edge.
        let comp_row = Rect::from_min_size(
            pos2(LABEL_W + 4.0 + 4.0, r.comp),
            vec2(72.0 - 8.0, 16.0),
        );
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            painted_text(&shapes, "Compressor", comp_row).is_some(),
            "the empty Compressor slot has no caption"
        );
        // The same caption in the interface's language: German "Kompressor".
        crate::i18n::set(crate::i18n::Lang::De);
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        crate::i18n::set(crate::i18n::Lang::En);
        assert!(
            painted_text(&shapes, "Kompressor", comp_row).is_some(),
            "the Compressor caption is not translated"
        );
        // A strip whose slot is filled shows the plug-in's name instead, and no caption: here
        // the strip holds the merged Compressor's FET 76 model.
        p.tracks[0].inserts = vec![Insert::new(FxKind::Fet76)];
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            painted_text(&shapes, "FET 76", comp_row).is_some(),
            "a filled Compressor slot shows the model"
        );
        assert!(
            painted_text(&shapes, "Compressor", comp_row).is_none(),
            "the caption must not sit under a filled slot"
        );
    }

    /// The channel-format button at the foot of a strip: it says what the strip is, a click
    /// switches it, and the route the engine is sent follows (Q6's visible, changeable part).
    #[test]
    fn the_strip_footer_switches_the_channel_format_and_the_route_follows() {
        let mut p = mixer_project();
        let mut s = UiState::new();
        // The default face is Logic's symbol (Q14); this test checks the click and the words,
        // which the preference keeps for anyone who prefers them.
        s.mixer.format_symbols = false;
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        // Strip 0's format row: the strip spans y 0..698, the format row sits above M/S at
        // 636..652, four points in from the strip's left (68).
        let row = Rect::from_min_size(pos2(LABEL_W + 8.0, 636.0), vec2(64.0, 16.0));
        let button = row.center();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // It says what the strip is before any click.
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            painted_text(&shapes, "Stereo", row).is_some(),
            "the footer says the strip is stereo"
        );
        h.click(button, |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(
            p.tracks[0].format,
            Some(crate::channel_format::ChannelFormat::Mono),
            "the click chose Mono"
        );
        assert_eq!(
            p.tracks[0].channel_format(),
            Some(crate::channel_format::ChannelFormat::Mono)
        );
        assert_eq!(
            crate::engine_sync::route_of(&p, 0).format,
            crate::channel_format::ChannelFormat::Mono,
            "the route the engine is sent follows the button"
        );
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            painted_text(&shapes, "Mono", row).is_some(),
            "the footer now says Mono"
        );
        // And back to Stereo, so the button is not a one-way switch.
        h.click(button, |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(
            p.tracks[0].format,
            Some(crate::channel_format::ChannelFormat::Stereo)
        );
    }

    /// Q14: the footer draws Logic's channel-format symbol by default (two linked circles for
    /// stereo, one for mono), the preference switches to the words and back, and the tooltip
    /// names the format either way.
    #[test]
    fn the_format_footer_draws_logic_s_symbol_by_default() {
        let mut p = mixer_project();
        let mut s = UiState::new();
        s.mixer.format_symbols = true;
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let row = Rect::from_min_size(pos2(LABEL_W + 8.0, 636.0), vec2(64.0, 16.0));
        let button = row.center();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(
            circles_in(&shapes, row),
            2,
            "a stereo strip draws the two linked circles"
        );
        assert!(
            painted_text(&shapes, "Stereo", row).is_none(),
            "the default is the symbol, not the word"
        );
        // The tooltip names the format even when the button shows the symbol.
        assert!(format_tooltip(ChannelFormat::Stereo).contains("Stereo"));
        assert!(format_tooltip(ChannelFormat::Mono).contains("Mono"));
        // The preference asks for the words ...
        s.mixer.format_symbols = false;
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert!(
            painted_text(&shapes, "Stereo", row).is_some(),
            "with the preference off the footer says Stereo"
        );
        // ... and back to the symbol.
        s.mixer.format_symbols = true;
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(circles_in(&shapes, row), 2, "the symbol comes back");
        // A click switches to mono: one circle, not two.
        h.click(button, |ui| show(ui, &mut p, &mut s, &meters));
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(circles_in(&shapes, row), 1, "a mono strip draws one circle");
        assert!(format_tooltip(ChannelFormat::Mono).contains("Mono"));
    }

    /// The circles drawn inside `row`, including inside grouped shapes.
    fn circles_in(shapes: &[egui::Shape], row: Rect) -> usize {
        shapes
            .iter()
            .map(|shape| match shape {
                egui::Shape::Circle(c) if row.contains(c.center) => 1,
                egui::Shape::Vec(v) => circles_in(v, row),
                _ => 0,
            })
            .sum()
    }

    /// The Mixer panel can be dragged taller and shorter from its top edge, from a whole strip
    /// to the whole window, and the app keeps the height for the next session.
    #[test]
    fn the_mixer_panel_drags_taller_and_shorter_from_its_top_edge() {
        let mut p = mixer_project();
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 1200.0);
        let layout = |ui: &mut Ui, p: &mut Project, s: &mut UiState| {
            let room = ui.available_height();
            s.mixer.room = room;
            let height = panel_height(room, p, &s.mixer);
            egui::Panel::bottom("bottom")
                .exact_size(height)
                .frame(egui::Frame::new())
                .show(ui, |ui| show(ui, p, s, &meters));
        };
        for _ in 0..2 {
            h.frame(vec![], |ui| layout(ui, &mut p, &mut s));
        }
        let min = min_panel_height(&p, &s.mixer);
        let start = panel_height(1200.0, &p, &s.mixer);
        assert!(start > min, "the automatic panel is taller than a strip");
        // Grab the handle at the panel's top edge and pull it down: the panel gets that much
        // shorter. The pull stays above the whole-strip minimum (the format row made that
        // minimum taller by 18 points).
        let pull = 40.0;
        assert!(
            start - pull > min,
            "the {pull}-point pull stays above the minimum {min}"
        );
        let top = 1200.0 - start;
        let handle = pos2(500.0, top + 2.0);
        h.drag(
            &[
                handle,
                handle + vec2(0.0, pull / 2.0),
                handle + vec2(0.0, pull),
            ],
            PointerButton::Primary,
            |ui| layout(ui, &mut p, &mut s),
        );
        let after = s.mixer.height.expect("the drag sets a height");
        assert!(
            (after - (start - pull)).abs() <= 3.0,
            "dragged down {pull} from {start}: got {after}"
        );
        assert!(s.mixer.height_dirty, "the new height must be saved");
        // Pull it down much further: it stops at the shortest panel that shows a whole strip,
        // never cutting the faders off.
        let top = 1200.0 - after;
        let handle = pos2(500.0, top + 2.0);
        h.drag(
            &[handle, handle + vec2(0.0, 300.0)],
            PointerButton::Primary,
            |ui| layout(ui, &mut p, &mut s),
        );
        assert_eq!(s.mixer.height, Some(min), "the minimum is a whole strip");
        // Pull it up past the top: it stops at the whole window (the Tracks area is then gone).
        let top = 1200.0 - min;
        let handle = pos2(500.0, top + 2.0);
        h.drag(
            &[
                handle,
                handle - vec2(0.0, 400.0),
                handle - vec2(0.0, 900.0),
            ],
            PointerButton::Primary,
            |ui| layout(ui, &mut p, &mut s),
        );
        assert_eq!(
            s.mixer.height,
            Some(s.mixer.room),
            "the maximum is the whole window"
        );
        // Double-click the handle: back to the automatic height.
        let handle = pos2(500.0, 2.0);
        let click = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.frame(
            vec![egui::Event::PointerMoved(handle)],
            |ui| layout(ui, &mut p, &mut s),
        );
        h.frame(
            vec![click(handle, true), click(handle, false)],
            |ui| layout(ui, &mut p, &mut s),
        );
        h.frame(
            vec![click(handle, true), click(handle, false)],
            |ui| layout(ui, &mut p, &mut s),
        );
        assert_eq!(s.mixer.height, None, "double-click goes back to automatic");
    }

    /// The height the user dragged to is used by [`panel_height`], kept inside the whole
    /// strip's minimum and the room there is (a shorter window does not lose the panel off the
    /// bottom).
    #[test]
    fn a_saved_mixer_height_is_kept_inside_the_window() {
        let p = mixer_project();
        let mut v = MixerView::default();
        let min = min_panel_height(&p, &v);
        assert_eq!(panel_height(2000.0, &p, &v), 500.0, "automatic height");
        // A height between the minimum and the room is used as is.
        let room = 900.0;
        v.height = Some(700.0);
        assert_eq!(panel_height(room, &p, &v), 700.0);
        // Below the minimum: a whole strip still shows.
        v.height = Some(100.0);
        assert_eq!(panel_height(room, &p, &v), min);
        // Above the room: the panel cannot take more than the window has.
        v.height = Some(5000.0);
        assert_eq!(panel_height(room, &p, &v), room);
        // The window shrinks under the panel: it follows the room instead of hanging off it.
        assert_eq!(panel_height(300.0, &p, &v), 300.0);
        assert_eq!(panel_height(0.0, &p, &v), 0.0);
        // The full window is allowed: it leaves the Tracks area no room but is not clipped.
        assert_eq!(panel_height(1200.0, &p, &v), 1200.0);
    }

    /// The Mixer height survives a restart: `mixer.txt` holds one `height=` line, and a
    /// damaged file falls back to the automatic height.
    #[test]
    fn the_mixer_height_survives_a_restart() {
        use super::panel_prefs::PanelPrefs;
        let saved = PanelPrefs { height: Some(612.0) };
        assert_eq!(PanelPrefs::parse(&saved.to_text()), saved);
        let auto = PanelPrefs::default();
        assert_eq!(auto.to_text(), "", "automatic height saves no line");
        assert_eq!(PanelPrefs::parse(&auto.to_text()), auto);
        // Other lines are ignored, junk numbers are ignored, and an absurd one is clamped.
        assert_eq!(PanelPrefs::parse("height=480\nother=1\n"), PanelPrefs { height: Some(480.0) });
        assert_eq!(PanelPrefs::parse("height=abc\n"), PanelPrefs::default());
        assert_eq!(PanelPrefs::parse("height=-5\n"), PanelPrefs::default());
        assert_eq!(PanelPrefs::parse("height=NaN\n"), PanelPrefs::default());
        assert_eq!(
            PanelPrefs::parse("height=999999\n"),
            PanelPrefs { height: Some(super::panel_prefs::MAX_HEIGHT) }
        );
        assert_eq!(
            PanelPrefs::parse("height=1\n"),
            PanelPrefs { height: Some(super::panel_prefs::MIN_HEIGHT) }
        );
    }

    #[test]
    fn toolbar_groups_never_overlap_and_give_way_in_order() {
        // Wide panel: modes centred, every filter a button, Sends on Faders shown.
        let f = fit_toolbar(200.0, 1200.0, 2300.0, 520.0, 160.0);
        assert!(f.filters_inline && f.show_sends);
        assert_eq!(f.modes_left, 1200.0 - MODE_W / 2.0 + 60.0);

        // Narrower: the modes move left of the filters, Sends on Faders goes first, the
        // required Mute All / Solo All pair stays.
        let f = fit_toolbar(200.0, 700.0, 1100.0, 520.0, 160.0);
        assert!(f.filters_inline && !f.show_sends);
        assert!(f.modes_left + MODE_W + TOOLBAR_GAP <= 1100.0 - 520.0);
        assert!(f.modes_left >= 200.0 + 160.0 + TOOLBAR_GAP);

        // Narrower still: the filters fold into one menu.
        let f = fit_toolbar(200.0, 500.0, 700.0, 520.0, 160.0);
        assert!(!f.filters_inline);
        assert!(f.modes_left >= 200.0 + 160.0 + TOOLBAR_GAP);
        assert!(f.modes_left + MODE_W + TOOLBAR_GAP <= 700.0 - FILTER_MENU_W);
    }

    /// The accent fill at `at`, if a filled rect there says the button is lit.
    fn fill_at(shapes: &[egui::Shape], at: egui::Pos2) -> Option<Color32> {
        let mut smallest: Option<(f32, Color32)> = None;
        for shape in shapes {
            if let egui::Shape::Rect(r) = shape {
                if r.rect.contains(at) && r.fill.a() > 0 {
                    let area = r.rect.width() * r.rect.height();
                    if smallest.is_none_or(|(a, _)| area < a) {
                        smallest = Some((area, r.fill));
                    }
                }
            }
        }
        smallest.map(|(_, c)| c)
    }

    /// Q29: both buttons are in the toolbar and read as on (the accent fill) only while on.
    #[test]
    fn the_toolbar_mute_all_and_solo_all_lit_while_they_are_on() {
        let mut p = mixer_project();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        run(&mut h, &mut p, &mut s, 3);
        let mute = h
            .find_label_rect("Mute All")
            .expect("the toolbar has Mute All");
        let solo = h
            .find_label_rect("Solo All")
            .expect("the toolbar has Solo All");
        let accent = palette::palette().accent;
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert_ne!(
            fill_at(&shapes, mute.1.center()),
            Some(accent),
            "Mute All starts off"
        );
        assert_ne!(
            fill_at(&shapes, solo.1.center()),
            Some(accent),
            "Solo All starts off"
        );

        h.click(mute.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(s.mixer.all.mute_all, "Mute All is on");
        assert!(p.tracks.iter().all(|t| t.mute), "every strip is muted");
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert_eq!(
            fill_at(&shapes, mute.1.center()),
            Some(accent),
            "Mute All reads as on"
        );

        h.click(solo.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            s.mixer.all.solo_all && !s.mixer.all.mute_all,
            "Solo All took over from Mute All"
        );
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert_eq!(
            fill_at(&shapes, solo.1.center()),
            Some(accent),
            "Solo All reads as on"
        );
        assert_ne!(
            fill_at(&shapes, mute.1.center()),
            Some(accent),
            "Mute All reads as released"
        );
    }

    /// Q29: Mute All puts every strip's mute back on release (a blanket unmute would be wrong)
    /// and a strip the user changed while it was on keeps that change.
    #[test]
    fn mute_all_restores_the_previous_mutes_and_keeps_one_changed_meanwhile() {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Audio);
        }
        p.tracks[0].mute = true;
        p.tracks[1].mute = true;
        let mut all = AllStrips::default();
        all.toggle_mute_all(&mut p);
        assert!(all.mute_all);
        assert!(
            p.tracks.iter().all(|t| t.mute),
            "Mute All silences every strip"
        );
        // Not a blanket unmute: the strip the user clears while it is on is the new pattern,
        // and the other previously muted strip comes back muted.
        p.tracks[0].mute = false;
        all.toggle_mute_all(&mut p);
        assert!(!all.mute_all);
        assert_eq!(
            p.tracks.iter().map(|t| t.mute).collect::<Vec<_>>(),
            vec![false, true, false]
        );
    }

    /// Q29's acceptance case: Solo All alone is not enough, because the engine lets a mute win
    /// over another strip's solo; Solo All clears the mutes so everything is audible, and its
    /// release restores the solos and mutes, keeping changes made while it was on.
    #[test]
    fn solo_all_makes_everything_audible_and_restores_the_pattern_after_it() {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..4 {
            p.add_track(TrackKind::Audio);
        }
        p.tracks[0].mute = true; // a muted strip: a naive Solo All would leave it silent
        p.tracks[2].solo = true; // a solo to restore
        p.tracks[3].solo = true; // a solo the user will change while Solo All is on
        let mut all = AllStrips::default();
        // The naive implementation: every solo, mutes untouched. The engine's audibility rule
        // (`!mute && (!any_solo || solo)`) then keeps strip 0 silent.
        let mut naive = p.clone();
        for t in &mut naive.tracks {
            t.solo = true;
        }
        assert!(
            naive.track_mix_of(0).1,
            "a mute wins over the solo, so soloing alone is not enough"
        );

        all.toggle_solo_all(&mut p);
        assert!(all.solo_all);
        for i in 0..4 {
            let (_, mute, solo) = p.track_mix_of(i);
            assert!(!mute, "strip {i} is still muted under Solo All");
            assert!(solo, "strip {i} is not soloed");
            assert!(!crate::tracks_area::silenced_by_solo(&p, i));
        }
        // A strip toggled while Solo All is on is the new pattern, not lost on release.
        p.tracks[3].solo = false; // was soloed before, too
        p.tracks[1].mute = true; // was not muted before
        all.toggle_solo_all(&mut p);
        assert!(!all.solo_all);
        assert_eq!(
            p.tracks.iter().map(|t| t.solo).collect::<Vec<_>>(),
            vec![false, false, true, false],
            "2 returns to its solo; 3 keeps the change made while it was on"
        );
        assert_eq!(
            p.tracks.iter().map(|t| t.mute).collect::<Vec<_>>(),
            vec![true, true, false, false],
            "0 returns to its mute; 1 keeps the mute set while Solo All was on"
        );
    }

    /// Q23: Cmd-click adds and drops strips, Shift-click takes the range, and the multi-chosen
    /// strips are visibly ringed without replacing the single strip the Inspector follows.
    #[test]
    fn cmd_click_adds_and_drops_and_shift_click_takes_the_range() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);

        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(s.mixer.selected_strips, vec![0, 1, 2]);
        assert_eq!(p.selected_track, 2, "the Inspector follows the last click");

        // The focused strip keeps its accent ring; the others read as chosen with a dimmer one.
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert!(
            has_ring(
                &shapes,
                strip_rect(1),
                palette::palette().accent.gamma_multiply(0.55)
            ),
            "a chosen strip is ringed"
        );
        assert!(
            has_ring(&shapes, strip_rect(2), palette::palette().accent),
            "the focused strip keeps the accent ring"
        );

        // Cmd-click drops one; dropping the focused strip moves the focus to another chosen one.
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(s.mixer.selected_strips, vec![0, 2]);
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(
            s.mixer.selected_strips,
            vec![0],
            "the focused strip was dropped"
        );
        assert_eq!(
            p.selected_track, 0,
            "the Inspector moved to the chosen strip"
        );

        // Shift-click takes the range from the anchor (the last plain click).
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(
            strip_body(2),
            egui::Modifiers {
                shift: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(
            s.mixer.selected_strips,
            vec![0, 1, 2],
            "the range is chosen"
        );
        assert_eq!(p.selected_track, 2);
    }

    /// Q23's main case: three strips selected, a 6 dB fader drag on one moves all three by
    /// 6 dB and keeps their offsets.
    #[test]
    fn three_selected_strips_move_together_and_keep_their_offsets() {
        let mut p = three_strips([-20.0, -10.0, 0.0]);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(s.mixer.selected_strips, vec![0, 1, 2]);

        let r = rows_for(&p);
        let x = fader_x(0);
        let y0 = fader_y(&r, -20.0);
        let y1 = fader_y(&r, -14.0);
        h.drag(
            &[pos2(x, y0), pos2(x, (y0 + y1) / 2.0), pos2(x, y1)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            (p.tracks[0].volume_db - -14.0).abs() < 0.05,
            "{}",
            p.tracks[0].volume_db
        );
        assert!(
            (p.tracks[1].volume_db - -4.0).abs() < 0.05,
            "{}",
            p.tracks[1].volume_db
        );
        assert!(
            (p.tracks[2].volume_db - 6.0).abs() < 0.05,
            "{}",
            p.tracks[2].volume_db
        );
    }

    /// Q23: a selected strip that reaches its limit stops there while the others keep moving.
    #[test]
    fn a_clamped_strip_stops_at_its_limit_while_the_others_continue() {
        let mut p = three_strips([0.0, -10.0, -20.0]);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });

        let r = rows_for(&p);
        let x = fader_x(0);
        let y0 = fader_y(&r, 0.0);
        let y1 = fader_y(&r, 6.0);
        h.drag(
            &[pos2(x, y0), pos2(x, (y0 + y1) / 2.0), pos2(x, y1)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            (p.tracks[0].volume_db - 6.0).abs() < 0.05,
            "the grabbed strip stopped at its top: {}",
            p.tracks[0].volume_db
        );
        assert!(
            (p.tracks[1].volume_db - -4.0).abs() < 0.05,
            "the others kept moving: {}",
            p.tracks[1].volume_db
        );
        assert!(
            (p.tracks[2].volume_db - -14.0).abs() < 0.05,
            "{}",
            p.tracks[2].volume_db
        );
    }

    /// Q23: a strip deselected during the drag is let go: it stops moving and the others go on.
    #[test]
    fn a_strip_deselected_during_the_drag_is_released() {
        let mut p = three_strips([-20.0, -10.0, 0.0]);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });

        let r = rows_for(&p);
        let x = fader_x(0);
        let y0 = fader_y(&r, -20.0);
        let mid = fader_y(&r, -17.0);
        let end = fader_y(&r, -14.0);
        h.press(pos2(x, y0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(vec![Event::PointerMoved(pos2(x, mid))], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let stopped_at = p.tracks[2].volume_db;
        assert!(
            (stopped_at - 3.0).abs() < 0.2,
            "strip 2 moved with the group until it was released: {stopped_at}"
        );
        s.mixer.selected_strips.retain(|&j| j != 2);
        h.frame(vec![Event::PointerMoved(pos2(x, end))], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.release(pos2(x, end), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            (p.tracks[2].volume_db - stopped_at).abs() < 1e-6,
            "the released strip did not move further: {} vs {stopped_at}",
            p.tracks[2].volume_db
        );
        assert!(
            (p.tracks[0].volume_db - -14.0).abs() < 0.05,
            "the others went on: {}",
            p.tracks[0].volume_db
        );
    }

    /// Q23: pan is dragged the same relative way across the selection.
    #[test]
    fn a_selected_pan_knob_moves_every_selected_strip() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        p.tracks[0].pan = 0.0;
        p.tracks[1].pan = 0.5;
        p.tracks[2].pan = -0.5;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });

        let r = rows_for(&p);
        let x = strip_left_at(0) + 36.0;
        let y = r.pan + 12.0;
        h.drag(
            &[pos2(x, y), pos2(x, y - 10.0), pos2(x, y - 20.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!((p.tracks[0].pan - 0.2).abs() < 0.01, "{}", p.tracks[0].pan);
        assert!((p.tracks[1].pan - 0.7).abs() < 0.01, "{}", p.tracks[1].pan);
        assert!((p.tracks[2].pan - -0.3).abs() < 0.01, "{}", p.tracks[2].pan);
    }

    /// Q23: a send level is dragged the same relative way; a strip without that send slot is
    /// skipped silently.
    #[test]
    fn a_selected_send_level_knob_moves_every_selected_strip() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        for (k, level) in [0.2, 0.5, 0.8].iter().enumerate() {
            p.tracks[k].sends = vec![SendSlot {
                bus: Some(1),
                level: *level,
                pre: false,
            }];
        }
        // Strip 2 has no send in slot 0 after all: it must be skipped, not made one.
        p.tracks[2].sends.clear();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });

        let r = rows_for(&p);
        let x = strip_left_at(0) + 60.0;
        let y = r.sends + 8.0;
        h.drag(
            &[pos2(x, y), pos2(x, y - 12.0), pos2(x, y - 24.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            (p.tracks[0].sends[0].level - 0.44).abs() < 0.02,
            "{}",
            p.tracks[0].sends[0].level
        );
        assert!(
            (p.tracks[1].sends[0].level - 0.74).abs() < 0.02,
            "{}",
            p.tracks[1].sends[0].level
        );
        assert!(p.tracks[2].sends.is_empty(), "no send was invented");
    }

    /// Q23: a muted strip and a frozen strip are skipped silently by the drag, and the strips
    /// that can move still do.
    #[test]
    fn a_multi_drag_skips_muted_and_frozen_strips() {
        let mut p = Project::empty();
        p.tracks.clear();
        for level in [-20.0, -10.0, 0.0, 0.0] {
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].volume_db = level;
        }
        p.selected_track = 0;
        p.tracks[1].mute = true;
        p.tracks[2].freeze = Some(crate::model::Freeze {
            mode: crate::model::FreezeMode::SourceOnly,
            file: prowave_engine::AudioFile {
                path: "frozen.wav".into(),
                sample_rate: 44_100,
                frames: 1,
                channels: 2,
            },
            fingerprint: 0,
            start_beat: 0.0,
            len_beats: 1.0,
            latency_frames: 0,
        });
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        for n in 0..4 {
            let modifiers = if n == 0 {
                egui::Modifiers::NONE
            } else {
                command_click()
            };
            h.click_with(strip_body(n), modifiers, |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        assert_eq!(s.mixer.selected_strips, vec![0, 1, 2, 3]);

        let r = rows_for(&p);
        let x = fader_x(0);
        let y0 = fader_y(&r, -20.0);
        let y1 = fader_y(&r, -14.0);
        h.drag(
            &[pos2(x, y0), pos2(x, (y0 + y1) / 2.0), pos2(x, y1)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            (p.tracks[0].volume_db - -14.0).abs() < 0.05,
            "{}",
            p.tracks[0].volume_db
        );
        assert_eq!(p.tracks[1].volume_db, -10.0, "the muted strip was skipped");
        assert_eq!(p.tracks[2].volume_db, 0.0, "the frozen strip was skipped");
        assert!(
            (p.tracks[3].volume_db - 6.0).abs() < 0.05,
            "the other strip moved: {}",
            p.tracks[3].volume_db
        );
    }

    /// Q23: the whole gesture is one undo step, not one per strip.
    #[test]
    fn one_undo_step_restores_the_whole_multi_drag() {
        let mut p = three_strips([-20.0, -10.0, 0.0]);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        h.click(strip_body(0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(1), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.click_with(strip_body(2), command_click(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let before: Vec<f32> = p.tracks.iter().map(|t| t.volume_db).collect();
        let mut history = crate::undo::History::new(&p);

        let r = rows_for(&p);
        let x = fader_x(0);
        let y0 = fader_y(&r, -20.0);
        let y1 = fader_y(&r, -14.0);
        h.drag(
            &[pos2(x, y0), pos2(x, (y0 + y1) / 2.0), pos2(x, y1)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(history.record(&p), "the drag is one edit");
        assert_eq!(
            history.depths().0,
            1,
            "one undo step for the whole multi-strip gesture"
        );
        assert!(history.undo(&mut p));
        assert_eq!(
            p.tracks.iter().map(|t| t.volume_db).collect::<Vec<_>>(),
            before,
            "one undo restored all three strips"
        );
    }

    /// The strip's name plate, as `show` places it in the 700-point test window.
    fn name_plate(n: usize) -> Rect {
        Rect::from_min_max(
            pos2(strip_left_at(n), 700.0 - 2.0 - 22.0),
            pos2(strip_left_at(n) + 72.0, 700.0 - 2.0),
        )
    }

    /// The Q35 insertion line: a 2-point accent bar between the strips.
    fn has_strip_drop_line(shapes: &[egui::Shape]) -> bool {
        shapes.iter().any(|shape| match shape {
            egui::Shape::Rect(r) => {
                (r.rect.width() - 2.0).abs() < 0.6 && r.fill == Color32::from_rgb(0x7e, 0xf0, 0xc0)
            }
            egui::Shape::Vec(v) => has_strip_drop_line(v),
            _ => false,
        })
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Q35: double-click, type, Enter renames the track in the Mixer, and the arrange header and
    /// Inspector show it at once. Escape leaves the name alone.
    #[test]
    fn renaming_from_the_mixer_reaches_the_arrange_and_the_inspector() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            p.tracks[i].name = (*name).into();
        }
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let at = name_plate(0).center();
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 1);
        assert!(
            s.mixer.track_rename.is_some(),
            "double-clicking the strip name opens the field"
        );
        h.frame(vec![Event::Text("Lead Vox".into())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(vec![key(egui::Key::Enter)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(s.mixer.track_rename.is_none(), "Enter closes the field");

        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut p, &mut s, &Meters::default()));
        let everywhere = Rect::from_min_max(pos2(-1000.0, -1000.0), pos2(3000.0, 3000.0));
        assert!(
            painted_text(&shapes, "Lead Vox", name_plate(0)).is_some(),
            "the Mixer strip shows the new name"
        );

        let mut ah = crate::ui_test::Harness::new(1200.0, 700.0);
        for _ in 0..2 {
            ah.frame(vec![], |ui| {
                crate::tracks_area::show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let shapes = ah.frame_shapes(vec![], |ui| {
            crate::tracks_area::show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            painted_text(&shapes, "Lead Vox", everywhere).is_some(),
            "the arrange header shows the new name"
        );

        let mut ih = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..2 {
            ih.frame(vec![], |ui| {
                crate::inspector::show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let shapes = ih.frame_shapes(vec![], |ui| {
            crate::inspector::show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            painted_text(&shapes, "Lead Vox", everywhere).is_some(),
            "the Inspector shows the new name"
        );

        // Escape: type something else, then Escape leaves the name where it was.
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 1);
        h.frame(vec![Event::Text("Wrong".into())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(vec![key(egui::Key::Escape)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(p.tracks[0].name, "Lead Vox", "Escape changed nothing");
        assert!(s.mixer.track_rename.is_none(), "Escape closes the field");
    }

    /// Every strip moves, not only the tracks: the Bus/Aux strip and the Stereo Out are
    /// dragged into the Mixer's own order, and the arrangement is left alone (an Aux has no
    /// place in the arrange list to move to).
    #[test]
    fn a_bus_strip_and_the_stereo_out_can_be_dragged_anywhere() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            p.tracks[i].name = (*name).into();
        }
        // A Bus strip after the tracks, and the Stereo Out after it: indices 3 and 4.
        let bus = p.add_track(TrackKind::Aux);
        p.tracks[bus].name = "Bus 1".into();
        p.tracks[bus].aux_bus = 3;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(
            p.mixer_slots()[3],
            crate::model::MixerSlot::Track(3),
            "the Bus strip is drawn after the tracks"
        );

        // Drag the Bus strip to the front: it is the Mixer's first strip now, and the
        // arrangement's tracks are exactly as they were.
        let start = name_plate(3).center();
        let end = pos2(strip_left_at(0) + 2.0, start.y);
        h.press(start, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(vec![Event::PointerMoved(end)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.release(end, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(p.mixer_slots()[0], crate::model::MixerSlot::Track(3));
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "Bus 1"], "the arrange order is untouched");

        // And the Stereo Out, dragged between the two.
        let out_at = p
            .mixer_slots()
            .iter()
            .position(|s| *s == crate::model::MixerSlot::StereoOut)
            .unwrap();
        let start = name_plate(out_at).center();
        let end = pos2(strip_left_at(1) + 2.0, start.y);
        h.press(start, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(vec![Event::PointerMoved(end)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.release(end, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(
            p.mixer_slots()[1],
            crate::model::MixerSlot::StereoOut,
            "the Stereo Out moved, and the order kept it"
        );
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "Bus 1"], "still untouched");
    }

    /// Q35: the name change is one undo step.
    #[test]
    fn one_undo_restores_a_track_name() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        p.tracks[0].name = "A".into();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let at = name_plate(0).center();
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        h.click(at, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 1);
        h.frame(vec![Event::Text("Lead Vox".into())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let mut history = crate::undo::History::new(&p);
        h.frame(vec![key(egui::Key::Enter)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(history.record(&p), "the name is one edit");
        assert_eq!(history.depths().0, 1, "one undo step");
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].name, "A", "one undo restored the name");
    }

    /// Q35: dragging a strip by its name past two others moves the track (not a rename), the
    /// arrange order follows, and one undo restores it.
    #[test]
    fn dragging_a_strip_by_its_name_reorders_the_track() {
        let mut p = three_strips([0.0, 0.0, 0.0]);
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            p.tracks[i].name = (*name).into();
        }
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let mut history = crate::undo::History::new(&p);
        let start = name_plate(0).center();
        let end = pos2(strip_left_at(0) + 3.0 * (72.0 + GAP) + 2.0, start.y);
        let mid = pos2((start.x + end.x) / 2.0, start.y);
        h.press(start, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let shapes = h.frame_shapes(vec![Event::PointerMoved(mid)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert!(
            has_strip_drop_line(&shapes),
            "the insertion line is drawn while the strip is dragged"
        );
        h.frame(vec![Event::PointerMoved(end)], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.release(end, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "A"], "the dragged track moved to the end");
        assert!(
            s.mixer.track_rename.is_none(),
            "a drag on the name did not open the editor"
        );

        // The Mixer's order and the arrange area both come from p.tracks.
        let keys = strip_keys(&p, &s.mixer);
        let mixer_names: Vec<&str> = keys
            .iter()
            .filter_map(|k| match k {
                StripKey::Track(i) => Some(p.tracks[*i].name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(mixer_names, ["B", "C", "A"]);
        let mut ah = crate::ui_test::Harness::new(1200.0, 700.0);
        for _ in 0..2 {
            ah.frame(vec![], |ui| {
                crate::tracks_area::show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let shapes = ah.frame_shapes(vec![], |ui| {
            crate::tracks_area::show(ui, &mut p, &mut s, &Meters::default())
        });
        let everywhere = Rect::from_min_max(pos2(-1000.0, -1000.0), pos2(3000.0, 3000.0));
        let y = |name: &str| {
            painted_text(&shapes, name, everywhere)
                .unwrap_or_else(|| panic!("the arrange header shows {name}"))
                .y
        };
        assert!(
            y("B") < y("C") && y("C") < y("A"),
            "the arrange headers are in the new order"
        );

        assert!(history.record(&p));
        assert_eq!(history.depths().0, 1, "one undo step for the drag");
        assert!(history.undo(&mut p));
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"], "one undo restored the order");
    }

    /// Q35: a child remains under its stack's parent; dragging it out does not split the stack.
    #[test]
    fn dragging_a_stack_member_stays_inside_its_stack() {
        let mut p = Project::empty();
        p.tracks.clear();
        for name in ["A", "B", "C"] {
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].name = name.into();
        }
        p.create_track_stack(&[0, 1], false)
            .expect("a folder stack");
        let parent = p.tracks.iter().position(|t| t.is_stack_parent()).unwrap();
        let end = p.folder_end(parent);
        assert_eq!(end - parent, 3, "the parent and its two children");
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);

        // Child A is the first strip; drag it past the last track.
        let start = pos2(strip_left_at(0) + 2.0, 420.0);
        let end_x = strip_left_at(0) + 3.0 * (72.0 + GAP) + 2.0;
        h.drag(
            &[
                start,
                pos2((start.x + end_x) / 2.0, 420.0),
                pos2(end_x, 420.0),
            ],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(
            p.folder_end(parent),
            end,
            "the stack still has the same block"
        );
        assert!(
            p.tracks[parent + 1..end].iter().all(|t| t.indent == 1),
            "both children are still under the parent"
        );
    }

    /// Q29: the two buttons cannot both own the strips' mute/solo state; pressing one releases
    /// the other first, so Solo All pressed while Mute All is on still makes everything audible.
    #[test]
    fn mute_all_and_solo_all_release_each_other() {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Audio);
        }
        p.tracks[0].mute = true;
        p.tracks[1].solo = true;
        let mut all = AllStrips::default();
        all.toggle_mute_all(&mut p);
        assert!(p.tracks.iter().all(|t| t.mute));
        all.toggle_solo_all(&mut p);
        assert!(all.solo_all && !all.mute_all, "Solo All released Mute All");
        for i in 0..3 {
            let (_, mute, solo) = p.track_mix_of(i);
            assert!(!mute && solo, "strip {i} is audible");
        }
        all.toggle_mute_all(&mut p);
        assert!(all.mute_all && !all.solo_all, "Mute All released Solo All");
        assert!(p.tracks.iter().all(|t| t.mute));
        // Releasing Mute All puts back the solo pattern Solo All had restored.
        all.toggle_mute_all(&mut p);
        assert!(!all.mute_all);
        assert!(p.tracks[1].solo, "the solo that was set before is back");
        assert!(p.tracks[0].mute, "the mute that was set before is back");
    }

    #[test]
    fn strips_follow_the_filter_buttons_and_folders_have_none() {
        let all = [true; 8];
        let mut only_aux = [false; 8];
        only_aux[2] = true;
        assert!(strip_visible(TrackKind::Aux, &all));
        assert!(strip_visible(TrackKind::Aux, &only_aux));
        assert!(!strip_visible(TrackKind::Audio, &only_aux));
        assert!(!strip_visible(TrackKind::Instrument, &only_aux));
        assert!(!strip_visible(TrackKind::Aux, &[false; 8]));
        assert!(
            !strip_visible(TrackKind::Folder, &all),
            "a folder has no channel strip"
        );
    }

    #[test]
    /// A disabled plug-in has to read as disabled at a glance. In the coloured mixer every
    /// plug-in slot was painted the track colour, so the disabled slot's grey (and a bypassed
    /// one's) never appeared — colour strips are on by default in the Black palette.
    #[test]
    fn a_disabled_slot_stays_grey_in_the_coloured_mixer() {
        let track = Color32::from_rgb(0x4e, 0xb0, 0x4a);
        STRIP_TINT.with(|c| c.set(Some(track)));
        let mut h = crate::ui_test::Harness::new(400.0, 300.0);
        let slot_rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(72.0, 16.0));
        let shapes = h.frame_shapes(vec![], |ui| {
            let g = ui.painter().clone();
            // On: the coloured mixer's tint, as before.
            slot_shaded(&g, slot_rect, "FET 76", plugin_blue(), Color32::WHITE, true);
            // Bypassed: grey, whatever the strip's colour is.
            let off = slot_rect.translate(vec2(0.0, 24.0));
            slot_shaded(&g, off, "FET 76", PLUGIN_OFF, Color32::WHITE, false);
            // Disabled: the darker grey of a plug-in that is not in memory.
            let disabled = slot_rect.translate(vec2(0.0, 48.0));
            slot_shaded(&g, disabled, "FET 76", PLUGIN_DISABLED, Color32::WHITE, false);
        });
        assert_eq!(
            fill_at(&shapes, slot_rect.center()),
            Some(alpha(track, 30)),
            "a running plug-in keeps the strip's colour"
        );
        assert_eq!(
            fill_at(&shapes, slot_rect.translate(vec2(0.0, 24.0)).center()),
            Some(PLUGIN_OFF),
            "a bypassed one is grey, not the track colour"
        );
        assert_eq!(
            fill_at(&shapes, slot_rect.translate(vec2(0.0, 48.0)).center()),
            Some(PLUGIN_DISABLED),
            "a disabled one is the darker grey"
        );
        STRIP_TINT.with(|c| c.set(None));
    }

    fn a_plug_in_that_is_not_installed_is_orange_unless_it_is_silent() {
        assert_eq!(insert_fill(false, false, false), plugin_blue());
        assert_eq!(insert_fill(false, true, false), PLUGIN_NOT_FOUND);
        assert_eq!(
            (
                PLUGIN_NOT_FOUND.r(),
                PLUGIN_NOT_FOUND.g(),
                PLUGIN_NOT_FOUND.b()
            ),
            (0xe0, 0x8a, 0x1c)
        );
        assert_eq!(insert_fill(true, true, false), PLUGIN_OFF, "bypass wins");
        assert_eq!(insert_fill(true, false, false), PLUGIN_OFF);
        assert_eq!(
            insert_fill(true, false, true),
            PLUGIN_DISABLED,
            "disabled is its own, darker state"
        );
        assert_eq!(insert_fill(false, false, true), PLUGIN_DISABLED);
    }
}
/// A parameter whose name looks like a meter but never moves is a switch, not a meter: the
/// 2A-style leveler showed full reduction at idle because of exactly that. A meter that
/// moves, reads.
#[test]
fn a_stuck_reduction_parameter_is_not_a_meter() {
    let mut switch = ReductionTrack::default();
    // Stuck at full scale, as a mode switch is.
    for _ in 0..5 {
        assert_eq!(reduction_from(&mut switch, 1.0), None);
    }
    // One that keeps moving becomes a meter, scaled to 30 dB full scale.
    let mut meter = ReductionTrack::default();
    assert_eq!(reduction_from(&mut meter, 0.0), None);
    reduction_from(&mut meter, 0.5);
    reduction_from(&mut meter, 0.25);
    let db = reduction_from(&mut meter, 0.5).expect("a meter that keeps moving reads");
    assert!((db - 15.0).abs() < 1e-3, "half scale is 15 dB, got {db}");
    // ...and keeps reading while it moves back to zero.
    assert_eq!(reduction_from(&mut meter, 0.0), Some(0.0));
}

/// The first value a meter parameter reports is only a baseline, never a move: a switch that
/// loads at full scale must not look like 30 dB of reduction on the frame it first appears.
#[test]
fn a_reduction_parameter_is_seeded_before_it_can_read() {
    let mut track = ReductionTrack::default();
    assert_eq!(reduction_from(&mut track, 0.75), None);
    assert_eq!(
        reduction_from(&mut track, 0.75),
        None,
        "a value that never changes is not a meter"
    );
    assert!(track.seeded, "the baseline was taken");
    assert!(!track.moved, "and nothing has moved yet");
}

/// One change is enough to make a parameter a meter. The reading is the parameter's position
/// across 30 dB, and standing still keeps it.
/// The "did it move" test has a 1e-4 dead band so control-rate noise in a UI parameter does not
/// turn a switch into a meter. One step above the band is a real move.
#[test]
fn a_reduction_parameter_ignores_jitter_below_the_threshold() {
    let mut track = ReductionTrack::default();
    assert_eq!(reduction_from(&mut track, 0.25), None);
    assert_eq!(
        reduction_from(&mut track, 0.250_05),
        None,
        "5e-5 of travel is noise"
    );
    reduction_from(&mut track, 0.250_2);
    reduction_from(&mut track, 0.250_4);
    let db = reduction_from(&mut track, 0.25).expect("a meter that keeps moving reads");
    assert!((db - 7.5).abs() < 1e-3, "got {db}");
}

/// Once a parameter has moved it stays a meter: returning to zero reads 0 dB (not "unknown")
/// and needs no second move to read again. This is what keeps the bar from blinking off every
/// time a compressor goes quiet.
#[test]
fn a_reduction_meter_stays_a_meter_after_returning_to_zero() {
    let mut track = ReductionTrack::default();
    assert_eq!(reduction_from(&mut track, 0.0), None);
    // Three changes make it a meter; a switch toggled once cannot (QC P2).
    assert_eq!(reduction_from(&mut track, 0.4), None);
    assert_eq!(reduction_from(&mut track, 0.0), None);
    for v in [0.4, 0.0, 0.4, 0.0] {
        let db = reduction_from(&mut track, v).expect("a meter keeps reading");
        assert!(
            (db - v * 30.0).abs() < 1e-4,
            "the reading follows {v}, got {db}"
        );
    }
}

/// Characterises a false positive the host cannot tell apart from a meter: a *switch* the user
/// flips once has "moved", so from then on its resting full-scale position reads as 30 dB of
/// reduction even though the compressor is not compressing. Reported, not fixed here: a hosted
/// parameter is a 0..=1 position with no way to know it is a mode rather than a meter.
#[test]
fn a_switch_toggled_once_never_becomes_a_meter() {
    let mut switch = ReductionTrack::default();
    assert_eq!(
        reduction_from(&mut switch, 1.0),
        None,
        "at rest it is only a switch"
    );
    assert_eq!(
        reduction_from(&mut switch, 0.0),
        None,
        "one toggle is not enough to be believed"
    );
    assert_eq!(
        reduction_from(&mut switch, 1.0),
        None,
        "back at rest it is now taken for a 30 dB meter"
    );
}

/// The names the strip treats as a possible gain-reduction meter. A name alone is only a
/// candidate (see the tests above); "GR Mode" matches too, which is why the first match is not
/// necessarily the meter.
#[test]
fn reduction_parameter_names_are_matched() {
    for name in [
        "GR",
        " gr ",
        "GR Mode",
        "Gain Reduction",
        "Reduction dB",
        "gainred",
    ] {
        assert!(is_reduction_param(name), "{name:?} should be a candidate");
    }
    for name in ["Gain", "Threshold", "Ratio"] {
        assert!(!is_reduction_param(name), "{name:?} is not a candidate");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod signal_flow_tests {
    use super::*;
    use egui::{Event, PointerButton};

    /// Track 0 → Bus 3; tracks 1 and 2 send to Bus 3; a second Aux on Bus 3 (never shown) and
    /// one on Bus 4. Exactly the acceptance shape.
    fn acceptance_project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Audio);
        }
        let bus3 = p.add_track(TrackKind::Aux);
        p.tracks[bus3].aux_bus = 3;
        let dup = p.add_track(TrackKind::Aux);
        p.tracks[dup].aux_bus = 3;
        let bus4 = p.add_track(TrackKind::Aux);
        p.tracks[bus4].aux_bus = 4;
        p.tracks[0].output = 3;
        p.tracks[1].sends = vec![SendSlot {
            bus: Some(3),
            level: 0.5,
            pre: false,
        }];
        p.tracks[2].sends = vec![SendSlot {
            bus: Some(3),
            level: 0.5,
            pre: true,
        }];
        p
    }

    /// `n` audio tracks and one Aux for Bus 3 at the end, so the bus starts off screen.
    fn long_project(n: usize) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..n {
            p.add_track(TrackKind::Audio);
        }
        let aux = p.add_track(TrackKind::Aux);
        p.tracks[aux].aux_bus = 3;
        p.tracks[0].sends = vec![SendSlot {
            bus: Some(3),
            level: 0.5,
            pre: false,
        }];
        p
    }

    fn run(h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState, n: usize) {
        for _ in 0..n {
            h.frame(vec![], |ui| show(ui, p, s, &Meters::default()));
        }
    }

    /// Rows of the mixer at `TOOLBAR_H`, from the keys on show.
    fn rows_now(p: &Project, s: &UiState) -> Rows {
        let keys = strip_keys(p, &s.mixer);
        rows(TOOLBAR_H, fx_rows_for(p, &keys), send_rows_for(p, &keys))
    }

    /// The left of strip `n`, as `show` places it.
    fn strip_left(s: &UiState, n: usize) -> f32 {
        LABEL_W + 4.0 + n as f32 * (72.0 + GAP) - s.mixer.scroll_x
    }

    #[test]
    fn strips_run_in_signal_flow_order_and_a_bus_is_shown_once() {
        let p = acceptance_project();
        let s = UiState::new();
        let keys = strip_keys(&p, &s.mixer);
        assert_eq!(
            keys,
            vec![
                StripKey::Track(0),
                StripKey::Track(1),
                StripKey::Track(2),
                StripKey::Track(3),
                StripKey::Track(5),
                StripKey::StereoOut,
                StripKey::Master,
            ],
            "tracks in arrange order, then the buses by number: the first Aux on Bus 3 wins, \
             the second is not shown, Bus 4 follows"
        );
        assert_eq!(
            keys.iter()
                .filter(|k| **k == StripKey::Track(3) || **k == StripKey::Track(4))
                .count(),
            1,
            "one strip per bus"
        );
    }

    #[test]
    fn a_project_with_no_aux_shows_tracks_then_stereo_out_and_invents_nothing() {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Instrument);
        let s = UiState::new();
        let keys = strip_keys(&p, &s.mixer);
        assert_eq!(
            keys,
            vec![
                StripKey::Track(0),
                StripKey::Track(1),
                StripKey::StereoOut,
                StripKey::Master,
            ],
            "no bus strip is invented"
        );
        assert!(destination(&p, 3).is_none(), "nothing listens to Bus 3");
        assert_eq!(destination(&p, 0), Some(StripKey::StereoOut));
    }

    #[test]
    fn single_still_shows_only_the_selected_strip() {
        let mut p = acceptance_project();
        let mut s = UiState::new();
        s.mixer.mode = MixerMode::Single;
        p.selected_track = 2;
        // Single keeps its existing shape: the selected strip and Stereo Out, no bus column.
        assert_eq!(
            strip_keys(&p, &s.mixer),
            vec![StripKey::Track(2), StripKey::StereoOut]
        );
    }

    #[test]
    fn clicking_a_send_takes_you_to_the_bus_strip_and_scrolls_it_into_view() {
        let mut p = long_project(20);
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        // Track 0's send slot: the name part, past the 18-point eye, 8 in from the strip's left.
        let send = pos2(strip_left(&s, 0) + 4.0 + 24.0, r.sends + 8.0);
        h.click(send, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(p.selected_track, 20, "Bus 3's Aux strip is selected");
        assert!(s.mixer.scroll_x > 0.0, "the strip was scrolled into view");
        let left = strip_left(&s, 20);
        assert!(
            left >= LABEL_W - 1.0 && left + 72.0 <= 1400.0 + 1.0,
            "the bus strip is on screen: {left}"
        );
    }

    /// Q12: the Output slot's plain click opens the destination menu; the navigation Q5 put on
    /// it moved to Option-click and right-click. The send slot keeps Q5's gesture.
    #[test]
    fn the_output_slot_opens_its_menu_on_a_click_and_navigates_on_option_or_right_click() {
        let mut p = long_project(20);
        p.tracks[0].output = 3;
        // `add_track` selects the last track; start the test on track 0 so a navigation shows.
        p.selected_track = 0;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        let out = pos2(strip_left(&s, 0) + 20.0, r.output + 8.0);

        // A plain click opens the menu and does not move you off the strip.
        h.click(out, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 1);
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "a plain click opens the output menu"
        );
        assert_eq!(p.selected_track, 0, "a plain click does not navigate");
        assert_eq!(s.mixer.scroll_x, 0.0, "and does not scroll");

        // Option-click takes you to the bus it runs into.
        h.click(pos2(20.0, 20.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        h.click_with(
            out,
            egui::Modifiers {
                alt: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(
            p.selected_track, 20,
            "Option-click selects the bus it runs into"
        );
        assert!(s.mixer.scroll_x > 0.0, "and scrolls it into view");

        // Right-click does the same.
        p.selected_track = 0;
        s.mixer.scroll_x = 0.0;
        h.right_click(out, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(
            p.selected_track, 20,
            "right-click selects the bus it runs into"
        );

        // The same slot with the output on Stereo Out brings Stereo Out into view; the
        // selection does not jump to a track.
        p.tracks[0].output = 0;
        p.selected_track = 0;
        s.mixer.scroll_x = 0.0;
        let r = rows_now(&p, &s);
        let out = pos2(strip_left(&s, 0) + 20.0, r.output + 8.0);
        h.click_with(
            out,
            egui::Modifiers {
                alt: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(p.selected_track, 0, "no track was selected");
        assert!(s.mixer.scroll_x > 0.0, "Stereo Out was scrolled into view");
    }

    /// Q12's menu, in the interface: Stereo Out and the buses are offered, and choosing one
    /// routes the track to it.
    #[test]
    fn choosing_a_bus_in_the_output_menu_routes_the_track_to_it() {
        let mut p = long_project(20);
        assert_eq!(p.tracks[0].output, 0, "the track starts on Stereo Out");
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        let out = pos2(strip_left(&s, 0) + 20.0, r.output + 8.0);
        h.click(out, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 2);
        assert!(
            h.find_label_rect("Stereo Out").is_some(),
            "the menu lists Stereo Out"
        );
        let bus = h
            .find_label_rect("Bus 3")
            .expect("the menu lists the buses");
        h.click(bus.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(
            p.tracks[0].output, 3,
            "choosing Bus 3 routed the track to it"
        );
    }

    #[test]
    fn a_slot_whose_bus_has_no_strip_opens_its_menu_instead_of_doing_nothing() {
        let mut p = acceptance_project();
        // Bus 7 has no Aux strip: a plain click on the send's name must still do something.
        p.tracks[0].sends = vec![SendSlot {
            bus: Some(7),
            level: 0.5,
            pre: false,
        }];
        p.tracks[0].output = 5;
        let before = p.selected_track;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        let strip = strip_left(&s, 0);
        h.click(
            pos2(strip + 4.0 + 24.0, r.sends + 8.0),
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the send menu opened for a bus with no strip"
        );
        assert_eq!(p.selected_track, before, "and nothing was selected");
        // Close it, then the Output slot: same fallback.
        h.click(
            pos2(20.0, 20.0),
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        let r = rows_now(&p, &s);
        h.click(
            pos2(strip + 4.0 + 20.0, r.output + 8.0),
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the output menu opened for a bus with no strip"
        );
    }

    #[test]
    fn the_send_is_still_edited_in_place_after_the_click() {
        let mut p = acceptance_project();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        let strip = strip_left(&s, 1);
        // The eye toggles the send pre/post where it sits.
        h.click(
            pos2(strip + 4.0 + 8.0, r.sends + 8.0),
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(p.tracks[1].sends[0].pre, "the eye switched it to pre-fader");
        // The level knob is still a drag: up 30 points raises the send, and the click on the
        // name (which takes you to the bus) does not take the knob away.
        let knob = pos2(strip + 4.0 + 64.0 - 8.0, r.sends + 8.0);
        let before = p.tracks[1].sends[0].level;
        h.drag(
            &[knob, knob - vec2(0.0, 30.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            p.tracks[1].sends[0].level > before,
            "the level knob still drags: {}",
            p.tracks[1].sends[0].level
        );
        // A plain click on the name navigates; the menu is on Option-click.
        h.click(
            pos2(strip + 4.0 + 24.0, r.sends + 8.0),
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(p.selected_track, 3, "the name click went to Bus 3");
        assert!(
            !egui::Popup::is_any_open(&h.ctx),
            "a plain click does not open the send menu"
        );
        h.click_with(
            pos2(strip + 4.0 + 24.0, r.sends + 8.0),
            egui::Modifiers {
                alt: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "Option-click opens the menu that changes the send"
        );
    }

    /// A wheel notch in a scrolling menu (the picker's tests build the same event).
    fn wheel(dy: f32) -> Event {
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Q12: the Output menu reaches Bus 200 and scrolls, so the last bus is on screen and can
    /// be clicked instead of running off the window (the same list the picker uses).
    #[test]
    fn the_output_bus_menu_reaches_bus_200_and_scrolls() {
        let mut p = long_project(3);
        p.selected_track = 0;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        let out = pos2(strip_left(&s, 0) + 20.0, r.output + 8.0);
        h.click(out, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        run(&mut h, &mut p, &mut s, 2);

        let last = h
            .find_label_rect("Bus 200")
            .expect("the bus list reaches Bus 200");
        assert!(
            last.1.top() > h.size.y,
            "before scrolling the last bus runs off the screen: {:?}",
            last.1
        );
        assert!(
            h.find_label_rect("Bus 201").is_none(),
            "the list stops at Bus 200"
        );

        let first = h.find_label_rect("Bus 1").expect("the first bus is drawn");
        h.frame(vec![Event::PointerMoved(first.1.center())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..60 {
            h.frame(vec![wheel(-120.0)], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let last = h
            .find_label_rect("Bus 200")
            .expect("Bus 200 is still in the list");
        assert!(
            last.1.bottom() <= h.size.y + 1.0 && last.1.top() >= 0.0,
            "the wheel brought Bus 200 on screen: {:?}",
            last.1
        );
        h.click(last.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        assert_eq!(p.tracks[0].output, 200, "Bus 200 was chosen");
    }

    /// The loop shape the engine's own test uses: A feeds Bus 3 while B listens to it, and B
    /// feeds Bus 1 while A listens to that. The Mixer must see the same cycle the engine clears.
    #[test]
    fn the_mixer_refuses_the_bus_loop_the_engine_would_clear() {
        let mut p = Project::empty();
        p.tracks.clear();
        let a = p.add_track(TrackKind::Aux);
        let b = p.add_track(TrackKind::Aux);
        p.tracks[a].aux_bus = 1;
        p.tracks[a].output = 3;
        p.tracks[b].aux_bus = 3;
        p.tracks[b].output = 1;
        assert!(closes_aux_loop(&p, a, 1, 3), "A through 3 and B back to 1");
        assert!(closes_aux_loop(&p, b, 3, 1), "B through 1 and A back to 3");
        // An Aux that feeds the bus it listens to blocks itself, too.
        assert!(closes_aux_loop(&p, a, 3, 3));
        // A nested bus that ends on Stereo Out is not a loop.
        p.tracks[b].output = 0;
        assert!(!closes_aux_loop(&p, a, 1, 3));
        assert!(!closes_aux_loop(&p, b, 3, 9));
    }

    /// Q12: an Aux strip's routing is editable in both directions. A is set to listen to Bus 3
    /// and feed Bus 5; B listens to Bus 5, and B feeding Bus 3 (which would close the loop) is
    /// refused and said in the status line.
    #[test]
    fn an_aux_can_listen_to_one_bus_and_feed_another_and_a_loop_is_refused() {
        let mut p = Project::empty();
        p.tracks.clear();
        // Fixed buses keep the strips in a stable order while the test changes them.
        let a = p.add_track(TrackKind::Aux);
        p.tracks[a].aux_bus = 10;
        let b = p.add_track(TrackKind::Aux);
        p.tracks[b].aux_bus = 20;
        p.selected_track = a;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        run(&mut h, &mut p, &mut s, 2);

        // A listens to Bus 3 (its Input slot).
        let r = rows_now(&p, &s);
        h.click(pos2(strip_left(&s, 0) + 20.0, r.input + 8.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        let bus = h
            .find_label_rect("Bus 3")
            .expect("the Aux input menu lists the buses");
        h.click(bus.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(p.tracks[a].aux_bus, 3, "A listens to Bus 3");

        // A feeds Bus 5 (its Output slot).
        let r = rows_now(&p, &s);
        h.click(pos2(strip_left(&s, 0) + 20.0, r.output + 8.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        let bus = h
            .find_label_rect("Bus 5")
            .expect("the Aux output menu lists the buses");
        h.click(bus.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(p.tracks[a].output, 5, "A feeds Bus 5");

        // B listens to Bus 5.
        let r = rows_now(&p, &s);
        h.click(pos2(strip_left(&s, 1) + 20.0, r.input + 8.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        let bus = h
            .find_label_rect("Bus 5")
            .expect("the Aux input menu lists the buses");
        h.click(bus.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(p.tracks[b].aux_bus, 5, "B listens to Bus 5");

        // B feeding Bus 3 closes A -> 5 -> B -> 3 -> A. It must be refused, not built.
        let r = rows_now(&p, &s);
        h.click(pos2(strip_left(&s, 1) + 20.0, r.output + 8.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        let bus = h
            .find_label_rect("Bus 3")
            .expect("the Aux output menu lists the buses");
        h.click(bus.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(p.tracks[b].output, 0, "the loop was not built");
        assert!(
            s.status.as_deref().is_some_and(|t| t.contains("loop")),
            "the status line says why: {:?}",
            s.status
        );
    }

    /// Q12 follow-up: a send reaches the same 200 buses the Output menu does, both when it is
    /// changed and when it is created, and the list scrolls to the last one.
    #[test]
    fn a_send_reaches_bus_200_and_its_list_scrolls() {
        let mut p = long_project(2);
        p.selected_track = 0;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        h.record_widgets();
        run(&mut h, &mut p, &mut s, 2);

        // Track 0's existing send: Option-click opens its destination menu.
        let r = rows_now(&p, &s);
        let send = pos2(strip_left(&s, 0) + 4.0 + 24.0, r.sends + 8.0);
        h.click_with(
            send,
            egui::Modifiers {
                alt: true,
                ..egui::Modifiers::NONE
            },
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        run(&mut h, &mut p, &mut s, 2);
        let last = h
            .find_label_rect("Bus 200")
            .expect("the send menu reaches Bus 200");
        assert!(
            last.1.top() > h.size.y,
            "before scrolling the last bus runs off the screen: {:?}",
            last.1
        );
        let first = h.find_label_rect("Bus 1").expect("the first bus is drawn");
        h.frame(vec![Event::PointerMoved(first.1.center())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..60 {
            h.frame(vec![wheel(-120.0)], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let last = h
            .find_label_rect("Bus 200")
            .expect("Bus 200 is still in the list");
        assert!(
            last.1.bottom() <= h.size.y + 1.0 && last.1.top() >= 0.0,
            "the wheel brought Bus 200 on screen: {:?}",
            last.1
        );
        h.click(last.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(
            p.tracks[0].sends[0].bus,
            Some(200),
            "the send was routed to Bus 200"
        );

        // A new send from the empty slot reaches the same list.
        p.tracks[0].sends.clear();
        run(&mut h, &mut p, &mut s, 2);
        let r = rows_now(&p, &s);
        h.click(pos2(strip_left(&s, 0) + 4.0 + 20.0, r.sends + 8.0), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        let first = h
            .find_label_rect("Bus 1")
            .expect("the new-send menu lists the buses");
        h.frame(vec![Event::PointerMoved(first.1.center())], |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        for _ in 0..60 {
            h.frame(vec![wheel(-120.0)], |ui| {
                show(ui, &mut p, &mut s, &Meters::default())
            });
        }
        let last = h
            .find_label_rect("Bus 200")
            .expect("the new-send menu reaches Bus 200");
        h.click(last.1.center(), |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 1);
        assert_eq!(
            p.tracks[0].sends[0].bus,
            Some(200),
            "the new send was created on Bus 200"
        );
    }

    #[test]
    fn a_copied_strip_gives_its_hosted_plugin_a_new_instance() {
        // Item 3: copying a strip with Cymatics Quake onto another track used to share the one
        // plug-in instance; two strips then fed the same buffers. A copy takes an instance of
        // its own, with the settings the original had.
        let info = crate::hosted_plugins::PluginInfo {
            format: crate::hosted_plugins::Format::Vst3,
            id: "quake-test".into(),
            name: "Quake".into(),
            vendor: "Cymatics".into(),
            path: std::path::PathBuf::from("/nonexistent/Cymatics Quake.vst3"),
            instrument: false,
        };
        let original = Insert::new_hosted(crate::hosted_plugins::add(&info, None));
        let copy = duplicate_insert(&original);
        assert_ne!(copy.hosted, original.hosted, "a new instance number");
        assert_eq!(
            crate::hosted_plugins::info(copy.hosted).map(|i| i.name),
            Some("Quake".to_string()),
            "the copy is the same plug-in"
        );
        // A stock effect is copied as it is.
        let eq = Insert::new(prowave_engine::FxKind::ChannelEq);
        assert_eq!(duplicate_insert(&eq), eq);
    }
}
