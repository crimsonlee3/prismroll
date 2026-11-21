//! Shared GUI building blocks for the stock plug-in windows: a tempo-sync picker, an ADSR
//! envelope editor and an 88-key-style keyboard strip.
//!
//! This is the first slice of the shared component library described in
//! `claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` (§2 tokens, §3 components): the three controls every
//! delay, dynamics, filter and instrument window wants, drawn entirely with egui shapes. The
//! value maths lives in pure functions (`seconds_per_beat`, `note_seconds`, `envelope_point`,
//! `key_at`) so it can be tested without a window, a GPU or fonts.
//!
//! The blocks are library code: no window calls them yet. They are wired in next (Tape Delay's
//! sync menu, the dynamics windows' envelope, the sampler/keys keyboard), so until then the
//! module opts out of the `dead_code` lint rather than carrying per-item `allow`s.
#![allow(dead_code)]

use egui::epaint::Vertex;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};

// ---------------------------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------------------------
//
// The design system's dark palette (`claude/STOCK-PLUGINS-DESIGN-SYSTEM.md` §2.1) and its radii
// and type sizes (§2.3). These constants are deliberately local: the shared token module
// (`fx_look::tokens`) is owned by another change and this file has to compile on its own until
// that work settles. When it does, every constant below is replaced by the token of the same
// value and this block is deleted.

const BG_TOP: Color32 = Color32::from_rgb(0x22, 0x2a, 0x38);
const BG_BOTTOM: Color32 = Color32::from_rgb(0x13, 0x18, 0x21);
const BAR: Color32 = Color32::from_rgb(0x15, 0x1a, 0x23);
const DISPLAY_TOP: Color32 = Color32::from_rgb(0x0e, 0x13, 0x1b);
const GRID: Color32 = Color32::from_rgb(0x1b, 0x23, 0x30);
const GRID_STRONG: Color32 = Color32::from_rgb(0x2a, 0x35, 0x47);
const EDGE: Color32 = Color32::from_rgb(0x2c, 0x36, 0x47);
const TEXT: Color32 = Color32::from_rgb(0xe3, 0xea, 0xf4);
const LABEL: Color32 = Color32::from_rgb(0x8c, 0x9a, 0xb0);
const FAINT: Color32 = Color32::from_rgb(0x56, 0x63, 0x77);
const ACCENT: Color32 = Color32::from_rgb(0x4f, 0x8c, 0xff);
const ACCENT_DEEP: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xd8);
const CURVE: Color32 = Color32::from_rgb(0xf2, 0xf6, 0xff);

const ACCENT_SOFT: Color32 = Color32::from_rgba_unmultiplied_const(0x4f, 0x8c, 0xff, 58);
const ACCENT_GLOW: Color32 = Color32::from_rgba_unmultiplied_const(0x2f, 0x6f, 0xd8, 92);
const ENVELOPE_FILL_TOP: Color32 = Color32::from_rgba_unmultiplied_const(0x4f, 0x8c, 0xff, 58);
const ENVELOPE_FILL_BOTTOM: Color32 = Color32::from_rgba_unmultiplied_const(0x4f, 0x8c, 0xff, 8);
const HOVER_TINT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 10);
const TIP_BG: Color32 = Color32::from_rgba_unmultiplied_const(0x15, 0x1a, 0x23, 238);

const RADIUS_BUTTON: u8 = 5;
const RADIUS_PANEL: u8 = 8;
const FONT_SMALL: f32 = 9.0;
const FONT_LABEL: f32 = 11.0;
const FONT_VALUE: f32 = 12.0;

const BLACK_KEY_RADIUS: CornerRadius = CornerRadius {
    nw: 0,
    ne: 0,
    sw: 2,
    se: 2,
};

// ---------------------------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------------------------

/// A time as a plug-in read-out writes it: `12 ms` below a second, `1.25 s` above.
fn format_seconds(seconds: f32) -> String {
    let seconds = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    if seconds < 0.01 {
        format!("{:.1} ms", seconds * 1000.0)
    } else if seconds < 1.0 {
        format!("{:.0} ms", seconds * 1000.0)
    } else {
        format!("{:.2} s", seconds)
    }
}

/// A hover bubble with `text` centred over `at`, kept inside `bounds`.
fn paint_tip(painter: &egui::Painter, bounds: Rect, at: egui::Pos2, text: &str) {
    let galley = painter.layout_no_wrap(
        text.to_string(),
        FontId::proportional(FONT_SMALL + 0.5),
        TEXT,
    );
    let size = galley.size() + vec2(9.0, 5.0);
    let max_x = (bounds.right() - size.x - 2.0).max(bounds.left() + 2.0);
    let x = (at.x - size.x * 0.5).clamp(bounds.left() + 2.0, max_x);
    let y = (at.y - size.y - 9.0).max(bounds.top() + 2.0);
    let bubble = Rect::from_min_size(pos2(x, y), size);
    painter.rect_filled(bubble, CornerRadius::same(RADIUS_BUTTON), TIP_BG);
    painter.rect_stroke(
        bubble,
        CornerRadius::same(RADIUS_BUTTON),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
    painter.galley(bubble.center() - galley.size() * 0.5, galley, TEXT);
}

// ---------------------------------------------------------------------------------------------
// 1. Tempo-sync picker
// ---------------------------------------------------------------------------------------------

/// The note values a time control can follow. `beats()` is counted in quarter notes, so the bar
/// entries assume a 4/4 bar (four beats); a project in another meter needs the caller's bar
/// length. Note that the design system specifies 1 bar at 120 BPM in 4/4 as 2.0 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteValue {
    /// A 1/128 note (4/128 of a whole note, 1/32 of a beat).
    N128,
    /// A 1/64 note.
    N64,
    /// A 1/32 note.
    N32,
    /// A 1/16 note.
    N16,
    /// A 1/8 note (half a beat).
    N8,
    /// A 1/4 note (one beat).
    N4,
    /// A 1/2 note (two beats).
    N2,
    /// One 4/4 bar (four beats).
    Bar,
    /// Two 4/4 bars.
    Bars2,
    /// Four 4/4 bars.
    Bars4,
    /// Eight 4/4 bars.
    Bars8,
}

impl NoteValue {
    /// The picker's grid, in increasing length: 1/128 … 1/2, then 1, 2, 4 and 8 bars.
    pub const ALL: [Self; 11] = [
        Self::N128,
        Self::N64,
        Self::N32,
        Self::N16,
        Self::N8,
        Self::N4,
        Self::N2,
        Self::Bar,
        Self::Bars2,
        Self::Bars4,
        Self::Bars8,
    ];

    /// How the note is written in the value button and the popup grid.
    pub fn label(self) -> &'static str {
        match self {
            Self::N128 => "1/128",
            Self::N64 => "1/64",
            Self::N32 => "1/32",
            Self::N16 => "1/16",
            Self::N8 => "1/8",
            Self::N4 => "1/4",
            Self::N2 => "1/2",
            Self::Bar => "1 bar",
            Self::Bars2 => "2 bars",
            Self::Bars4 => "4 bars",
            Self::Bars8 => "8 bars",
        }
    }

    /// The note's length in quarter notes (4/4 bars count four beats).
    pub fn beats(self) -> f32 {
        match self {
            Self::N128 => 4.0 / 128.0,
            Self::N64 => 4.0 / 64.0,
            Self::N32 => 4.0 / 32.0,
            Self::N16 => 4.0 / 16.0,
            Self::N8 => 4.0 / 8.0,
            Self::N4 => 1.0,
            Self::N2 => 2.0,
            Self::Bar => 4.0,
            Self::Bars2 => 8.0,
            Self::Bars4 => 16.0,
            Self::Bars8 => 32.0,
        }
    }
}

/// The shortest free time the picker allows, in milliseconds.
pub const FREE_MS_MIN: f32 = 1.0;
/// The longest free time the picker allows, in milliseconds.
pub const FREE_MS_MAX: f32 = 10_000.0;

/// A tempo-sync setting: either a note value (with an optional dot or triplet feel) or a free
/// time in milliseconds.
///
/// The picker keeps `dotted` and `triplet` mutually exclusive, but both are stored so a preset can
/// round-trip any combination; [`note_seconds`] applies both multiplicatively when both are set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncValue {
    /// Follow the project tempo (`true`) or use `free_ms` (`false`).
    pub synced: bool,
    /// The note value followed while synced.
    pub note: NoteValue,
    /// A dot: the note lasts 1.5× as long.
    pub dotted: bool,
    /// A triplet: the note lasts 2/3 as long.
    pub triplet: bool,
    /// The free time in milliseconds, clamped to [`FREE_MS_MIN`]..=[`FREE_MS_MAX`].
    pub free_ms: f32,
}

impl Default for SyncValue {
    fn default() -> Self {
        Self {
            synced: true,
            note: NoteValue::N8,
            dotted: false,
            triplet: false,
            free_ms: 250.0,
        }
    }
}

impl SyncValue {
    /// The value button's text: `1/8`, `1/8 D`, `1 bar T`.
    pub fn label(&self) -> String {
        let mut text = self.note.label().to_string();
        if self.dotted {
            text.push_str(" D");
        }
        if self.triplet {
            text.push_str(" T");
        }
        text
    }
}

/// The length of one quarter-note beat at `bpm`, in seconds.
///
/// A non-finite or non-positive tempo falls back to 120 BPM, and the tempo is clamped to
/// 1..=1000 BPM, so the result is always finite and positive.
pub fn seconds_per_beat(bpm: f32) -> f32 {
    let bpm = if bpm.is_finite() && bpm > 0.0 {
        bpm.clamp(1.0, 1000.0)
    } else {
        120.0
    };
    60.0 / bpm
}

/// The time one step lasts, in seconds.
///
/// While synced this is the note value at `bpm` with the dot (×1.5) and triplet (×2/3) modifiers
/// applied. While unsynced it is `free_ms` in seconds, clamped to the picker's range; a
/// non-finite `free_ms` falls back to 250 ms.
pub fn note_seconds(value: &SyncValue, bpm: f32) -> f32 {
    if !value.synced {
        let free_ms = if value.free_ms.is_finite() {
            value.free_ms.clamp(FREE_MS_MIN, FREE_MS_MAX)
        } else {
            250.0
        };
        return free_ms / 1000.0;
    }
    let mut seconds = value.note.beats() * seconds_per_beat(bpm);
    if value.dotted {
        seconds *= 1.5;
    }
    if value.triplet {
        seconds *= 2.0 / 3.0;
    }
    seconds
}

/// A tempo-sync value button with a `SYNC` toggle, in the stock plug-ins' style.
///
/// While synced the button shows the note (`1/8 D`); while free it shows milliseconds. Clicking
/// the button opens a popup grid of note values plus Straight / Dotted / Triplet in either mode,
/// and picking from the grid switches a free value back to sync. Dragging the button while free
/// changes `free_ms` between 1 ms and 10 s (Shift = fine; double-click resets to 250 ms); the
/// `SYNC` pill toggles between the note value and the free time. Returns `true` when any part of
/// the value changed.
pub fn tempo_sync_picker(ui: &mut Ui, value: &mut SyncValue) -> bool {
    let mut changed = false;

    let height = 24.0;
    let sync_width = 46.0;
    let gap = 6.0;
    let value_width = 92.0;
    let (row, row_response) =
        ui.allocate_exact_size(vec2(sync_width + gap + value_width, height), Sense::hover());

    let sync_rect = Rect::from_min_size(row.min, vec2(sync_width, height));
    let button_rect = Rect::from_min_size(
        pos2(row.left() + sync_width + gap, row.top()),
        vec2(value_width, height),
    );
    let sync_response = ui.interact(sync_rect, row_response.id.with("sync"), Sense::click());
    let button_response = ui.interact(
        button_rect,
        row_response.id.with("value"),
        Sense::click_and_drag(),
    );

    let painter = ui.painter();

    // The SYNC pill: accent when on, a quiet outline when off.
    painter.rect_filled(
        sync_rect,
        CornerRadius::same(RADIUS_BUTTON),
        if value.synced { ACCENT } else { BG_BOTTOM },
    );
    if !value.synced {
        painter.rect_stroke(
            sync_rect,
            CornerRadius::same(RADIUS_BUTTON),
            Stroke::new(1.0, EDGE),
            StrokeKind::Inside,
        );
    }
    if sync_response.hovered() {
        painter.rect_filled(sync_rect, CornerRadius::same(RADIUS_BUTTON), HOVER_TINT);
    }
    painter.text(
        sync_rect.center(),
        Align2::CENTER_CENTER,
        "SYNC",
        FontId::proportional(10.0),
        if value.synced { TEXT } else { LABEL },
    );
    if sync_response.clicked() {
        value.synced = !value.synced;
        changed = true;
    }
    if sync_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // The value button: note + chevron when synced, a draggable millisecond field when free.
    painter.rect_filled(
        button_rect,
        CornerRadius::same(RADIUS_BUTTON),
        if button_response.hovered() {
            BG_TOP
        } else {
            BG_BOTTOM
        },
    );
    painter.rect_stroke(
        button_rect,
        CornerRadius::same(RADIUS_BUTTON),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
    let text = if value.synced {
        value.label()
    } else {
        format_free_ms(value.free_ms)
    };
    painter.text(
        pos2(button_rect.left() + 9.0, button_rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(FONT_VALUE),
        TEXT,
    );
    if value.synced {
        let centre = pos2(button_rect.right() - 12.0, button_rect.center().y);
        painter.line_segment(
            [
                pos2(centre.x - 3.5, centre.y - 2.0),
                pos2(centre.x, centre.y + 2.0),
            ],
            Stroke::new(1.2, LABEL),
        );
        painter.line_segment(
            [
                pos2(centre.x, centre.y + 2.0),
                pos2(centre.x + 3.5, centre.y - 2.0),
            ],
            Stroke::new(1.2, LABEL),
        );
    }

    if !value.synced && button_response.dragged() {
        let dx = button_response.drag_delta().x;
        if dx != 0.0 {
            let fine = ui.input(|input| input.modifiers.shift);
            let sensitivity = if fine { 0.003 } else { 0.012 };
            let current = if value.free_ms.is_finite() {
                value.free_ms.clamp(FREE_MS_MIN, FREE_MS_MAX)
            } else {
                250.0
            };
            let next = (current * (dx * sensitivity).exp()).clamp(FREE_MS_MIN, FREE_MS_MAX);
            if next != current {
                value.free_ms = next;
                changed = true;
            }
        }
    }
    if !value.synced && button_response.double_clicked() && value.free_ms != 250.0 {
        value.free_ms = 250.0;
        changed = true;
    }
    if button_response.hovered() {
        ui.ctx().set_cursor_icon(if value.synced {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::ResizeHorizontal
        });
    }

    // The grid is a click away in either mode; picking a note or a feel from it means the
    // caller wants the note value, so a free time switches back to sync.
    let _ = egui::Popup::menu(&button_response).show(|ui| {
        ui.set_min_width(222.0);
        ui.label(egui::RichText::new("NOTE VALUE").size(9.0).color(FAINT));
        ui.add_space(2.0);
        egui::Grid::new("fx_blocks_note_values")
            .spacing(vec2(3.0, 3.0))
            .show(ui, |ui| {
                for (index, note) in NoteValue::ALL.iter().enumerate() {
                    if popup_button(ui, note.label(), value.note == *note, 50.0) {
                        changed |= value.note != *note || !value.synced;
                        value.note = *note;
                        value.synced = true;
                        ui.close();
                    }
                    if (index + 1) % 4 == 0 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(4.0);
        ui.label(egui::RichText::new("FEEL").size(9.0).color(FAINT));
        ui.horizontal(|ui| {
            if popup_button(ui, "Straight", !value.dotted && !value.triplet, 58.0)
                && (value.dotted || value.triplet || !value.synced)
            {
                value.dotted = false;
                value.triplet = false;
                value.synced = true;
                changed = true;
            }
            if popup_button(ui, "Dotted", value.dotted, 50.0) && (!value.dotted || !value.synced) {
                value.dotted = true;
                value.triplet = false;
                value.synced = true;
                changed = true;
            }
            if popup_button(ui, "Triplet", value.triplet, 50.0) && (!value.triplet || !value.synced)
            {
                value.triplet = true;
                value.dotted = false;
                value.synced = true;
                changed = true;
            }
        });
    });

    changed
}

/// A small dark button for the sync popup grid; returns whether it was clicked.
fn popup_button(ui: &mut Ui, text: &str, selected: bool, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), ACCENT_SOFT);
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_BUTTON),
            Stroke::new(1.0, ACCENT),
            StrokeKind::Inside,
        );
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), HOVER_TINT);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(FONT_LABEL),
        if selected { TEXT } else { LABEL },
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// The free time as the value button writes it.
fn format_free_ms(ms: f32) -> String {
    let ms = if ms.is_finite() {
        ms.clamp(FREE_MS_MIN, FREE_MS_MAX)
    } else {
        250.0
    };
    if ms >= 1000.0 {
        format!("{:.2} s", ms / 1000.0)
    } else if ms >= 100.0 {
        format!("{:.0} ms", ms)
    } else {
        format!("{:.1} ms", ms)
    }
}

#[cfg(test)]
mod tempo_sync_tests {
    use super::*;

    const TEMPOS: [f32; 3] = [60.0, 120.0, 174.0];

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-6 * b.abs().max(1.0)
    }

    #[test]
    fn note_value_table_is_the_eleven_note_values() {
        assert_eq!(NoteValue::ALL.len(), 11);
        let labels: Vec<&str> = NoteValue::ALL.iter().map(|note| note.label()).collect();
        assert_eq!(
            labels,
            [
                "1/128", "1/64", "1/32", "1/16", "1/8", "1/4", "1/2", "1 bar", "2 bars", "4 bars",
                "8 bars"
            ]
        );
        let beats: Vec<f32> = NoteValue::ALL.iter().map(|note| note.beats()).collect();
        assert_eq!(
            beats,
            [
                4.0 / 128.0,
                4.0 / 64.0,
                4.0 / 32.0,
                4.0 / 16.0,
                4.0 / 8.0,
                1.0,
                2.0,
                4.0,
                8.0,
                16.0,
                32.0,
            ]
        );
    }

    #[test]
    fn seconds_per_beat_at_60_120_and_174() {
        assert!(close(seconds_per_beat(60.0), 1.0));
        assert!(close(seconds_per_beat(120.0), 0.5));
        assert!(close(seconds_per_beat(174.0), 60.0 / 174.0));
        assert!(close(seconds_per_beat(174.0), 0.344_827_6));
    }

    #[test]
    fn one_bar_at_120_bpm_in_4_4_is_two_seconds() {
        let value = SyncValue {
            note: NoteValue::Bar,
            ..SyncValue::default()
        };
        assert_eq!(note_seconds(&value, 120.0), 2.0);
        assert_eq!(note_seconds(&value, 60.0), 4.0);
        assert!(close(note_seconds(&value, 174.0), 4.0 * 60.0 / 174.0));
    }

    #[test]
    fn every_note_value_straight_at_every_tempo() {
        for bpm in TEMPOS {
            for note in NoteValue::ALL {
                let value = SyncValue {
                    note,
                    ..SyncValue::default()
                };
                let expected = note.beats() * 60.0 / bpm;
                let got = note_seconds(&value, bpm);
                assert!(
                    close(got, expected),
                    "{} at {bpm} BPM: got {got}, expected {expected}",
                    note.label()
                );
            }
        }
    }

    #[test]
    fn every_note_value_dotted_and_triplet_at_every_tempo() {
        for bpm in TEMPOS {
            for note in NoteValue::ALL {
                let straight = note.beats() * 60.0 / bpm;
                let dotted = SyncValue {
                    note,
                    dotted: true,
                    ..SyncValue::default()
                };
                let triplet = SyncValue {
                    note,
                    triplet: true,
                    ..SyncValue::default()
                };
                assert!(
                    close(note_seconds(&dotted, bpm), straight * 1.5),
                    "{} dotted at {bpm} BPM",
                    note.label()
                );
                assert!(
                    close(note_seconds(&triplet, bpm), straight * 2.0 / 3.0),
                    "{} triplet at {bpm} BPM",
                    note.label()
                );
            }
        }
    }

    #[test]
    fn dotted_and_triplet_together_cancel_out() {
        let both = SyncValue {
            note: NoteValue::N8,
            dotted: true,
            triplet: true,
            ..SyncValue::default()
        };
        let straight = SyncValue {
            note: NoteValue::N8,
            ..SyncValue::default()
        };
        assert!(close(
            note_seconds(&both, 120.0),
            note_seconds(&straight, 120.0)
        ));
    }

    #[test]
    fn sync_label_writes_dots_and_triplets() {
        let mut value = SyncValue::default();
        assert_eq!(value.label(), "1/8");
        value.dotted = true;
        assert_eq!(value.label(), "1/8 D");
        value.dotted = false;
        value.triplet = true;
        assert_eq!(value.label(), "1/8 T");
        value.dotted = true;
        assert_eq!(value.label(), "1/8 D T");
        value.note = NoteValue::Bars2;
        value.dotted = false;
        value.triplet = false;
        assert_eq!(value.label(), "2 bars");
    }

    #[test]
    fn free_time_uses_and_clamps_milliseconds() {
        let value = SyncValue {
            synced: false,
            free_ms: 250.0,
            ..SyncValue::default()
        };
        assert!(close(note_seconds(&value, 120.0), 0.25));
        assert!(close(note_seconds(&value, 174.0), 0.25));

        let too_small = SyncValue {
            synced: false,
            free_ms: 0.0,
            ..SyncValue::default()
        };
        assert!(close(note_seconds(&too_small, 120.0), 0.001));

        let too_big = SyncValue {
            synced: false,
            free_ms: 20_000.0,
            ..SyncValue::default()
        };
        assert!(close(note_seconds(&too_big, 120.0), 10.0));

        let nan = SyncValue {
            synced: false,
            free_ms: f32::NAN,
            ..SyncValue::default()
        };
        assert!(close(note_seconds(&nan, 120.0), 0.25));

        let free_ignores_tempo = SyncValue {
            synced: false,
            note: NoteValue::Bars8,
            free_ms: 500.0,
            ..SyncValue::default()
        };
        assert!(close(note_seconds(&free_ignores_tempo, 60.0), 0.5));
        assert!(close(note_seconds(&free_ignores_tempo, 174.0), 0.5));
    }

    #[test]
    fn a_bad_tempo_falls_back_to_120_bpm() {
        assert_eq!(seconds_per_beat(f32::NAN), 0.5);
        assert_eq!(seconds_per_beat(f32::INFINITY), 0.5);
        assert_eq!(seconds_per_beat(0.0), 0.5);
        assert_eq!(seconds_per_beat(-40.0), 0.5);
        assert_eq!(seconds_per_beat(0.5), 60.0);
        assert_eq!(seconds_per_beat(5000.0), 60.0 / 1000.0);
    }

    #[test]
    fn sync_value_defaults_are_a_synced_eighth() {
        let value = SyncValue::default();
        assert!(value.synced);
        assert_eq!(value.note, NoteValue::N8);
        assert!(!value.dotted);
        assert!(!value.triplet);
        assert_eq!(value.free_ms, 250.0);
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        harness: &mut crate::ui_test::Harness,
        events: Vec<egui::Event>,
        value: &mut SyncValue,
        origin: &mut egui::Pos2,
    ) {
        harness.frame(events, |ui| {
            *origin = ui.cursor().min;
            tempo_sync_picker(ui, value);
        });
    }

    #[test]
    fn the_sync_pill_toggles_the_mode() {
        let mut value = SyncValue {
            synced: false,
            ..SyncValue::default()
        };
        let mut harness = crate::ui_test::Harness::new(260.0, 80.0);
        let mut origin = egui::Pos2::ZERO;
        frame(&mut harness, vec![], &mut value, &mut origin);
        let pill = origin + egui::vec2(23.0, 12.0);
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(pill)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![pointer_button(pill, true)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![pointer_button(pill, false)],
            &mut value,
            &mut origin,
        );
        frame(&mut harness, vec![], &mut value, &mut origin);
        assert!(value.synced, "the SYNC pill did not turn sync on");
        frame(
            &mut harness,
            vec![pointer_button(pill, true)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![pointer_button(pill, false)],
            &mut value,
            &mut origin,
        );
        frame(&mut harness, vec![], &mut value, &mut origin);
        assert!(!value.synced, "the SYNC pill did not turn sync off");
    }

    #[test]
    fn dragging_the_free_value_changes_the_milliseconds() {
        let mut value = SyncValue {
            synced: false,
            free_ms: 250.0,
            ..SyncValue::default()
        };
        let mut harness = crate::ui_test::Harness::new(260.0, 80.0);
        let mut origin = egui::Pos2::ZERO;
        frame(&mut harness, vec![], &mut value, &mut origin);
        let start = origin + egui::vec2(46.0 + 6.0 + 46.0, 12.0);
        let end = start + egui::vec2(40.0, 0.0);
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(start)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![pointer_button(start, true)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(end)],
            &mut value,
            &mut origin,
        );
        assert!(
            value.free_ms > 250.0,
            "right-drag must lengthen the free time, got {}",
            value.free_ms
        );
        frame(
            &mut harness,
            vec![pointer_button(end, false)],
            &mut value,
            &mut origin,
        );
        assert!(!value.synced, "dragging the value must not leave free mode");
    }

    #[test]
    fn clicking_the_synced_value_runs_the_note_grid() {
        let mut value = SyncValue::default();
        let mut harness = crate::ui_test::Harness::new(260.0, 120.0);
        let mut origin = egui::Pos2::ZERO;
        frame(&mut harness, vec![], &mut value, &mut origin);
        let button = origin + egui::vec2(46.0 + 6.0 + 46.0, 12.0);
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(button)],
            &mut value,
            &mut origin,
        );
        frame(
            &mut harness,
            vec![pointer_button(button, true)],
            &mut value,
            &mut origin,
        );
        // The release frame opens the popup and draws its grid; a panic would fail the test.
        frame(
            &mut harness,
            vec![pointer_button(button, false)],
            &mut value,
            &mut origin,
        );
        frame(&mut harness, vec![], &mut value, &mut origin);
        assert_eq!(value.note, NoteValue::N8);
        assert!(value.synced);
    }
}

// ---------------------------------------------------------------------------------------------
// 2. Envelope editor
// ---------------------------------------------------------------------------------------------

/// An ADSR envelope with a hold stage and a bend control, the shape the dynamics, filter,
/// sampler and instrument windows share.
///
/// Times are in seconds (`attack`, `hold`, `decay`, `release`), `sustain` is a level in 0..=1 and
/// `curve` bends the slopes in -1..=1 (0 is linear). Negative or non-finite times are treated as
/// zero by the drawing model; the editor's drags stop at 2 s for attack/hold/decay and 5 s for
/// release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adsr {
    /// Time to rise from 0 to 1, in seconds.
    pub attack: f32,
    /// Time held at 1 after the attack, in seconds.
    pub hold: f32,
    /// Time to fall from 1 to the sustain level, in seconds.
    pub decay: f32,
    /// The level held while the note is held, 0..=1.
    pub sustain: f32,
    /// Time to fall from the sustain level to 0 after release, in seconds.
    pub release: f32,
    /// Slope bend, -1..=1: negative is slow-then-fast, positive is fast-then-slow.
    pub curve: f32,
}

impl Default for Adsr {
    fn default() -> Self {
        Self {
            attack: 0.01,
            hold: 0.0,
            decay: 0.20,
            sustain: 0.70,
            release: 0.40,
            curve: 0.0,
        }
    }
}

/// How much of the drawn window an envelope with no length at all still shows as sustain. The
/// sustain has no length of its own (a note decides how long it is held), so the editor gives it
/// a share of the window: 22 % of it.
const ENVELOPE_SUSTAIN_SHARE: f32 = 0.22;
/// The shortest drawn envelope window, in seconds, so a near-instant envelope still has handles.
const ENVELOPE_MIN_WINDOW: f32 = 1.0;

const ATTACK_MAX: f32 = 2.0;
const DECAY_MAX: f32 = 2.0;
const RELEASE_MAX: f32 = 5.0;

/// The five boundaries of the drawn envelope, in seconds from the note start.
#[derive(Clone, Copy, Debug)]
struct EnvelopeSegments {
    attack_end: f32,
    hold_end: f32,
    decay_end: f32,
    release_start: f32,
    release_end: f32,
}

impl EnvelopeSegments {
    /// The segments for `env`: attack, hold, decay and release keep their own lengths, and the
    /// sustain fills the rest of a window that is at least one second and always gives the
    /// sustain [`ENVELOPE_SUSTAIN_SHARE`] of the width.
    fn of(env: &Adsr) -> Self {
        let attack = sanitized_time(env.attack);
        let hold = sanitized_time(env.hold);
        let decay = sanitized_time(env.decay);
        let release = sanitized_time(env.release);
        let active = attack + hold + decay + release;
        let window = (active / (1.0 - ENVELOPE_SUSTAIN_SHARE)).max(ENVELOPE_MIN_WINDOW);
        let sustain = window - active;
        Self {
            attack_end: attack,
            hold_end: attack + hold,
            decay_end: attack + hold + decay,
            release_start: attack + hold + decay + sustain,
            release_end: window,
        }
    }
}

fn sanitized_time(seconds: f32) -> f32 {
    if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    }
}

fn sanitized_sustain(level: f32) -> f32 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A power bend for a normalised rise or fall: `unit` 0..=1 shaped by `curve` -1..=1.
///
/// 0 is linear; positive is fast-then-slow (an exponential-looking release), negative is
/// slow-then-fast. The result is always inside 0..=1 and finite.
fn bend(unit: f32, curve: f32) -> f32 {
    let unit = unit.clamp(0.0, 1.0);
    let exponent = 2.0f32.powf(-curve.clamp(-1.0, 1.0) * 2.0);
    unit.powf(exponent).clamp(0.0, 1.0)
}

/// The envelope's level at `t` seconds after the note starts, in 0..=1.
///
/// It rises 0→1 over the attack, stays at 1 over the hold, falls to the sustain level over the
/// decay, holds the sustain, and falls to 0 over the release. The sustain has no length of its own
/// (a note decides how long it is held), so this drawing model gives it [`ENVELOPE_SUSTAIN_SHARE`]
/// of the window after the decay and starts the release there. A zero-length segment is skipped
/// rather than divided by, the curve bends the slopes without leaving 0..=1, and a NaN or
/// infinite time or parameter can never make the result NaN.
pub fn envelope_point(env: &Adsr, t: f32) -> f32 {
    if !t.is_finite() || t < 0.0 {
        return 0.0;
    }
    let segments = EnvelopeSegments::of(env);
    let sustain = sanitized_sustain(env.sustain);
    let curve = if env.curve.is_finite() {
        env.curve.clamp(-1.0, 1.0)
    } else {
        0.0
    };

    let level = if t < segments.attack_end {
        bend(t / segments.attack_end, curve)
    } else if t < segments.hold_end {
        1.0
    } else if t < segments.decay_end {
        let unit = (t - segments.hold_end) / (segments.decay_end - segments.hold_end);
        1.0 - (1.0 - sustain) * bend(unit, curve)
    } else if t < segments.release_start {
        sustain
    } else if t < segments.release_end {
        let unit = (t - segments.release_start) / (segments.release_end - segments.release_start);
        sustain * (1.0 - bend(unit, curve))
    } else {
        0.0
    };
    level.clamp(0.0, 1.0)
}

/// The four handle positions: attack end, decay end, a point on the sustain, and release end.
fn handle_positions(segments: &EnvelopeSegments, plot: Rect, sustain: f32) -> [egui::Pos2; 4] {
    let x = |t: f32| plot.left() + plot.width() * (t / segments.release_end).clamp(0.0, 1.0);
    let y = |level: f32| plot.bottom() - plot.height() * level.clamp(0.0, 1.0);
    let sustain_x = segments.decay_end + (segments.release_start - segments.decay_end) * 0.5;
    [
        pos2(x(segments.attack_end), y(1.0)),
        pos2(x(segments.decay_end), y(sustain)),
        pos2(x(sustain_x), y(sustain)),
        pos2(x(segments.release_end), y(0.0)),
    ]
}

fn paint_handle(painter: &egui::Painter, at: egui::Pos2, active: bool) {
    if active {
        painter.circle_filled(at, 8.0, ACCENT_GLOW);
        painter.circle_stroke(at, 7.0, Stroke::new(1.0, ACCENT));
    }
    painter.circle_filled(at, 4.0, DISPLAY_TOP);
    painter.circle_stroke(
        at,
        4.0,
        Stroke::new(2.0, if active { TEXT } else { ACCENT }),
    );
    painter.circle_filled(at, 1.5, ACCENT);
}

/// Draws an ADSR envelope in `rect` and edits it with four handles.
///
/// The filled curve is drawn from [`envelope_point`] so the picture is the model: attack rises,
/// hold stays at 1, decay falls to the sustain, the sustain is flat and the release falls to 0.
/// The four handles drag horizontally for time (attack, decay, release) and vertically for the
/// sustain level; Shift is fine. Values are shown only while a handle is hovered or dragged.
/// Returns `true` when the envelope changed.
pub fn envelope_editor(ui: &mut Ui, rect: Rect, env: &mut Adsr) -> bool {
    if !rect.is_positive() {
        return false;
    }
    let plot = rect.shrink2(vec2(10.0, 12.0));
    if !plot.is_positive() {
        return false;
    }

    let mut changed = false;
    let id = ui.make_persistent_id((
        "fx_blocks_adsr",
        rect.left().to_bits(),
        rect.top().to_bits(),
    ));

    // The display surface: darker than the window, so the curve is the brightest thing.
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(RADIUS_PANEL), DISPLAY_TOP);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_PANEL),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
    for fraction in [0.25, 0.5, 0.75] {
        let x = plot.left() + plot.width() * fraction;
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, GRID),
        );
        let y = plot.bottom() - plot.height() * fraction;
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, GRID),
        );
    }
    painter.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        Stroke::new(1.0, GRID_STRONG),
    );
    painter.line_segment(
        [plot.left_top(), plot.right_top()],
        Stroke::new(1.0, GRID_STRONG),
    );

    // Work out where the handles were, take the drags, then redraw from the new values.
    let mut segments = EnvelopeSegments::of(env);
    let mut sustain = sanitized_sustain(env.sustain);
    let [attack_pos, decay_pos, sustain_pos, release_pos] =
        handle_positions(&segments, plot, sustain);
    let fine = if ui.input(|input| input.modifiers.shift) {
        0.2
    } else {
        1.0
    };
    let seconds_per_pixel = segments.release_end / plot.width();

    let attack_response = ui.interact(
        Rect::from_center_size(attack_pos, vec2(20.0, 20.0)),
        id.with("attack"),
        Sense::drag(),
    );
    if attack_response.dragged() {
        let dx = attack_response.drag_delta().x;
        if dx != 0.0 {
            let current = sanitized_time(env.attack);
            let next = (current + dx * seconds_per_pixel * fine).clamp(0.0, ATTACK_MAX);
            if next != current {
                env.attack = next;
                changed = true;
            }
        }
    }

    let decay_response = ui.interact(
        Rect::from_center_size(decay_pos, vec2(20.0, 20.0)),
        id.with("decay"),
        Sense::drag(),
    );
    if decay_response.dragged() {
        let dx = decay_response.drag_delta().x;
        if dx != 0.0 {
            let current = sanitized_time(env.decay);
            let next = (current + dx * seconds_per_pixel * fine).clamp(0.0, DECAY_MAX);
            if next != current {
                env.decay = next;
                changed = true;
            }
        }
    }

    let sustain_response = ui.interact(
        Rect::from_center_size(sustain_pos, vec2(20.0, 20.0)),
        id.with("sustain"),
        Sense::drag(),
    );
    if sustain_response.dragged() {
        let dy = sustain_response.drag_delta().y;
        if dy != 0.0 {
            let current = sanitized_sustain(env.sustain);
            let next = (current - dy / plot.height() * fine).clamp(0.0, 1.0);
            if next != current {
                env.sustain = next;
                changed = true;
            }
        }
    }

    let release_response = ui.interact(
        Rect::from_center_size(release_pos, vec2(20.0, 20.0)),
        id.with("release"),
        Sense::drag(),
    );
    if release_response.dragged() {
        let dx = release_response.drag_delta().x;
        if dx != 0.0 {
            let current = sanitized_time(env.release);
            let next = (current + dx * seconds_per_pixel * fine).clamp(0.0, RELEASE_MAX);
            if next != current {
                env.release = next;
                changed = true;
            }
        }
    }

    segments = EnvelopeSegments::of(env);
    sustain = sanitized_sustain(env.sustain);
    let [attack_pos, decay_pos, sustain_pos, release_pos] =
        handle_positions(&segments, plot, sustain);
    let window = segments.release_end;

    // The filled power curve, sampled from the same function a caller reads.
    let samples = 128;
    let points: Vec<egui::Pos2> = (0..=samples)
        .map(|index| {
            let t = window * index as f32 / samples as f32;
            let level = envelope_point(env, t);
            pos2(
                plot.left() + plot.width() * (t / window).clamp(0.0, 1.0),
                plot.bottom() - plot.height() * level.clamp(0.0, 1.0),
            )
        })
        .collect();
    let mut mesh = Mesh::default();
    for (index, point) in points.iter().enumerate() {
        mesh.vertices.push(Vertex::untextured(
            pos2(point.x, point.y),
            ENVELOPE_FILL_TOP,
        ));
        mesh.vertices.push(Vertex::untextured(
            pos2(point.x, plot.bottom()),
            ENVELOPE_FILL_BOTTOM,
        ));
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 2, base + 1, base + 3);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(points.clone(), Stroke::new(6.0, ACCENT_GLOW)));
    painter.add(Shape::line(points, Stroke::new(2.5, CURVE)));

    // The hold stage has no handle of its own; a tick marks where it ends.
    if segments.hold_end > segments.attack_end + 1e-6 {
        let x = plot.left() + plot.width() * (segments.hold_end / window).clamp(0.0, 1.0);
        painter.line_segment(
            [pos2(x, plot.top() - 3.0), pos2(x, plot.top() + 4.0)],
            Stroke::new(1.0, FAINT),
        );
    }

    let states = [
        (
            attack_pos,
            attack_response.hovered() || attack_response.dragged(),
        ),
        (
            decay_pos,
            decay_response.hovered() || decay_response.dragged(),
        ),
        (
            sustain_pos,
            sustain_response.hovered() || sustain_response.dragged(),
        ),
        (
            release_pos,
            release_response.hovered() || release_response.dragged(),
        ),
    ];
    for (at, active) in states {
        paint_handle(&painter, at, active);
    }

    let tip = if attack_response.hovered() || attack_response.dragged() {
        Some((attack_pos, format!("A {}", format_seconds(env.attack))))
    } else if decay_response.hovered() || decay_response.dragged() {
        Some((decay_pos, format!("D {}", format_seconds(env.decay))))
    } else if sustain_response.hovered() || sustain_response.dragged() {
        Some((sustain_pos, format!("S {:.0}%", sustain * 100.0)))
    } else if release_response.hovered() || release_response.dragged() {
        Some((release_pos, format!("R {}", format_seconds(env.release))))
    } else {
        None
    };
    if let Some((at, text)) = tip {
        paint_tip(&painter, rect, at, &text);
    }

    if attack_response.hovered()
        || decay_response.hovered()
        || release_response.hovered()
        || attack_response.dragged()
        || decay_response.dragged()
        || release_response.dragged()
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    } else if sustain_response.hovered() || sustain_response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    changed
}

#[cfg(test)]
mod envelope_editor_tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-6 * b.abs().max(1.0)
    }

    fn envelope() -> Adsr {
        Adsr {
            attack: 0.01,
            hold: 0.05,
            decay: 0.20,
            sustain: 0.6,
            release: 0.40,
            curve: 0.0,
        }
    }

    #[test]
    fn attack_hold_decay_release_durations_add_up() {
        let env = envelope();
        let segments = EnvelopeSegments::of(&env);
        assert!(close(segments.attack_end, 0.01));
        assert!(close(segments.hold_end, 0.06));
        assert!(close(segments.decay_end, 0.26));
        assert!(close(
            segments.release_start - segments.decay_end,
            segments.release_end - 0.66
        ));
        assert!(close(segments.release_end - segments.release_start, 0.40));

        let sustain_span = segments.release_start - segments.decay_end;
        let rebuilt = (segments.attack_end - 0.0)
            + (segments.hold_end - segments.attack_end)
            + (segments.decay_end - segments.hold_end)
            + sustain_span
            + (segments.release_end - segments.release_start);
        assert!(close(rebuilt, segments.release_end));
        assert!(segments.release_end > 0.0);
    }

    #[test]
    fn the_five_stages_have_the_expected_levels() {
        let env = envelope();
        let segments = EnvelopeSegments::of(&env);
        assert!(close(envelope_point(&env, 0.0), 0.0));
        assert!(close(envelope_point(&env, segments.attack_end * 0.5), 0.5));
        assert!(close(envelope_point(&env, segments.attack_end), 1.0));
        assert!(close(envelope_point(&env, segments.attack_end + 0.01), 1.0));
        assert!(close(envelope_point(&env, segments.hold_end - 0.01), 1.0));
        assert!(close(envelope_point(&env, segments.hold_end), 1.0));
        assert!(close(envelope_point(&env, segments.decay_end), 0.6));
        assert!(close(envelope_point(&env, segments.decay_end + 0.01), 0.6));
        assert!(close(envelope_point(&env, segments.release_start), 0.6));
        assert!(close(
            envelope_point(&env, segments.release_start + 0.20),
            0.3
        ));
        assert!(close(envelope_point(&env, segments.release_end), 0.0));
        assert_eq!(envelope_point(&env, segments.release_end + 1.0), 0.0);
    }

    #[test]
    fn zero_length_segments_do_not_divide_by_zero() {
        let all_zero = Adsr {
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 0.75,
            release: 0.0,
            curve: 0.0,
        };
        for index in 0..=100 {
            let t = index as f32 * 0.02;
            let level = envelope_point(&all_zero, t);
            assert!(level.is_finite());
            assert!((0.0..=1.0).contains(&level));
        }
        assert!(close(envelope_point(&all_zero, 0.0), 0.75));

        let only_decay = Adsr {
            attack: 0.0,
            hold: 0.0,
            decay: 0.2,
            sustain: 0.5,
            release: 0.0,
            curve: 0.0,
        };
        assert!(close(envelope_point(&only_decay, 0.0), 1.0));
        assert!(close(envelope_point(&only_decay, 0.1), 0.75));
        assert!(close(envelope_point(&only_decay, 0.2), 0.5));
        assert_eq!(envelope_point(&only_decay, 0.21), 0.5);
    }

    #[test]
    fn curve_bends_the_slopes_but_never_leaves_zero_to_one() {
        let mut env = envelope();
        env.attack = 0.5;
        env.hold = 0.0;
        env.decay = 0.5;
        env.release = 0.5;
        for curve in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            env.curve = curve;
            let segments = EnvelopeSegments::of(&env);
            for index in 0..=200 {
                let t = segments.release_end * index as f32 / 200.0;
                let level = envelope_point(&env, t);
                assert!(
                    level.is_finite() && (0.0..=1.0).contains(&level),
                    "curve {curve} at t {t}: {level}"
                );
            }
        }

        env.curve = 1.0;
        let fast = envelope_point(&env, 0.25);
        env.curve = -1.0;
        let slow = envelope_point(&env, 0.25);
        assert!(fast > slow, "fast {fast} slow {slow}");
        assert!(fast > 0.8 && slow < 0.1);

        env.curve = 0.0;
        assert!(close(envelope_point(&env, 0.25), 0.5));
    }

    #[test]
    fn nan_inputs_never_produce_nan() {
        let broken = Adsr {
            attack: f32::NAN,
            hold: f32::NAN,
            decay: f32::NAN,
            sustain: f32::NAN,
            release: f32::NAN,
            curve: f32::NAN,
        };
        for index in -20..=200 {
            let t = index as f32 * 0.05;
            let level = envelope_point(&broken, t);
            assert!(level.is_finite(), "t {t} -> {level}");
            assert!((0.0..=1.0).contains(&level));
        }
        assert!(envelope_point(&broken, f32::NAN).is_finite());
        assert!(envelope_point(&broken, f32::INFINITY).is_finite());
        assert!(envelope_point(&broken, f32::NEG_INFINITY).is_finite());

        let mut env = envelope();
        env.attack = f32::NAN;
        env.decay = f32::INFINITY;
        env.release = f32::NAN;
        for index in 0..=100 {
            let t = index as f32 * 0.02;
            assert!(envelope_point(&env, t).is_finite());
        }
    }

    #[test]
    fn negative_times_are_silent() {
        let env = envelope();
        assert_eq!(envelope_point(&env, -0.001), 0.0);
        assert_eq!(envelope_point(&env, -1.0), 0.0);
        assert_eq!(envelope_point(&env, f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn sustain_is_clamped_and_holds_flat() {
        let mut env = envelope();
        env.sustain = 2.0;
        let segments = EnvelopeSegments::of(&env);
        assert!(close(envelope_point(&env, segments.decay_end), 1.0));
        assert!(close(envelope_point(&env, segments.release_start), 1.0));

        env.sustain = -3.0;
        assert!(close(envelope_point(&env, segments.decay_end), 0.0));
        assert!(close(envelope_point(&env, segments.release_start), 0.0));
    }

    #[test]
    fn the_default_envelope_is_sane() {
        let env = Adsr::default();
        let segments = EnvelopeSegments::of(&env);
        assert!(segments.attack_end > 0.0);
        assert!(segments.release_end > segments.release_start);
        assert!(close(envelope_point(&env, 0.0), 0.0));
        assert!(close(envelope_point(&env, env.attack), 1.0));
        assert!(close(envelope_point(&env, segments.decay_end), env.sustain));
        assert!(close(envelope_point(&env, segments.release_end), 0.0));
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        harness: &mut crate::ui_test::Harness,
        events: Vec<egui::Event>,
        rect: Rect,
        env: &mut Adsr,
    ) -> bool {
        let mut changed = false;
        harness.frame(events, |ui| {
            changed |= envelope_editor(ui, rect, env);
        });
        changed
    }

    #[test]
    fn dragging_the_attack_handle_changes_the_attack() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 180.0));
        let mut env = envelope();
        let plot = rect.shrink2(vec2(10.0, 12.0));
        let [attack_pos, ..] = handle_positions(&EnvelopeSegments::of(&env), plot, env.sustain);
        let end = attack_pos + egui::vec2(50.0, 0.0);
        let mut harness = crate::ui_test::Harness::new(420.0, 180.0);
        let mut changed = frame(&mut harness, vec![], rect, &mut env);
        changed |= frame(
            &mut harness,
            vec![egui::Event::PointerMoved(attack_pos)],
            rect,
            &mut env,
        );
        changed |= frame(
            &mut harness,
            vec![pointer_button(attack_pos, true)],
            rect,
            &mut env,
        );
        changed |= frame(
            &mut harness,
            vec![egui::Event::PointerMoved(end)],
            rect,
            &mut env,
        );
        changed |= frame(
            &mut harness,
            vec![pointer_button(end, false)],
            rect,
            &mut env,
        );
        assert!(changed, "the editor did not report the drag");
        assert!(
            env.attack > 0.05,
            "dragging the attack handle right must lengthen it, got {}",
            env.attack
        );
        assert!(env.attack <= ATTACK_MAX);
    }

    #[test]
    fn dragging_the_sustain_handle_changes_the_level() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 180.0));
        let mut env = envelope();
        let plot = rect.shrink2(vec2(10.0, 12.0));
        let [_, _, sustain_pos, _] =
            handle_positions(&EnvelopeSegments::of(&env), plot, env.sustain);
        let end = sustain_pos - egui::vec2(0.0, 50.0);
        let mut harness = crate::ui_test::Harness::new(420.0, 180.0);
        frame(&mut harness, vec![], rect, &mut env);
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(sustain_pos)],
            rect,
            &mut env,
        );
        frame(
            &mut harness,
            vec![pointer_button(sustain_pos, true)],
            rect,
            &mut env,
        );
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(end)],
            rect,
            &mut env,
        );
        frame(
            &mut harness,
            vec![pointer_button(end, false)],
            rect,
            &mut env,
        );
        assert!(
            env.sustain > 0.8,
            "dragging the sustain handle up must raise it, got {}",
            env.sustain
        );
        assert!((0.0..=1.0).contains(&env.sustain));
    }
}

// ---------------------------------------------------------------------------------------------
// 3. Keyboard strip
// ---------------------------------------------------------------------------------------------

/// The black keys' width as a fraction of a white key.
const BLACK_KEY_WIDTH_RATIO: f32 = 0.6;
/// The black keys' height as a fraction of the strip's height.
const BLACK_KEY_HEIGHT_RATIO: f32 = 0.62;

fn is_white(note: u8) -> bool {
    matches!(note % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11)
}

/// Clamps a MIDI note range to 0..=127 and orders it.
fn normalized_range(low: u8, high: u8) -> (u8, u8) {
    let low = low.min(127);
    let high = high.min(127);
    if low > high {
        (high, low)
    } else {
        (low, high)
    }
}

fn white_count(low: u8, high: u8) -> usize {
    (low..=high).filter(|note| is_white(*note)).count()
}

fn nth_white(low: u8, high: u8, index: usize) -> Option<u8> {
    (low..=high).filter(|note| is_white(*note)).nth(index)
}

/// A black key's width for a strip whose white keys are `white_key_width` points wide.
fn black_key_width(white_key_width: f32) -> f32 {
    (white_key_width * BLACK_KEY_WIDTH_RATIO).clamp(1.0, (white_key_width - 1.0).max(1.0))
}

/// The white key under a horizontal position, ignoring the black keys.
fn white_key_at(x: f32, width: f32, low: u8, high: u8) -> Option<u8> {
    if !x.is_finite() || !width.is_finite() || width <= 0.0 || x < 0.0 || x >= width {
        return None;
    }
    let (low, high) = normalized_range(low, high);
    let count = white_count(low, high);
    if count == 0 {
        return None;
    }
    let white_key_width = width / count as f32;
    let index = ((x / white_key_width).floor() as usize).min(count - 1);
    nth_white(low, high, index)
}

/// The MIDI note at horizontal position `x` in a strip of `width` points spanning
/// `low..=high`, or `None` outside the strip.
///
/// This is the pure hit test that does not need a `Ui`: `x` is measured from the strip's left
/// edge, and the point is treated as being in the black-key band at the top (a caller that has a
/// `y` uses the white-key band below it). Black keys are centred on the boundary between their
/// two white neighbours and are 60 % of a white key wide. A range whose first or last note is
/// black includes that clipped edge key.
pub fn key_at(x: f32, width: f32, low: u8, high: u8) -> Option<u8> {
    if !x.is_finite() || !width.is_finite() || width <= 0.0 || x < 0.0 || x >= width {
        return None;
    }
    let (low, high) = normalized_range(low, high);
    let count = white_count(low, high);
    if count == 0 {
        // A range of black notes only: the whole strip is that key.
        return Some(low);
    }
    let white_key_width = width / count as f32;
    let black_width = black_key_width(white_key_width);

    // A range that starts or ends on a black note carries a clipped black key at that edge.
    if !is_white(low) && x <= black_width * 0.5 {
        return Some(low);
    }
    if !is_white(high) && x >= width - black_width * 0.5 {
        return Some(high);
    }

    // A black key sits on the boundary after a white key when the next white is a tone higher.
    for index in 0..count.saturating_sub(1) {
        let (Some(current), Some(next)) =
            (nth_white(low, high, index), nth_white(low, high, index + 1))
        else {
            break;
        };
        if next == current + 2 {
            let centre = (index + 1) as f32 * white_key_width;
            if (x - centre).abs() <= black_width * 0.5 {
                return Some(current + 1);
            }
        }
    }

    let index = ((x / white_key_width).floor() as usize).min(count - 1);
    nth_white(low, high, index)
}

/// The note under a point given both axes: the black-key band at the top, white keys below.
fn key_at_point(x: f32, y: f32, width: f32, height: f32, low: u8, high: u8) -> Option<u8> {
    if y.is_finite() && y >= 0.0 && y <= height * BLACK_KEY_HEIGHT_RATIO {
        key_at(x, width, low, high)
    } else {
        white_key_at(x, width, low, high)
    }
}

/// Logic's name for a MIDI note: 60 is C3.
fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[note as usize % 12], note as i32 / 12 - 2)
}

/// The fixed geometry of a keyboard strip, shared by the white and black key drawing.
struct KeyBed {
    rect: Rect,
    black_height: f32,
    black_width: f32,
}

fn paint_black_key(
    painter: &egui::Painter,
    centre_x: f32,
    note: u8,
    bed: &KeyBed,
    held: &[u8],
    hovered: Option<u8>,
) {
    let key = Rect::from_min_max(
        pos2(centre_x - bed.black_width * 0.5, bed.rect.top()),
        pos2(
            centre_x + bed.black_width * 0.5,
            bed.rect.top() + bed.black_height,
        ),
    );
    let is_held = held.contains(&note);
    let fill = if is_held {
        ACCENT_DEEP
    } else if hovered == Some(note) {
        BG_TOP
    } else {
        BAR
    };
    painter.rect_filled(key, BLACK_KEY_RADIUS, fill);
    painter.rect_stroke(
        key,
        BLACK_KEY_RADIUS,
        Stroke::new(1.0, if is_held { ACCENT } else { EDGE }),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(key.left() + 2.0, key.top() + 1.0),
            pos2(key.right() - 2.0, key.top() + 1.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
}

/// An 88-key-style keyboard strip from MIDI note `low` to `high`.
///
/// White keys are equal widths; black keys sit at the correct boundaries (60 % of a white key
/// wide, 62 % of the strip high) and are drawn over the whites. Notes in `held` are filled with
/// the accent colour. The note under the pointer is returned while the primary button is pressed
/// on the strip — the caller starts an audition on the change to `Some` and stops it when the
/// call returns `None` again. The hovered key's name (Logic naming, 60 = C3) is shown in small
/// text. Pass `21..=108` for the full 88-key range.
pub fn keyboard_strip(ui: &mut Ui, rect: Rect, low: u8, high: u8, held: &[u8]) -> Option<u8> {
    if !rect.is_positive() {
        return None;
    }
    let (low, high) = normalized_range(low, high);
    let id = ui.make_persistent_id((
        "fx_blocks_keyboard",
        rect.left().to_bits(),
        rect.top().to_bits(),
    ));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), DISPLAY_TOP);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_BUTTON),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );

    let hovered_note = if response.hovered() {
        response.hover_pos().and_then(|pos| {
            key_at_point(
                pos.x - rect.left(),
                pos.y - rect.top(),
                rect.width(),
                rect.height(),
                low,
                high,
            )
        })
    } else {
        None
    };

    let count = white_count(low, high);
    if count == 0 {
        // An unusual but legal request: a range that contains no white key. One black key fills
        // the strip so the control is still usable.
        let is_held = held.contains(&low);
        painter.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(2),
            if is_held { ACCENT_DEEP } else { BAR },
        );
        if is_held {
            painter.rect_stroke(
                rect.shrink(1.0),
                CornerRadius::same(2),
                Stroke::new(1.0, ACCENT),
                StrokeKind::Inside,
            );
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        return if response.is_pointer_button_down_on() {
            Some(low)
        } else {
            None
        };
    }

    let white_key_width = rect.width() / count as f32;
    let black_height = rect.height() * BLACK_KEY_HEIGHT_RATIO;
    let black_width = black_key_width(white_key_width);
    let bed = KeyBed {
        rect,
        black_height,
        black_width,
    };

    for index in 0..count {
        let Some(note) = nth_white(low, high, index) else {
            break;
        };
        let left = rect.left() + index as f32 * white_key_width;
        let key = Rect::from_min_max(
            pos2(left, rect.top()),
            pos2(left + white_key_width, rect.bottom()),
        );
        let is_held = held.contains(&note);
        let fill = if is_held {
            ACCENT
        } else if hovered_note == Some(note) {
            CURVE
        } else {
            TEXT
        };
        painter.rect_filled(key, CornerRadius::same(2), fill);
        painter.rect_stroke(
            key,
            CornerRadius::same(2),
            Stroke::new(1.0, EDGE),
            StrokeKind::Inside,
        );
        if note % 12 == 0 && white_key_width >= 14.0 {
            painter.text(
                pos2(key.center().x, key.bottom() - 5.0),
                Align2::CENTER_BOTTOM,
                note_name(note),
                FontId::proportional(FONT_SMALL),
                if is_held { BG_BOTTOM } else { FAINT },
            );
        }
    }

    for index in 0..count.saturating_sub(1) {
        let (Some(current), Some(next)) =
            (nth_white(low, high, index), nth_white(low, high, index + 1))
        else {
            break;
        };
        if next != current + 2 {
            continue;
        }
        let centre = rect.left() + (index + 1) as f32 * white_key_width;
        paint_black_key(&painter, centre, current + 1, &bed, held, hovered_note);
    }
    if !is_white(low) {
        paint_black_key(&painter, rect.left(), low, &bed, held, hovered_note);
    }
    if !is_white(high) {
        paint_black_key(&painter, rect.right(), high, &bed, held, hovered_note);
    }

    if let Some(note) = hovered_note {
        let name = note_name(note);
        let galley = painter.layout_no_wrap(name, FontId::proportional(FONT_SMALL), TEXT);
        let chip = Rect::from_min_size(
            pos2(rect.right() - galley.size().x - 12.0, rect.top() + 4.0),
            galley.size() + vec2(8.0, 4.0),
        );
        painter.rect_filled(chip, CornerRadius::same(3), TIP_BG);
        painter.rect_stroke(
            chip,
            CornerRadius::same(3),
            Stroke::new(1.0, EDGE),
            StrokeKind::Inside,
        );
        painter.galley(chip.center() - galley.size() * 0.5, galley, TEXT);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if response.is_pointer_button_down_on() {
        if let Some(pos) = response.interact_pointer_pos() {
            if rect.contains(pos) {
                return key_at_point(
                    pos.x - rect.left(),
                    pos.y - rect.top(),
                    rect.width(),
                    rect.height(),
                    low,
                    high,
                );
            }
        }
    }
    None
}

#[cfg(test)]
mod keyboard_strip_tests {
    use super::*;

    const WIDTH: f32 = 880.0;
    const LOW: u8 = 21;
    const HIGH: u8 = 108;

    fn white_key_width() -> f32 {
        WIDTH / white_count(LOW, HIGH) as f32
    }

    #[test]
    fn the_full_88_key_range_starts_and_ends_on_white_keys() {
        assert_eq!(white_count(21, 108), 52);
        assert!(is_white(21));
        assert!(is_white(108));
        assert_eq!(note_name(21), "A-1");
        assert_eq!(note_name(108), "C7");
        assert_eq!(key_at(0.0, WIDTH, LOW, HIGH), Some(21));
        assert_eq!(key_at(WIDTH - 0.1, WIDTH, LOW, HIGH), Some(108));
    }

    #[test]
    fn every_white_key_is_the_same_width() {
        let step = white_key_width();
        for (index, note) in (LOW..=HIGH).filter(|note| is_white(*note)).enumerate() {
            let centre = (index as f32 + 0.5) * step;
            assert_eq!(
                key_at(centre, WIDTH, LOW, HIGH),
                Some(note),
                "white key {note} at {centre}"
            );
        }
    }

    #[test]
    fn a_click_on_a_black_key_returns_the_black_note() {
        let step = white_key_width();
        let black = black_key_width(step);
        // A#0 sits on the A0/B0 boundary, one white key from the left.
        let boundary = step;
        assert_eq!(key_at(boundary, WIDTH, LOW, HIGH), Some(22));
        assert_eq!(
            key_at(boundary - black * 0.5 - 0.5, WIDTH, LOW, HIGH),
            Some(21)
        );
        assert_eq!(key_at(boundary + black * 0.4, WIDTH, LOW, HIGH), Some(22));
        assert_eq!(key_at(boundary - black * 0.4, WIDTH, LOW, HIGH), Some(22));
        // Just past the black key's right edge is B0.
        assert_eq!(
            key_at(boundary + black * 0.5 + 0.5, WIDTH, LOW, HIGH),
            Some(23)
        );
    }

    #[test]
    fn e_to_f_and_b_to_c_have_no_black_key() {
        let step = white_key_width();
        for (low_white, high_white) in [(28, 29), (35, 36), (40, 41)] {
            assert!(is_white(low_white) && is_white(high_white));
            let index = (LOW..=HIGH)
                .filter(|note| is_white(*note))
                .position(|note| note == low_white)
                .expect("white key in the range");
            let boundary = (index + 1) as f32 * step;
            assert_eq!(key_at(boundary - 0.01, WIDTH, LOW, HIGH), Some(low_white));
            assert_eq!(key_at(boundary, WIDTH, LOW, HIGH), Some(high_white));
            assert_eq!(key_at(boundary + 0.01, WIDTH, LOW, HIGH), Some(high_white));
        }
    }

    #[test]
    fn every_note_in_the_range_can_be_reached() {
        let step = white_key_width();
        let mut reached = Vec::new();
        for index in 0..white_count(LOW, HIGH) {
            let note = nth_white(LOW, HIGH, index).unwrap();
            reached.push(key_at((index as f32 + 0.5) * step, WIDTH, LOW, HIGH).unwrap());
            assert_eq!(reached.last(), Some(&note));
        }
        for index in 0..white_count(LOW, HIGH).saturating_sub(1) {
            let note = key_at((index + 1) as f32 * step, WIDTH, LOW, HIGH).unwrap();
            if !is_white(note) {
                reached.push(note);
            }
        }
        for note in LOW..=HIGH {
            assert!(reached.contains(&note), "note {note} is unreachable");
        }
    }

    #[test]
    fn out_of_range_points_return_none() {
        assert_eq!(key_at(-0.1, WIDTH, LOW, HIGH), None);
        assert_eq!(key_at(-100.0, WIDTH, LOW, HIGH), None);
        assert_eq!(key_at(WIDTH, WIDTH, LOW, HIGH), None);
        assert_eq!(key_at(WIDTH + 1.0, WIDTH, LOW, HIGH), None);
        assert_eq!(key_at(f32::NAN, WIDTH, LOW, HIGH), None);
        assert_eq!(key_at(0.0, 0.0, LOW, HIGH), None);
        assert_eq!(key_at(0.0, -20.0, LOW, HIGH), None);
        assert_eq!(key_at(0.0, f32::NAN, LOW, HIGH), None);
    }

    #[test]
    fn a_reversed_or_clamped_range_is_normalised() {
        assert_eq!(key_at(0.0, WIDTH, HIGH, LOW), Some(LOW));
        assert_eq!(key_at(WIDTH - 0.1, WIDTH, HIGH, LOW), Some(HIGH));
        assert_eq!(key_at(0.0, WIDTH, 200, 220), Some(127));
        assert_eq!(key_at(0.0, WIDTH, 127, 0), Some(0));
    }

    #[test]
    fn a_small_range_has_the_right_key_count() {
        // C3..C4 in Logic naming: eight white keys, five black.
        assert_eq!(white_count(48, 60), 8);
        assert_eq!(key_at(0.0, 80.0, 48, 60), Some(48));
        assert_eq!(key_at(79.9, 80.0, 48, 60), Some(60));
        assert_eq!(key_at(10.0, 80.0, 48, 60), Some(49));
        assert_eq!(key_at(5.0, 80.0, 48, 60), Some(48));
        assert_eq!(key_at(15.0, 80.0, 48, 60), Some(50));
    }

    #[test]
    fn edge_black_notes_are_included() {
        // A range that starts on C#3: the clipped black key at the left edge is reachable.
        assert_eq!(key_at(0.0, 80.0, 49, 60), Some(49));
        assert_eq!(key_at(1.0, 80.0, 49, 60), Some(49));
        // ...and a range that ends on a black note has one at the right edge.
        assert_eq!(key_at(79.9, 80.0, 48, 61), Some(61));
        // A range of only black notes is still a round trip.
        assert_eq!(key_at(0.0, 80.0, 61, 61), Some(61));
        assert_eq!(white_key_at(0.0, 80.0, 61, 61), None);
    }

    #[test]
    fn note_names_follow_logic() {
        assert_eq!(note_name(0), "C-2");
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(69), "A3");
        assert_eq!(note_name(127), "G8");
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        harness: &mut crate::ui_test::Harness,
        events: Vec<egui::Event>,
        rect: Rect,
        last: &mut Option<u8>,
    ) {
        harness.frame(events, |ui| {
            *last = keyboard_strip(ui, rect, LOW, HIGH, &[60, 64]);
        });
    }

    #[test]
    fn clicking_the_strip_auditions_the_note_under_the_pointer() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(WIDTH, 80.0));
        let step = white_key_width();
        let black_pos = egui::pos2(step, 10.0);
        let white_pos = egui::pos2(step, 70.0);
        let mut last = None;
        let mut harness = crate::ui_test::Harness::new(WIDTH, 80.0);
        frame(&mut harness, vec![], rect, &mut last);
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(black_pos)],
            rect,
            &mut last,
        );
        frame(
            &mut harness,
            vec![pointer_button(black_pos, true)],
            rect,
            &mut last,
        );
        assert_eq!(last, Some(22), "the A#0 black key must be auditioned");
        frame(
            &mut harness,
            vec![pointer_button(black_pos, false)],
            rect,
            &mut last,
        );
        assert_eq!(last, None, "letting go must stop the audition");
        frame(
            &mut harness,
            vec![egui::Event::PointerMoved(white_pos)],
            rect,
            &mut last,
        );
        frame(
            &mut harness,
            vec![pointer_button(white_pos, true)],
            rect,
            &mut last,
        );
        assert_eq!(
            last,
            Some(23),
            "below the black keys the same x is the B0 white key"
        );
    }
}
