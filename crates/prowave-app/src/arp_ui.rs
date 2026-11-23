//! The Arpeggiator window (design round 3): the board's 32-step grid, the held-notes keyboard
//! and Logic's control set, driving a track's MIDI FX slot.
//!
//! The Arpeggiator is a **MIDI effect**: its notes are made in the track's MIDI FX chain
//! (`crate::midi_fx::render_arp`, over the engine's `prowave_engine::arp` note logic) and never
//! in the audio chain. The window edits the `MidiFx::Arpeggiator` settings of one track's slot;
//! every change bumps the song revision so the engine gets the new notes, exactly as the other
//! MIDI FX do.
//!
//! The screen is built to `claude/plugin-design/round3/Arpeggiator.dc.html` (900×580): the step
//! grid with the Velocity / Gate / Pitch lanes, the held-notes keyboard, and the control panel.
//! Own artwork and names; Logic's names are working names for the import map only.
use crate::fx_look;
use crate::i18n::tr;
use crate::midi_fx::{ArpLane, ArpPattern, ArpSettings, ArpStep, MidiFx, MAX_ARP_STEPS};
use crate::model::Project;
use crate::pattern::StepRate;
use crate::UiState;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use prowave_engine::NoteEvent;

/// The board's size, including its two bars (44 px top, 34 px bottom like the design system).
pub(crate) const W: f32 = 900.0;
pub(crate) const H: f32 = 580.0;
const TOP: f32 = 44.0;
const BOT: f32 = 34.0;

/// Where the board puts the three panels (from `gen4_logicfx.py`'s `board_arp`).
const GRID: Rect = Rect {
    min: egui::pos2(14.0, 58.0),
    max: egui::pos2(886.0, 248.0),
};
const KEYS: Rect = Rect {
    min: egui::pos2(14.0, 262.0),
    max: egui::pos2(886.0, 332.0),
};
const CTL_Y: f32 = 342.0;
const CTL_H: f32 = 176.0;

fn polyline(painter: &egui::Painter, pts: &[Pos2], color: Color32, width: f32) {
    painter.add(Shape::line(pts.to_vec(), Stroke::new(width, color)));
}

fn glass_panel(painter: &egui::Painter, rect: Rect, radius: u8) {
    painter.rect_filled(rect, CornerRadius::same(radius), fx_look::tokens::glass());
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, fx_look::tokens::glass_edge()),
        StrokeKind::Inside,
    );
}

fn caps(painter: &egui::Painter, at: Pos2, text: &str, align: egui::Align2, color: Color32) {
    painter.text(at, align, text.to_uppercase(), FontId::proportional(9.0), color);
}

fn pattern_name(p: ArpPattern) -> &'static str {
    match p {
        ArpPattern::Up => tr("Up"),
        ArpPattern::Down => tr("Down"),
        ArpPattern::UpDown => tr("Up/Down"),
        ArpPattern::OutsideIn => tr("Outside-in"),
        ArpPattern::Random => tr("Random"),
        ArpPattern::AsPlayed => tr("As Played"),
    }
}

fn pattern_order() -> [ArpPattern; 6] {
    [
        ArpPattern::Up,
        ArpPattern::Down,
        ArpPattern::UpDown,
        ArpPattern::OutsideIn,
        ArpPattern::Random,
        ArpPattern::AsPlayed,
    ]
}

fn lane_name(l: ArpLane) -> &'static str {
    match l {
        ArpLane::Velocity => tr("Velocity"),
        ArpLane::Gate => tr("Gate"),
        ArpLane::Pitch => tr("Pitch"),
    }
}

fn lane_order() -> [ArpLane; 3] {
    [ArpLane::Velocity, ArpLane::Gate, ArpLane::Pitch]
}

/// The track's notes in the first `bars` bars, as engine notes, for the keyboard's display.
fn displayed_notes(p: &Project, ti: usize, bars: f64) -> Vec<NoteEvent> {
    let Some(track) = p.tracks.get(ti) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for region in &track.regions {
        if region.params.mute {
            continue;
        }
        let origin = p.region_start_beats(region);
        for n in &region.notes {
            if n.muted {
                continue;
            }
            let start = origin + f64::from(n.start);
            if start >= bars * 4.0 {
                continue;
            }
            out.push(NoteEvent {
                start_beat: start,
                end_beat: start + f64::from(n.len).max(1e-3),
                pitch: n.pitch,
                vel: n.vel,
                track: ti as u16,
            });
        }
    }
    out
}

/// A knob for a plain setting number (the arp's settings are not `ParamInfo`s). It edits the
/// value in place and returns whether it changed.
fn knob(
    ui: &mut Ui,
    at: Pos2,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    default: f32,
    size: f32,
    text: &dyn Fn(f32) -> String,
) -> bool {
    // The label is painted (and clipped) inside the cell, so the cell is as wide as the
    // translated label needs: a long one ("Length Rnd", "Vel Range") must not be cut.
    let width = (12.0 + label.chars().count() as f32 * 6.2).max(size).max(64.0);
    let cell = Rect::from_center_size(at, vec2(width, size + 27.0));
    let mut v = *value;
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(cell), |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                fx_look::knob(
                    ui,
                    fx_look::KnobSpec::new(label, &mut v, min, max, default)
                        .size(size)
                        .width(width)
                        .text(text),
                )
            })
            .inner
        })
        .inner;
    if response.changed() {
        *value = v;
        true
    } else {
        false
    }
}

/// The Arpeggiator window. It edits the MIDI FX slot `s.arp_editor` names; closing it clears the
/// field.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((ti, slot)) = s.arp_editor else {
        return;
    };
    // The slot can go away (the track deleted, the effect removed): close instead of editing
    // something else.
    let valid = p
        .tracks
        .get(ti)
        .and_then(|t| t.midi_fx.get(slot))
        .is_some_and(|slot| matches!(slot.fx, MidiFx::Arpeggiator(_)));
    if !valid {
        s.arp_editor = None;
        return;
    }
    let track_name = p.tracks[ti].name.clone();
    let open = p
        .tracks
        .get(ti)
        .and_then(|t| t.midi_fx.get(slot))
        .is_some_and(|slot| slot.on);
    let mut close = false;
    let mut changed = false;
    let beat = p.position_beats;
    let playing = p.playing;
    let input = displayed_notes(p, ti, 4.0);
    let mut open_editor = true;
    let mut window = egui::Window::new(tr("Arpeggiator"))
        .id(egui::Id::unique("arp_window"))
        .title_bar(false)
        .resizable(false)
        .open(&mut open_editor)
        .frame(fx_look::window_chrome());
    if let Some(at) = shot_window_pos() {
        window = window.fixed_pos(at);
    }
    window.show(ctx, |ui| {
            let body = fx_look::window_frame(ui);
            body.show(ui, |ui| {
                let (win, _) = ui.allocate_exact_size(vec2(W, H), Sense::hover());
                let painter = ui.painter_at(win);
                // The design system's two bars.
                fx_look::paint_bar(&painter, Rect::from_min_size(win.min, vec2(W, TOP)), true);
                fx_look::paint_bar(
                    &painter,
                    Rect::from_min_size(pos2(win.left(), win.bottom() - BOT), vec2(W, BOT)),
                    false,
                );
                // Header: name, family, the slot's power switch and the close button.
                painter.circle_filled(pos2(win.left() + 26.0, win.top() + 22.0), 11.0, fx_look::tokens::accent_deep());
                painter.text(
                    pos2(win.left() + 26.0, win.top() + 22.0),
                    egui::Align2::CENTER_CENTER,
                    "A",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                painter.text(
                    pos2(win.left() + 46.0, win.top() + 16.0),
                    egui::Align2::LEFT_CENTER,
                    tr("Arpeggiator"),
                    FontId::proportional(14.0),
                    fx_look::tokens::text(),
                );
                painter.text(
                    pos2(win.left() + 46.0, win.top() + 31.0),
                    egui::Align2::LEFT_CENTER,
                    tr("MIDI effect"),
                    FontId::proportional(10.0),
                    fx_look::tokens::label(),
                );
                caps(
                    &painter,
                    pos2(win.left() + 380.0, win.top() + 22.0),
                    &trf("MIDI FX of {}", &[&track_name]),
                    egui::Align2::CENTER_CENTER,
                    fx_look::tokens::faint(),
                );
                // Power switch (the slot's On) and close.
                let power = Rect::from_center_size(pos2(win.right() - 74.0, win.top() + 22.0), vec2(26.0, 18.0));
                let resp = ui.interact(power, ui.make_persistent_id(("arp_power", ti, slot)), Sense::click());
                let knob = pos2(
                    if open { power.right() - 8.0 } else { power.left() + 8.0 },
                    power.center().y,
                );
                painter.rect_filled(power, CornerRadius::same(9), if open { fx_look::tokens::accent_deep() } else { Color32::from_white_alpha(18) });
                painter.circle_filled(knob, 7.0, Color32::from_rgb(0xf2, 0xf5, 0xfa));
                if resp.clicked() {
                    if let Some(slot) = p.tracks[ti].midi_fx.get_mut(slot) {
                        slot.on = !slot.on;
                        changed = true;
                    }
                }
                painter.text(
                    pos2(win.right() - 44.0, win.top() + 22.0),
                    egui::Align2::LEFT_CENTER,
                    if open { tr("On") } else { tr("Off") },
                    FontId::proportional(10.5),
                    fx_look::tokens::label(),
                );
                let close_rect = Rect::from_center_size(pos2(win.right() - 18.0, win.top() + 22.0), vec2(22.0, 22.0));
                let cresp = ui.interact(close_rect, ui.make_persistent_id(("arp_close", ti, slot)), Sense::click());
                painter.text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(12.0),
                    fx_look::tokens::label(),
                );
                if cresp.clicked() {
                    close = true;
                }
                // The board, in its own coordinates.
                let o = win.min;
                let board = Rect::from_min_size(o, vec2(W, H));
                draw_board(ui, &painter, board, p, ti, slot, beat, playing, &input, &mut changed);
            });
            fx_look::finish_window(ui, Rect::from_min_size(ui.min_rect().min, vec2(W, H)));
        });
    if close || !open_editor {
        s.arp_editor = None;
    }
    if changed {
        p.song_rev += 1;
    }
}

fn trf(text: &str, args: &[&dyn std::fmt::Display]) -> String {
    crate::i18n::trf(text, args)
}

#[allow(clippy::too_many_arguments)]
fn draw_board(
    ui: &mut Ui,
    painter: &egui::Painter,
    board: Rect,
    p: &mut Project,
    ti: usize,
    slot: usize,
    beat: f64,
    playing: bool,
    input: &[NoteEvent],
    changed: &mut bool,
) {
    if p.tracks.get(ti).and_then(|t| t.midi_fx.get(slot)).is_none() {
        return;
    }
    // The board's absolute rectangles, in window coordinates.
    let grid = Rect::from_min_max(
        pos2(board.left() + GRID.min.x, board.top() + GRID.min.y),
        pos2(board.left() + GRID.max.x, board.top() + GRID.max.y),
    );
    let keys = Rect::from_min_max(
        pos2(board.left() + KEYS.min.x, board.top() + KEYS.min.y),
        pos2(board.left() + KEYS.max.x, board.top() + KEYS.max.y),
    );
    let ctl = Rect::from_min_size(
        pos2(board.left() + 14.0, board.top() + CTL_Y),
        vec2(872.0, CTL_H),
    );
    // Work on a copy: the settings are written back when they change.
    let (mut settings, was_on) = match &p.tracks[ti].midi_fx[slot].fx {
        MidiFx::Arpeggiator(settings) => ((**settings).clone(), p.tracks[ti].midi_fx[slot].on),
        _ => return,
    };
    let mut edited = false;
    // -- the step grid -------------------------------------------------------------------
    glass_panel(painter, grid, 16);
    let steps = settings.steps.len().max(1);
    let header_h = 28.0;
    let cell_w = (grid.width() - 16.0) / steps as f32;
    let bar_top = grid.top() + header_h;
    let bar_h = grid.height() - header_h - 40.0;
    caps(
        painter,
        pos2(grid.left() + 8.0, grid.top() + 6.0),
        tr("Velocity · Step On/Off · Tie · Pitch Colour"),
        egui::Align2::LEFT_TOP,
        fx_look::tokens::label(),
    );
    // The current step, from the transport position: the grid follows the music.
    let step_idx = if playing && settings.step_beats() > 0.0 {
        let bar_step = (beat / settings.step_beats()).floor().max(0.0) as usize;
        Some(bar_step % steps)
    } else {
        None
    };
    for i in 0..steps {
        let x = grid.left() + 8.0 + i as f32 * cell_w;
        let cell = Rect::from_min_size(pos2(x, bar_top), vec2(cell_w - 5.0, bar_h));
        let current = step_idx == Some(i);
        painter.rect_filled(
            cell,
            CornerRadius::same(8),
            Color32::from_black_alpha(82),
        );
        painter.rect_stroke(
            cell,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if current {
                    fx_look::tokens::accent().gamma_multiply(0.7)
                } else {
                    Color32::from_white_alpha(12)
                },
            ),
            StrokeKind::Inside,
        );
        let step = &settings.steps[i];
        let lane = settings.lane;
        // The bar's height and colour from the lane.
        let (v, color) = match lane {
            ArpLane::Velocity => (
                f32::from(step.velocity) / 127.0,
                pitch_colour(step.pitch),
            ),
            ArpLane::Gate => (f32::from(step.gate) / 100.0, fx_look::tokens::bands(3)),
            ArpLane::Pitch => (
                (f32::from(step.pitch) + 24.0) / 48.0,
                pitch_colour(step.pitch),
            ),
        };
        if step.on {
            let h = bar_h * v.max(0.03);
            let bar = Rect::from_min_size(
                pos2(cell.left(), cell.bottom() - h),
                vec2(cell.width(), h),
            );
            painter.rect_filled(bar, CornerRadius::same(8), color.gamma_multiply(0.55));
            painter.rect_filled(
                Rect::from_min_size(bar.left_top(), vec2(cell.width(), 3.0)),
                CornerRadius::same(2),
                color,
            );
        }
        if step.tie {
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(cell.right() - 10.0, cell.bottom() - 26.0),
                    vec2(14.0, 4.0),
                ),
                CornerRadius::same(2),
                fx_look::tokens::text(),
            );
        }
        // The step number and its on/off dot.
        painter.text(
            pos2(cell.center().x, grid.bottom() - 30.0),
            egui::Align2::CENTER_TOP,
            format!("{}", i + 1),
            FontId::monospace(10.0),
            if current {
                fx_look::tokens::text()
            } else {
                fx_look::tokens::label()
            },
        );
        painter.circle_filled(
            pos2(cell.center().x, grid.bottom() - 13.0),
            5.0,
            if step.on {
                fx_look::tokens::accent()
            } else {
                Color32::from_white_alpha(30)
            },
        );
        // Click toggles the step; drag up/down edits the lane's value.
        let resp = ui.interact(
            cell,
            ui.make_persistent_id(("arp_step", ti, slot, i)),
            Sense::click_and_drag(),
        );
        if resp.clicked() {
            if let Some(step) = settings.steps.get_mut(i) {
                step.on = !step.on;
                edited = true;
            }
        }
        if resp.dragged() {
            let dy = resp.drag_delta().y;
            if dy.abs() > 0.5 {
                if let Some(step) = settings.steps.get_mut(i) {
                    match lane {
                        ArpLane::Velocity => {
                            let v = (f32::from(step.velocity) - dy * 1.6).clamp(1.0, 127.0);
                            step.velocity = v.round() as u8;
                        }
                        ArpLane::Gate => {
                            let v = (f32::from(step.gate) - dy * 1.2).clamp(5.0, 100.0);
                            step.gate = v.round() as u8;
                        }
                        ArpLane::Pitch => {
                            let v = (f32::from(step.pitch) - dy * 0.25).clamp(-24.0, 24.0);
                            step.pitch = v.round() as i8;
                        }
                    }
                    edited = true;
                }
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if resp.secondary_clicked() {
            if let Some(step) = settings.steps.get_mut(i) {
                step.tie = !step.tie;
                edited = true;
            }
        }
    }
    // Lane selector (right) and step count (left of it), as the board's header.
    let lanes = lane_order();
    let lane_rect = Rect::from_min_size(
        pos2(grid.right() - 240.0, grid.top() + 3.0),
        vec2(228.0, 22.0),
    );
    if let Some(i) = fx_look::segmented(
        ui,
        ui.make_persistent_id(("arp_lane", ti, slot)),
        &[lane_name(lanes[0]), lane_name(lanes[1]), lane_name(lanes[2])],
        settings.lane.index() as usize,
    ) {
        let _ = lane_rect;
        settings.lane = lanes[i];
        edited = true;
    }
    // -- the held-notes keyboard ---------------------------------------------------------
    glass_panel(painter, keys, 12);
    caps(
        painter,
        pos2(keys.left() + 8.0, keys.top() + 4.0),
        tr("Held Notes"),
        egui::Align2::LEFT_TOP,
        fx_look::tokens::label(),
    );
    caps(
        painter,
        pos2(keys.left() + 150.0, keys.top() + 4.0),
        tr("Arpeggio Notes"),
        egui::Align2::LEFT_TOP,
        fx_look::tokens::label(),
    );
    // The blue key is a note the track holds; the green one a note the arp will play from those.
    let held: std::collections::BTreeSet<u8> = input.iter().map(|n| n.pitch).collect();
    let generated: std::collections::BTreeSet<u8> = {
        let near: Vec<NoteEvent> = input
            .iter()
            .filter(|n| n.start_beat < 16.0)
            .cloned()
            .collect();
        crate::midi_fx::render_arp(near, &settings)
            .iter()
            .map(|n| n.pitch)
            .collect()
    };
    draw_keyboard(painter, keys, &held, &generated);
    // -- the control panel ---------------------------------------------------------------
    glass_panel(painter, ctl, 16);
    let x0 = ctl.left() + 16.0;
    let y0 = ctl.top() + 10.0;
    // Row 1: Direction, Lock, Latch.
    caps(
        painter,
        pos2(x0, y0),
        tr("Direction"),
        egui::Align2::LEFT_TOP,
        fx_look::tokens::label(),
    );
    let order = pattern_order();
    let mut dx = x0 + 64.0;
    for pattern in order {
        let label = pattern_name(pattern);
        let width = 12.0 + label.chars().count() as f32 * 7.0;
        let rect = Rect::from_min_size(pos2(dx, y0 - 2.0), vec2(width, 24.0));
        let lit = settings.pattern == pattern;
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            if lit {
                fx_look::tokens::accent_deep().gamma_multiply(0.85)
            } else {
                Color32::from_black_alpha(70)
            },
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if lit {
                fx_look::tokens::text()
            } else {
                fx_look::tokens::label()
            },
        );
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("arp_dir", ti, slot, pattern as u8)),
            Sense::click(),
        );
        if resp.clicked() {
            settings.pattern = pattern;
            edited = true;
        }
        dx += width + 4.0;
    }
    if toggle_at(ui, painter, pos2(560.0, y0 + 10.0), tr("Lock"), settings.lock) {
        settings.lock = !settings.lock;
        edited = true;
    }
    if toggle_at(ui, painter, pos2(812.0, y0 + 10.0), tr("Latch"), settings.latch) {
        settings.latch = !settings.latch;
        edited = true;
    }
    // Row 2: Rate and its feel, then Live/Grid, Capture and Clear.
    let ry = y0 + 54.0;
    let mut rate = settings.rate;
    if let Some(i) = rate_dropdown(
        ui,
        painter,
        Rect::from_min_size(pos2(x0, ry), vec2(90.0, 26.0)),
        rate,
    ) {
        rate = StepRate::ALL[i];
        settings.rate = rate;
        edited = true;
    }
    let feels = ["Straight", "Triplet", "Dotted"].map(|f| tr(f));
    let feels_rect = Rect::from_min_size(pos2(x0, ry + 36.0), vec2(200.0, 24.0));
    let mut feel_pick = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(feels_rect), |ui| {
        feel_pick = fx_look::segmented(
            ui,
            ui.make_persistent_id(("arp_feel", ti, slot)),
            &feels,
            settings.feel.index() as usize,
        );
    });
    if let Some(i) = feel_pick {
        settings.feel = crate::midi_fx::RateFeel::from_index(i as u8);
        edited = true;
    }
    let grid_rect = Rect::from_min_size(pos2(600.0, ry), vec2(104.0, 24.0));
    let mut grid_pick = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(grid_rect), |ui| {
        grid_pick = fx_look::segmented(
            ui,
            ui.make_persistent_id(("arp_grid", ti, slot)),
            &[tr("Live"), tr("Grid")],
            usize::from(settings.live_grid),
        );
    });
    if let Some(i) = grid_pick {
        settings.live_grid = i == 1;
        edited = true;
    }
    let breathe = Rect::from_min_size(pos2(712.0, ry), vec2(70.0, 24.0));
    painter.rect_filled(breathe, CornerRadius::same(6), Color32::from_white_alpha(10));
    painter.text(
        breathe.center(),
        egui::Align2::CENTER_CENTER,
        tr("Capture"),
        FontId::proportional(11.0),
        fx_look::tokens::faint(),
    );
    ui.interact(
        breathe,
        ui.make_persistent_id(("arp_capture", ti, slot)),
        Sense::hover(),
    )
    .on_hover_text(tr("Region capture is a later ticket (A2): the arpeggio is played live from the MIDI FX chain, not written to a region yet."));
    if button_at(
        ui,
        painter,
        Rect::from_min_size(pos2(788.0, ry), vec2(56.0, 24.0)),
        tr("Clear"),
    ) {
        settings.steps = (0..settings.steps.len().max(1))
            .map(|_| ArpStep::default())
            .collect();
        edited = true;
    }
    // Row 3: Oct Range / Inversions and the four positions.
    caps(
        painter,
        pos2(150.0, ry + 10.0),
        tr("Oct Range · Inversions"),
        egui::Align2::LEFT_BOTTOM,
        fx_look::tokens::label(),
    );
    let oct_rect = Rect::from_min_size(pos2(150.0, ry + 14.0), vec2(160.0, 24.0));
    let mut oct_pick = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(oct_rect), |ui| {
        oct_pick = fx_look::segmented(
            ui,
            ui.make_persistent_id(("arp_octmode", ti, slot)),
            &[tr("Oct Range"), tr("Inversions")],
            usize::from(settings.inversion_mode),
        );
    });
    if let Some(i) = oct_pick {
        settings.inversion_mode = i == 1;
        edited = true;
    }
    caps(
        painter,
        pos2(330.0, ry + 10.0),
        tr("Position"),
        egui::Align2::LEFT_BOTTOM,
        fx_look::tokens::label(),
    );
    let pos_rect = Rect::from_min_size(pos2(330.0, ry + 14.0), vec2(110.0, 24.0));
    let mut pos_pick = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(pos_rect), |ui| {
        pos_pick = fx_look::segmented(
            ui,
            ui.make_persistent_id(("arp_position", ti, slot)),
            &["1", "2", "3", "4"],
            (settings.position.clamp(1, 4) - 1) as usize,
        );
    });
    if let Some(i) = pos_pick {
        settings.position = i as u8 + 1;
        if !settings.inversion_mode {
            settings.octaves = settings.position;
        }
        edited = true;
    }
    // Row 4: the six knobs, one row (Variation, Note Length [shown as Gate], Length Rnd,
    // Vel Base, Vel Range, Swing).
    let ky = ry + 46.0;
    let knob_x = |i: usize| 470.0 + 76.0 * i as f32;
    let mut variation = f32::from(settings.variation + 1);
    if knob(
        ui,
        pos2(knob_x(0), ky),
        tr("Variation"),
        &mut variation,
        1.0,
        4.0,
        1.0,
        34.0,
        &|v| format!("{}", v.round() as i32),
    ) {
        settings.variation = (variation.round().clamp(1.0, 4.0) as u8) - 1;
        edited = true;
    }
    let mut note_length = f32::from(settings.note_length);
    if knob(
        ui,
        pos2(knob_x(1), ky),
        tr("Gate"),
        &mut note_length,
        5.0,
        100.0,
        80.0,
        34.0,
        &|v| format!("{v:.0} %"),
    ) {
        settings.note_length = note_length.round().clamp(5.0, 100.0) as u8;
        edited = true;
    }
    let mut length_rnd = f32::from(settings.length_rnd);
    if knob(
        ui,
        pos2(knob_x(2), ky),
        tr("Length Rnd"),
        &mut length_rnd,
        0.0,
        100.0,
        0.0,
        34.0,
        &|v| format!("{v:.0} %"),
    ) {
        settings.length_rnd = length_rnd.round().clamp(0.0, 100.0) as u8;
        edited = true;
    }
    let mut vel_base = f32::from(settings.velocity_base);
    if knob(
        ui,
        pos2(knob_x(3), ky),
        tr("Vel Base"),
        &mut vel_base,
        1.0,
        127.0,
        127.0,
        34.0,
        &|v| format!("{}", v.round() as i32),
    ) {
        settings.velocity_base = vel_base.round().clamp(1.0, 127.0) as u8;
        edited = true;
    }
    let mut vel_range = f32::from(settings.velocity_range);
    if knob(
        ui,
        pos2(knob_x(4), ky),
        tr("Vel Range"),
        &mut vel_range,
        0.0,
        127.0,
        0.0,
        34.0,
        &|v| format!("{}", v.round() as i32),
    ) {
        settings.velocity_range = vel_range.round().clamp(0.0, 127.0) as u8;
        edited = true;
    }
    let mut swing = f32::from(settings.swing);
    if knob(
        ui,
        pos2(knob_x(5), ky),
        tr("Swing"),
        &mut swing,
        0.0,
        50.0,
        12.0,
        34.0,
        &|v| format!("{v:.0} %"),
    ) {
        settings.swing = swing.round().clamp(0.0, 50.0) as u8;
        edited = true;
    }
    // The grid's length: 16 or 32 steps, at the panel's bottom left.
    if let Some(mut len) = steps_selector(ui, painter, pos2(x0, ctl.bottom() - 30.0), settings.steps.len()) {
        if len != settings.steps.len() {
            len = len.clamp(1, MAX_ARP_STEPS);
            settings.steps.resize(len, ArpStep::default());
            settings.steps.truncate(len);
            edited = true;
        }
    }
    // The footer's informational read-outs, as the board has them.
    let foot_y = board.bottom() - BOT + 17.0;
    let footer = [
        tr("MIDI Learn"),
        "|",
        tr("Channel All"),
        "|",
        tr("Tempo Host 120 BPM"),
        "|",
        tr("Panic"),
    ];
    let mut fx = board.left() + 14.0;
    for item in footer {
        painter.text(
            pos2(fx, foot_y),
            egui::Align2::LEFT_CENTER,
            item,
            FontId::proportional(10.0),
            fx_look::tokens::label(),
        );
        fx += 12.0 + item.chars().count() as f32 * 5.6;
    }
    // Write the settings back once, if anything moved; the song revision tells the engine.
    if edited {
        if let MidiFx::Arpeggiator(stored) = &mut p.tracks[ti].midi_fx[slot].fx {
            **stored = settings;
        }
        if !was_on {
            // Editing an effect the chain has switched off does not switch it back on.
            p.tracks[ti].midi_fx[slot].on = false;
        }
        *changed = true;
    }
}

fn pitch_colour(semitone: i8) -> Color32 {
    let pos = (f32::from(semitone) + 24.0) / 48.0;
    Color32::from_rgb(
        (90.0 + 140.0 * pos) as u8,
        (90.0 + 60.0 * (1.0 - pos)) as u8,
        (230.0 - 90.0 * pos) as u8,
    )
}

/// A small design-system switch with a label, at a board position; returns whether it clicked.
fn toggle_at(ui: &mut Ui, painter: &egui::Painter, at: Pos2, label: &str, on: bool) -> bool {
    let width = 40.0 + label.chars().count() as f32 * 6.0;
    let rect = Rect::from_center_size(at, vec2(width, 20.0));
    let painter = painter.with_clip_rect(Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(rect.right() + 200.0, rect.bottom()),
    ));
    painter.text(
        pos2(rect.left() + 34.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        if on {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::label()
        },
    );
    let track = Rect::from_min_size(rect.left_top(), vec2(28.0, 16.0));
    painter.rect_filled(
        track,
        CornerRadius::same(8),
        if on {
            fx_look::tokens::accent_deep()
        } else {
            Color32::from_white_alpha(20)
        },
    );
    painter.circle_filled(
        pos2(
            if on {
                track.right() - 8.0
            } else {
                track.left() + 8.0
            },
            track.center().y,
        ),
        6.0,
        Color32::from_rgb(0xf2, 0xf5, 0xfa),
    );
    let resp = ui.interact(rect, ui.make_persistent_id(("arp_toggle", at.x as i32, at.y as i32)), Sense::click());
    resp.clicked()
}

fn button_at(ui: &mut Ui, painter: &egui::Painter, rect: Rect, label: &str) -> bool {
    let hot = ui
        .interact(rect, ui.make_persistent_id(("arp_btn", rect.min.x as i32, rect.min.y as i32)), Sense::click())
        .hovered();
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        if hot {
            Color32::from_white_alpha(24)
        } else {
            Color32::from_white_alpha(12)
        },
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        fx_look::tokens::text(),
    );
    ui.interact(rect, ui.make_persistent_id(("arp_btn_click", rect.min.x as i32, rect.min.y as i32)), Sense::click())
        .clicked()
}

/// The Rate dropdown (1/4, 1/8, 1/16, 1/32), drawn like the board's.
fn rate_dropdown(ui: &mut Ui, painter: &egui::Painter, rect: Rect, rate: StepRate) -> Option<usize> {
    painter.rect_filled(rect, CornerRadius::same(7), Color32::from_black_alpha(70));
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0, Color32::from_white_alpha(20)),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.left() + 9.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        rate.name(),
        FontId::proportional(11.5),
        fx_look::tokens::text(),
    );
    let c = pos2(rect.right() - 12.0, rect.center().y);
    polyline(
        painter,
        &[pos2(c.x - 4.0, c.y - 2.0), pos2(c.x, c.y + 2.0), pos2(c.x + 4.0, c.y - 2.0)],
        fx_look::tokens::label(),
        1.4,
    );
    let resp = ui.interact(rect, ui.make_persistent_id(("arp_rate_dd", rect.min.x as i32)), Sense::click());
    let mut picked = None;
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(rect.width());
        for (i, r) in StepRate::ALL.iter().enumerate() {
            if ui.selectable_label(*r == rate, r.name()).clicked() {
                picked = Some(i);
                ui.close();
            }
        }
    });
    picked
}

/// The step-count chooser (16 / 32) at a board position: the grid can be 16 or 32 steps long.
fn steps_selector(ui: &mut Ui, painter: &egui::Painter, at: Pos2, len: usize) -> Option<usize> {
    let rect = Rect::from_min_size(at, vec2(80.0, 20.0));
    painter.text(
        pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        tr("Steps"),
        FontId::proportional(9.0),
        fx_look::tokens::label(),
    );
    let seg = Rect::from_min_size(pos2(rect.left() + 34.0, rect.top()), vec2(46.0, 20.0));
    let lit = usize::from(len > 16);
    let mut picked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(seg), |ui| {
        picked = fx_look::segmented(
            ui,
            ui.make_persistent_id(("arp_steps", rect.min.x as i32)),
            &["16", "32"],
            lit,
        );
    });
    picked.map(|i| if i == 0 { 16 } else { 32 })
}

/// The held-notes keyboard: blue = held by the track's regions, green = the notes the arp makes
/// from them (octave range and inversions included), white = free keys.
fn draw_keyboard(
    painter: &egui::Painter,
    rect: Rect,
    held: &std::collections::BTreeSet<u8>,
    generated: &std::collections::BTreeSet<u8>,
) {
    // Four octaves from C1 (36) up, like the board.
    let low = 36u8;
    let octaves = 4;
    let white_semis = [0u8, 2, 4, 5, 7, 9, 11];
    let n_white = white_semis.len() * octaves;
    let key_top = rect.top() + 22.0;
    let key_h = 40.0;
    let ww = (rect.width() - 16.0) / n_white as f32;
    let mut k = 0usize;
    for oct in 0..octaves {
        for semi in white_semis {
            let n = low + 12 * oct as u8 + semi;
            let x = rect.left() + 8.0 + k as f32 * ww;
            let key = Rect::from_min_size(pos2(x, key_top), vec2(ww - 1.5, key_h));
            let fill = if held.contains(&n) {
                fx_look::tokens::accent()
            } else if generated.contains(&n) {
                Color32::from_rgb(0x3a, 0xc8, 0x8a)
            } else {
                Color32::from_rgb(0xc9, 0xd2, 0xe2)
            };
            painter.rect_filled(key, CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 }, fill);
            painter.line_segment(
                [key.left_bottom(), key.right_bottom()],
                Stroke::new(2.0, Color32::from_black_alpha(40)),
            );
            k += 1;
        }
    }
    // The black keys, drawn over the white ones.
    k = 0;
    for oct in 0..octaves {
        for (i, semi) in white_semis.iter().enumerate() {
            if matches!(semi, 0 | 2 | 5 | 7 | 9) {
                let n = low + 12 * oct as u8 + semi + 1;
                let x = rect.left() + 8.0 + k as f32 * ww + ww * 0.62;
                let key = Rect::from_min_size(pos2(x, key_top), vec2(ww * 0.62, 24.0));
                let fill = if held.contains(&n) {
                    fx_look::tokens::accent_deep()
                } else if generated.contains(&n) {
                    Color32::from_rgb(0x2b, 0x9f, 0x70)
                } else {
                    Color32::from_rgb(0x1a, 0x20, 0x2b)
                };
                painter.rect_filled(key, CornerRadius { nw: 0, ne: 0, sw: 3, se: 3 }, fill);
                let _ = i;
            }
            k += 1;
        }
    }
    // The legend dots, as the board draws them.
    painter.circle_filled(pos2(rect.left() + 96.0, rect.top() + 9.0), 4.0, fx_look::tokens::accent());
    painter.circle_filled(
        pos2(rect.left() + 262.0, rect.top() + 9.0),
        4.0,
        Color32::from_rgb(0x3a, 0xc8, 0x8a),
    );
}

/// The window position a layout picture asks for with `PROWAVE_SHOT_FX_POS=x,y` (points).
fn shot_window_pos() -> Option<egui::Pos2> {
    if cfg!(test) {
        return None;
    }
    let text = std::env::var("PROWAVE_SHOT_FX_POS").ok()?;
    let (x, y) = text.split_once(',')?;
    Some(pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    fn arp(settings: ArpSettings) -> UiState {
        let mut s = UiState::new();
        s.arp_editor = Some((0, 0));
        s
    }

    #[test]
    fn the_window_draws_and_edits_the_slot() {
        let mut p = Project::demo();
        p.tracks[0].midi_fx = vec![crate::midi_fx::FxSlot {
            fx: MidiFx::Arpeggiator(Box::new(ArpSettings::default())),
            on: true,
        }];
        let mut s = arp(ArpSettings::default());
        let mut h = Harness::new(1100.0, 800.0);
        let rev = p.song_rev;
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.arp_editor.is_some());
        assert_eq!(p.song_rev, rev, "looking changes nothing");
        assert!(matches!(
            p.tracks[0].midi_fx[0].fx,
            MidiFx::Arpeggiator(_)
        ));
    }

    #[test]
    fn a_window_whose_slot_is_gone_closes() {
        let mut p = Project::demo();
        p.tracks[0].midi_fx.clear();
        let mut s = arp(ArpSettings::default());
        let mut h = Harness::new(1100.0, 800.0);
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert_eq!(s.arp_editor, None);
    }

    #[test]
    fn every_pattern_and_lane_has_a_name() {
        for p in pattern_order() {
            assert!(!pattern_name(p).is_empty());
        }
        for l in lane_order() {
            assert!(!lane_name(l).is_empty());
        }
    }
}
