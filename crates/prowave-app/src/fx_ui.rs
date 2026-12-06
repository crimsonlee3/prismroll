//! The window of an effect in a channel strip's Audio FX slot (Logic: the plug-in window).
//!
//! Each window has the same chrome: the effect's name, a family chip (EQ, Dynamics, Space,
//! Time, Drive, Filter), Bypass and Reset, one bespoke visualization, and a rack of knobs.
//! Every control is automatable: moving one while the project plays writes it, and it moves by
//! itself when its lane is played.
use crate::automation;
use crate::fx_look;
use crate::i18n::{tr, trf};
use crate::mixer::Meters;
use crate::model::{AutoTarget, Insert, Project, Track};
use crate::UiState;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Ui,
};
use prowave_engine::{
    delay_time_ms, oversampling_latencies, FxKind, ParamInfo, AMP_CABS, AMP_MODELS,
    DELAY_DIVISION_NAMES, OVERSAMPLING_NAMES,
};

/// Sample rate the curve of the EQs is drawn for.
const CURVE_RATE: f32 = 48_000.0;

/// Width and height of the Amp Designer's faceplate.
const AMP_W: f32 = 470.0;
const AMP_H: f32 = 146.0;

// The window palette, read from the active theme every time (see `fx_look::theme`).
fn win_bg() -> Color32 {
    fx_look::tokens::bg_bottom()
}
fn head_bg() -> Color32 {
    fx_look::tokens::bar()
}
fn line() -> Color32 {
    fx_look::tokens::edge()
}
fn txt() -> Color32 {
    fx_look::tokens::text()
}
fn dim() -> Color32 {
    fx_look::tokens::label()
}
fn faint() -> Color32 {
    fx_look::tokens::faint()
}
/// The one signal accent of the stock plug-in windows: Pro Wave blue.
fn accent() -> Color32 {
    fx_look::tokens::accent()
}

/// A slider the user moved: parameter number, new value, and whether the gesture ended.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edit {
    pub(crate) param: usize,
    pub(crate) value: f32,
    pub(crate) ended: bool,
}

/// The family an effect belongs to; it chooses the accent and the copy in the header.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Eq,
    Dynamics,
    Space,
    Time,
    Drive,
    Filter,
}

fn family(kind: FxKind) -> (Family, &'static str, Color32) {
    let (family, name) = match kind {
        // A plug-in has its own window (a LADSPA one `plugin_rack`, a hosted one `plugin_window`).
        FxKind::Plugin => (Family::Filter, "Plug-in"),
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::ConsoleEq
        | FxKind::GraphicEq => (Family::Eq, "EQ"),
        FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::DeEsser
        | FxKind::Limiter
        | FxKind::Fet76
        | FxKind::Opto2a
        | FxKind::BusVca
        | FxKind::ClassicVca => (Family::Dynamics, "Dynamics"),
        FxKind::Reverb | FxKind::ColourVerb | FxKind::SilkVerb => (Family::Space, "Space"),
        FxKind::Delay | FxKind::Chorus | FxKind::Phaser | FxKind::Flanger | FxKind::Spreader => {
            (Family::Time, "Time")
        }
        FxKind::Overdrive | FxKind::Amp => (Family::Drive, "Drive"),
        FxKind::Filter => (Family::Filter, "Filter"),
        FxKind::PitchCorrection => (Family::Filter, "Pitch"),
    };
    // The design system has one accent, Pro Wave blue, in every window.
    (family, name, accent())
}

/// The window size index a layout picture asks for with `PROWAVE_FX_SIZE=S` (S, M, L or XL).
#[cfg(not(test))]
fn shot_size_index(value: &str) -> Option<usize> {
    match value.trim().to_ascii_lowercase().as_str() {
        "s" => Some(0),
        "m" => Some(1),
        "l" => Some(2),
        "xl" => Some(3),
        _ => None,
    }
}

/// The window size of a stock plug-in, from the design mockups: 820×520 for the dynamics
/// windows, 920×560 for the EQ, filter, delay and multi-band windows.
fn window_size(kind: FxKind) -> egui::Vec2 {
    // The round-3 units' boards are drawn at the window's own size (their bars are the two
    // design-system bars): 900×584, 860×500 and 860×548.
    if crate::round3_ui::is_round3(kind) {
        return crate::round3_ui::window_size(kind);
    }
    // The analog faceplates are drawn in their own coordinate space, at 1:1 at the medium
    // size: the board's 1180-wide rack space for the six vector units, and the FET 76 kit's
    // 892 x 390 (see `analog_ui::plate_width`), plus the two bars' padding.
    if crate::analog_ui::is_analog(kind) {
        return egui::vec2(
            crate::analog_ui::plate_width(kind) + 2.0 * crate::analog_ui::SIDE,
            crate::analog_ui::plate_height(kind) + fx_look::TOP_BAR_H + fx_look::BOTTOM_BAR_H + 14.0,
        );
    }
    match kind {
        FxKind::Compressor | FxKind::Gate | FxKind::Limiter => egui::vec2(820.0, 520.0),
        _ => egui::vec2(920.0, 560.0),
    }
}

/// The strip between the top and bottom bars: where a display draws.
fn display_rect(win: Rect) -> Rect {
    Rect::from_min_max(
        pos2(win.left(), win.top() + fx_look::TOP_BAR_H),
        pos2(win.right(), win.bottom() - fx_look::BOTTOM_BAR_H),
    )
}

/// The window state key of the effect window's position: the floating window is moved only from
/// its top bar, by the app, so the position is ours to keep.
fn fx_window_pos_id(ti: usize, slot: usize) -> egui::Id {
    egui::Id::unique(("fx_window_pos", ti, slot))
}

/// The window state key of the top bar drag's pointer motion, waiting for the window's end.
fn fx_window_drag_id(ti: usize, slot: usize) -> egui::Id {
    egui::Id::unique(("fx_window_bar_drag", ti, slot))
}

/// Draws the effect window for the insert the Mixer opened, if any.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState, meters: &Meters) {
    let Some((ti, slot)) = s.mixer.fx_window else {
        forget_editor(s, None);
        return;
    };
    // The Stereo Out strip has effects but no automation lanes: a stand-in track with none.
    let master = ti == crate::mixer::MASTER_STRIP;
    let found = if master {
        p.master_inserts.get(slot)
    } else {
        p.tracks.get(ti).and_then(|t| t.inserts.get(slot))
    };
    let Some(insert) = found.copied() else {
        s.mixer.fx_window = None;
        return;
    };
    // One plug-in window at a time, as in Logic with its Link button on: another slot's
    // window takes the place of the one that was open.
    forget_editor(s, (insert.hosted != 0).then_some(insert.hosted));
    if insert.hosted != 0 {
        plugin_window(ctx, p, s, ti, slot, insert);
        return;
    }
    let stand_in;
    let track: &Track = if master {
        stand_in = Project::empty().tracks[0].clone();
        &stand_in
    } else {
        &p.tracks[ti]
    };
    let (reduction, input_level) = if master {
        (meters.master_reduction, meters.master_fx_input)
    } else {
        (
            meters.reduction.get(ti).copied().unwrap_or(0.0),
            meters.fx_input.get(ti).copied().unwrap_or(0.0),
        )
    };
    let beat = p.position_beats;
    // The tempo the sync divisions are measured against, taken at the window's beat so a tempo
    // change re-times the readout the moment it is reached.
    let bpm = p.tempo_at(beat);
    if insert.kind == FxKind::Reverb {
        #[allow(deprecated)]
        let id = egui::Id::unique(("space_designer", ti, slot));
        let (edited, edits, open) = crate::space_designer_ui::window(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
            bpm,
            id,
            input_level,
        );
        finish(ctx, p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    let mut open = true;
    let mut close = false;
    let owner = if master {
        "Stereo Out".to_string()
    } else {
        p.tracks[ti].name.clone()
    };
    let title = format!("{} · {}", owner, insert.label());
    // The output's sample rate, for the latency the oversampling selector reports. A measuring
    // run without a device (or with audio off) falls back to the EQ curve's rate.
    let sample_rate = s
        .audio_info
        .as_ref()
        .map_or(CURVE_RATE, |info| info.sample_rate as f32);
    let mut edited = insert;
    let mut edits: Vec<Edit> = Vec::new();
    let (_, family_name, accent) = family(edited.kind);
    let frame = fx_look::window_chrome();
    let mut win_rect = Rect::NOTHING;
    // The window's own state (selected band, A/B/C/D, preset field, plug-in undo) lives in
    // egui's memory for the strip slot, so closing and reopening keeps it.
    let mut view = FxView::load(ctx, ti, slot);
    // The analyzer's newest snapshot: the engine tap's consumer publishes it once per frame;
    // until that line is wired the window simply draws without a spectrum.
    let live = fx_look::analysis::snapshot();
    // The raw FFT repaints faster than a human can read peaks, so smooth its bins at the
    // selected speed on the GUI copy, once per frame (frame-rate independent via `stable_dt`).
    let dt = ctx.input(|i| i.stable_dt);
    let live = view.smoothed_analyzer(&live, dt);
    // The insert's own input and output peaks from the engine's analyzer tap (the tap watches
    // the open window's slot): the Opto 2A's VU switch shows them, and the stock displays draw
    // the same numbers. Before the tap has published anything they are silence.
    let (face_in_peak, face_out_peak) = live
        .history
        .as_ref()
        .map_or((0.0, 0.0), |h| (h.peak(), h.output_peak()));
    // The window is movable only from its top bar. A `Window` without a title bar falls back
    // to "drag anywhere", which is what made a press on a knob drag the whole window (and the
    // knob along with it); the built-in drag is off and `top_bar` registers the bar as the
    // window's own handle. The position is kept in egui's memory per strip slot.
    let window_pos_id = fx_window_pos_id(ti, slot);
    let stored_pos = ctx.data_mut(|d| d.get_temp::<Pos2>(window_pos_id));
    let mut window = egui::Window::new(title)
        .id(egui::Id::unique("fx_window"))
        .title_bar(false)
        .open(&mut open)
        .resizable(false)
        .movable(false)
        .frame(frame);
    if let Some(pos) = stored_pos {
        window = window.current_pos(pos);
    }
    // Layout pictures (`measure` runs) put the window at a known place so the crop is exact;
    // the app itself leaves the placement to egui.
    if let Some(at) = shot_window_pos() {
        window = window.fixed_pos(at);
    }
    let shown = window.show(ctx, |ui| {
            let body = fx_look::window_frame(ui);
            body.show(ui, |ui| {
                // The window is laid out at the mockup's own size, then the whole layer is
                // scaled by S/M/L/XL. Scaling as one picture keeps every display, knob and
                // label in the mockup's proportions; at M the transform is the identity and
                // the look is exactly the mockup's.
                // The analog set's Advanced drawers grow the fixed window by the board's
                // drawer height instead of scrolling inside it.
                let mut base = window_size(edited.kind);
                if crate::analog_ui::is_analog(edited.kind) {
                    base.y +=
                        crate::analog_ui::drawer_window_extra(ui.ctx(), ti, slot, edited.kind);
                }
                // The compressor circuits carry the round-3 Character strip under their
                // faceplate, so the model can be changed where the Compressor's board has it.
                let character = crate::analog_ui::is_analog(edited.kind)
                    && crate::model::is_compressor(edited.kind);
                if character {
                    base.y += CHARACTER_H;
                }
                let scale = view.size_scale();
                let (win, _) = ui.allocate_exact_size(base, Sense::hover());
                win_rect = win;
                let translation = win.min.to_vec2() * (1.0 - scale);
                ui.ctx().set_transform_layer(
                    ui.layer_id(),
                    egui::emath::TSTransform::new(translation, scale),
                );
                if crate::round3_ui::is_round3(edited.kind) {
                    // The round-3 set: the board's own displays and controls at the board's
                    // coordinates; the design system's chrome stays above and below them.
                    crate::round3_ui::faceplate(
                        ui,
                        win,
                        &mut edited,
                        track,
                        ti,
                        slot,
                        beat,
                        bpm,
                        sample_rate,
                        &mut edits,
                        reduction,
                        face_in_peak,
                        face_out_peak,
                    );
                } else if crate::analog_ui::is_analog(edited.kind) {
                    // The analog set's window: the board's hardware faceplate, whose controls
                    // are the effect's parameters (the design system's chrome stays above and
                    // below it). There is no knob rack: the faceplate is the rack.
                    let plate_win = if character {
                        Rect::from_min_max(win.min, pos2(win.right(), win.bottom() - CHARACTER_H))
                    } else {
                        win
                    };
                    if character {
                        character_strip(ui, win, &mut edited, ti, slot, &mut view, ui.input(|i| i.time));
                    }
                    crate::analog_ui::faceplate(
                        ui,
                        plate_win,
                        &mut edited,
                        track,
                        ti,
                        slot,
                        beat,
                        reduction,
                        face_in_peak,
                        face_out_peak,
                        &mut edits,
                    );
                } else {
                    display(
                        ui,
                        win,
                        &edited,
                        track,
                        slot,
                        beat,
                        bpm,
                        reduction,
                        input_level,
                        accent,
                        &mut view,
                        &live,
                        &mut edits,
                    );
                }
                top_bar(
                    ui,
                    win,
                    &mut edited,
                    family_name,
                    &owner,
                    ti,
                    slot,
                    &mut view,
                    &mut close,
                );
                if edited.kind != FxKind::Amp
                    && !crate::analog_ui::is_analog(edited.kind)
                    && !crate::round3_ui::is_round3(edited.kind)
                {
                    control_panel(
                        ui,
                        win,
                        &mut edited,
                        track,
                        ti,
                        slot,
                        beat,
                        accent,
                        &mut view,
                        &live,
                        &mut edits,
                    );
                }
                // Q34: the appended Input/Output trims live in the bottom bar's I/O entry,
                // opened as a small panel; they are not drawn on the face.
                bottom_bar(
                    ui,
                    win,
                    &mut edited,
                    track,
                    beat,
                    sample_rate,
                    input_level,
                    reduction,
                    ti,
                    slot,
                    &mut view,
                    &live,
                    &mut edits,
                );
            });
            fx_look::finish_window(ui, win_rect);
        });
    if close {
        open = false;
    }
    // The bar drag's frame of pointer motion is applied here, one frame after the press (as
    // egui's own title-bar drag does): the window then follows the pointer without the rest of
    // the window's content moving under a knob drag.
    let actual_pos = shown.map_or(win_rect.min, |r| r.response.rect.min);
    let bar_drag = ctx
        .data_mut(|d| d.remove_temp::<egui::Vec2>(fx_window_drag_id(ti, slot)))
        .unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(window_pos_id, actual_pos + bar_drag));
    view.store(ctx, ti, slot);
    // The body's rect, kept for the layout tests and for anything that has to place a window
    // on top of it.
    ctx.data_mut(|d| d.insert_temp(FxView::rect_key(ti, slot), win_rect));
    // A picture run cannot see egui's memory: `PROWAVE_FX_SHOT_RECT=1` prints the window rect
    // (in points) once per frame so the picture can be cropped to the window exactly. Never
    // read by the app itself.
    #[cfg(not(test))]
    if std::env::var("PROWAVE_FX_SHOT_RECT").is_ok() {
        eprintln!(
            "PROWAVE_FX_RECT {:.2} {:.2} {:.2} {:.2}",
            win_rect.left(),
            win_rect.top(),
            win_rect.width(),
            win_rect.height()
        );
    }
    finish(ctx, p, s, ti, slot, insert, edited, edits, open);
}

/// What the merged Compressor's model menu calls a circuit. The four analog names are the
/// model names printed on the faceplates and stay English in every language; "Compressor" is
/// the plug-in's common name and is translated.
/// The height of the Character strip under an analog compressor's faceplate.
const CHARACTER_H: f32 = 56.0;

/// The round-3 Character strip on the analog compressor windows: the model menu's circuits by
/// name (Compressor, FET 76, Opto 2A, Bus VCA, Classic VCA), the current one lit; a choice
/// switches the circuit, as the model menu does.
fn character_strip(ui: &mut Ui, win: Rect, edited: &mut Insert, ti: usize, slot: usize, view: &mut FxView, now: f64) {
    let strip = Rect::from_min_max(
        pos2(win.left(), win.bottom() - fx_look::BOTTOM_BAR_H - CHARACTER_H),
        pos2(win.right(), win.bottom() - fx_look::BOTTOM_BAR_H),
    );
    let painter = ui.painter_at(strip);
    painter.line_segment([strip.left_top(), strip.right_top()], Stroke::new(1.0, Color32::from_white_alpha(16)));
    fx_look::tracked_text(
        &painter,
        pos2(strip.left() + 22.0, strip.center().y),
        &tr("Character").to_uppercase(),
        FontId::proportional(9.0),
        fx_look::tokens::label(),
        fx_look::SECTION_TRACKING,
        fx_look::TrackAlign::Left,
    );
    let models = crate::model::COMPRESSOR_VARIANTS;
    let names: Vec<&str> = models.iter().map(|k| compressor_model_name(*k)).collect();
    let lit = models.iter().position(|k| *k == edited.kind).unwrap_or(0);
    let mut picked = None;
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(strip.left() + 100.0, strip.center().y - 15.0), egui::vec2(440.0, 30.0))),
        |ui| {
            picked = fx_look::segmented(ui, ui.make_persistent_id(("analog_character", ti, slot)), &names, lit);
        },
    );
    if let Some(i) = picked {
        let to = models[i.min(models.len() - 1)];
        if to != edited.kind && edited.switch_compressor(to) {
            preset_api::set_preset_name(ti, slot, None);
            view.undo.clear();
            view.redo.clear();
            view.last_edit = now;
        }
    }
}

pub(crate) fn compressor_model_name(kind: FxKind) -> &'static str {
    match kind {
        FxKind::Compressor => tr("Compressor"),
        FxKind::Fet76 => tr("FET 76"),
        FxKind::Opto2a => tr("Opto 2A"),
        FxKind::BusVca => tr("Bus VCA"),
        FxKind::ClassicVca => tr("Classic VCA"),
        // The menu only lists the family; any other kind keeps its own name.
        other => other.name(),
    }
}

/// The id under which the model chip's rect is kept for the UI tests (they click it open).
fn model_chip_key(ti: usize, slot: usize) -> egui::Id {
    egui::Id::unique(("fx_model_chip", ti, slot))
}

/// Logic's Compressor has its model menu in the window's header; this is ours: one chip naming
/// the circuit in use, clicked open into the five single-band circuits. Choosing one swaps the
/// circuit and its faceplate in place — the insert does not move — and the settings that mean
/// the same thing in both circuits come along (see [`crate::model::mapped_compressor_params`]).
///
/// `PROWAVE_FX_SHOW_MENU=compressor` holds the menu open for the layout pictures.
#[allow(clippy::too_many_arguments)]
fn compressor_model_chip(
    ui: &Ui,
    painter: &egui::Painter,
    bar: Rect,
    left: f32,
    edited: &mut Insert,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    now: f64,
) -> Rect {
    let name = compressor_model_name(edited.kind);
    let font = FontId::proportional(12.5);
    let text_width = painter
        .layout_no_wrap(name.to_string(), font.clone(), txt())
        .size()
        .x;
    let width = (text_width + 34.0).max(84.0);
    let rect = Rect::from_min_size(pos2(left, bar.center().y - 12.0), egui::vec2(width, 24.0));
    let hovered = ui
        .interact(
            rect,
            ui.make_persistent_id(("fx_model_chip", ti, slot)),
            Sense::click(),
        )
        .on_hover_text(tr("Choose the circuit behind the plug-in."));
    painter.rect_filled(
        rect,
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(0, 0, 0, 82),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 13)),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font,
        txt(),
    );
    chevron(
        painter,
        pos2(rect.right() - 11.0, rect.center().y),
        1.0,
        fx_look::tokens::label(),
    );
    if hovered.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let forced = std::env::var("PROWAVE_FX_SHOW_MENU").is_ok_and(|menu| menu.trim() == "compressor");
    let popup = egui::Popup::menu(&hovered).style(menu_style(ui));
    let popup = if forced {
        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        popup
    };
    popup.show(|ui| {
        ui.set_min_width(190.0);
        ui.label(RichText::new(tr("Compressor model")).size(11.0).color(dim()));
        for kind in crate::model::COMPRESSOR_VARIANTS {
            if ui
                .selectable_label(kind == edited.kind, compressor_model_name(kind))
                .clicked()
            {
                if edited.switch_compressor(kind) {
                    // The preset field, the A/B/C/D snapshots and the plug-in undo history
                    // belong to the old circuit; the new one starts unpreset, so they must not
                    // be read as if they described it.
                    preset_api::set_preset_name(ti, slot, None);
                    view.undo.clear();
                    view.redo.clear();
                    view.last_edit = now;
                }
                ui.close();
            }
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(model_chip_key(ti, slot), rect));
    rect
}

/// The single translucent top bar of the mockups: mark and name on the left, the preset field
/// in the middle, and the window buttons on the right. Every button here is live: the field
/// searches the presets, the chevrons step through them, A/B/C/D are four parameter snapshots
/// with a copy menu, and the arrows undo and redo inside the plug-in.
#[allow(clippy::too_many_arguments)]
fn top_bar(
    ui: &mut Ui,
    win: Rect,
    edited: &mut Insert,
    _family_name: &str,
    owner: &str,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    close: &mut bool,
) {
    let bar = Rect::from_min_size(win.min, egui::vec2(win.width(), fx_look::TOP_BAR_H));
    let painter = &ui.painter_at(win);
    fx_look::paint_bar(painter, bar, true);
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    // The window's drag handle: dragging the bar's free area moves the window. This is
    // registered before the bar's own controls, so a press on the power switch, the preset
    // field or a button is theirs and never a window move.
    let window_drag = ui.interact(
        bar,
        egui::Id::unique(("fx_window_bar", ti, slot)),
        Sense::click_and_drag(),
    );
    if window_drag.dragged() {
        let delta = ctx.input(|i| i.pointer.delta());
        let mut pending = ctx
            .data_mut(|d| d.get_temp::<egui::Vec2>(fx_window_drag_id(ti, slot)))
            .unwrap_or_default();
        pending += delta;
        ctx.data_mut(|d| d.insert_temp(fx_window_drag_id(ti, slot), pending));
    }
    if window_drag.hovered() {
        ctx.set_cursor_icon(if window_drag.dragged() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        });
    }

    // Power (Logic: the blue switch at the left of the header), then the logo and name. The
    // hosted plug-in windows and Space Designer have the same switch in their top bar.
    if top_bar_power(ui, painter, win, edited.bypass, ti, slot) {
        edited.bypass = !edited.bypass;
    }

    // Logo: 22×22, after the power switch, vertically centred.
    let logo = Rect::from_center_size(
        pos2(bar.left() + 12.0 + 22.0 + 10.0 + 11.0, bar.center().y),
        egui::vec2(22.0, 22.0),
    );
    fx_look::logo(painter, logo);
    // The merged Compressor is one plug-in with a model menu (as in Logic): the header names it
    // "Compressor" and the chip next to the name names the circuit that is loaded. Every other
    // effect still shows its own name.
    let merged_compressor = crate::model::is_compressor(edited.kind);
    let title: String = if merged_compressor {
        tr("Compressor").to_string()
    } else {
        edited.label()
    };
    painter.text(
        pos2(logo.right() + 9.0, bar.center().y),
        Align2::LEFT_CENTER,
        &title,
        FontId::proportional(14.0),
        txt(),
    );

    // ------------------------------------------------------------------------------------
    // The preset field: up to 300×28, radius 9, with the usual chevrons and star. It shrinks
    // to fit between the plug-in name (and the Compressor's model chip) and the window
    // buttons on the narrower windows.
    // ------------------------------------------------------------------------------------
    let label_width = painter
        .layout_no_wrap(title, FontId::proportional(14.0), txt())
        .size()
        .x;
    let name_right = logo.right() + 9.0 + label_width;
    let mut left_after = name_right;
    if merged_compressor {
        left_after = compressor_model_chip(
            ui,
            painter,
            bar,
            name_right + 8.0,
            edited,
            ti,
            slot,
            view,
            now,
        )
        .right();
    }
    let tools_left = bar.right() - 334.0;
    let pill_width = (tools_left - 10.0 - (left_after + 8.0)).clamp(160.0, 300.0);
    let pill_left = (bar.center().x - pill_width / 2.0).clamp(
        left_after + 8.0,
        (tools_left - 10.0 - pill_width).max(left_after + 8.0),
    );
    let pill = Rect::from_min_size(
        pos2(pill_left, bar.center().y - 14.0),
        egui::vec2(pill_width, 28.0),
    );
    painter.rect_filled(
        pill,
        CornerRadius::same(9),
        Color32::from_rgba_unmultiplied(0, 0, 0, 82),
    );
    painter.rect_stroke(
        pill,
        CornerRadius::same(9),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 13)),
        StrokeKind::Inside,
    );
    let prev_rect = Rect::from_center_size(
        pos2(pill.left() + 17.0, pill.center().y),
        egui::vec2(20.0, 24.0),
    );
    let next_rect = Rect::from_center_size(
        pos2(pill.right() - 11.0, pill.center().y),
        egui::vec2(20.0, 24.0),
    );
    let star_rect = Rect::from_center_size(
        pos2(pill.right() - 26.0, pill.center().y),
        egui::vec2(18.0, 24.0),
    );
    let label_rect = Rect::from_min_max(
        pos2(pill.left() + 30.0, pill.top()),
        pos2(star_rect.left() - 2.0, pill.bottom()),
    );
    let prev = ui.interact(
        prev_rect,
        ui.make_persistent_id(("fx_preset_prev", ti, slot)),
        Sense::click(),
    );
    let next = ui.interact(
        next_rect,
        ui.make_persistent_id(("fx_preset_next", ti, slot)),
        Sense::click(),
    );
    let star_resp = ui.interact(
        star_rect,
        ui.make_persistent_id(("fx_preset_star", ti, slot)),
        Sense::click(),
    );
    let field = ui.interact(
        label_rect,
        ui.make_persistent_id(("fx_preset_field", ti, slot)),
        Sense::click(),
    );
    star_resp.clone().on_hover_text(tr(
        "Favourite: keeps the preset at the top of the browser, in favourites.txt.",
    ));
    let current_preset = preset_api::preset_name(ti, slot).unwrap_or_default();
    let favourites = preset_api::favourites(edited.kind);
    if prev.clicked() {
        if let Some(p) = preset_api::previous(edited.kind, &current_preset) {
            apply_preset(edited, ti, slot, view, &p, now);
        }
    }
    if next.clicked() {
        if let Some(p) = preset_api::next(edited.kind, &current_preset) {
            apply_preset(edited, ti, slot, view, &p, now);
        }
    }
    let favourite = !current_preset.is_empty() && favourites.iter().any(|f| f == &current_preset);
    if star_resp.clicked() && !current_preset.is_empty() {
        preset_api::toggle_favourite(edited.kind, &current_preset);
    }
    let shown_name = if current_preset.is_empty() {
        tr("Default").to_string()
    } else {
        current_preset.clone()
    };
    let name_galley = painter.layout_no_wrap(shown_name.clone(), FontId::proportional(12.0), txt());
    let clip = label_rect.width() - 8.0;
    let x =
        label_rect.left() + ((label_rect.width() - name_galley.size().x).max(0.0) / 2.0).min(clip);
    painter.galley(
        pos2(x, pill.center().y - name_galley.size().y / 2.0),
        name_galley,
        txt(),
    );
    chevron(painter, prev_rect.center(), -1.0, fx_look::tokens::label());
    chevron(painter, next_rect.center(), 1.0, fx_look::tokens::label());
    star(
        painter,
        star_rect.center(),
        6.0,
        if favourite {
            fx_look::tokens::warn()
        } else {
            fx_look::tokens::label()
        },
    );
    if field.hovered() || prev.hovered() || next.hovered() || star_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // The browser: a searchable list of the effect's factory and user presets.
    let presets = preset_api::list(edited.kind);
    let mut to_delete: Option<String> = None;
    // `PROWAVE_FX_SHOW_MENU=presets` opens the browser for the layout pictures.
    let force_menu = std::env::var("PROWAVE_FX_SHOW_MENU").ok();
    let popup = egui::Popup::menu(&field).style(menu_style(ui));
    let popup = if force_menu.as_deref() == Some("presets") {
        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        popup
    };
    popup.show(|ui| {
        ui.set_min_width(280.0);
        ui.label(RichText::new(tr("Presets")).size(11.0).color(dim()));
        ui.add(
            egui::TextEdit::singleline(&mut view.preset_search)
                .hint_text(tr("Search"))
                .desired_width(f32::INFINITY),
        );
        // The star filter: the same persisted favourites the stars write (favourites.txt).
        ui.checkbox(
            &mut view.preset_favourites_only,
            format!("★ {}", tr("Favourites only")),
        );
        let favourites = preset_api::favourites(edited.kind);
        let matches = preset_api::filter(
            &presets,
            &view.preset_search,
            &favourites,
            view.preset_favourites_only,
        );
        if matches.is_empty() {
            let message = if view.preset_favourites_only && favourites.is_empty() {
                tr("No favourites yet: click a preset's star to keep it here.")
            } else if presets.is_empty() {
                tr("No presets for this plug-in yet")
            } else if view.preset_favourites_only {
                tr("None of the favourites match")
            } else {
                tr("Nothing matches")
            };
            ui.label(RichText::new(message).size(11.0).color(faint()));
        }
        let mut last_category: Option<String> = None;
        for (index, preset) in matches.iter().enumerate() {
            let category = preset_api::category(preset);
            if last_category.as_deref() != Some(category.as_str()) {
                ui.label(RichText::new(category.clone()).size(9.5).color(faint()));
                last_category = Some(category);
            }
            ui.horizontal(|ui| {
                let lit = preset.name == current_preset;
                let starred = favourites.iter().any(|f| f == &preset.name);
                let text = if starred {
                    format!("★ {}", preset.name)
                } else {
                    preset.name.clone()
                };
                if ui.selectable_label(lit, text).clicked() {
                    apply_preset(edited, ti, slot, view, preset, now);
                    ui.close();
                }
                if !preset.factory
                    && ui
                        .small_button("✕")
                        .on_hover_text(tr("Delete this user preset"))
                        .clicked()
                {
                    to_delete = Some(preset.name.clone());
                    ui.close();
                }
                if ui
                    .small_button(if starred { "★" } else { "☆" })
                    .on_hover_text(tr(
                        "Favourite: kept in favourites.txt for every plug-in window.",
                    ))
                    .clicked()
                {
                    preset_api::toggle_favourite(edited.kind, &preset.name);
                }
            });
            if index > 200 {
                break;
            }
        }
        ui.separator();
        let user_name = if view.preset_search.trim().is_empty() {
            shown_name.clone()
        } else {
            view.preset_search.trim().to_string()
        };
        if ui
            .button(format!("{} “{}”", tr("Save as"), user_name))
            .on_hover_text(tr(
                "Saves this state as a user preset in the preset library on disk.",
            ))
            .clicked()
        {
            if preset_api::save(edited.kind, &user_name, edited.params).is_ok() {
                preset_api::set_preset_name(ti, slot, Some(&user_name));
            }
            ui.close();
        }
    });
    if let Some(name) = to_delete {
        let _ = crate::fx_presets::delete(edited.kind, &name);
        // A deleted preset leaves no stale star behind in favourites.txt.
        if crate::fx_presets::is_favourite(edited.kind, &name) {
            crate::fx_presets::toggle_favourite(edited.kind, &name);
        }
    }

    // ------------------------------------------------------------------------------------
    // Buttons, right to left: close, settings, help, D C B A, copy, redo, undo.
    // ------------------------------------------------------------------------------------
    let mut right = bar.right() - 12.0;
    let close_rect = Rect::from_min_size(
        pos2(right - 26.0, bar.center().y - 13.0),
        egui::vec2(26.0, 26.0),
    );
    if fx_look::icon_button(ui, close_rect, ui.make_persistent_id("fx_close")).clicked() {
        *close = true;
    }
    close_glyph(painter, close_rect.center(), fx_look::tokens::label());
    right -= 30.0;

    let settings_rect = Rect::from_min_size(
        pos2(right - 26.0, bar.center().y - 13.0),
        egui::vec2(26.0, 26.0),
    );
    let settings_resp =
        fx_look::icon_button(ui, settings_rect, ui.make_persistent_id("fx_settings"));
    gear_glyph(painter, settings_rect.center(), fx_look::tokens::label());
    settings_menu(ui, &settings_resp, ti, slot, view, edited);
    right -= 30.0;

    let help_rect = Rect::from_min_size(
        pos2(right - 26.0, bar.center().y - 13.0),
        egui::vec2(26.0, 26.0),
    );
    let help_on = fx_look::help_mode(&ctx);
    let help_resp = fx_look::icon_button(ui, help_rect, ui.make_persistent_id("fx_help"));
    if help_on {
        painter.rect_stroke(
            help_rect,
            CornerRadius::same(fx_look::RADIUS_BUTTON),
            Stroke::new(1.0, fx_look::tokens::accent()),
            StrokeKind::Inside,
        );
    }
    help_glyph(
        painter,
        help_rect.center(),
        if help_on {
            fx_look::tokens::accent()
        } else {
            fx_look::tokens::label()
        },
    );
    if help_resp
        .on_hover_text(tr("Help mode: hover a control to read what it does."))
        .clicked()
    {
        fx_look::set_help_mode(&ctx, !help_on);
    }
    right -= 30.0;

    // A/B/C/D: four 24 px snapshots. The lit one is the state being edited.
    let letters = ["A", "B", "C", "D"];
    for k in (0..4).rev() {
        let rect = Rect::from_min_size(
            pos2(right - 26.0, bar.center().y - 13.0),
            egui::vec2(26.0, 26.0),
        );
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_ab", k, ti, slot)),
            Sense::click(),
        );
        let lit = crate::fx_presets::ab_active(ti, slot) == k;
        if lit {
            painter.add(fx_look::gradient_shape(
                rect,
                Color32::from_rgba_unmultiplied(91, 155, 255, 220),
                Color32::from_rgba_unmultiplied(47, 111, 216, 220),
                CornerRadius::same(fx_look::RADIUS_BUTTON),
            ));
        } else {
            painter.rect_filled(
                rect,
                CornerRadius::same(fx_look::RADIUS_BUTTON),
                Color32::from_rgba_unmultiplied(255, 255, 255, 9),
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            letters[k],
            FontId::proportional(11.0),
            if lit {
                fx_look::tokens::text()
            } else {
                fx_look::tokens::label()
            },
        );
        let tip = if crate::fx_presets::ab_params(ti, slot, k).is_some() {
            trf(
                "Snapshot {}: restore it (click the lit one to store the current state).",
                &[&letters[k]],
            )
        } else {
            trf(
                "Snapshot {}: store the current state in it.",
                &[&letters[k]],
            )
        };
        if resp.on_hover_text(tip).clicked() {
            switch_snapshot(ti, slot, view, edited, k, now);
        }
        right -= 28.0;
    }

    // Copy snapshot: a small menu of every A→B pair.
    let copy_rect = Rect::from_min_size(
        pos2(right - 24.0, bar.center().y - 13.0),
        egui::vec2(24.0, 26.0),
    );
    let copy_resp = ui.interact(
        copy_rect,
        ui.make_persistent_id(("fx_ab_copy", ti, slot)),
        Sense::click(),
    );
    painter.text(
        copy_rect.center(),
        Align2::CENTER_CENTER,
        "⧉",
        FontId::proportional(12.0),
        fx_look::tokens::label(),
    );
    egui::Popup::menu(&copy_resp)
        .style(menu_style(ui))
        .show(|ui| {
            ui.label(RichText::new(tr("Copy snapshot")).size(11.0).color(dim()));
            for from in 0..4 {
                for to in 0..4 {
                    if from == to {
                        continue;
                    }
                    let enabled = crate::fx_presets::ab_params(ti, slot, from).is_some();
                    let text = format!("{} {} → {}", tr("Copy"), letters[from], letters[to]);
                    if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
                        if crate::fx_presets::ab_copy(ti, slot, from, to, &edited.params) {
                            // Copy and switch to the target, as a compare workflow expects.
                            switch_snapshot(ti, slot, view, edited, to, now);
                        }
                        ui.close();
                    }
                }
            }
        });
    right -= 28.0;

    let redo_rect = Rect::from_min_size(
        pos2(right - 26.0, bar.center().y - 13.0),
        egui::vec2(26.0, 26.0),
    );
    let redo_resp = fx_look::icon_button(ui, redo_rect, ui.make_persistent_id("fx_redo"));
    redo_glyph(
        painter,
        redo_rect.center(),
        if view.redo.is_empty() {
            fx_look::tokens::faint()
        } else {
            fx_look::tokens::label()
        },
    );
    if redo_resp
        .on_hover_text(tr("Redo the last plug-in change"))
        .clicked()
    {
        if let Some(state) = redo_params(view, edited.params) {
            edited.params = state;
            preset_api::set_preset_name(ti, slot, None);
        }
    }
    right -= 30.0;

    let undo_rect = Rect::from_min_size(
        pos2(right - 26.0, bar.center().y - 13.0),
        egui::vec2(26.0, 26.0),
    );
    let undo_resp = fx_look::icon_button(ui, undo_rect, ui.make_persistent_id("fx_undo"));
    undo_glyph(
        painter,
        undo_rect.center(),
        if view.undo.is_empty() {
            fx_look::tokens::faint()
        } else {
            fx_look::tokens::label()
        },
    );
    if undo_resp
        .on_hover_text(tr(
            "Undo the last plug-in change (the app's Edit > Undo still covers the project).",
        ))
        .clicked()
    {
        if let Some(state) = undo_params(view, edited.params) {
            edited.params = state;
            preset_api::set_preset_name(ti, slot, None);
        }
    }
    let _ = owner;
}

/// Puts a preset into the window: its parameters, and the field's name. The change lands in
/// the project through the usual `finish` path, so it is one undo step.
fn apply_preset(
    edited: &mut Insert,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    preset: &preset_api::Preset,
    now: f64,
) {
    let Some(params) = preset_api::load(edited.kind, &preset.name) else {
        return;
    };
    let before = edited.params;
    edited.params = edited.kind.clamp_params(params);
    preset_api::set_preset_name(ti, slot, Some(&preset.name));
    record_change(view, before, now);
}

/// A/B/C/D: remember what is being edited in the current slot, then load the clicked one (a
/// slot that has never been stored takes the current state).
fn switch_snapshot(
    ti: usize,
    slot: usize,
    view: &mut FxView,
    edited: &mut Insert,
    target: usize,
    now: f64,
) {
    let before = edited.params;
    if let Some(state) = crate::fx_presets::ab_switch(ti, slot, target, &before) {
        edited.params = state;
    }
    record_change(view, before, now);
}

/// The plug-in's own undo history: one entry per gesture (changes within 0.35 s coalesce).
fn record_change(view: &mut FxView, before: [f32; prowave_engine::MAX_FX_PARAMS], now: f64) {
    if now - view.last_edit < 0.35 {
        view.last_edit = now;
        return;
    }
    view.last_edit = now;
    if view.undo.last() == Some(&before) {
        return;
    }
    view.undo.push(before);
    if view.undo.len() > 64 {
        view.undo.remove(0);
    }
    view.redo.clear();
}

/// Steps the plug-in's history back. `current` is pushed to the redo stack.
fn undo_params(
    view: &mut FxView,
    current: [f32; prowave_engine::MAX_FX_PARAMS],
) -> Option<[f32; prowave_engine::MAX_FX_PARAMS]> {
    let state = view.undo.pop()?;
    view.redo.push(current);
    Some(state)
}

/// Steps the plug-in's history forward. `current` is pushed back to the undo stack.
fn redo_params(
    view: &mut FxView,
    current: [f32; prowave_engine::MAX_FX_PARAMS],
) -> Option<[f32; prowave_engine::MAX_FX_PARAMS]> {
    let state = view.redo.pop()?;
    view.undo.push(current);
    Some(state)
}

/// The gear's menu: theme, help mode, which analyzers are drawn, and a reset.
fn settings_menu(
    ui: &Ui,
    response: &egui::Response,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    edited: &mut Insert,
) {
    let force = std::env::var("PROWAVE_FX_SHOW_MENU").ok().as_deref() == Some("settings");
    let popup = egui::Popup::menu(response).style(menu_style(ui));
    let popup = if force {
        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        popup
    };
    popup.show(|ui| {
        ui.set_min_width(230.0);
        ui.label(
            RichText::new(tr("Plug-in settings"))
                .size(11.0)
                .color(dim()),
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("Theme"))
                    .size(11.0)
                    .color(fx_look::tokens::label()),
            );
            let dark = egui::Button::new(tr("Dark"))
                .selected(fx_look::theme::current() == fx_look::theme::Theme::Dark);
            let light = egui::Button::new(tr("Light"))
                .selected(fx_look::theme::current() == fx_look::theme::Theme::Light);
            if ui.add(dark).clicked() {
                fx_look::theme::set(fx_look::theme::Theme::Dark);
            }
            if ui.add(light).clicked() {
                fx_look::theme::set(fx_look::theme::Theme::Light);
            }
        });
        ui.label(
            RichText::new(tr("The choice is remembered for every Pro Wave plug-in."))
                .size(9.5)
                .color(faint()),
        );
        ui.separator();
        let mut help = fx_look::help_mode(ui.ctx());
        if ui.checkbox(&mut help, tr("Help mode")).changed() {
            fx_look::set_help_mode(ui.ctx(), help);
        }
        ui.checkbox(&mut view.analyzer_pre, tr("Analyzer: input spectrum"));
        ui.checkbox(&mut view.analyzer_post, tr("Analyzer: output spectrum"));
        ui.separator();
        // The analyzer's settings, as FabFilter's Pro-Q 4 manual lists them: Range, Tilt,
        // Speed (a release only) and Freeze. Every value is persisted with the theme and the
        // speed, so the display comes back the way it was left.
        ui.label(
            RichText::new(format!("{} (dB)", tr("Analyzer range")))
                .size(11.0)
                .color(fx_look::tokens::label()),
        );
        ui.horizontal(|ui| {
            for range in fx_look::analysis::Range::ALL {
                if ui
                    .add(
                        egui::Button::new(format!("{:.0}", range.db()))
                            .selected(fx_look::analysis::range() == range),
                    )
                    .on_hover_text(tr(
                        "The height of the analyzer's window, 0 dBFS at the top: 60, 90 (the default, which puts a voice in the middle of the display) or 120 dB.",
                    ))
                    .clicked()
                {
                    fx_look::analysis::set_range(range);
                }
            }
        });
        ui.label(
            RichText::new(format!("{} (dB/oct)", tr("Analyzer tilt")))
                .size(11.0)
                .color(fx_look::tokens::label()),
        );
        ui.horizontal(|ui| {
            for tilt in fx_look::analysis::Tilt::ALL {
                let label = if tilt == fx_look::analysis::Tilt::Off {
                    tr("Off").to_string()
                } else {
                    format!("{:.1}", tilt.db_per_oct())
                };
                if ui
                    .add(
                        egui::Button::new(label)
                            .selected(fx_look::analysis::tilt() == tilt),
                    )
                    .on_hover_text(tr(
                        "Tilts the spectrum about 1 kHz, the way loudness is perceived: it lifts the high end and pulls the lows down so a voice reads evenly.",
                    ))
                    .clicked()
                {
                    fx_look::analysis::set_tilt(tilt);
                }
            }
        });
        ui.label(
            RichText::new(tr("Analyzer speed"))
                .size(11.0)
                .color(fx_look::tokens::label()),
        );
        let speeds = [
            (fx_look::analysis::Speed::Slow, tr("Slow")),
            (fx_look::analysis::Speed::Medium, tr("Medium")),
            (fx_look::analysis::Speed::Fast, tr("Fast")),
        ];
        ui.horizontal(|ui| {
            for (speed, label) in speeds {
                if ui
                    .add(
                        egui::Button::new(label)
                            .selected(fx_look::analysis::speed() == speed),
                    )
                    .on_hover_text(tr(
                        "The release speed: the curve jumps to a louder level at once and sinks at this rate. A slow release gives you time to examine the spectrum before it disappears; a fast one shows the changes more clearly.",
                    ))
                    .clicked()
                {
                    fx_look::analysis::set_speed(speed);
                }
            }
        });
        ui.label(
            RichText::new(trf(
                "Release: falls at {} dB per second.",
                &[&fx_look::analysis::speed().release_db_per_s()],
            ))
            .size(9.5)
            .color(faint()),
        );
        ui.checkbox(&mut view.analyzer_freeze, tr("Freeze"))
            .on_hover_text(tr(
                "Freeze stops the sinking and builds up a maximum over time.",
            ));
        if fx_look::analysis::snapshot().pre.is_none() {
            ui.label(
                RichText::new(tr(
                    "No analyzer data yet: the engine's audio to GUI tap is not connected.",
                ))
                .size(9.5)
                .color(faint()),
            );
        }
        ui.separator();
        if ui.button(tr("Reset all settings")).clicked() {
            edited.params = edited.kind.defaults();
            preset_api::set_preset_name(ti, slot, None);
            view.selected_band = None;
            ui.close();
        }
        let _ = (ti, slot);
    });
}

/// The bottom bar: the processing context on the left, Bypass, and the size buttons on the
/// right. Items whose engine feature does not exist yet are drawn quiet, say why on hover, and
/// do nothing — they are never drawn as if they worked.
#[allow(clippy::too_many_arguments)]
fn bottom_bar(
    ui: &mut Ui,
    win: Rect,
    edited: &mut Insert,
    track: &Track,
    beat: f64,
    sample_rate: f32,
    input_level: f32,
    reduction: f32,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let bar = Rect::from_min_size(
        pos2(win.left(), win.bottom() - fx_look::BOTTOM_BAR_H),
        egui::vec2(win.width(), fx_look::BOTTOM_BAR_H),
    );
    let painter = &ui.painter_at(win);
    fx_look::paint_bar(painter, bar, false);
    let cy = bar.center().y;
    let mut x = bar.left() + 12.0;

    // MIDI learn: the mode itself is visual here; the mapping and its storage belong to the
    // preset/MIDI agent's module. A control learns from its right-click menu.
    let learn_rect = Rect::from_min_size(pos2(x - 1.0, cy - 11.0), egui::vec2(84.0, 22.0));
    let learn = ui.interact(
        learn_rect,
        ui.make_persistent_id(("fx_midi_learn", ti, slot)),
        Sense::click(),
    );
    let learning = crate::midi_learn::pending();
    let ink = if learning {
        fx_look::tokens::accent()
    } else {
        fx_look::tokens::label()
    };
    midi_glyph(painter, pos2(x + 6.0, cy), ink);
    fx_look::label_text(
        painter,
        pos2(x + 16.0, cy),
        if learning {
            tr("Waiting for CC…")
        } else {
            tr("MIDI Learn")
        },
        ink,
        fx_look::TrackAlign::Left,
    );
    if learn
        .on_hover_text(if learning {
            tr("Move a control or turn a knob on your MIDI device; click here to cancel.")
        } else {
            tr("Right-click any control and choose MIDI Learn, then move a CC on your device.")
        })
        .clicked()
        && learning
    {
        crate::midi_learn::cancel_learn();
    }
    x += 106.0;
    divider(painter, pos2(x, cy), bar.height());
    x += 12.0;

    fx_look::label_text(
        painter,
        pos2(x, cy),
        tr("Channel"),
        fx_look::tokens::label(),
        fx_look::TrackAlign::Left,
    );
    x += 50.0;
    fx_look::mono_text(
        painter,
        pos2(x, cy),
        tr("Stereo"),
        11.0,
        fx_look::tokens::text(),
        fx_look::TrackAlign::Left,
    );
    x += 52.0;

    // Tempo sync for the modulation effects: the LFO Rate is the free knob, or one whole LFO
    // cycle per note division of the project tempo. (The Tape Delay's sync lives in its own
    // display; Space Designer's ♪ button is in its window.) The switches write the appended
    // Sync and Division parameters through the same Edit path as every other control.
    if matches!(edited.kind, FxKind::Chorus | FxKind::Phaser) {
        let (sync_param, division_param) = if edited.kind == FxKind::Chorus {
            (prowave_engine::CHORUS_SYNC, prowave_engine::CHORUS_DIVISION)
        } else {
            (prowave_engine::PHASER_SYNC, prowave_engine::PHASER_DIVISION)
        };
        divider(painter, pos2(x, cy), bar.height());
        x += 12.0;
        let sync = shown(edited, track, slot, sync_param, beat) >= 0.5;
        let division_value = shown(edited, track, slot, division_param, beat)
            .round()
            .clamp(0.0, DELAY_DIVISION_NAMES.len() as f32 - 1.0) as usize;
        let mut toggle_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(x, cy - 12.0),
                    egui::vec2(260.0, 24.0),
                ))
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(("fx_mod_sync", slot)),
        );
        let response = fx_look::toggle(&mut toggle_ui, sync, tr("Sync to tempo"));
        let toggle_rect = response.rect;
        let response = fx_look::help_hover(
            response,
            ui.ctx(),
            tr("The Rate follows the project tempo; the Division is one LFO cycle. With Sync off, the Rate knob is the free rate."),
        );
        if response.clicked() {
            edits.push(Edit {
                param: sync_param,
                value: if sync { 0.0 } else { 1.0 },
                ended: true,
            });
        }
        // Kept for the UI tests that click these two controls (they are painted, not labelled
        // widgets, like the model chip).
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(("fx_mod_sync_rect", slot)),
                toggle_rect,
            )
        });
        // The switch's width follows its label, so the division pill never overlaps it.
        x = toggle_rect.right() + 10.0;
        // The note value, as a menu button. It only opens while Sync is on; with Sync off it
        // is drawn quiet and says why, so it is never a dead control.
        let name = DELAY_DIVISION_NAMES[division_value];
        let font = FontId::monospace(11.0);
        let ink = if sync {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::faint()
        };
        let galley = painter.layout_no_wrap(name.to_string(), font, ink);
        let width = galley.size().x + 30.0;
        let div_rect = Rect::from_min_size(pos2(x, cy - 12.0), egui::vec2(width, 24.0));
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique(("fx_mod_division_rect", slot)), div_rect));
        let div_resp = ui.interact(
            div_rect,
            ui.make_persistent_id(("fx_mod_division", slot)),
            Sense::click(),
        );
        painter.rect_filled(
            div_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, 70),
        );
        painter.rect_stroke(
            div_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 13)),
            StrokeKind::Inside,
        );
        painter.galley(
            pos2(div_rect.left() + 9.0, div_rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
        chevron(
            painter,
            pos2(div_rect.right() - 9.0, div_rect.center().y),
            1.0,
            if sync {
                fx_look::tokens::label()
            } else {
                fx_look::tokens::faint()
            },
        );
        if !sync {
            div_resp
                .clone()
                .on_hover_text(tr("Turn Sync on to choose the note value."));
        } else {
            if div_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let mut chosen = None;
            egui::Popup::menu(&div_resp)
                .style(menu_style(ui))
                .show(|ui| {
                    ui.set_min_width(120.0);
                    for (i, item) in DELAY_DIVISION_NAMES.iter().enumerate() {
                        if ui.selectable_label(i == division_value, *item).clicked() {
                            chosen = Some(i);
                            ui.close();
                        }
                    }
                });
            if let Some(i) = chosen {
                edits.push(Edit {
                    param: division_param,
                    value: i as f32,
                    ended: true,
                });
            }
        }
        x += width + 4.0;
    }

    // Auto Gain on the EQs: they have no knob rack, so the switch lives in the bottom bar (as
    // the design system's common block places it for the EQs), with the make-up it is applying.
    if matches!(edited.kind, FxKind::ChannelEq | FxKind::MultiEq) {
        let width = 178.0;
        let rect = Rect::from_min_size(pos2(x, cy - 12.0), egui::vec2(width, 24.0));
        if let Some(edit) = auto_gain_widget(ui, rect, edited, track, beat, ti, slot, live) {
            edits.push(edit);
        }
        x += width + 4.0;
    }

    // Q26: the Linear Phase switch, beside Auto Gain on both EQ windows (the same twelve-band
    // engine serves Channel EQ and Multi-Band EQ, so the appended parameter is shared).
    if matches!(edited.kind, FxKind::ChannelEq | FxKind::MultiEq) {
        let width = 156.0;
        let rect = Rect::from_min_size(pos2(x, cy - 12.0), egui::vec2(width, 24.0));
        if let Some(edit) = linear_phase_widget(ui, rect, edited, track, beat, ti, slot) {
            edits.push(edit);
        }
        x += width + 4.0;
    }

    // Spectral mode: while a band of this EQ is spectral, the bottom bar names the processing
    // resolution ("Spectral Medium" in the mockup), with the latency it adds on hover.
    if matches!(edited.kind, FxKind::ChannelEq | FxKind::MultiEq) && win.width() >= 880.0 {
        let params = edited.kind.clamp_params(edited.params);
        if any_spectral(&params) {
            divider(painter, pos2(x, cy), bar.height());
            x += 12.0;
            let ink = fx_look::tokens::accent();
            for (i, h) in [4.0f32, 8.0, 5.5].into_iter().enumerate() {
                let bx = x + i as f32 * 4.0;
                painter.line_segment(
                    [pos2(bx, cy + h / 2.0), pos2(bx, cy - h / 2.0)],
                    Stroke::new(1.8, ink),
                );
            }
            x += 16.0;
            fx_look::label_text(
                painter,
                pos2(x, cy),
                tr("Spectral"),
                ink,
                fx_look::TrackAlign::Left,
            );
            x += 54.0;
            let resolution = prowave_engine::eq::spectral_resolution(&params);
            fx_look::mono_text(
                painter,
                pos2(x, cy),
                resolution_name(resolution),
                11.0,
                fx_look::tokens::text(),
                fx_look::TrackAlign::Left,
            );
            let hover = Rect::from_min_size(pos2(x - 122.0, cy - 11.0), egui::vec2(122.0, 22.0));
            ui.interact(
                hover,
                ui.make_persistent_id(("fx_spectral_mode", ti, slot)),
                Sense::hover(),
            )
            .on_hover_text(trf(
                "Spectral {} resolution, {} samples of latency.",
                &[&resolution_name(resolution), &resolution.latency()],
            ));
            x += 60.0;
        }
    }

    if edited.kind == FxKind::Compressor && win.width() >= 880.0 {
        divider(painter, pos2(x, cy), bar.height());
        x += 12.0;
        // The same numbers as the window's meters: the insert's own input and output, so a
        // silent input cannot become a large negative reading (the -88.5 dB bug).
        let meter = dyn_levels(reduction, live);
        for (label, value) in [(tr("In"), meter.in_db), (tr("Out"), meter.out_db)] {
            fx_look::label_text(
                painter,
                pos2(x, cy),
                label,
                fx_look::tokens::label(),
                fx_look::TrackAlign::Left,
            );
            x += 22.0;
            let text = format!("{value:.1} dB");
            let galley =
                painter.layout_no_wrap(text, FontId::monospace(11.0), fx_look::tokens::text());
            painter.galley(
                pos2(x, cy - galley.size().y / 2.0),
                galley,
                fx_look::tokens::text(),
            );
            x += 58.0;
        }
    }

    // Oversampling: a real Off / 2× / 4× / 8× / 16× selector where the engine has the path, with
    // the latency it adds on hover; the Amp Designer's built-in 2× stays a fixed note. An
    // effect with no oversampled path simply has no item here — nothing is drawn dead.
    if let Some(support) = oversampling_support(edited.kind) {
        divider(painter, pos2(x, cy), bar.height());
        x += 12.0;
        let os_label = if win.width() >= 880.0 {
            tr("Oversampling")
        } else {
            tr("OS")
        };
        fx_look::label_text(
            painter,
            pos2(x, cy),
            os_label,
            fx_look::tokens::label(),
            fx_look::TrackAlign::Left,
        );
        x += if win.width() >= 880.0 { 82.0 } else { 26.0 };
        match support {
            Oversampling::Selector(param) => {
                let lit = shown(edited, track, slot, param, beat)
                    .round()
                    .clamp(0.0, OVERSAMPLING_NAMES.len() as f32 - 1.0)
                    as usize;
                let mut labels = OVERSAMPLING_NAMES;
                labels[0] = tr("Off");
                let width = fx_look::segmented_width(painter, &labels, 10.5);
                let track_rect =
                    Rect::from_center_size(pos2(x + width / 2.0, cy), egui::vec2(width, 26.0));
                fx_look::segmented_track(painter, track_rect);
                let latencies = oversampling_latencies(sample_rate);
                let items = fx_look::segmented_item_rects(painter, track_rect, &labels, 10.5);
                for (value, rect) in items.iter().enumerate() {
                    let response = ui.interact(
                        *rect,
                        ui.make_persistent_id(("fx_overs", value, ti, slot)),
                        Sense::click(),
                    );
                    fx_look::segmented_item(
                        painter,
                        *rect,
                        labels[value],
                        10.5,
                        value == lit,
                        response.hovered(),
                    );
                    // The position's latency, from the engine's own table for the output rate.
                    let why = if value == 0 {
                        tr("Oversampling is off: the effect runs at the session's sample rate.")
                            .to_string()
                    } else if fx_look::help_mode(ui.ctx()) {
                        tr("Oversampling: the effect runs at the chosen multiple of the session rate and adds latency.").to_string()
                    } else {
                        trf(
                            "{}: {} samples of latency at {} Hz.",
                            &[
                                &labels[value],
                                &latencies[value],
                                &format!("{sample_rate:.0}"),
                            ],
                        )
                    };
                    if response.on_hover_text(why).clicked() {
                        edits.push(Edit {
                            param,
                            value: value as f32,
                            ended: true,
                        });
                    }
                }
                x += width + 4.0;
            }
            Oversampling::Fixed(note) => {
                // The Amp Designer oversamples around its valves already; the note says so.
                let text = trf("Fixed: {}.", &[&note]);
                let faint = fx_look::tokens::faint();
                let font = FontId::proportional(10.5);
                let galley = painter.layout_no_wrap(text.clone(), font, faint);
                let rect = Rect::from_min_size(
                    pos2(x, cy - galley.size().y / 2.0),
                    egui::vec2(galley.size().x, galley.size().y),
                );
                painter.galley(rect.min, galley, faint);
                ui.interact(
                    rect.expand2(egui::vec2(0.0, 6.0)),
                    ui.make_persistent_id(("fx_overs_fixed", ti, slot)),
                    Sense::hover(),
                )
                .on_hover_text(text);
                x += rect.width() + 4.0;
            }
        }
    }

    // The Analyzer button: click to cycle input → input and output → off.
    divider(painter, pos2(x + 2.0, cy), bar.height());
    x += 12.0;
    let analyzer_width = if win.width() >= 880.0 { 98.0 } else { 68.0 };
    let analyzer_rect = Rect::from_min_size(pos2(x, cy - 11.0), egui::vec2(analyzer_width, 22.0));
    let analyzer = ui.interact(
        analyzer_rect,
        ui.make_persistent_id(("fx_analyzer", ti, slot)),
        Sense::click(),
    );
    let state = (view.analyzer_pre, view.analyzer_post);
    let (analyzer_text, lit) = match state {
        (true, true) => (tr("Pre + Post"), true),
        (true, false) => (tr("Pre"), true),
        (false, true) => (tr("Post"), true),
        (false, false) => (tr("Analyzer Off"), false),
    };
    let analyzer_text = if win.width() >= 880.0 {
        analyzer_text
    } else if state.0 || state.1 {
        tr("Analyzer")
    } else {
        tr("Analyzer Off")
    };
    if analyzer
        .clone()
        .on_hover_text(tr(
            "Click: input, input and output, then off. Right-click toggles the output trace.",
        ))
        .clicked()
    {
        match state {
            (true, true) => {
                view.analyzer_pre = false;
                view.analyzer_post = true;
            }
            (false, true) => {
                view.analyzer_pre = false;
                view.analyzer_post = false;
            }
            _ => {
                view.analyzer_pre = true;
                view.analyzer_post = true;
            }
        }
    }
    if analyzer.secondary_clicked() {
        view.analyzer_post = !view.analyzer_post;
    }
    fx_look::label_text(
        painter,
        pos2(x + 6.0, cy),
        analyzer_text,
        if lit {
            fx_look::tokens::accent()
        } else {
            fx_look::tokens::faint()
        },
        fx_look::TrackAlign::Left,
    );
    if state.0 || state.1 {
        let data = live.pre.is_some() || live.post.is_some();
        painter.circle_filled(
            pos2(analyzer_rect.right() - 6.0, cy),
            2.5,
            if data {
                fx_look::tokens::accent()
            } else {
                fx_look::tokens::faint()
            },
        );
    }
    x += analyzer_width;

    divider(painter, pos2(x, cy), bar.height());
    x += 12.0;
    let bypass_rect = Rect::from_min_size(pos2(x, cy - 10.0), egui::vec2(66.0, 20.0));
    let bypass = ui.interact(
        bypass_rect,
        ui.make_persistent_id("fx_bypass"),
        Sense::click(),
    );
    if bypass.clicked() {
        edited.bypass = !edited.bypass;
    }
    let bypass_ink = if edited.bypass {
        fx_look::tokens::accent()
    } else {
        fx_look::tokens::label()
    };
    power_glyph(painter, pos2(x + 5.0, cy), 6.0, bypass_ink);
    fx_look::label_text(
        painter,
        pos2(x + 16.0, cy),
        tr("Bypass"),
        bypass_ink,
        fx_look::TrackAlign::Left,
    );
    bypass.on_hover_text(if edited.bypass {
        tr("The effect is bypassed: click to hear it again.")
    } else {
        tr("Bypass the effect: the sound passes through it unchanged.")
    });

    // S M L XL: the window size. The window is laid out at the mockup's size and the whole layer
    // is scaled, so every size keeps the mockup's proportions; M is the mockup size itself.
    let mut right = bar.right() - 12.0 - 20.0;
    for (which, label, factor) in [
        (3usize, "XL", 1.34),
        (2, "L", 1.16),
        (1, "M", 1.0),
        (0, "S", 0.82),
    ] {
        let galley = painter.layout_no_wrap(
            label.to_string(),
            FontId::proportional(11.0),
            if view.size == which {
                fx_look::tokens::text()
            } else {
                fx_look::tokens::label()
            },
        );
        let w = galley.size().x.max(12.0) + 10.0;
        let rect = Rect::from_min_size(pos2(right - w, cy - 9.0), egui::vec2(w, 18.0));
        if view.size == which {
            painter.rect_filled(
                rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(5),
                Stroke::new(1.0, fx_look::tokens::edge()),
                StrokeKind::Inside,
            );
        }
        painter.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                cy - galley.size().y / 2.0,
            ),
            galley,
            if view.size == which {
                fx_look::tokens::text()
            } else {
                fx_look::tokens::label()
            },
        );
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_size", which, ti, slot)),
            Sense::click(),
        );
        if resp.clicked() {
            view.size = which;
        }
        let size_name = match which {
            0 => tr("Small window"),
            1 => tr("Medium window (the mockup size)"),
            2 => tr("Large window"),
            _ => tr("Extra large window"),
        };
        resp.on_hover_text(trf(
            "{}: the window at {} × the mockup size.",
            &[&size_name, &format!("{factor:.2}")],
        ));
        right -= w + 4.0;
    }
    // Q34: one I/O entry in the same place in every unit: the trims at a glance, and a click
    // opens the two draggable fields. The face and the window keep their size; the bottom bar
    // already reserves this height, so nothing is covered.
    if let Some((i, o)) = edited.kind.io_pair() {
        let params = edited.kind.params();
        let (ii, oi) = (&params[i], &params[o]);
        let at = |p: usize| {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: p as u8,
            };
            track
                .auto
                .played(target, beat)
                .map(|n| params[p].from_norm(n))
                .unwrap_or(edited.params[p])
        };
        let entry_w = 142.0;
        let entry = Rect::from_min_size(
            pos2(right - 10.0 - entry_w, cy - 10.0),
            egui::vec2(entry_w, 20.0),
        );
        painter.rect_filled(
            entry,
            5.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
        painter.rect_stroke(
            entry,
            5.0,
            Stroke::new(1.0, fx_look::tokens::edge()),
            StrokeKind::Inside,
        );
        let text = format!("IN {:.1}  OUT {:.1}", at(i), at(o));
        painter.text(
            entry.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(10.5),
            fx_look::tokens::text(),
        );
        let resp = ui.interact(
            entry,
            ui.make_persistent_id(("fx_io_entry", ti, slot)),
            Sense::click(),
        );
        resp.clone().on_hover_text(tr(
            "Input and Output trims: click to open the two fields.",
        ));
        egui::Popup::menu(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(190.0);
                for (label, k, info) in
                    [(tr("In"), i, ii), (tr("Out"), o, oi)]
                {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let target = AutoTarget::Fx {
                            slot: slot as u8,
                            param: k as u8,
                        };
                        let played = track.auto.played(target, beat);
                        let mut v = played
                            .map(|n| info.from_norm(n))
                            .unwrap_or(edited.params[k]);
                        let locked =
                            played.is_some() || !automation::editable(track, target);
                        let drag = egui::DragValue::new(&mut v)
                            .range(info.min..=info.max)
                            .speed(0.1)
                            .suffix(format!(" {}", info.unit));
                        let r = ui.add_enabled(!locked, drag);
                        if r.changed() {
                            edits.push(Edit {
                                param: k,
                                value: v,
                                ended: false,
                            });
                        }
                        if r.drag_stopped() {
                            edits.push(Edit {
                                param: k,
                                value: v,
                                ended: true,
                            });
                        }
                    });
                }
            });
    }
    // The mockup's corner marks open a detached window. Pro Wave's plug-in windows live inside
    // the main window, so the marks are drawn quiet and say why on hover.
    let fs = Rect::from_center_size(pos2(bar.right() - 15.0, cy), egui::vec2(12.0, 12.0));
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = fs.center() + egui::vec2(dx * 5.0, dy * 5.0);
        painter.line_segment(
            [corner, corner + egui::vec2(-dx * 3.5, 0.0)],
            Stroke::new(1.2, fx_look::tokens::faint()),
        );
        painter.line_segment(
            [corner, corner + egui::vec2(0.0, -dy * 3.5)],
            Stroke::new(1.2, fx_look::tokens::faint()),
        );
    }
    ui.interact(
        fs,
        ui.make_persistent_id(("fx_detach", ti, slot)),
        Sense::hover(),
    )
    .on_hover_text(tr(
        "Detached plug-in windows are not available: the window stays with the main window.",
    ));
}

/// How an effect oversamples. Besides the effects that expose the engine's Oversampling
/// parameter, the Amp Designer always runs its valves at twice the rate, which is a fixed note
/// rather than a choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Oversampling {
    /// The engine parameter the bottom bar's selector sets (its index in [`FxKind::params`]).
    Selector(usize),
    /// Built in at a fixed factor; the note says what it does.
    Fixed(&'static str),
}

/// Whether an effect can oversample, and how. `None` means the engine has no oversampled path
/// for it, so the bottom bar shows no oversampling item at all.
fn oversampling_support(kind: FxKind) -> Option<Oversampling> {
    if kind == FxKind::Amp {
        // The Amp Designer already runs its valves at twice the rate internally.
        return Some(Oversampling::Fixed("2× around the valves, built in"));
    }
    kind.params()
        .iter()
        .position(|info| info.name == "Oversampling")
        .map(Oversampling::Selector)
}

/// Draws the effect's display, behind the bars and the floating control panel.
#[allow(clippy::too_many_arguments)]
fn display(
    ui: &mut Ui,
    win: Rect,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    bpm: f32,
    reduction: f32,
    input_level: f32,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let params = insert.kind.clamp_params(insert.params);
    match insert.kind {
        FxKind::ChannelEq | FxKind::MultiEq => eq_display(
            ui, win, insert, track, slot, beat, accent, view, live, edits,
        ),
        FxKind::PultEq => {
            // The Pult EQ's controls are the hardware dials, not placeable bands: draw the
            // vacuum-tube response and the analyzer, without EQ nodes.
            pult_display(ui, win, insert.kind, &params, live, view)
        }
        FxKind::Compressor | FxKind::Gate | FxKind::Limiter => dynamics_display(
            ui,
            win,
            insert.kind,
            &params,
            reduction,
            input_level,
            accent,
            view,
            live,
        ),
        FxKind::Amp => {
            let area = Rect::from_center_size(
                pos2(win.center().x, win.center().y - 30.0),
                egui::vec2(AMP_W + 40.0, AMP_H + 90.0),
            );
            let mut amp_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area)
                    .id_salt(("fx_amp", slot)),
            );
            let mut amp_insert = *insert;
            amp_faceplate(&mut amp_ui, &mut amp_insert, track, slot, beat, edits);
        }
        FxKind::MultiComp => multi_display(
            ui, win, insert, track, slot, beat, accent, view, live, edits,
        ),
        FxKind::Plugin => {}
        _ => {
            let area = Rect::from_min_max(
                pos2(win.left() + 24.0, win.top() + fx_look::TOP_BAR_H + 8.0),
                pos2(
                    win.right() - 24.0,
                    win.bottom() - fx_look::BOTTOM_BAR_H - fx_look::CONTROL_PANEL_H - 20.0,
                ),
            );
            let mut visual_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area)
                    .id_salt(("fx_visual", slot)),
            );
            visual(
                &mut visual_ui,
                insert,
                reduction,
                beat,
                bpm,
                slot,
                accent,
                view,
                live,
                edits,
            );
        }
    }
}

/// Whether a parameter is drawn by the window itself instead of the generic knob rack: the
/// Oversampling position (the bottom bar's selector), and the Tape Delay's Sync and Division
/// (the delay display's own controls). The parameter indices themselves never change.
fn drawn_elsewhere(kind: FxKind, param: usize) -> bool {
    // Q34: the appended Input/Output trims are driven from the bottom bar's I/O entry, not
    // shown as rack knobs.
    let (io_in, io_out) = kind.io_gains();
    if Some(param) == io_in || Some(param) == io_out {
        return true;
    }
    match kind {
        // Parameters 0..=4 keep their free-time meaning; Sync and Division are appended at 5
        // and 6, so old five-parameter projects are untouched.
        FxKind::Delay => param >= 5,
        // The Chorus and the Phaser draw their tempo-sync controls in the bottom bar, after
        // the free Rate/Depth/Mix knobs.
        FxKind::Chorus => param >= prowave_engine::CHORUS_SYNC,
        FxKind::Phaser => param >= prowave_engine::PHASER_SYNC,
        // Auto Gain is a switch with a dB read-out, not a knob: every window that has the
        // parameter draws it itself (the dynamics racks, the multi-band panel, the EQ bar).
        _ => kind
            .params()
            .get(param)
            .is_some_and(|info| info.name == "Oversampling" || info.name == "Auto Gain"),
    }
}

/// The Auto Gain parameter of a kind, if it has one (the compressor, the multi-band
/// compressor, the gate, the limiter and both EQs).
fn auto_gain_param(kind: FxKind) -> Option<usize> {
    kind.auto_gain_param()
}

/// The applied Auto Gain make-up in dB for the read-out: the engine's number from the watched
/// insert's history while the window is fed by the tap, 0 when the switch is off (or before the
/// first audio block has arrived).
fn auto_gain_shown(live: &fx_look::analysis::Live, on: bool) -> f32 {
    if on {
        live.history.as_ref().map_or(0.0, |h| h.auto_gain_db())
    } else {
        0.0
    }
}

/// The **Auto Gain** switch and its make-up read-out ("[switch] Auto Gain +12.3 dB"), drawn
/// right-aligned inside `rect` in a mixing plug-in's control area. The switch is a real
/// parameter: a click writes the appended Auto Gain parameter through the same `Edit` path as
/// the knobs, so automation, undo and the Stereo Out strip all see it. The read-out is the
/// make-up the engine is applying now, in dB; it is dim when the switch is off.
#[allow(clippy::too_many_arguments)]
fn auto_gain_widget(
    ui: &mut Ui,
    rect: Rect,
    insert: &Insert,
    track: &Track,
    beat: f64,
    ti: usize,
    slot: usize,
    live: &fx_look::analysis::Live,
) -> Option<Edit> {
    let param = auto_gain_param(insert.kind)?;
    let info = insert.kind.params().get(param)?;
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: param as u8,
    };
    let played = track.auto.played(target, beat);
    let value = played
        .map(|n| info.from_norm(n))
        .unwrap_or(insert.params[param]);
    let on = value >= 0.5;
    let locked = played.is_some() || !automation::editable(track, target);

    let makeup = auto_gain_shown(live, on);
    let readout = format!("{makeup:+.1} dB");
    let painter = &ui.painter_at(rect);
    let read_galley = painter.layout_no_wrap(
        readout.clone(),
        FontId::monospace(11.0),
        if on {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::faint()
        },
    );
    // The switch and its label sit to the left of the read-out, right-aligned in `rect`.
    let label = tr("Auto Gain");
    let label_galley = painter.layout_no_wrap(
        label.to_string(),
        FontId::proportional(11.0),
        if on {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::label()
        },
    );
    let switch_w = 28.0;
    let gap = 8.0;
    let read_w = read_galley.size().x;
    let total = switch_w + gap + label_galley.size().x + 12.0 + read_w;
    let left = (rect.right() - total).max(rect.left());
    let cy = rect.center().y;
    let switch = Rect::from_min_size(pos2(left, cy - 8.0), vec2(switch_w, 16.0));
    let label_right = switch.right() + gap + label_galley.size().x;
    let response = ui.interact(
        Rect::from_min_max(
            pos2(switch.left() - 2.0, cy - 10.0),
            pos2(label_right + 2.0, cy + 10.0),
        ),
        ui.make_persistent_id(("fx_auto_gain", ti, slot, param)),
        Sense::click(),
    );
    // The switch, in the toggle style of the design system.
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("fx_auto_gain_on"), on, 0.09);
    let track_rect = switch;
    if t > 0.01 {
        for (grow, alpha) in [(4.0, 18), (2.0, 30), (0.0, 45)] {
            painter.rect_filled(
                track_rect.expand(grow),
                CornerRadius::same(fx_look::RADIUS_TOGGLE),
                Color32::from_rgba_unmultiplied_const(91, 155, 255, (alpha as f32 * t) as u8),
            );
        }
        painter.rect_filled(
            track_rect,
            CornerRadius::same(fx_look::RADIUS_TOGGLE),
            fx_look::tokens::accent().gamma_multiply(t),
        );
    } else {
        painter.rect_filled(
            track_rect,
            CornerRadius::same(fx_look::RADIUS_TOGGLE),
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 26),
        );
    }
    painter.circle_filled(
        pos2(track_rect.left() + 8.0 + t * 12.0, cy),
        6.0,
        Color32::WHITE,
    );
    painter.galley(
        pos2(track_rect.right() + gap, cy - label_galley.size().y / 2.0),
        label_galley,
        fx_look::tokens::text(),
    );
    painter.galley(
        pos2(rect.right() - read_w, cy - read_galley.size().y / 2.0),
        read_galley,
        if on {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::faint()
        },
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let help = tr("Auto Gain: measures the level going into and out of the effect and adds the make-up the processing removed, so bypassing the plug-in does not change its loudness. The gain moves over seconds; the read-out is what it is applying now.");
    let why = if locked {
        tr("This control is being automated, so it cannot be moved here.")
    } else {
        help
    };
    response.clone().on_hover_text(why);
    // Hovering the read-out explains the number on its own.
    ui.interact(
        Rect::from_min_size(pos2(rect.right() - read_w, cy - 9.0), vec2(read_w, 18.0)),
        ui.make_persistent_id(("fx_auto_gain_readout", ti, slot, param)),
        Sense::hover(),
    )
    .on_hover_text(trf(
        "The make-up Auto Gain is applying now: {} dB (limited to ±24 dB).",
        &[&format!("{makeup:+.1}")],
    ));
    if response.clicked() && !locked {
        Some(Edit {
            param,
            value: if on { 0.0 } else { 1.0 },
            ended: true,
        })
    } else {
        None
    }
}

/// The Q26 **Linear Phase** switch on the EQs: a toggle beside Auto Gain that writes the
/// appended parameter through the same `Edit` path as a knob, so automation and undo see it.
/// Its hover text carries the latency, because a 42.7 ms delay is the cost of the mode.
fn linear_phase_widget(
    ui: &mut Ui,
    rect: Rect,
    insert: &Insert,
    track: &Track,
    beat: f64,
    ti: usize,
    slot: usize,
) -> Option<Edit> {
    let param = prowave_engine::eq::LINEAR_PHASE;
    let info = insert.kind.params().get(param)?;
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: param as u8,
    };
    let played = track.auto.played(target, beat);
    let value = played
        .map(|n| info.from_norm(n))
        .unwrap_or(insert.params[param]);
    let on = value >= 0.5;
    let locked = played.is_some() || !automation::editable(track, target);
    let painter = &ui.painter_at(rect);
    let label = tr("Linear Phase");
    let label_galley = painter.layout_no_wrap(
        label.to_string(),
        FontId::proportional(11.0),
        if on {
            fx_look::tokens::text()
        } else {
            fx_look::tokens::label()
        },
    );
    let switch_w = 28.0;
    let gap = 8.0;
    let total = switch_w + gap + label_galley.size().x;
    let left = (rect.right() - total).max(rect.left());
    let cy = rect.center().y;
    let switch = Rect::from_min_size(pos2(left, cy - 8.0), vec2(switch_w, 16.0));
    let response = ui.interact(
        Rect::from_min_max(
            pos2(switch.left() - 2.0, cy - 10.0),
            pos2(
                switch.right() + gap + label_galley.size().x + 2.0,
                cy + 10.0,
            ),
        ),
        ui.make_persistent_id(("fx_linear_phase", ti, slot, param)),
        Sense::click(),
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("fx_linear_phase_on"), on, 0.09);
    if t > 0.01 {
        for (grow, alpha) in [(4.0, 18), (2.0, 30), (0.0, 45)] {
            painter.rect_filled(
                switch.expand(grow),
                CornerRadius::same(fx_look::RADIUS_TOGGLE),
                Color32::from_rgba_unmultiplied_const(91, 155, 255, (alpha as f32 * t) as u8),
            );
        }
        painter.rect_filled(
            switch,
            CornerRadius::same(fx_look::RADIUS_TOGGLE),
            fx_look::tokens::accent().gamma_multiply(t),
        );
    } else {
        painter.rect_filled(
            switch,
            CornerRadius::same(fx_look::RADIUS_TOGGLE),
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 26),
        );
    }
    painter.circle_filled(
        pos2(switch.left() + 8.0 + t * 12.0, cy),
        6.0,
        Color32::WHITE,
    );
    painter.galley(
        pos2(switch.right() + gap, cy - label_galley.size().y / 2.0),
        label_galley,
        fx_look::tokens::text(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // The latency is a number, not prose: only the label needs a translation.
    let why = if locked {
        format!(
            "{}: 2048 samples / 42.7 ms\n{}",
            tr("Linear Phase"),
            tr("This control is being automated, so it cannot be moved here.")
        )
    } else {
        format!(
            "{}: a symmetric 4096-tap FIR from the same curve, 2048 samples / 42.7 ms. The mixer compensates it.",
            tr("Linear Phase")
        )
    };
    response.clone().on_hover_text(why);
    if response.clicked() && !locked {
        Some(Edit {
            param,
            value: if on { 0.0 } else { 1.0 },
            ended: true,
        })
    } else {
        None
    }
}

/// The glass control panel at the bottom: the 2–5 main knobs, plus an Advanced reveal for the
/// effects with more parameters than fit on the face.
#[allow(clippy::too_many_arguments)]
fn control_panel(
    ui: &mut Ui,
    win: Rect,
    insert: &mut Insert,
    track: &Track,
    ti: usize,
    slot: usize,
    beat: f64,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    // The EQs' face is the display and its floating band panel, not a knob rack (as the mockup).
    if matches!(insert.kind, FxKind::ChannelEq | FxKind::MultiEq) {
        return;
    }
    // The Multi-Band Compressor's Pro-MB panel: the selected band's own controls, not a rack of
    // all thirteen parameters.
    if insert.kind == FxKind::MultiComp {
        multicomp_panel(
            ui, win, insert, track, ti, slot, beat, accent, view, live, edits,
        );
        return;
    }
    if insert.kind == FxKind::Plugin {
        let panel = Rect::from_min_max(
            pos2(win.left() + 14.0, win.bottom() - 48.0 - 124.0),
            pos2(win.right() - 14.0, win.bottom() - 48.0),
        );
        fx_look::glass(&ui.painter_at(win), panel, fx_look::RADIUS_PANEL);
        let mut cui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(panel.shrink2(egui::vec2(18.0, 10.0)))
                .id_salt(("fx_plugin_rack", slot)),
        );
        plugin_rack(&mut cui, insert, track, ti, slot, beat, accent, view, edits);
        return;
    }

    let params = insert.kind.params();
    // The window draws a few controls itself: the bottom bar's Oversampling selector and the
    // Tape Delay's Sync/Division, which live in the delay display. They must not turn into
    // knobs as well, so the rack shows every other parameter (in parameter order, unchanged).
    let (io_in, io_out) = insert.kind.io_gains();
    let knobs: Vec<usize> = (0..params.len())
        .filter(|param| !drawn_elsewhere(insert.kind, *param))
        .filter(|param| Some(*param) != io_in && Some(*param) != io_out)
        .collect();
    let n = knobs.len();
    if n == 0 {
        return;
    }
    let advanced_id = egui::Id::unique(("fx_advanced", slot, insert.kind.name()));
    let mut advanced = ui
        .ctx()
        .data_mut(|data| data.get_temp::<bool>(advanced_id).unwrap_or(false));
    let cols = 5;
    let visible = if advanced { n } else { n.min(cols) };
    let rows = visible.div_ceil(cols);
    let extra = rows.saturating_sub(1) as f32 * 110.0;
    let panel = Rect::from_min_max(
        pos2(
            win.left() + fx_look::CONTROL_PANEL_SIDE,
            win.bottom() - fx_look::CONTROL_PANEL_BOTTOM - fx_look::CONTROL_PANEL_H - extra,
        ),
        pos2(
            win.right() - fx_look::CONTROL_PANEL_SIDE,
            win.bottom() - fx_look::CONTROL_PANEL_BOTTOM,
        ),
    );
    let painter = &ui.painter_at(win);
    fx_look::glass(painter, panel, fx_look::RADIUS_PANEL);
    fx_look::tracked_text(
        painter,
        pos2(panel.left() + 18.0, panel.top() + 16.0),
        "CONTROLS",
        FontId::proportional(9.0),
        fx_look::tokens::label(),
        fx_look::SECTION_TRACKING,
        fx_look::TrackAlign::Left,
    );

    if n > cols {
        let rect = Rect::from_min_size(
            pos2(panel.right() - 18.0 - 96.0, panel.top() + 10.0),
            egui::vec2(96.0, 24.0),
        );
        let mut button_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(("fx_advanced_ui", slot)),
        );
        if fx_look::button_sized(&mut button_ui, "Advanced", 11.0, 24.0).clicked() {
            advanced = !advanced;
            ui.ctx()
                .data_mut(|data| data.insert_temp(advanced_id, advanced));
        }
    }

    // The Auto Gain switch and its make-up read-out: at the panel's top right, in the same
    // control area as the gain/output knob it makes up for.
    if insert.kind.auto_gain_param().is_some() {
        let rect = Rect::from_min_size(
            pos2(panel.right() - 196.0, panel.top() + 8.0),
            egui::vec2(190.0, 24.0),
        );
        if let Some(edit) = auto_gain_widget(ui, rect, insert, track, beat, ti, slot, live) {
            edits.push(edit);
        }
    }

    // The Tape Delay's Time is a note value while Sync is on: the knob then shows the division
    // and stays put, because the delay display owns the Sync and Division controls.
    let delay_sync = insert.kind == FxKind::Delay && insert.params[5] >= 0.5;
    let delay_division = (insert.params[6].round() as usize).min(DELAY_DIVISION_NAMES.len() - 1);
    let delay_note = DELAY_DIVISION_NAMES[delay_division];
    let size = fx_look::KNOB_SIZE;
    let gap = 10.0;
    let row_h = size + 27.0;
    let mut first_cell = Rect::NOTHING;
    for row in 0..rows {
        let first = row * cols;
        let count = visible.saturating_sub(first).min(cols);
        if count == 0 {
            break;
        }
        let width = count as f32 * size + (count - 1) as f32 * gap;
        let left = panel.center().x - width / 2.0;
        let top = panel.bottom() - 8.0 - row_h - (rows - 1 - row) as f32 * (row_h + 3.0);
        for i in 0..count {
            let k = knobs[first + i];
            let info = &params[k];
            let mut renamed;
            let info = if insert.kind == FxKind::Compressor && k == 4 {
                renamed = *info;
                renamed.name = "Output";
                &renamed
            } else {
                info
            };
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            };
            let played = track.auto.played(target, beat);
            let value = played
                .map(|n| info.from_norm(n))
                .unwrap_or(insert.params[k]);
            let mut locked = played.is_some() || !automation::editable(track, target);
            if insert.kind == FxKind::Delay && k == 0 && delay_sync {
                locked = true;
            }
            let automated = !track.auto.lane(target).is_empty();
            // In sync mode the Time knob reads the note division the engine repeats at.
            let delay_text = |v: f32| {
                if delay_sync {
                    delay_note.to_string()
                } else {
                    format!("{v:.1} ms")
                }
            };
            let text: Option<&dyn Fn(f32) -> String> =
                (insert.kind == FxKind::Delay && k == 0).then_some(&delay_text);
            let cell = Rect::from_min_size(
                pos2(left + i as f32 * (size + gap), top),
                egui::vec2(size, row_h),
            );
            if row == 0 && i == 0 {
                first_cell = cell;
            }
            let mut knob_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(cell)
                    .layout(Layout::top_down(Align::Center))
                    .id_salt(("fx_knob", slot, k)),
            );
            let change = param_knob(
                &mut knob_ui,
                info,
                value,
                locked,
                automated,
                accent,
                insert.kind,
                text,
                size,
                k,
                ti,
                slot,
                view,
            );
            if let Some((value, ended)) = change {
                edits.push(Edit {
                    param: k,
                    value,
                    ended,
                });
            }
        }
    }
    // The compressor's Threshold reads its value in a bubble above the knob, as the mockup
    // does (the mockups use it as the drag value bubble).
    if insert.kind == FxKind::Compressor && first_cell != Rect::NOTHING {
        let info = &params[0];
        let text = param_text(insert.kind, info, insert.params[0]);
        let bubble = Rect::from_center_size(
            pos2(first_cell.center().x, panel.top() - 6.0),
            egui::vec2(132.0, 28.0),
        );
        painter.rect_filled(
            bubble,
            CornerRadius::same(fx_look::RADIUS_BUTTON),
            Color32::from_rgba_unmultiplied(9, 12, 18, 235),
        );
        painter.rect_stroke(
            bubble,
            CornerRadius::same(fx_look::RADIUS_BUTTON),
            Stroke::new(1.0, fx_look::tokens::accent()),
            StrokeKind::Inside,
        );
        fx_look::mono_text(
            painter,
            bubble.center(),
            &text,
            11.0,
            fx_look::tokens::text(),
            fx_look::TrackAlign::Center,
        );
    }
}

/// One of the engine's twelve EQ bands. Both EQ windows show the same twelve-band engine; the
/// band's settings live at `band * FIELDS + field` in the flat parameter table, and the engine's
/// `ParamInfo` table gives every one of them its name, range and default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BandSpec {
    /// The band's 0-based number.
    number: usize,
}

const fn band(number: usize) -> BandSpec {
    BandSpec { number }
}

/// Every band both EQ windows can show (the engine has [`prowave_engine::eq::BANDS`]).
const EQ_BANDS: [BandSpec; prowave_engine::eq::BANDS] = [
    band(0),
    band(1),
    band(2),
    band(3),
    band(4),
    band(5),
    band(6),
    band(7),
    band(8),
    band(9),
    band(10),
    band(11),
];

/// The bands an EQ window can draw, in band order.
fn band_specs(kind: FxKind) -> &'static [BandSpec] {
    match kind {
        FxKind::ChannelEq | FxKind::MultiEq => &EQ_BANDS,
        _ => &[],
    }
}

impl BandSpec {
    /// The flat parameter index of one of the band's fields.
    fn idx(&self, field: usize) -> usize {
        prowave_engine::eq::index(self.number, field)
    }

    fn on(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> bool {
        params[self.idx(prowave_engine::eq::field::ON)] >= 0.5
    }

    fn kind(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> prowave_engine::eq::BandKind {
        prowave_engine::eq::kind_of(params[self.idx(prowave_engine::eq::field::TYPE)])
    }

    fn hz(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> f32 {
        params[self.idx(prowave_engine::eq::field::FREQ)]
    }

    fn gain(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> f32 {
        params[self.idx(prowave_engine::eq::field::GAIN)]
    }

    fn q(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> f32 {
        params[self.idx(prowave_engine::eq::field::Q)]
    }

    fn slope(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> f32 {
        prowave_engine::eq::slope_of(params[self.idx(prowave_engine::eq::field::SLOPE)])
    }

    /// The band's colour: the design system's six band hues, reused around the twelve.
    fn colour(&self) -> Color32 {
        fx_look::tokens::bands(self.number % 6)
    }
}

/// Whether a shape has a gain to drag (bells, shelves and tilt do; the cuts, notches, band
/// passes and all passes do not).
fn shape_uses_gain(kind: prowave_engine::eq::BandKind) -> bool {
    use prowave_engine::eq::BandKind;
    matches!(
        kind,
        BandKind::Bell | BandKind::LowShelf | BandKind::HighShelf | BandKind::Tilt
    )
}

/// Whether a shape's slope applies (the shelves and the cuts are the sloped shapes).
fn shape_uses_slope(kind: prowave_engine::eq::BandKind) -> bool {
    use prowave_engine::eq::BandKind;
    matches!(
        kind,
        BandKind::LowShelf | BandKind::HighShelf | BandKind::LowCut | BandKind::HighCut
    )
}

/// Whether a shape's Q applies (a cut takes its Q from its Butterworth slope instead).
fn shape_uses_q(kind: prowave_engine::eq::BandKind) -> bool {
    !shape_uses_slope(kind)
        || !matches!(
            kind,
            prowave_engine::eq::BandKind::LowCut | prowave_engine::eq::BandKind::HighCut
        )
}

/// The interface name of a band shape (the engine's names, translated where they are drawn).
fn shape_name(kind: prowave_engine::eq::BandKind) -> &'static str {
    use prowave_engine::eq::BandKind;
    match kind {
        BandKind::Bell => tr("Bell"),
        BandKind::LowShelf => tr("Low Shelf"),
        BandKind::HighShelf => tr("High Shelf"),
        BandKind::LowCut => tr("Low Cut"),
        BandKind::HighCut => tr("High Cut"),
        BandKind::Notch => tr("Notch"),
        BandKind::BandPass => tr("Band Pass"),
        BandKind::Tilt => tr("Tilt"),
        BandKind::AllPass => tr("All Pass"),
    }
}

/// Every shape the band menu offers, in the engine's Type order.
const SHAPES: [prowave_engine::eq::BandKind; 9] = {
    use prowave_engine::eq::BandKind;
    [
        BandKind::Bell,
        BandKind::LowShelf,
        BandKind::HighShelf,
        BandKind::LowCut,
        BandKind::HighCut,
        BandKind::Notch,
        BandKind::BandPass,
        BandKind::Tilt,
        BandKind::AllPass,
    ]
};

/// The Type parameter value of a band shape.
fn shape_value(kind: prowave_engine::eq::BandKind) -> f32 {
    SHAPES.iter().position(|known| *known == kind).unwrap_or(0) as f32
}

/// The shape a band starts with, read from the engine's own [`ParamInfo`] table rather than a
/// copy of it: the EQ module owns the defaults, the window only asks.
fn default_shape(band: usize) -> prowave_engine::eq::BandKind {
    use prowave_engine::eq;
    let info = &eq::info()[eq::index(band, eq::field::TYPE)];
    eq::kind_of(info.default)
}

/// Whether a band is drawn as a node: a band the user placed or changed, a band with a gain or
/// dynamics, the selected band. The engine starts with twelve flat bands, and twelve nodes on
/// the 0 dB line would only get in the way.
fn band_shown(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    used: &[bool; MAX_VIEW_BANDS],
    selected: Option<usize>,
) -> bool {
    if selected == Some(spec.number) {
        return true;
    }
    if !spec.on(params) {
        return false;
    }
    used.get(spec.number).copied().unwrap_or(false)
        || spec.gain(params).abs() > 0.01
        || spec.kind(params) != default_shape(spec.number)
        || params[spec.idx(prowave_engine::eq::field::DYN_RANGE)].abs() > 0.01
}

/// The frequency axis of the big displays: 20 Hz to 20 kHz, three decades.
pub(crate) const DISPLAY_LOW_HZ: f32 = 20.0;
pub(crate) const DISPLAY_HIGH_HZ: f32 = 20_000.0;

/// Where `hz` sits across `rect` on the display's log axis.
fn x_of_hz(hz: f32, rect: Rect) -> f32 {
    let hz = hz.clamp(DISPLAY_LOW_HZ, DISPLAY_HIGH_HZ);
    rect.left() + (hz / DISPLAY_LOW_HZ).log10() / 3.0 * rect.width()
}

/// The frequency at `x` on the display's log axis.
fn hz_of_x(x: f32, rect: Rect) -> f32 {
    let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    DISPLAY_LOW_HZ * 1000f32.powf(t)
}

/// Where `db` sits vertically in the EQ display (`range` is the half-height in dB).
fn y_of_db(db: f32, rect: Rect, range: f32) -> f32 {
    rect.center().y - db / range.max(1.0) * (rect.height() * 0.42)
}

/// The dB value at `y` in the EQ display.
fn db_of_y(y: f32, rect: Rect, range: f32) -> f32 {
    (rect.center().y - y) / (rect.height() * 0.42).max(1.0) * range.max(1.0)
}

/// The node position of a band, from the values the strip is playing now.
fn band_point(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    rect: Rect,
    range: f32,
) -> Pos2 {
    let gain = if shape_uses_gain(spec.kind(params)) {
        spec.gain(params)
    } else {
        0.0
    };
    pos2(
        x_of_hz(spec.hz(params), rect),
        y_of_db(gain.clamp(-range, range), rect, range),
    )
}

/// The band whose node is closest to `pointer`, within 15 px (the topmost if two overlap).
#[allow(dead_code)]
fn band_at(
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    used: &[bool; MAX_VIEW_BANDS],
    pointer: Pos2,
    rect: Rect,
    range: f32,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, spec) in band_specs(kind).iter().enumerate() {
        if !band_shown(spec, params, used, None) {
            continue;
        }
        let d = band_point(spec, params, rect, range).distance(pointer);
        if d <= 15.0 && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// What shape a click at `hz` wants: a low shelf near the low end, a high shelf near the high
/// end, and a bell in between, so the shape matches the gesture.
fn click_shape(hz: f32, rect: Rect) -> prowave_engine::eq::BandKind {
    use prowave_engine::eq::BandKind;
    let x = x_of_hz(hz, rect);
    let edge = rect.width() * 0.12;
    if x < rect.left() + edge {
        BandKind::LowShelf
    } else if x > rect.right() - edge {
        BandKind::HighShelf
    } else {
        BandKind::Bell
    }
}

/// Whether a band has been left flat and untouched, so a click may place a band there.
fn band_free(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    used: &[bool; MAX_VIEW_BANDS],
) -> bool {
    !used.get(spec.number).copied().unwrap_or(false)
        && (!spec.on(params)
            || (spec.gain(params).abs() < 0.01
                && spec.kind(params) == default_shape(spec.number)
                && params[spec.idx(prowave_engine::eq::field::DYN_RANGE)].abs() < 0.01))
}

/// The next band a click can place: a free band of the shape the click wants, else any free
/// band. `None` when all twelve bands are taken (the click then just deselects).
fn free_band(
    specs: &[BandSpec],
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    used: &[bool; MAX_VIEW_BANDS],
    hz: f32,
    rect: Rect,
) -> Option<usize> {
    let wanted = click_shape(hz, rect);
    let mut fallback = None;
    for (i, spec) in specs.iter().enumerate() {
        if !band_free(spec, params, used) {
            continue;
        }
        if spec.kind(params) == wanted {
            return Some(i);
        }
        fallback.get_or_insert(i);
    }
    fallback
}

/// What dragging a node changes: frequency and gain, with Q on a Cmd/Option vertical drag. A
/// shape without a gain bends its Q on the vertical axis instead. Returns the parameter writes
/// to make. Pure, so the gesture can be tested.
#[allow(clippy::too_many_arguments)]
fn drag_band(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    dx: f32,
    dy: f32,
    rect: Rect,
    range: f32,
    fine: bool,
    q_drag: bool,
) -> Vec<(usize, f32)> {
    use prowave_engine::eq::field;
    let speed = if fine { 0.25 } else { 1.0 };
    let shape = spec.kind(params);
    let qp = spec.idx(field::Q);
    let mut writes = Vec::new();
    if q_drag && shape_uses_q(shape) {
        let info = &infos[qp];
        let step = -(info.max - info.min) * 0.006 * dy * speed;
        let value = (params[qp] + step).clamp(info.min, info.max);
        writes.push((qp, value));
        return writes;
    }
    let fp = spec.idx(field::FREQ);
    let info = &infos[fp];
    let t = (hz_of_x(x_of_hz(params[fp], rect) + dx * speed, rect) / params[fp].max(1.0)).ln();
    let value = (params[fp] * t.exp()).clamp(info.min, info.max);
    writes.push((fp, value));
    let gp = spec.idx(field::GAIN);
    if shape_uses_gain(shape) {
        let info = &infos[gp];
        let value = (params[gp] - dy * speed * range / (rect.height() * 0.42).max(1.0))
            .clamp(info.min, info.max);
        writes.push((gp, value));
    } else if shape_uses_q(shape) {
        let info = &infos[qp];
        let step = -(info.max - info.min) * 0.004 * dy * speed;
        let value = (params[qp] + step).clamp(info.min, info.max);
        writes.push((qp, value));
    }
    writes
}

/// The dynamic range a fresh "Make dynamic" gives a band (dB): a gentle compression.
const MAKE_DYNAMIC_DB: f32 = -6.0;

/// What a vertical drag of `dy` px on a band's dynamic ring (on its node, on the Gain knob's
/// outer ring, or on the range handle) writes: the new range at `db_per_px` (a quarter with
/// Shift), passing cleanly through 0. A band that turns dynamic gets the Auto threshold, as a
/// new Pro-Q dynamic band does; one that goes back to 0 is static again. Pure, so the gesture
/// can be tested.
fn drag_dyn_range(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    dy: f32,
    db_per_px: f32,
    fine: bool,
) -> Vec<(usize, f32)> {
    use prowave_engine::eq::{field, AUTO_THRESHOLD};
    if !shape_uses_gain(spec.kind(params)) {
        return Vec::new();
    }
    let rp = spec.idx(field::DYN_RANGE);
    let info = &infos[rp];
    let speed = if fine { 0.25 } else { 1.0 };
    let before = params[rp];
    let mut after = (before - dy * db_per_px * speed).clamp(info.min, info.max);
    // Crossing zero stops on it for a moment, so "static" is easy to land on.
    if before != 0.0 && after != 0.0 && before.signum() != after.signum() {
        after = 0.0;
    }
    if after.abs() < 0.05 {
        after = 0.0;
    }
    let mut writes = vec![(rp, after)];
    if before.abs() < 0.01 && after != 0.0 {
        writes.push((spec.idx(field::DYN_THRESHOLD), AUTO_THRESHOLD));
    }
    writes
}

/// The dynamic move shown for a band: the engine's newest move, held inside the band's range
/// (and 0 for a static band), so a stale meter never draws past the ring.
fn live_dyn(range: f32, moved: f32) -> f32 {
    if !moved.is_finite() {
        0.0
    } else if range < 0.0 {
        moved.clamp(range, 0.0)
    } else if range > 0.0 {
        moved.clamp(0.0, range)
    } else {
        0.0
    }
}

/// The writes of the band menu's "Make dynamic": a gentle compressing range with the Auto
/// threshold (the default dynamics of a new Pro-Q band).
fn make_dynamic(spec: &BandSpec) -> [(usize, f32); 2] {
    use prowave_engine::eq::{field, AUTO_THRESHOLD};
    [
        (spec.idx(field::DYN_RANGE), MAKE_DYNAMIC_DB),
        (spec.idx(field::DYN_THRESHOLD), AUTO_THRESHOLD),
    ]
}

/// Whether a band is dynamic: on, a shape with a gain, and a range. A spectral band is not
/// drawn as a broadband dynamic band: its move is per frequency (see [`band_spectral`]).
fn band_dynamic(spec: &BandSpec, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> bool {
    spec.on(params)
        && shape_uses_gain(spec.kind(params))
        && params[spec.idx(prowave_engine::eq::field::DYN_RANGE)].abs() >= 0.01
        && !prowave_engine::eq::is_spectral(params, spec.number)
}

/// Whether a band is a spectral band (Pro-Q 4's spectral dynamics).
fn band_spectral(spec: &BandSpec, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> bool {
    prowave_engine::eq::is_spectral(params, spec.number)
}

/// Whether any band of this EQ is a spectral band that is on, so the window shows the
/// processing resolution and the shaded spectral curve.
fn any_spectral(params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> bool {
    (0..prowave_engine::eq::BANDS).any(|band| {
        params[prowave_engine::eq::index(band, prowave_engine::eq::field::ON)] >= 0.5
            && prowave_engine::eq::is_spectral(params, band)
    })
}

/// The name of a resolution in the user's language.
fn resolution_name(resolution: prowave_engine::spectral::Resolution) -> &'static str {
    match resolution {
        prowave_engine::spectral::Resolution::Low => tr("Low"),
        prowave_engine::spectral::Resolution::Medium => tr("Medium"),
        prowave_engine::spectral::Resolution::High => tr("High"),
    }
}

/// The summed EQ curve with each band's gain moved by `deltas` (dB), for the dynamic range's
/// shaded band and the curve that moves with the audio.
fn curve_moved(
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    deltas: &[f32; prowave_engine::eq::BANDS],
    freqs: &[f32],
) -> Vec<f32> {
    let mut moved = *params;
    for (band, delta) in deltas.iter().enumerate() {
        let gp = prowave_engine::eq::index(band, prowave_engine::eq::field::GAIN);
        moved[gp] += *delta;
    }
    prowave_engine::response_db(kind, moved, freqs, CURVE_RATE)
}

/// The analyzer's vertical scale for the EQ displays: the selected Range (60 / 90 / 120 dB, 90
/// by default) from 0 dBFS at the top to -range at the bottom, with the selected Tilt (4.5
/// dB/octave by default) about 1 kHz. The gain axis of the EQ itself (±3/6/12/30 dB) is a
/// different scale and does not move the spectrum.
pub(crate) fn analyzer_y(db: f32, hz: f32, plot: Rect) -> f32 {
    plot.bottom() - fx_look::analysis::selected_analyzer_level(db, hz) * plot.height()
}

/// The analyzer's own vertical scale marks: the selected Range split into thirds, drawn at the
/// display's left edge and referenced at 1 kHz where the tilt is zero. Four marks (0 dBFS at the
/// top, then a third and two thirds down, then -range at the bottom) so the curve's absolute
/// level can be read off without confusing it with the EQ's gain axis on the right.
fn analyzer_scale_marks(plot: Rect) -> [(f32, f32); 4] {
    let range = fx_look::analysis::range().db();
    let dbs = [0.0f32, -range / 3.0, -range * 2.0 / 3.0, -range];
    dbs.map(|db| (db, analyzer_y(db, 1_000.0, plot)))
}

/// Draws [`analyzer_scale_marks`] quietly at the display's left edge.
fn analyzer_scale(painter: &egui::Painter, plot: Rect) {
    let x = plot.left() + 6.0;
    for (db, y) in analyzer_scale_marks(plot) {
        // Keep the top mark clear of the Sketch/Grab pills and the bottom mark clear of the
        // frequency labels: the scale is a quiet reference, not a chrome element.
        let y = y.clamp(plot.top() + 10.0, plot.bottom() - 18.0);
        painter.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            format!("{db:.0}"),
            FontId::monospace(8.5),
            fx_look::tokens::faint(),
        );
    }
}

/// The maximum number of bands an EQ window draws. The engine's EQ layout is one 12-band
/// table for both Channel EQ and Multi-Band EQ, so the window is ready for all twelve.
const MAX_VIEW_BANDS: usize = 12;

/// What a knob table row means, for the band panel's value text.
fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

// ---------------------------------------------------------------------------------------------
// Sketch: draw the curve, fit the bands to it
// ---------------------------------------------------------------------------------------------

/// The unit shape of a bell band: 1 at the centre frequency and falling away from it, with a
/// width set by the engine's Q (a high Q is a narrow bell). This is the shape the fit weighs the
/// drawn curve against; the engine's own biquad is what finally draws and plays it.
fn bell_unit(hz: f32, f0: f32, q: f32) -> f32 {
    if !(hz > 0.0) || !(f0 > 0.0) {
        return 0.0;
    }
    let ratio = hz / f0;
    let d = (ratio - 1.0 / ratio) * q.max(0.05);
    1.0 / (1.0 + d * d)
}

/// The unit shape of a low shelf: 1 far below `f0`, 0 far above it, 0.5 at `f0`.
fn low_shelf_unit(hz: f32, f0: f32) -> f32 {
    let ratio = hz / f0.max(1.0);
    1.0 / (1.0 + ratio * ratio)
}

/// The unit shape of a high shelf: 0 far below `f0`, 1 far above it, 0.5 at `f0`.
fn high_shelf_unit(hz: f32, f0: f32) -> f32 {
    1.0 - low_shelf_unit(hz, f0)
}

/// The target curve at `hz`, interpolated in log frequency between the drawn points and held
/// flat outside them (a drag that does not reach an edge keeps the edge's height).
fn sketch_target_at(points: &[(f32, f32)], hz: f32) -> f32 {
    let first = points.first().copied().unwrap_or((20.0, 0.0));
    let last = points.last().copied().unwrap_or((20_000.0, 0.0));
    if hz <= first.0 {
        return first.1;
    }
    if hz >= last.0 {
        return last.1;
    }
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if hz >= a.0 && hz <= b.0 && b.0 > a.0 {
            let t = (hz / a.0).ln() / (b.0 / a.0).ln();
            return a.1 + (b.1 - a.1) * t;
        }
    }
    last.1
}

/// The drawn curve resampled onto `count` even log-frequency steps: a slow drag must not weigh
/// one octave more than another, so the least-squares is over the curve's shape, not over how
/// fast the pointer happened to move.
fn sketch_grid(points: &[(f32, f32)], count: usize) -> Vec<(f32, f32)> {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    (0..=count)
        .map(|i| {
            let hz = DISPLAY_LOW_HZ * 1000f32.powf(i as f32 / count as f32);
            (hz, sketch_target_at(&points, hz))
        })
        .collect()
}

/// The best engine shape for one band against a residual curve. Every candidate is evaluated
/// with the engine's own EQ response, so the shapes, slopes and Qs are exactly the ones the user
/// will hear, not an approximation: a band's frequency and Q are searched, the gain is solved in
/// closed form (the response is nearly linear in gain) and then corrected against the engine
/// response itself. All candidates stay inside the engine's [`ParamInfo`] ranges.
fn fit_one_band(
    spec: &BandSpec,
    infos: &[ParamInfo],
    freqs: &[f32],
    residual: &[f32],
    rate: f32,
) -> BandFit {
    use prowave_engine::eq::{self, field, BandKind};

    /// Writes one candidate into the single-band parameter list and returns its solved gain and
    /// the error of the engine's real response.
    fn candidate(
        one: &mut [f32; prowave_engine::MAX_FX_PARAMS],
        spec: &BandSpec,
        kind: BandKind,
        f0: f32,
        q: f32,
        residual: &[f32],
        freqs: &[f32],
        rate: f32,
        gain_min: f32,
        gain_max: f32,
    ) -> Option<(f32, f32)> {
        let put = |one: &mut [f32; prowave_engine::MAX_FX_PARAMS], field: usize, value: f32| {
            one[spec.idx(field)] = value;
        };
        put(one, field::ON, 1.0);
        put(one, field::TYPE, shape_value(kind));
        put(one, field::FREQ, f0);
        put(one, field::Q, q);
        put(one, field::SLOPE, 12.0);
        // The unit response at a reference gain gives the engine's shape, solved for gain.
        put(one, field::GAIN, 6.0);
        let unit = eq::response_db(one, freqs, rate);
        let mut numerator = 0.0f32;
        let mut denominator = 0.0f32;
        for (r, s) in residual.iter().zip(&unit) {
            numerator += r * s;
            denominator += s * s;
        }
        if denominator <= 1e-9 {
            return None;
        }
        let mut gain = (numerator / denominator).clamp(gain_min, gain_max);
        // Two corrections against the engine's real response at that gain, since a biquad is
        // not exactly linear in dB gain.
        let mut error = 0.0f32;
        for _ in 0..2 {
            put(one, field::GAIN, gain);
            let response = eq::response_db(one, freqs, rate);
            error = residual
                .iter()
                .zip(&response)
                .map(|(r, s)| (r - s) * (r - s))
                .sum();
            let mut num = 0.0f32;
            let mut den = 0.0f32;
            for (r, s) in residual.iter().zip(&response) {
                let unit = if gain.abs() > 1e-3 { s / gain } else { *s };
                num += r * unit;
                den += unit * unit;
            }
            if den <= 1e-9 {
                break;
            }
            let next = (num / den).clamp(gain_min, gain_max);
            if (next - gain).abs() < 0.01 {
                break;
            }
            gain = next;
        }
        Some((gain, error))
    }

    let freq_info = &infos[spec.idx(field::FREQ)];
    let q_info = &infos[spec.idx(field::Q)];
    let gain_info = &infos[spec.idx(field::GAIN)];
    let freq_span: Vec<f32> = (0..=20)
        .map(|i| fx_look::from_norm(i as f32 / 20.0, freq_info.min, freq_info.max, true))
        .collect();
    let q_span: Vec<f32> = (0..=6)
        .map(|i| fx_look::from_norm(i as f32 / 6.0, q_info.min, q_info.max.max(1.0), true))
        .collect();
    let mut one = [0.0f32; prowave_engine::MAX_FX_PARAMS];
    let mut best = BandFit {
        kind: default_shape(spec.number),
        gain: 0.0,
        freq: value_in_range(infos, spec, field::FREQ),
        q: value_in_range(infos, spec, field::Q),
    };
    let mut best_error = f32::INFINITY;
    for kind in [BandKind::Bell, BandKind::LowShelf, BandKind::HighShelf] {
        let qs: &[f32] = if kind == BandKind::Bell {
            &q_span
        } else {
            &[0.7f32]
        };
        for &f0 in &freq_span {
            for &q in qs {
                let Some((gain, error)) = candidate(
                    &mut one,
                    spec,
                    kind,
                    f0,
                    q,
                    residual,
                    freqs,
                    rate,
                    gain_info.min,
                    gain_info.max,
                ) else {
                    continue;
                };
                if error < best_error {
                    best_error = error;
                    best = BandFit {
                        kind,
                        gain,
                        freq: f0,
                        q,
                    };
                }
            }
        }
    }
    best
}

/// The engine's default of one of a band's fields, put inside its own range.
fn value_in_range(infos: &[ParamInfo], spec: &BandSpec, field: usize) -> f32 {
    let info = &infos[spec.idx(field)];
    info.default.clamp(info.min, info.max)
}

/// The parameters [`sketch_fit_bands`] found for one band.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BandFit {
    kind: prowave_engine::eq::BandKind,
    gain: f32,
    freq: f32,
    q: f32,
}

/// Fits the engine's twelve bands to a drawn curve: a Gauss-Seidel least-squares over the band
/// shapes, three passes, each band fitted to what the bands so far leave over. Returns the fitted
/// bands in band order and the RMS error over the resampled curve (dB). Pure, so the fit can be
/// tested without a widget.
fn sketch_fit_bands(
    kind: FxKind,
    specs: &[BandSpec],
    infos: &[ParamInfo],
    points: &[(f32, f32)],
) -> (Vec<BandFit>, f32) {
    use prowave_engine::eq::{self, field};
    let grid = sketch_grid(points, 96);
    let freqs: Vec<f32> = grid.iter().map(|(hz, _)| *hz).collect();
    let targets: Vec<f32> = grid.iter().map(|(_, db)| *db).collect();
    // The fit starts from a flat EQ with every band on the curve's own shapes: the drawn curve
    // is what the user wants to hear, not a change to the current settings.
    let mut params = kind.defaults();
    for band in 0..prowave_engine::eq::BANDS {
        let base = prowave_engine::eq::index(band, field::ON);
        params[base] = 1.0;
        params[base + field::TYPE] = shape_value(default_shape(band));
        params[base + field::GAIN] = 0.0;
        params[base + field::Q] = 1.0;
        params[base + field::SLOPE] = 12.0;
        params[base + field::DYN_RANGE] = 0.0;
    }
    let mut fits: Vec<BandFit> = specs
        .iter()
        .map(|spec| BandFit {
            kind: spec.kind(&params),
            gain: 0.0,
            freq: spec.hz(&params),
            q: spec.q(&params),
        })
        .collect();
    for _ in 0..3 {
        for (index, spec) in specs.iter().enumerate() {
            // The residual is measured against the bands as they are now, including the ones
            // this pass has already fitted: a Gauss-Seidel sweep has to see its own updates.
            let total = eq::response_db(&params, &freqs, CURVE_RATE);
            let residual: Vec<f32> = targets
                .iter()
                .zip(&total)
                .map(|(target, got)| target - got)
                .collect();
            let fit = fit_one_band(spec, infos, &freqs, &residual, CURVE_RATE);
            let base = spec.idx(field::ON);
            params[base] = 1.0;
            params[base + field::TYPE] = shape_value(fit.kind);
            params[base + field::FREQ] = fit.freq;
            params[base + field::GAIN] = fit.gain;
            params[base + field::Q] = fit.q;
            fits[index] = fit;
        }
    }
    let fitted = eq::response_db(&params, &freqs, CURVE_RATE);
    let rms = (targets
        .iter()
        .zip(&fitted)
        .map(|(target, got)| (target - got).powi(2))
        .sum::<f32>()
        / targets.len().max(1) as f32)
        .sqrt();
    (fits, rms)
}

/// The curve the sketch tool draws in the layout pictures (`PROWAVE_FX_SHOT_SKETCH=fitted`): a
/// musical curve the Channel EQ's three shapes can match closely, so the confirmation is real.
fn sketch_demo_curve() -> Vec<(f32, f32)> {
    (0..=64)
        .map(|i| {
            let hz = DISPLAY_LOW_HZ * 1000f32.powf(i as f32 / 64.0);
            let low = 5.0 * low_shelf_unit(hz, 120.0);
            let dip = -4.0 * bell_unit(hz, 900.0, 1.2);
            let high = 4.0 * high_shelf_unit(hz, 8_000.0);
            (hz, low + dip + high)
        })
        .collect()
}

/// Fits the bands to the curve in `view.sketch` and turns the result into parameter writes. The
/// fit is measured with the engine's own response, so the report on screen is the error the user
/// will actually hear. Locked (automated) bands are left alone and the report says how many
/// bands were fitted.
#[allow(clippy::too_many_arguments)]
fn sketch_apply(
    view: &mut FxView,
    kind: FxKind,
    track: &Track,
    slot: usize,
    insert: &Insert,
    infos: &[ParamInfo],
    edits: &mut Vec<Edit>,
    now: f64,
) -> SketchFit {
    use prowave_engine::eq::field;
    let specs = band_specs(kind);
    let (fits, _) = sketch_fit_bands(kind, specs, infos, &view.sketch);
    let mut applied = kind.clamp_params(insert.params);
    let editable = |param: usize| {
        automation::editable(
            track,
            AutoTarget::Fx {
                slot: slot as u8,
                param: param as u8,
            },
        )
    };
    let mut fitted = 0usize;
    for (index, spec) in specs.iter().enumerate() {
        let fit = fits[index];
        // A band that fits a real gain is on; a band that only shaves off a fraction of a dB
        // is left off, so the draw makes as many bands as the curve needs instead of twelve
        // nodes crowding the display. (The report's RMS is measured after this pruning, so it
        // says what the fitted EQ really does.)
        let on = fit.gain.abs() >= 0.5;
        let fields = [
            field::ON,
            field::TYPE,
            field::FREQ,
            field::GAIN,
            field::Q,
            field::SLOPE,
        ];
        let values = [
            if on { 1.0 } else { 0.0 },
            shape_value(fit.kind),
            fit.freq,
            fit.gain,
            fit.q,
            12.0,
        ];
        let mut band_editable = true;
        for f in fields {
            if !editable(spec.idx(f)) {
                band_editable = false;
            }
        }
        if !band_editable {
            continue;
        }
        if on {
            fitted += 1;
            view.used_band(spec.number);
        }
        for (f, value) in fields.into_iter().zip(values) {
            applied[spec.idx(f)] = value;
            edits.push(Edit {
                param: spec.idx(f),
                value,
                ended: true,
            });
        }
    }
    // The honest error: what the engine will draw from the parameters that were actually
    // written (a band automation holds stays where it was).
    let grid = sketch_grid(&view.sketch, 96);
    let freqs: Vec<f32> = grid.iter().map(|(hz, _)| *hz).collect();
    let targets: Vec<f32> = grid.iter().map(|(_, db)| *db).collect();
    let response = prowave_engine::response_db(kind, applied, &freqs, CURVE_RATE);
    let rms_db = (targets
        .iter()
        .zip(&response)
        .map(|(target, got)| (target - got).powi(2))
        .sum::<f32>()
        / targets.len().max(1) as f32)
        .sqrt();
    view.sketch_fit = Some(SketchFit {
        fitted,
        bands: specs.len(),
        rms_db,
        when: now,
    });
    SketchFit {
        fitted,
        bands: specs.len(),
        rms_db,
        when: now,
    }
}

/// Opens the band panel's dynamics for the layout pictures (`PROWAVE_FX_SHOT_DYN=1`) and puts
/// a non-zero range and threshold on the selected band, so the picture shows a live control.
#[cfg(not(test))]
fn shot_panel_seed(
    view: &mut FxView,
    insert: &Insert,
    track: &Track,
    slot: usize,
    infos: &[ParamInfo],
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::field;
    if std::env::var("PROWAVE_FX_SHOT_DYN").ok().as_deref() != Some("1") {
        return;
    }
    view.band_dyn_open = true;
    let specs = band_specs(insert.kind);
    if specs.is_empty() {
        return;
    }
    let band = view
        .selected_band
        .unwrap_or(0)
        .min(specs.len().saturating_sub(1));
    let spec = specs[band];
    let range = spec.idx(field::DYN_RANGE);
    if insert.params[range].abs() >= 0.01 {
        return;
    }
    for (param, value) in [(range, 6.0), (spec.idx(field::DYN_THRESHOLD), -30.0)] {
        if infos.get(param).is_some()
            && automation::editable(
                track,
                AutoTarget::Fx {
                    slot: slot as u8,
                    param: param as u8,
                },
            )
        {
            edits.push(Edit {
                param,
                value,
                ended: true,
            });
        }
    }
}

/// Seeds the Sketch tool's state for the layout pictures (`PROWAVE_FX_SHOT_SKETCH=drawing` or
/// `=fitted`), so both the drawing and the fitted state can be photographed. A normal run never
/// sets the variable and this does nothing.
#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
fn sketch_shot_seed(
    view: &mut FxView,
    kind: FxKind,
    track: &Track,
    slot: usize,
    insert: &Insert,
    infos: &[ParamInfo],
    edits: &mut Vec<Edit>,
    now: f64,
) {
    let Ok(mode) = std::env::var("PROWAVE_FX_SHOT_SKETCH") else {
        return;
    };
    if mode != "drawing" && mode != "fitted" {
        return;
    }
    view.eq_tool = EqTool::Sketch;
    if view.sketch.is_empty() {
        view.sketch = sketch_demo_curve();
    }
    if mode == "fitted" && view.sketch_fit.is_none() {
        sketch_apply(view, kind, track, slot, insert, infos, edits, now);
    }
}

/// The EQ display: the mockup's full-bleed curve over a 20 Hz–20 kHz grid, with the analyzer
/// behind it, draggable band nodes, and the glass band panel for the selected band.
#[allow(clippy::too_many_arguments)]
fn eq_display(
    ui: &mut Ui,
    win: Rect,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let kind = insert.kind;
    let params = kind.clamp_params(insert.params);
    let specs = band_specs(kind);
    let infos = kind.params();
    let painter = &ui.painter_at(win);
    let plot = display_rect(win);
    let range = view.eq_range;
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let zero_y = plot.center().y;

    // Frequency grid and labels, as in the mockup.
    const FREQS: [(f32, &str, bool); 10] = [
        (20.0, "20", false),
        (50.0, "50", false),
        (100.0, "100", true),
        (200.0, "200", false),
        (500.0, "500", false),
        (1_000.0, "1k", true),
        (2_000.0, "2k", false),
        (5_000.0, "5k", false),
        (10_000.0, "10k", true),
        (20_000.0, "20k", false),
    ];
    for (hz, label, strong) in FREQS {
        let x = x_of_hz(hz, plot);
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(
                1.0,
                if strong {
                    fx_look::tokens::grid_strong()
                } else {
                    fx_look::tokens::grid()
                },
            ),
        );
        if hz > 20.0 && hz < 20_000.0 {
            painter.text(
                pos2(x + 4.0, plot.bottom() - 6.0),
                Align2::LEFT_BOTTOM,
                label,
                FontId::monospace(9.5),
                faint(),
            );
        }
    }
    let db_step = if range > 24.0 { 12.0 } else { 3.0 };
    let mut db = -range;
    while db <= range + 0.001 {
        let y = y_of_db(db, plot, range);
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(
                1.0,
                if db == 0.0 {
                    fx_look::tokens::grid_strong()
                } else {
                    fx_look::tokens::grid()
                },
            ),
        );
        if db != 0.0 {
            painter.text(
                pos2(win.right() - 8.0, y),
                Align2::RIGHT_CENTER,
                format!("{db:+.0}"),
                FontId::monospace(9.0),
                faint(),
            );
        }
        db += db_step;
    }
    painter.line_segment(
        [pos2(plot.left(), zero_y), pos2(plot.right(), zero_y)],
        Stroke::new(1.0, fx_look::tokens::grid_strong()),
    );
    // The analyzer's own vertical scale (0 to -range dBFS at 1 kHz, with the tilt), drawn quiet
    // at the left edge: the EQ's gain axis on the right is a different scale.
    analyzer_scale(painter, plot);

    // -------------------------------------------------------------------------------------
    // Analyzer: the tap's input spectrum as a filled level shape, the output as a 2 px line.
    // -------------------------------------------------------------------------------------
    if view.analyzer_pre {
        if let Some(pre) = live.pre.as_ref() {
            spectrum_fill_mapped(
                painter,
                plot,
                pre,
                fx_look::tokens::level().gamma_multiply(0.22),
                &|db, hz| analyzer_y(db, hz, plot),
            );
        }
    }
    if view.analyzer_post {
        if let Some(post) = live.post.as_ref() {
            spectrum_line_mapped(
                painter,
                plot,
                post,
                2.0,
                fx_look::tokens::curve(),
                &|db, hz| analyzer_y(db, hz, plot),
            );
        } else if let Some(pre) = live.pre.as_ref() {
            // Only the input was published: draw it as the brighter trace.
            spectrum_line_mapped(
                painter,
                plot,
                pre,
                1.5,
                fx_look::tokens::curve(),
                &|db, hz| analyzer_y(db, hz, plot),
            );
        }
    }

    // -------------------------------------------------------------------------------------
    // The summed curve, with a soft bloom and a fill that fades to the 0 dB line.
    // -------------------------------------------------------------------------------------
    let n = 240;
    let freqs: Vec<f32> = (0..=n)
        .map(|i| DISPLAY_LOW_HZ * 1000f32.powf(i as f32 / n as f32))
        .collect();
    let curve = prowave_engine::response_db(kind, params, &freqs, CURVE_RATE);
    let points: Vec<Pos2> = freqs
        .iter()
        .zip(&curve)
        .map(|(hz, db)| {
            pos2(
                x_of_hz(*hz, plot),
                y_of_db(db.clamp(-range, range), plot, range),
            )
        })
        .collect();
    let spectral_bands_on = specs
        .iter()
        .any(|spec| spec.on(&params) && band_spectral(spec, &params));
    fill_to(painter, &points, zero_y, accent.gamma_multiply(0.12));
    if spectral_bands_on {
        // The static setting stays on screen as a dashed guide; the solid curve is the per-bin
        // one the engine is applying (drawn in the spectral block below).
        painter.add(Shape::dashed_line(
            &points,
            Stroke::new(1.4, fx_look::tokens::faint()),
            6.0,
            5.0,
        ));
    } else {
        for (width, alpha) in [(10.0f32, 0.10f32), (5.0, 0.18)] {
            painter.add(Shape::line(
                points.clone(),
                Stroke::new(width, accent.gamma_multiply(alpha)),
            ));
        }
        painter.add(Shape::line(
            points.clone(),
            Stroke::new(2.4, fx_look::tokens::curve()),
        ));
    }

    // -------------------------------------------------------------------------------------
    // Dynamic bands: the range each one can move through, shaded in its colour between the
    // curve at rest and the curve with the whole range applied, and the curve the audio is
    // moving it to now (the engine's per-band move, published by the analyzer tap).
    // -------------------------------------------------------------------------------------
    let to_points = |values: &[f32]| -> Vec<Pos2> {
        freqs
            .iter()
            .zip(values)
            .map(|(hz, db)| {
                pos2(
                    x_of_hz(*hz, plot),
                    y_of_db(db.clamp(-range, range), plot, range),
                )
            })
            .collect()
    };
    let moved_now = live
        .history
        .as_ref()
        .map(|h| *h.band_dynamics())
        .unwrap_or([0.0; prowave_engine::eq::BANDS]);
    let mut live_deltas = [0.0; prowave_engine::eq::BANDS];
    let mut any_dynamic = false;
    for spec in specs {
        if !band_dynamic(spec, &params) {
            continue;
        }
        any_dynamic = true;
        let dyn_range = params[spec.idx(prowave_engine::eq::field::DYN_RANGE)];
        live_deltas[spec.number] = live_dyn(dyn_range, moved_now[spec.number]);
        let mut deltas = [0.0; prowave_engine::eq::BANDS];
        deltas[spec.number] = dyn_range;
        let edge = to_points(&curve_moved(kind, &params, &deltas, &freqs));
        // The shaded range is drawn as thin quads between the two curves (a single concave
        // polygon would not fill reliably).
        let fill = spec.colour().gamma_multiply(0.22);
        for i in 0..points.len().saturating_sub(1) {
            let quad = vec![points[i], points[i + 1], edge[i + 1], edge[i]];
            if (points[i].y - edge[i].y).abs() + (points[i + 1].y - edge[i + 1].y).abs() > 0.3 {
                painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
            }
        }
        painter.add(Shape::dashed_line(
            &edge,
            Stroke::new(1.2, spec.colour().gamma_multiply(0.75)),
            5.0,
            3.0,
        ));
    }
    if any_dynamic {
        if live_deltas.iter().any(|d| d.abs() > 0.05) {
            let now_curve = to_points(&curve_moved(kind, &params, &live_deltas, &freqs));
            painter.add(Shape::line(
                now_curve,
                Stroke::new(2.0, fx_look::tokens::warn()),
            ));
        }
        // The move follows the audio: keep drawing while a dynamic band is on screen.
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    // -------------------------------------------------------------------------------------
    // Spectral bands: the per-bin dynamic gain the engine publishes, shaded between the static
    // curve and the curve the sound is being moved to. The moving curve is jagged on purpose —
    // one value per display bin, so a resonance is ducked individually, as the design's
    // spectral mode reads.
    // -------------------------------------------------------------------------------------
    if spectral_bands_on {
        if let Some(curve_live) = live.spectral.as_ref().filter(|curve| curve.active()) {
            let moved: Vec<f32> = curve
                .iter()
                .zip(&freqs)
                .map(|(db, hz)| db + curve_live.at_hz(*hz))
                .collect();
            let moved_points = to_points(&moved);
            // The area the per-bin dynamics are taking away (or adding) against the static
            // setting, in the dynamic-move colour; then the per-bin curve as the solid one.
            let fill = fx_look::tokens::warn().gamma_multiply(0.20);
            for i in 0..points.len().saturating_sub(1) {
                let quad = vec![
                    points[i],
                    points[i + 1],
                    moved_points[i + 1],
                    moved_points[i],
                ];
                if (points[i].y - moved_points[i].y).abs()
                    + (points[i + 1].y - moved_points[i + 1].y).abs()
                    > 0.3
                {
                    painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
                }
            }
            for (width, alpha) in [(9.0f32, 0.12f32), (4.5, 0.22)] {
                painter.add(Shape::line(
                    moved_points.clone(),
                    Stroke::new(width, accent.gamma_multiply(alpha)),
                ));
            }
            painter.add(Shape::line(
                moved_points,
                Stroke::new(2.4, fx_look::tokens::curve()),
            ));
        } else {
            // No live curve yet: the static setting is the best the display has.
            painter.add(Shape::line(
                points.clone(),
                Stroke::new(2.4, fx_look::tokens::curve()),
            ));
        }
        // Keep the shaded curve live while a spectral band is on screen.
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    // -------------------------------------------------------------------------------------
    // Nodes. Each one is a real drag target: frequency + gain by dragging, Q on the wheel (or
    // a Cmd-drag), double-click to reset, right-click for the band menu.
    // -------------------------------------------------------------------------------------
    // The display's background is interacted *before* the nodes, so a click on a node reaches
    // the node (egui gives the topmost, i.e. most recently added, widget the pointer).
    let background = ui.interact(
        plot,
        egui::Id::unique(("fx_eq_plot", slot, kind.name())),
        Sense::click_and_drag(),
    );
    // The pointer in the window's own (mockup) coordinates: the whole window is scaled by
    // S/M/L/XL, and egui reports the pointer in screen coordinates.
    let to_local = ctx
        .layer_transform_from_global(ui.layer_id())
        .unwrap_or_default();
    let pointer = ctx.pointer_latest_pos().map(|p| to_local * p);

    // -------------------------------------------------------------------------------------
    // Sketch: with the tool on, a drag across the display draws the target curve, and letting go
    // fits the bands to it as one undoable edit. The nodes keep their hover read-out but do not
    // take the drag while the pencil is out.
    // -------------------------------------------------------------------------------------
    #[cfg(not(test))]
    sketch_shot_seed(view, kind, track, slot, insert, infos, edits, now);
    #[cfg(not(test))]
    shot_panel_seed(view, insert, track, slot, infos, edits);
    if view.eq_tool == EqTool::Sketch && ctx.memory(|m| m.focused().is_none()) {
        if background.drag_started() {
            view.sketch.clear();
            view.sketch_fit = None;
            if let Some(at) = background.interact_pointer_pos() {
                view.sketch
                    .push((hz_of_x(at.x, plot), db_of_y(at.y, plot, range)));
            }
        }
        if background.dragged() {
            if let Some(at) = background.interact_pointer_pos() {
                let hz = hz_of_x(at.x, plot);
                let db = db_of_y(at.y, plot, range).clamp(-range, range);
                let far_enough = view.sketch.last().is_none_or(|(last_hz, last_db)| {
                    (hz / last_hz.max(1.0)).log10().abs() > 0.002 || (db - last_db).abs() > 0.05
                });
                if far_enough {
                    view.sketch.push((hz, db));
                }
            }
        }
        if background.drag_stopped() && view.sketch.len() >= 2 {
            sketch_apply(view, kind, track, slot, insert, infos, edits, now);
        }
    }
    // The drawn target: bright accent so it reads against the fitted white curve, which is what
    // the engine will actually play.
    if !view.sketch.is_empty() {
        let mut drawn = view.sketch.clone();
        drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
        let points: Vec<Pos2> = drawn
            .iter()
            .map(|(hz, db)| {
                pos2(
                    x_of_hz(*hz, plot),
                    y_of_db(db.clamp(-range, range), plot, range),
                )
            })
            .collect();
        painter.add(Shape::line(
            points.clone(),
            Stroke::new(2.0, fx_look::tokens::accent().gamma_multiply(0.9)),
        ));
        for point in points.iter().step_by(8) {
            painter.circle_filled(*point, 1.8, fx_look::tokens::accent());
        }
    }
    let mut hovered = None;
    // The values the strip is playing now: the set parameters, with any automation lanes over
    // them, so the nodes follow the song during playback.
    let mut display = params;
    for spec in specs {
        for f in [
            prowave_engine::eq::field::ON,
            prowave_engine::eq::field::FREQ,
            prowave_engine::eq::field::GAIN,
            prowave_engine::eq::field::Q,
        ] {
            let p = spec.idx(f);
            display[p] = shown(insert, track, slot, p, beat);
        }
    }
    for (index, spec) in specs.iter().enumerate() {
        use prowave_engine::eq::field;
        let selected = view.selected_band == Some(index);
        let on = display[spec.idx(field::ON)] >= 0.5;
        let shape = spec.kind(&display);
        let touched = view.used.get(index).copied().unwrap_or(false)
            || display[spec.idx(field::GAIN)].abs() > 0.01
            || shape != default_shape(spec.number)
            || params[spec.idx(field::DYN_RANGE)].abs() > 0.01;
        if !selected && !(on && touched) {
            continue;
        }
        let c = band_point(spec, &display, plot, range);
        let colour = spec.colour();
        let hover = pointer.is_some_and(|p| p.distance(c) <= 13.0);
        if hover {
            hovered = Some(index);
        }
        let radius = if selected { 11.0 } else { 9.0 };
        // The dynamic ring around the node (bells, shelves and tilt): drag it up or down for
        // the band's dynamic range. A dynamic band also shows its range as a bar from the node
        // to where the range takes the gain, with a handle at its end, and the move the audio
        // makes now in the meter colour.
        let can_dyn = on && shape_uses_gain(shape) && view.eq_tool == EqTool::Grab;
        let dyn_range = params[spec.idx(field::DYN_RANGE)];
        let dynamic = can_dyn && dyn_range.abs() >= 0.01;
        let gain_now = if shape_uses_gain(shape) {
            spec.gain(&display)
        } else {
            0.0
        };
        let ring_r = radius + 6.0;
        let ring_hover = pointer.is_some_and(|p| {
            let d = p.distance(c);
            d > 13.0 && d <= ring_r + 6.0
        });
        let range_end = pos2(
            c.x,
            y_of_db((gain_now + dyn_range).clamp(-range, range), plot, range),
        );
        if dynamic {
            // FabFilter-style: the ring around the node is the handle (hover shows the up/down
            // cursor, drag sets the range); the stem to the range's end only shows while the ring
            // is hovered or dragged, so a dynamic band is not a node with a stick through it.
            let dragging_ring = ui.ctx().is_being_dragged(egui::Id::unique(("fx_band_ring", slot, kind.name(), index)));
            if ring_hover || dragging_ring {
                painter.line_segment([c, range_end], Stroke::new(1.5, colour.gamma_multiply(0.55)));
            }
            let moved = live_dyn(dyn_range, moved_now[spec.number]);
            if moved.abs() > 0.05 {
                let now_at = pos2(
                    c.x,
                    y_of_db((gain_now + moved).clamp(-range, range), plot, range),
                );
                painter.line_segment([c, now_at], Stroke::new(3.5, fx_look::tokens::warn()));
            }
            painter.circle_filled(range_end, 3.0, colour.gamma_multiply(0.85));
            painter.circle_stroke(range_end, 3.0, Stroke::new(1.0, win_bg()));
        }
        if can_dyn && (dynamic || selected || ring_hover) {
            let (width, alpha) = if ring_hover {
                (2.0, 0.9)
            } else if dynamic {
                (1.6, 0.75)
            } else {
                (1.0, 0.35)
            };
            painter.circle_stroke(c, ring_r, Stroke::new(width, colour.gamma_multiply(alpha)));
        }
        painter.circle_filled(
            c,
            radius + 5.0,
            colour.gamma_multiply(if selected { 0.30 } else { 0.16 }),
        );
        painter.circle_filled(c, radius, win_bg());
        painter.circle_stroke(
            c,
            radius,
            Stroke::new(
                if selected { 2.5 } else { 2.0 },
                if on {
                    colour
                } else {
                    colour.gamma_multiply(0.4)
                },
            ),
        );
        if selected {
            painter.circle_stroke(
                c,
                radius + 3.5,
                Stroke::new(1.0, colour.gamma_multiply(0.5)),
            );
        }
        painter.text(
            c,
            Align2::CENTER_CENTER,
            (spec.number + 1).to_string(),
            FontId::monospace(9.0),
            if on {
                colour
            } else {
                colour.gamma_multiply(0.5)
            },
        );
        if can_dyn {
            let ring_resp = ui.interact(
                Rect::from_center_size(c, egui::vec2(2.0 * ring_r + 12.0, 2.0 * ring_r + 12.0)),
                egui::Id::unique(("fx_band_ring", slot, kind.name(), index)),
                Sense::click_and_drag(),
            );
            let handle_resp = dynamic.then(|| {
                ui.interact(
                    Rect::from_center_size(range_end, egui::vec2(14.0, 14.0)),
                    egui::Id::unique(("fx_band_range_end", slot, kind.name(), index)),
                    Sense::drag(),
                )
            });
            let db_per_px = range / (plot.height() * 0.42).max(1.0);
            if ring_resp.double_clicked() && dynamic {
                // Double-clicking the ring clears the dynamics, as Pro-Q's clear button does.
                edits.push(Edit {
                    param: spec.idx(field::DYN_RANGE),
                    value: 0.0,
                    ended: true,
                });
                record_change(view, insert.params, now);
            }
            for resp in std::iter::once(ring_resp).chain(handle_resp) {
                if resp.hovered() || resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if resp.clicked() || resp.drag_started() {
                    view.selected_band = Some(index);
                    view.band_panel_hidden = None;
                }
                if resp.dragged() {
                    let dy = resp.drag_delta().y;
                    if dy != 0.0 {
                        let fine = ctx.input(|i| i.modifiers.shift);
                        for (p, value) in drag_dyn_range(spec, &params, infos, dy, db_per_px, fine)
                        {
                            if automation::editable(
                                track,
                                AutoTarget::Fx {
                                    slot: slot as u8,
                                    param: p as u8,
                                },
                            ) {
                                edits.push(Edit {
                                    param: p,
                                    value,
                                    ended: false,
                                });
                            }
                        }
                        view.used_band(index);
                    }
                }
                if resp.drag_stopped() {
                    record_change(view, insert.params, now);
                }
                if resp.hovered() && !resp.dragged() {
                    resp.on_hover_text(if dynamic {
                        trf(
                            "Dynamic range {} dB: drag up or down to change it, double-click the ring to make the band static.",
                            &[&format!("{dyn_range:+.1}")],
                        )
                    } else {
                        tr("Drag the ring up or down to make the band dynamic: down compresses it when it is loud, up expands it.").to_string()
                    });
                }
            }
        }
        // The node's own interact area on top of the display's. With the Sketch pencil out the
        // node only answers the pointer with its read-out, so the drag reaches the drawing.
        let node_sense = if view.eq_tool == EqTool::Grab {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(
            Rect::from_center_size(c, egui::vec2(26.0, 26.0)),
            egui::Id::unique(("fx_band", slot, kind.name(), index)),
            node_sense,
        );
        if view.eq_tool == EqTool::Grab {
            if resp.clicked() || resp.drag_started() {
                view.selected_band = Some(index);
                    view.band_panel_hidden = None;
            }
            if resp.double_clicked() {
                band_reset(view, spec, infos, edits);
            }
        }
        if view.eq_tool == EqTool::Grab && resp.dragged() {
            let mods = ctx.input(|i| i.modifiers);
            let d = resp.drag_delta();
            if d != egui::Vec2::ZERO {
                let writes = drag_band(
                    spec,
                    &display,
                    infos,
                    d.x,
                    d.y,
                    plot,
                    range,
                    mods.shift,
                    mods.command || mods.alt,
                );
                for (p, value) in writes {
                    if automation::editable(
                        track,
                        AutoTarget::Fx {
                            slot: slot as u8,
                            param: p as u8,
                        },
                    ) {
                        edits.push(Edit {
                            param: p,
                            value,
                            ended: false,
                        });
                    }
                }
                view.used_band(index);
            }
        }
        if resp.drag_stopped() {
            // One undo step per gesture: mark it now that the value has settled.
            record_change(view, insert.params, now);
        }
        if hover || resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            let mut parts = vec![
                trf("Band {}", &[&(spec.number + 1)]),
                shape_name(shape).to_string(),
                hz_text(spec.hz(&display)),
            ];
            if shape_uses_gain(shape) {
                parts.push(format!("{:+.1} dB", spec.gain(&display)));
            }
            if shape_uses_slope(shape) {
                parts.push(format!("{:.0} dB/oct", spec.slope(&display)));
            }
            if shape_uses_q(shape) {
                parts.push(format!("Q {:.2}", spec.q(&display)));
            }
            let pad = params[spec.idx(field::DYN_RANGE)];
            if pad.abs() > 0.01 {
                parts.push(format!("DYN {pad:+.1} dB"));
            }
            resp.clone().on_hover_text(parts.join(" · "));
        }
        // The wheel: Q for bells and cuts, gain for shelves; Shift for finer steps.
        if (resp.hovered() || selected) && ctx.memory(|m| m.focused().is_none()) {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            let alt = ctx.input(|i| i.modifiers.alt);
            if scroll != 0.0 && alt && can_dyn {
                // Alt+wheel is the dynamic range, as in Pro-Q.
                let fine = ctx.input(|i| i.modifiers.shift);
                let step = if fine { 0.1 } else { 0.5 };
                for (p, value) in
                    drag_dyn_range(spec, &params, infos, -scroll.signum(), step, false)
                {
                    if automation::editable(
                        track,
                        AutoTarget::Fx {
                            slot: slot as u8,
                            param: p as u8,
                        },
                    ) {
                        edits.push(Edit {
                            param: p,
                            value,
                            ended: false,
                        });
                    }
                }
                record_change(view, insert.params, now);
                view.used_band(index);
            } else if scroll != 0.0 {
                let fine = ctx.input(|i| i.modifiers.shift);
                let (p, value) = if shape_uses_q(shape) {
                    let p = spec.idx(field::Q);
                    let info = &infos[p];
                    let step = (info.max - info.min) * if fine { 0.004 } else { 0.02 };
                    let v = (display[p] + scroll.signum() * step).clamp(info.min, info.max);
                    (p, v)
                } else {
                    let p = spec.idx(field::GAIN);
                    let info = &infos[p];
                    let step = if fine { 0.05 } else { 0.25 };
                    let v = (display[p] + scroll.signum() * step).clamp(info.min, info.max);
                    (p, v)
                };
                if automation::editable(
                    track,
                    AutoTarget::Fx {
                        slot: slot as u8,
                        param: p as u8,
                    },
                ) {
                    edits.push(Edit {
                        param: p,
                        value,
                        ended: false,
                    });
                    record_change(view, insert.params, now);
                    view.used_band(index);
                }
            }
        }
        band_menu(ui, &resp, view, spec, &params, infos, kind, edits);
    }

    if view.eq_tool == EqTool::Grab && background.clicked() && hovered.is_none() {
        if let Some(at) = background.interact_pointer_pos() {
            let hz = hz_of_x(at.x, plot);
            let target = db_of_y(at.y, plot, range).clamp(-range, range);
            if let Some(index) = free_band(specs, &params, &view.used, hz, plot) {
                let spec = specs[index];
                place_band(
                    view,
                    &spec,
                    &params,
                    infos,
                    hz,
                    target,
                    click_shape(hz, plot),
                    edits,
                );
            } else {
                // No free band left: a click deselects, as in the design's rule.
                view.selected_band = None;
            }
        }
    }
    if view.eq_tool == EqTool::Grab && background.double_clicked() {
        if let Some(at) = background.interact_pointer_pos() {
            let hz = hz_of_x(at.x, plot);
            let target = db_of_y(at.y, plot, range).clamp(-range, range);
            if let Some(index) = free_band(specs, &params, &view.used, hz, plot) {
                let spec = specs[index];
                place_band(
                    view,
                    &spec,
                    &params,
                    infos,
                    hz,
                    target,
                    click_shape(hz, plot),
                    edits,
                );
            }
        }
    }

    // Delete/Backspace removes the selected band (turns it off).
    if view.selected_band.is_some() && ctx.memory(|m| m.focused().is_none()) {
        let delete =
            ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
        if delete {
            if let Some(index) = view.selected_band {
                let spec = specs[index];
                band_off(view, &spec, &params, edits);
            }
        }
    }

    // -------------------------------------------------------------------------------------
    // The floating glass band panel, next to the display's foot as in the mockup.
    // -------------------------------------------------------------------------------------
    band_panel(
        ui, win, view, specs, &params, infos, insert, track, slot, beat, accent, edits,
    );

    // Sketch and Grab pills, top left. Grab places bands where the user clicks (the default);
    // Sketch turns the display into a drawing board. Clicking either one selects that tool, and
    // the tool the window is in is lit.
    let sketch_rect = Rect::from_min_size(
        pos2(win.left() + 14.0, win.top() + fx_look::TOP_BAR_H + 12.0),
        egui::vec2(92.0, 26.0),
    );
    let grab_rect = Rect::from_min_size(
        pos2(sketch_rect.right() + 8.0, sketch_rect.top()),
        egui::vec2(86.0, 26.0),
    );
    let tools = [
        (
            sketch_rect,
            EqTool::Sketch,
            "sketch",
            tr("Sketch"),
            tr("Sketch: drag across the display to draw the curve you want; let go to fit the bands to it."),
        ),
        (
            grab_rect,
            EqTool::Grab,
            "grab",
            tr("Grab"),
            tr("Grab: click a peak of the analyzer to place a band on it."),
        ),
    ];
    for (rect, tool, tool_id, label, why) in tools {
        let lit = view.eq_tool == tool;
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_eq_tool", tool_id)),
            Sense::click(),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            if lit {
                Color32::from_rgba_unmultiplied(91, 155, 255, 40)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 9)
            },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if lit {
                    fx_look::tokens::accent()
                } else {
                    fx_look::tokens::glass_edge()
                },
            ),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if lit { txt() } else { dim() },
        );
        if resp.clicked() {
            view.eq_tool = tool;
            if tool == EqTool::Grab {
                // The pencil's curve belongs to the Sketch tool; Grab starts from a clean
                // display so a click means "place a band here", not "read the last target".
                view.sketch.clear();
                view.sketch_fit = None;
            }
        }
        resp.on_hover_text(why);
    }
    // Escape puts the pencil away (Grab), as it does in the design tools this borrows from.
    if view.eq_tool == EqTool::Sketch && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        view.eq_tool = EqTool::Grab;
        view.sketch.clear();
        view.sketch_fit = None;
    }

    // The sketch caption: the live instruction while the pencil is out, then, after a fit, how
    // many bands took part and how far the result is from the drawn curve (the RMS error the
    // engine's own response really has).
    if let Some(fit) = view.sketch_fit {
        let (text, color) = if fit.fitted == 0 {
            (
                tr("Sketch: no band could be fitted — the bands are held by automation.")
                    .to_string(),
                fx_look::tokens::warn(),
            )
        } else if fit.rms_db <= 1.0 {
            (
                trf(
                    "Sketch: fitted {} of {} bands (RMS error {} dB).",
                    &[&fit.fitted, &fit.bands, &format!("{:.2}", fit.rms_db)],
                ),
                fx_look::tokens::ok(),
            )
        } else {
            (
                trf(
                    "Sketch: fitted as closely as possible with {} of {} bands (RMS error {} dB); this EQ's shapes cannot match every part of the curve.",
                    &[&fit.fitted, &fit.bands, &format!("{:.2}", fit.rms_db)],
                ),
                fx_look::tokens::warn(),
            )
        };
        let at = pos2(win.left() + 14.0, sketch_rect.bottom() + 8.0);
        let galley = painter.layout(
            text,
            FontId::proportional(10.5),
            color,
            (plot.width() - 28.0).max(120.0),
        );
        let bubble = Rect::from_min_size(at, galley.size() + egui::vec2(16.0, 8.0));
        painter.rect_filled(
            bubble,
            CornerRadius::same(fx_look::RADIUS_BUTTON),
            fx_look::tokens::bubble(),
        );
        painter.rect_stroke(
            bubble,
            CornerRadius::same(fx_look::RADIUS_BUTTON),
            Stroke::new(1.0, color.gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
        painter.galley(bubble.min + egui::vec2(8.0, 4.0), galley, color);
        // The confirmation is a moment, not a permanent label: it fades after six seconds.
        let age = ctx.input(|i| i.time) - fit.when;
        if age > 6.0 {
            view.sketch_fit = None;
        } else if age > 4.0 {
            ctx.request_repaint();
        }
    } else if view.eq_tool == EqTool::Sketch && !view.sketch.is_empty() {
        let text = tr("Sketch: let go to fit the bands to the drawn curve.");
        painter.text(
            pos2(win.left() + 18.0, sketch_rect.bottom() + 16.0),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(10.5),
            fx_look::tokens::label(),
        );
    } else if view.eq_tool == EqTool::Sketch {
        let text = tr("Sketch: drag across the display to draw the curve.");
        painter.text(
            pos2(win.left() + 18.0, sketch_rect.bottom() + 16.0),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(10.5),
            fx_look::tokens::label(),
        );
    }

    // The range pills, top right: 3 / 6 / 12 / 30 dB (the chosen one lit). They really change
    // the vertical scale.
    let range = Rect::from_min_size(
        pos2(
            win.right() - 14.0 - 232.0,
            win.top() + fx_look::TOP_BAR_H + 12.0,
        ),
        egui::vec2(232.0, 26.0),
    );
    let mut range_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(range)
            .layout(Layout::right_to_left(Align::Center))
            .id_salt(("fx_eq_range", slot)),
    );
    let lit = match view.eq_range as i32 {
        3 => 0,
        6 => 1,
        30 => 3,
        _ => 2,
    };
    if let Some(picked) = fx_look::segmented(
        &mut range_ui,
        egui::Id::unique(("fx_eq_range_seg", slot)),
        &["3", "6", "12", "30", "dB"],
        lit,
    ) {
        if picked < 4 {
            view.eq_range = [3.0, 6.0, 12.0, 30.0][picked];
        }
    }
}

/// Turns a band on or off. An off band keeps all of its settings, so the power button brings
/// the same shape back.
fn band_off(
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::field;
    let on = params[spec.idx(field::ON)] >= 0.5;
    edits.push(Edit {
        param: spec.idx(field::ON),
        value: if on { 0.0 } else { 1.0 },
        ended: true,
    });
    view.selected_band = Some(spec.number);
}

/// Resets a band to the engine's defaults for it.
fn band_reset(view: &mut FxView, spec: &BandSpec, infos: &[ParamInfo], edits: &mut Vec<Edit>) {
    use prowave_engine::eq::field;
    for f in [
        field::ON,
        field::TYPE,
        field::FREQ,
        field::GAIN,
        field::Q,
        field::SLOPE,
        field::DYN_RANGE,
        field::DYN_THRESHOLD,
        field::DYN_ATTACK,
        field::DYN_RELEASE,
    ] {
        let param = spec.idx(f);
        edits.push(Edit {
            param,
            value: infos[param].default,
            ended: true,
        });
    }
    view.used[spec.number] = false;
    view.selected_band = Some(spec.number);
}

/// Places a band at a click: the shape the gesture wants (a shelf near an edge, a bell in the
/// middle), its frequency and gain, and it is remembered as placed.
#[allow(clippy::too_many_arguments)]
fn place_band(
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    hz: f32,
    db: f32,
    shape: prowave_engine::eq::BandKind,
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::field;
    let on = spec.idx(field::ON);
    edits.push(Edit {
        param: on,
        value: 1.0,
        ended: false,
    });
    let type_param = spec.idx(field::TYPE);
    edits.push(Edit {
        param: type_param,
        value: shape_value(shape),
        ended: false,
    });
    let freq_param = spec.idx(field::FREQ);
    let freq_info = &infos[freq_param];
    edits.push(Edit {
        param: freq_param,
        value: hz.clamp(freq_info.min, freq_info.max),
        ended: false,
    });
    let gain_param = spec.idx(field::GAIN);
    let gain_info = &infos[gain_param];
    edits.push(Edit {
        param: gain_param,
        value: if shape_uses_gain(shape) {
            db.clamp(gain_info.min, gain_info.max)
        } else {
            0.0
        },
        ended: true,
    });
    let _ = params;
    view.used_band(spec.number);
    view.selected_band = Some(spec.number);
}

impl FxView {
    fn used_band(&mut self, number: usize) {
        if number < MAX_VIEW_BANDS {
            self.used[number] = true;
        }
    }
}

/// The band's right-click menu: shape, slope, bypass, solo, reset, delete. Everything here is a
/// real edit now that the engine's twelve bands can change shape and slope.
#[allow(clippy::too_many_arguments)]
fn band_menu(
    ui: &Ui,
    response: &egui::Response,
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    kind: FxKind,
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::{self, field};
    let _ = infos;
    egui::Popup::context_menu(response)
        .style(menu_style(ui))
        .show(|ui| {
            ui.set_min_width(200.0);
            ui.label(
                RichText::new(trf("Band {}", &[&(spec.number + 1)]))
                    .size(11.0)
                    .color(dim()),
            );
            let shape = spec.kind(params);
            let on = spec.on(params);
            if ui
                .button(if on { tr("Bypass band") } else { tr("Band on") })
                .clicked()
            {
                band_off(view, spec, params, edits);
                ui.close();
            }
            ui.menu_button(trf("Shape: {}", &[&shape_name(shape)]), |ui| {
                for candidate in SHAPES {
                    let lit = candidate == shape;
                    let text = if lit {
                        format!("✓ {}", shape_name(candidate))
                    } else {
                        format!("   {}", shape_name(candidate))
                    };
                    if ui.selectable_label(lit, text).clicked() {
                        edits.push(Edit {
                            param: spec.idx(field::TYPE),
                            value: shape_value(candidate),
                            ended: true,
                        });
                        view.used_band(spec.number);
                        ui.close();
                    }
                }
            });
            if shape_uses_slope(shape) {
                ui.menu_button(
                    trf("Slope: {} dB/oct", &[&format!("{:.0}", spec.slope(params))]),
                    |ui| {
                        let current = spec.slope(params);
                        for slope in eq::SLOPES {
                            if ui
                                .selectable_label(
                                    (slope - current).abs() < 0.5,
                                    format!("{slope:.0} dB/oct"),
                                )
                                .clicked()
                            {
                                edits.push(Edit {
                                    param: spec.idx(field::SLOPE),
                                    value: slope,
                                    ended: true,
                                });
                                view.used_band(spec.number);
                                ui.close();
                            }
                        }
                    },
                );
            }
            if shape_uses_gain(shape) {
                let dynamic = params[spec.idx(field::DYN_RANGE)].abs() >= 0.01;
                if !dynamic && ui.button(tr("Make dynamic")).clicked() {
                    for (param, value) in make_dynamic(spec) {
                        edits.push(Edit {
                            param,
                            value,
                            ended: true,
                        });
                    }
                    view.used_band(spec.number);
                    ui.close();
                }
                if dynamic && ui.button(tr("Clear dynamics")).clicked() {
                    edits.push(Edit {
                        param: spec.idx(field::DYN_RANGE),
                        value: 0.0,
                        ended: true,
                    });
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(tr("Reset band")).clicked() {
                band_reset(view, spec, infos, edits);
                ui.close();
            }
            if ui.button(tr("Solo band")).clicked() {
                view.solo = if view.solo == Some(spec.number) {
                    None
                } else {
                    Some(spec.number)
                };
                apply_solo(view, band_specs(kind), params, edits);
                ui.close();
            }
            if ui.button(tr("Delete band")).clicked() {
                edits.push(Edit {
                    param: spec.idx(field::ON),
                    value: 0.0,
                    ended: true,
                });
                view.used[spec.number] = false;
                view.selected_band = None;
                ui.close();
            }
        });
}

/// Solo turns every other band off (and remembers which ones were on, so switching it off puts
/// them back). With twelve bands this is a real per-band solo.
fn apply_solo(
    view: &mut FxView,
    specs: &[BandSpec],
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::field;
    // Put back the bands the previous solo turned off.
    for (i, spec) in specs.iter().enumerate() {
        if view.solo_saved.get(i).copied().unwrap_or(false) {
            view.solo_saved[i] = false;
            edits.push(Edit {
                param: spec.idx(field::ON),
                value: 1.0,
                ended: true,
            });
        }
    }
    let Some(solo) = view.solo else {
        return;
    };
    for (i, spec) in specs.iter().enumerate() {
        if i == solo || !spec.on(params) {
            continue;
        }
        view.solo_saved[i] = true;
        edits.push(Edit {
            param: spec.idx(field::ON),
            value: 0.0,
            ended: true,
        });
    }
}

/// One of the panel's dropdown-shaped menus: the mockup's dropdown, opening the options above
/// it. Returns the option the user picked.
fn panel_menu(
    pui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    text: &str,
    enabled: bool,
    options: &[(String, bool)],
    force_open: bool,
) -> Option<usize> {
    let resp = pui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    fx_look::dropdown_drawn(pui.painter(), rect, text, enabled);
    if resp.hovered() {
        pui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut picked = None;
    if enabled {
        let popup = egui::Popup::menu(&resp).style(menu_style(pui));
        // `PROWAVE_FX_SHOW_MENU=bandslope` opens it for the layout pictures.
        let popup = if force_open {
            popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
        } else {
            popup
        };
        popup.show(|ui| {
            for (i, (label, lit)) in options.iter().enumerate() {
                if ui.selectable_label(*lit, label).clicked() {
                    picked = Some(i);
                    ui.close();
                }
            }
        });
    }
    picked
}

/// The floating band panel from the mockup: power, solo, the shape and slope menus, the three
/// band knobs, the dynamic range control (which opens the dynamics knobs above the panel),
/// prev/next and delete.
#[allow(clippy::too_many_arguments)]
fn band_panel(
    ui: &mut Ui,
    win: Rect,
    view: &mut FxView,
    specs: &'static [BandSpec],
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    accent: Color32,
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::eq::field;
    if specs.is_empty() {
        return;
    }
    // Pro-Q's empty EQ shows no band panel: it belongs to a band, and appears when one is
    // selected (a placed band is selected as it appears).
    let Some(index) = view.selected_band else {
        return;
    };
    let index = index.min(specs.len() - 1);
    let spec = specs[index];
    // The panel docks in a bottom corner of the display, away from the band being edited:
    // bottom left, or bottom right while the band is on the left half (Traven: a panel that
    // follows the node hides what you are pulling). Its ⋯ button hides it until another band
    // is selected.
    if view.band_panel_hidden == Some(index) {
        return;
    }
    view.band_panel_hidden = None;
    let plot = display_rect(win);
    let node = band_point(&spec, params, plot, view.eq_range);
    let (pw, ph) = (500.0f32, 232.0f32);
    let px = if node.x < plot.center().x {
        plot.right() - pw - 10.0
    } else {
        plot.left() + 10.0
    };
    let py = plot.bottom() - ph - 10.0;
    let panel = Rect::from_min_size(pos2(px, py), egui::vec2(pw, ph));
    if plot.width() < pw + 16.0 {
        return;
    }
    // Opaque under the glass, as on the board: the curve must not run through the controls.
    ui.painter_at(win).rect_filled(panel, CornerRadius::same(fx_look::RADIUS_PANEL), Color32::from_rgba_unmultiplied(14, 16, 21, 238));
    fx_look::glass(&ui.painter_at(win), panel, fx_look::RADIUS_PANEL);
    let mut pui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(panel)
            .id_salt(("fx_band_panel", slot)),
    );
    let painter = pui.painter().clone();
    let now = pui.input(|i| i.time);
    let shape = spec.kind(params);
    let chip = |painter: &egui::Painter, rect: Rect, lit: bool| {
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            if lit {
                Color32::from_rgba_unmultiplied(91, 155, 255, 50)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 10)
            },
        );
    };

    // -- the header: ‹ n ›, Shape, Slope, Stereo; Solo, On, More ---------------------------
    let hy = panel.top() + 12.0;
    let prev_r = Rect::from_min_size(pos2(panel.left() + 12.0, hy), egui::vec2(22.0, 26.0));
    let num_r = Rect::from_min_size(pos2(panel.left() + 38.0, hy), egui::vec2(26.0, 26.0));
    let next_r = Rect::from_min_size(pos2(panel.left() + 68.0, hy), egui::vec2(22.0, 26.0));
    for (rect, glyph) in [(prev_r, "‹"), (next_r, "›")] {
        let resp = pui.interact(rect, pui.make_persistent_id(("fx_band_nav", glyph, slot)), Sense::click());
        chip(&painter, rect, false);
        painter.text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(13.0), dim());
        if resp.clicked() {
            // The previous / next band that is in use (Pro-Q steps through placed bands).
            let n = specs.len();
            let step = if glyph == "‹" { n - 1 } else { 1 };
            let next = (1..=n)
                .map(|k| (index + k * step) % n)
                .find(|&b| band_shown(&specs[b], params, &view.used, None))
                .unwrap_or((index + step) % n);
            view.selected_band = Some(next);
        }
    }
    painter.rect_filled(num_r, CornerRadius::same(7), spec.colour());
    painter.text(num_r.center(), Align2::CENTER_CENTER, (spec.number + 1).to_string(), FontId::monospace(12.0), Color32::from_rgb(0x10, 0x12, 0x16));

    // Shape: the engine's nine shapes.
    let shape_options: Vec<(String, bool)> = SHAPES
        .iter()
        .map(|candidate| (shape_name(*candidate).to_string(), *candidate == shape))
        .collect();
    let shape_rect = Rect::from_min_size(pos2(panel.left() + 98.0, hy), egui::vec2(84.0, 26.0));
    let shape_id = pui.make_persistent_id(("fx_band_shape", slot));
    if let Some(picked) = panel_menu(&mut pui, shape_rect, shape_id, shape_name(shape), true, &shape_options, false) {
        edits.push(Edit {
            param: spec.idx(field::TYPE),
            value: shape_value(SHAPES[picked.min(SHAPES.len() - 1)]),
            ended: true,
        });
        view.used_band(spec.number);
    }
    // Slope: the engine's five slopes, on the shapes that have one.
    let slope_enabled = shape_uses_slope(shape);
    let slope_options: Vec<(String, bool)> = prowave_engine::eq::SLOPES
        .iter()
        .map(|slope| (format!("{slope:.0} dB/oct"), (*slope - spec.slope(params)).abs() < 0.5))
        .collect();
    let slope_rect = Rect::from_min_size(pos2(panel.left() + 188.0, hy), egui::vec2(96.0, 26.0));
    let slope_text = format!("{:.0} dB/oct", spec.slope(params));
    let slope_id = pui.make_persistent_id(("fx_band_slope", slot));
    let force_slope = std::env::var("PROWAVE_FX_SHOW_MENU").ok().as_deref() == Some("bandslope");
    if let Some(picked) = panel_menu(&mut pui, slope_rect, slope_id, &slope_text, slope_enabled, &slope_options, force_slope) {
        edits.push(Edit {
            param: spec.idx(field::SLOPE),
            value: prowave_engine::eq::SLOPES[picked.min(4)],
            ended: true,
        });
        view.used_band(spec.number);
    }
    if !slope_enabled {
        pui.interact(slope_rect, pui.make_persistent_id(("fx_band_slope_why", slot)), Sense::hover())
            .on_hover_text(tr("Only shelves and cuts have a slope; bells take their width from Q."));
    }
    // Stereo placement: on the board, not in the engine yet.
    let stereo_rect = Rect::from_min_size(pos2(panel.left() + 290.0, hy), egui::vec2(76.0, 26.0));
    chip(&painter, stereo_rect, false);
    painter.text(stereo_rect.center(), Align2::CENTER_CENTER, tr("Stereo"), FontId::proportional(11.0), faint());
    pui.interact(stereo_rect, pui.make_persistent_id(("fx_band_stereo", slot)), Sense::hover())
        .on_hover_text(tr("Per-band stereo placement is not in the engine yet: both EQ windows process stereo."));
    // Solo, On, More (delete).
    let solo_rect = Rect::from_min_size(pos2(panel.right() - 146.0, hy), egui::vec2(30.0, 26.0));
    let power = Rect::from_min_size(pos2(panel.right() - 112.0, hy), egui::vec2(30.0, 26.0));
    let remove = Rect::from_min_size(pos2(panel.right() - 78.0, hy), egui::vec2(30.0, 26.0));
    let more = Rect::from_min_size(pos2(panel.right() - 44.0, hy), egui::vec2(30.0, 26.0));
    let on = spec.on(params);
    for (rect, label, lit, why) in [
        (solo_rect, "S", view.solo == Some(spec.number), tr("Solo: turns every other band off.")),
        (power, "⏻", on, tr("Band on or off: an off band keeps its settings.")),
        (remove, "×", false, tr("Remove this band.")),
        (more, "⋯", false, tr("Hide this panel (select a band to show it again).")),
    ] {
        chip(&painter, rect, lit);
        let ink = if lit { txt() } else { dim() };
        let c = rect.center();
        match label {
            "⏻" => {
                painter.add(Shape::line(
                    (0..=20)
                        .map(|i| {
                            let a = (-60.0f32 + 300.0 * i as f32 / 20.0 - 90.0).to_radians();
                            c + egui::vec2(a.cos(), a.sin()) * 6.0
                        })
                        .collect(),
                    Stroke::new(1.5, ink),
                ));
                painter.line_segment([c + egui::vec2(0.0, -8.0), c + egui::vec2(0.0, -2.0)], Stroke::new(1.5, ink));
            }
            "⋯" => {
                for dx in [-5.0f32, 0.0, 5.0] {
                    painter.circle_filled(c + egui::vec2(dx, 0.0), 1.6, ink);
                }
            }
            _ => {
                painter.text(c, Align2::CENTER_CENTER, label, FontId::proportional(11.0), ink);
            }
        }
        let resp = pui.interact(rect, pui.make_persistent_id(("fx_band_btn", label, slot)), Sense::click());
        let resp = resp.on_hover_text(why);
        if resp.clicked() {
            match label {
                "S" => {
                    view.solo = if view.solo == Some(spec.number) { None } else { Some(spec.number) };
                    apply_solo(view, specs, params, edits);
                }
                "⏻" => {
                    band_off(view, &spec, params, edits);
                    record_change(view, insert.params, now);
                }
                "×" => {
                    // Remove: the band goes back to its unused state and the panel closes.
                    band_reset(view, &spec, infos, edits);
                    record_change(view, insert.params, now);
                    view.selected_band = None;
                }
                _ => {
                    view.band_panel_hidden = Some(index);
                }
            }
        }
    }

    // -- the knob row: FREQ, GAIN, Q, PAN, LFO --------------------------------------------
    let knob_size = 40.0;
    let ky = panel.top() + 48.0;
    let cell_w = (panel.width() - 32.0) / 5.0;
    let mut changes: Vec<(usize, f32)> = Vec::new();
    let band_knobs = [
        (tr("Freq"), field::FREQ, true, tr("Drag to change the frequency, Shift for fine, double-click to reset.")),
        (
            tr("Gain"),
            field::GAIN,
            shape_uses_gain(shape),
            if shape_uses_gain(shape) {
                tr("Drag to change the gain, Shift for fine, double-click to reset.")
            } else {
                tr("This shape has no gain; it cuts or filters at its own level.")
            },
        ),
        (
            tr("Q"),
            field::Q,
            shape_uses_q(shape),
            if shape_uses_q(shape) {
                tr("Drag to change the width, Shift for fine, double-click to reset.")
            } else {
                tr("A cut takes its width from its slope, not from Q.")
            },
        ),
    ];
    for (k, (label, field_no, enabled, help)) in band_knobs.into_iter().enumerate() {
        let param = spec.idx(field_no);
        let info = &infos[param];
        let value = shown(insert, track, slot, param, beat);
        let mut edited = value;
        let target = AutoTarget::Fx { slot: slot as u8, param: param as u8 };
        let locked = track.auto.played(target, beat).is_some() || !automation::editable(track, target);
        let automated = !track.auto.lane(target).is_empty();
        let text = |v: f32| {
            if field_no == field::FREQ {
                hz_text(v)
            } else if field_no == field::Q {
                format!("{v:.2}")
            } else {
                format!("{v:+.1} dB")
            }
        };
        let mut cell = pui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(panel.left() + 16.0 + cell_w * k as f32, ky), egui::vec2(cell_w, knob_size + 30.0)))
                .layout(Layout::top_down(Align::Center))
                .id_salt(("fx_band_knob", field_no, slot)),
        );
        let knobs = fx_look::KnobSpec::new(label, &mut edited, info.min, info.max, info.default)
            .log(info.log)
            .text(&text)
            .enabled(enabled && !locked)
            .automated(automated)
            .accent(spec.colour())
            .size(knob_size)
            .width(cell_w)
            .help(help);
        let resp = fx_look::knob(&mut cell, knobs);
        if resp.changed() && enabled && !locked {
            changes.push((param, edited));
            record_change(view, insert.params, now);
            view.used_band(spec.number);
        }
    }
    // PAN and LFO: on the board, waiting for the engine.
    for (k, label) in [(3usize, tr("Pan")), (4, tr("LFO"))] {
        let mut dummy = 0.0f32;
        let mut cell = pui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(panel.left() + 16.0 + cell_w * k as f32, ky), egui::vec2(cell_w, knob_size + 30.0)))
                .layout(Layout::top_down(Align::Center))
                .id_salt(("fx_band_knob_coming", k, slot)),
        );
        let off = |_v: f32| tr("Off").to_string();
        let knobs = fx_look::KnobSpec::new(label, &mut dummy, -1.0, 1.0, 0.0)
            .text(&off)
            .enabled(false)
            .accent(spec.colour())
            .size(knob_size)
            .width(cell_w)
            .help(tr("Coming: this needs a new engine feature."));
        fx_look::knob(&mut cell, knobs);
    }
    for (param, value) in changes.drain(..) {
        if automation::editable(track, AutoTarget::Fx { slot: slot as u8, param: param as u8 }) {
            edits.push(Edit { param, value, ended: false });
        }
    }

    // -- the dynamics: THRESH (Auto), Attack, Release, Above (range), Spectral, Below --------
    let dy = panel.top() + 130.0;
    painter.line_segment(
        [pos2(panel.left() + 14.0, dy), pos2(panel.right() - 14.0, dy)],
        Stroke::new(1.0, Color32::from_white_alpha(14)),
    );
    let small = 34.0;
    let dyn_knob = |pui: &mut Ui, view: &mut FxView, edits: &mut Vec<Edit>, label: &'static str, field_no: usize, x: f32, w: f32, size: f32, help: &'static str| {
        let param = spec.idx(field_no);
        let info = &infos[param];
        let value = shown(insert, track, slot, param, beat);
        let mut edited = value;
        let target = AutoTarget::Fx { slot: slot as u8, param: param as u8 };
        let locked = track.auto.played(target, beat).is_some() || !automation::editable(track, target);
        let text = |v: f32| match field_no {
            f if f == field::DYN_THRESHOLD && v.abs() < 0.01 => tr("Auto").to_string(),
            f if f == field::DYN_ATTACK || f == field::DYN_RELEASE => format!("{v:.0} ms"),
            f if f == field::DYN_RANGE && v.abs() < 0.01 => tr("off").to_string(),
            _ => format!("{v:+.1}"),
        };
        let mut cell = pui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(x, dy + 10.0), egui::vec2(w, size + 30.0)))
                .layout(Layout::top_down(Align::Center))
                .id_salt(("fx_band_dyn_knob", field_no, slot)),
        );
        let knobs = fx_look::KnobSpec::new(label, &mut edited, info.min, info.max, info.default)
            .log(info.log)
            .text(&text)
            .enabled(!locked)
            .accent(spec.colour())
            .size(size)
            .width(w)
            .help(help);
        let resp = fx_look::knob(&mut cell, knobs);
        if resp.changed() && !locked {
            record_change(view, insert.params, now);
            edits.push(Edit { param, value: edited, ended: resp.drag_stopped() });
            view.used_band(spec.number);
        }
    };
    dyn_knob(&mut pui, view, edits, tr("Thresh"), field::DYN_THRESHOLD, panel.left() + 10.0, 76.0, 40.0,
        tr("The level the band's dynamics work above (or below, for a lift)."));
    // Auto: the threshold follows the band's level (the engine's 0 dB setting).
    let auto_r = Rect::from_min_size(pos2(panel.left() + 22.0, dy + 84.0), egui::vec2(52.0, 20.0));
    let thr_auto = params[spec.idx(field::DYN_THRESHOLD)].abs() < 0.01;
    painter.rect(auto_r, CornerRadius::same(10), if thr_auto { Color32::from_rgba_unmultiplied(245, 184, 74, 50) } else { Color32::from_white_alpha(8) },
        Stroke::new(1.0, if thr_auto { Color32::from_rgb(245, 184, 74) } else { Color32::from_white_alpha(30) }), StrokeKind::Inside);
    painter.text(auto_r.center(), Align2::CENTER_CENTER, tr("Auto"), FontId::proportional(10.0), if thr_auto { txt() } else { dim() });
    if pui.interact(auto_r, pui.make_persistent_id(("fx_band_thr_auto", slot)), Sense::click()).clicked() {
        record_change(view, insert.params, now);
        edits.push(Edit { param: spec.idx(field::DYN_THRESHOLD), value: if thr_auto { -18.0 } else { 0.0 }, ended: true });
    }
    dyn_knob(&mut pui, view, edits, tr("Attack"), field::DYN_ATTACK, panel.left() + 92.0, 66.0, small,
        tr("How fast the band's gain follows a level rise."));
    dyn_knob(&mut pui, view, edits, tr("Release"), field::DYN_RELEASE, panel.left() + 158.0, 66.0, small,
        tr("How fast the band's gain comes back after a level drop."));
    // Above: the band's dynamic range (compress down when positive).
    let dyn_range = params[spec.idx(field::DYN_RANGE)];
    dyn_knob(&mut pui, view, edits, tr("Range"), field::DYN_RANGE, panel.left() + 226.0, 70.0, small,
        tr("How far the band's gain compresses down (+) or lifts up (-). 0 is off."));
    // Spectral (kept from the old panel: per-frequency dynamics inside the band).
    let spec_rect = Rect::from_min_size(pos2(panel.left() + 310.0, dy + 22.0), egui::vec2(84.0, 24.0));
    let spectral = band_spectral(&spec, params);
    let can_spectral = shape_uses_gain(shape);
    chip(&painter, spec_rect, spectral);
    painter.text(spec_rect.center(), Align2::CENTER_CENTER, "SPECTRAL", FontId::proportional(9.0), if spectral { txt() } else { dim() });
    let spec_resp = pui
        .interact(spec_rect, pui.make_persistent_id(("fx_band_spectral", slot)), if can_spectral { Sense::click() } else { Sense::hover() })
        .on_hover_text(if !can_spectral {
            tr("Spectral dynamics works on a bell or shelf band: this shape has no gain to move.")
        } else if spectral {
            tr("Spectral dynamics on: the band's dynamic range works per frequency inside the band. Click to turn it off.")
        } else {
            tr("Spectral dynamics: make the band's dynamic range work per frequency inside the band (Pro-Q 4's spectral mode). Click to turn it on.")
        });
    if spec_resp.clicked() && can_spectral {
        record_change(view, insert.params, now);
        let on = if spectral { 0.0 } else { 1.0 };
        edits.push(Edit { param: prowave_engine::eq::SPECTRAL_MODE + spec.number, value: on, ended: true });
        if on > 0.5 && dyn_range.abs() < 0.01 {
            edits.push(Edit { param: spec.idx(field::DYN_RANGE), value: MAKE_DYNAMIC_DB, ended: true });
        }
        view.used_band(spec.number);
    }
    if spectral {
        painter.text(pos2(panel.left() + 400.0, dy + 34.0), Align2::LEFT_CENTER, tr("RESOLUTION"), FontId::proportional(8.5), faint());
        let items = [tr("Low"), tr("Medium"), tr("High")];
        let lit = prowave_engine::eq::spectral_resolution(params).index();
        let mut rui = pui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(panel.left() + 310.0, dy + 56.0), egui::vec2(176.0, 26.0)))
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(("fx_band_spec_res", slot)),
        );
        let res_id = rui.make_persistent_id(("fx_band_spec_res_seg", slot));
        if let Some(picked) = fx_look::segmented_help(
            &mut rui,
            res_id,
            &items,
            lit,
            &tr("How fine the spectral FFT is: higher resolution finds narrower resonances and adds latency."),
        ) {
            record_change(view, insert.params, now);
            edits.push(Edit { param: prowave_engine::eq::SPECTRAL_RESOLUTION, value: picked as f32, ended: true });
        }
    }
    // Below (expansion under the threshold): on the board, waiting for the engine.
    let below_r = Rect::from_min_size(pos2(panel.left() + 410.0, dy + 12.0), egui::vec2(76.0, 16.0));
    painter.text(below_r.left_center(), Align2::LEFT_CENTER, tr("Below"), FontId::proportional(11.0), faint());
    pui.interact(below_r, pui.make_persistent_id(("fx_band_below", slot)), Sense::hover())
        .on_hover_text(tr("Coming: this needs a new engine feature."));

    // -- the readout line across the display's top --------------------------------------
    let used = specs.iter().filter(|b| band_shown(b, params, &view.used, None)).count();
    let mut parts = vec![
        format!("{} {}", tr("Band").to_uppercase(), spec.number + 1),
        shape_name(shape).to_uppercase(),
        hz_text(spec.hz(params)),
    ];
    if shape_uses_gain(shape) {
        parts.push(format!("{:+.1} dB", spec.gain(params)));
    }
    if shape_uses_slope(shape) {
        parts.push(format!("{:.0} dB/oct", spec.slope(params)));
    }
    if shape_uses_q(shape) {
        parts.push(format!("Q {:.2}", spec.q(params)));
    }
    if dyn_range.abs() >= 0.01 {
        parts.push(format!("DYN {:+.1} dB", -dyn_range));
    }
    parts.push(format!("{used} / {} {}", specs.len(), tr("bands")));
    let info_at = pos2(plot.left() + 232.0, plot.top() + 26.0);
    painter.text(info_at, Align2::LEFT_CENTER, parts.join("   "), FontId::monospace(11.0), spec.colour());
}

/// The Pult EQ's display: its vacuum-tube response over the analyzer, with no placeable bands
/// (its dials are the hardware's, not a band list).
fn pult_display(
    ui: &mut Ui,
    win: Rect,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    live: &fx_look::analysis::Live,
    view: &FxView,
) {
    let painter = &ui.painter_at(win);
    let plot = display_rect(win);
    let range = 18.0;
    for hz in [
        50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0,
    ] {
        let x = x_of_hz(hz, plot);
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, fx_look::tokens::grid()),
        );
    }
    painter.line_segment(
        [
            pos2(plot.left(), plot.center().y),
            pos2(plot.right(), plot.center().y),
        ],
        Stroke::new(1.0, fx_look::tokens::grid_strong()),
    );
    if view.analyzer_pre {
        if let Some(pre) = live.pre.as_ref() {
            spectrum_fill_mapped(
                painter,
                plot,
                pre,
                fx_look::tokens::level().gamma_multiply(0.22),
                &|db, hz| analyzer_y(db, hz, plot),
            );
        }
    }
    if view.analyzer_post {
        if let Some(post) = live.post.as_ref() {
            spectrum_line_mapped(
                painter,
                plot,
                post,
                2.0,
                fx_look::tokens::curve(),
                &|db, hz| analyzer_y(db, hz, plot),
            );
        }
    }
    let n = 200;
    let freqs: Vec<f32> = (0..=n)
        .map(|i| DISPLAY_LOW_HZ * 1000f32.powf(i as f32 / n as f32))
        .collect();
    let curve = prowave_engine::response_db(kind, *params, &freqs, CURVE_RATE);
    let points: Vec<Pos2> = freqs
        .iter()
        .zip(&curve)
        .map(|(hz, db)| {
            pos2(
                x_of_hz(*hz, plot),
                y_of_db(db.clamp(-range, range), plot, range),
            )
        })
        .collect();
    fill_to(
        painter,
        &points,
        plot.center().y,
        accent().gamma_multiply(0.10),
    );
    painter.add(Shape::line(
        points,
        Stroke::new(2.4, fx_look::tokens::curve()),
    ));
}

/// [`spectrum_fill_mapped`], which paints a spectrum as a filled shape in the design's `level`
/// colour at 18–28 % alpha, fading to nothing toward the bottom of the display.
/// The spectrum as a filled shape under its curve, with the caller's own dB→y mapping.
fn spectrum_fill_mapped(
    painter: &egui::Painter,
    plot: Rect,
    spectrum: &fx_look::analysis::Spectrum,
    color: Color32,
    y_of: &dyn Fn(f32, f32) -> f32,
) {
    if spectrum.is_empty() {
        return;
    }
    let bottom = plot.bottom();
    let fade = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    let mut mesh = egui::Mesh::default();
    let steps = 280;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let hz = DISPLAY_LOW_HZ * 1000f32.powf(t);
        let x = x_of_hz(hz, plot);
        let y = y_of(spectrum.at(hz).clamp(-120.0, 0.0), hz).clamp(plot.top(), plot.bottom());
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(x, y),
            uv: egui::epaint::WHITE_UV,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(x, bottom),
            uv: egui::epaint::WHITE_UV,
            color: fade,
        });
        if base >= 2 {
            mesh.add_triangle(base - 2, base - 1, base);
            mesh.add_triangle(base - 1, base, base + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The output spectrum as a thin line.
fn spectrum_line_mapped(
    painter: &egui::Painter,
    plot: Rect,
    spectrum: &fx_look::analysis::Spectrum,
    width: f32,
    color: Color32,
    y_of: &dyn Fn(f32, f32) -> f32,
) {
    if spectrum.is_empty() {
        return;
    }
    let steps = 280;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let hz = DISPLAY_LOW_HZ * 1000f32.powf(t);
            let db = spectrum.at(hz).clamp(-120.0, 0.0);
            pos2(
                x_of_hz(hz, plot),
                y_of(db, hz).clamp(plot.top(), plot.bottom()),
            )
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(width, color)));
}

/// The dynamics display: the mockup's horizontal dB grid, threshold line, knee/transfer panel
/// and IN/GR/OUT meters.
#[allow(clippy::too_many_arguments)]
fn dynamics_display(
    ui: &mut Ui,
    win: Rect,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    reduction: f32,
    input_level: f32,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
) {
    let painter = &ui.painter_at(win);
    let plot = display_rect(win);
    // The display's dB range is chosen by the 9 / 18 / 30 / 48 / 90 pills. A gate without a
    // choice of its own opens at 90 dB so its -80 dB threshold is on screen.
    let shown = if view.dyn_range >= 9.0 {
        view.dyn_range
    } else if kind == FxKind::Gate {
        90.0
    } else {
        48.0
    };
    let span = shown;
    let now = ui.input(|i| i.time);
    let y_of = |db: f32| plot.top() + (-db) / shown * plot.height();

    // The scrolling level history: the input's peak over the last six seconds, filled from the
    // bottom of the display, then the gain reduction traced in red from the top. Both come from
    // the engine tap when it is connected; before that the same ring is fed by the meters the
    // window already receives, so the display moves with real audio either way.
    //
    // IN, GR and OUT are the insert's own numbers now (see [`dyn_levels`]): silence is 0 dB of
    // gain reduction, not a floor minus a reduction.
    let mut meter = dyn_levels(reduction, live);
    // The GR meters move at the engine's rate, which is too fast to read (Traven: "the GR
    // meters move too fast"). The number, the needle and the peak tick all come from one shared
    // ballistics filter (8 ms attack, 350 ms release, 200 ms hold at 20 dB/s), so they agree.
    let raw_gr = live
        .history
        .as_ref()
        .map_or(reduction, |history| history.reduction_db());
    let dt = ui.input(|i| i.stable_dt);
    let reading = view.gr_meter.update(raw_gr, dt);
    meter.gr_db = gr_face_db(reading.level);
    view.push_history(now, meter.in_db, meter.gr_db);
    // The engine's tap keeps its own 2 s level trace; use it when it is connected, and the
    // local ring (filled by the meters above) otherwise.
    let engine_levels: Option<Vec<(f64, f32)>> = live
        .history
        .as_ref()
        .filter(|h| h.level_trace().len() >= 2)
        .map(|h| {
            h.level_trace()
                .iter()
                .map(|(t, db)| (now + *t as f64, *db))
                .collect()
        });
    let levels: Vec<(f64, f32)> = match &engine_levels {
        Some(points) => points.clone(),
        None => view
            .level_history
            .iter()
            .map(|(t, db, _)| (*t, *db))
            .collect(),
    };
    // Three seconds of history across the display (the design's 3 / 6 / 12 s choice, 3 s here
    // because the engine tap keeps two seconds).
    let window = 3.0;
    let x_of_time =
        |t: f64| plot.left() + ((1.0 - (now - t) / window) as f32).clamp(0.0, 1.0) * plot.width();
    if levels.len() >= 2 {
        let bottom = plot.bottom();
        let mut mesh = egui::Mesh::default();
        let color = fx_look::tokens::level().gamma_multiply(0.42);
        let fade = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
        let mut previous: Option<u32> = None;
        for (t, db) in levels.iter().filter(|(t, _)| now - *t <= window) {
            {
                let x = x_of_time(*t);
                let y = y_of((*db).clamp(-span, 0.0)).clamp(plot.top(), plot.bottom());
                let base = mesh.vertices.len() as u32;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pos2(x, y),
                    uv: egui::epaint::WHITE_UV,
                    color,
                });
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pos2(x, bottom),
                    uv: egui::epaint::WHITE_UV,
                    color: fade,
                });
                if let Some(p) = previous {
                    mesh.add_triangle(p, p + 1, base);
                    mesh.add_triangle(p + 1, base, base + 1);
                }
                previous = Some(base);
            }
        }
        if !mesh.is_empty() {
            painter.add(Shape::mesh(mesh));
            // A bright edge on the envelope.
            let edge: Vec<Pos2> = levels
                .iter()
                .filter(|(t, _)| now - *t <= window)
                .map(|(t, db)| pos2(x_of_time(*t), y_of((*db).clamp(-span, 0.0))))
                .collect();
            if edge.len() >= 2 {
                painter.add(Shape::line(
                    edge,
                    Stroke::new(1.4, Color32::from_rgb(0x8f, 0xb6, 0xff)),
                ));
            }
        }
        // The gain-reduction trace: ONE quiet band, not the bunch of red lines (Traven: "it's
        // just the bunch of red lines when doing gain reduction — everything else looks fine").
        // The engine publishes the raw reduction at 60 Hz; the display runs that history through
        // the meters' own ballistics (fast attack, deliberately slow release) and fills under
        // the envelope with a low-alpha red plus one 1 px top edge. A silent history has no
        // band: its top edge is 0 dB.
        let (ages, raw): (Vec<f64>, Vec<f32>) = match live.history.as_ref() {
            Some(history) => {
                let points: Vec<(f64, f32)> = history
                    .trace()
                    .iter()
                    // The app-side history keeps time as seconds from now (0.0 = newest,
                    // negative = older); the trace wants the age as a positive number.
                    .map(|(t, gr)| ((-*t) as f64, *gr))
                    .filter(|(age, _)| *age <= window)
                    .collect();
                points.into_iter().unzip()
            }
            None => view
                .level_history
                .iter()
                .map(|(t, _, gr)| ((now - t).max(0.0), *gr))
                .filter(|(age, _)| *age <= window)
                .unzip(),
        };
        let smoothed = fx_look::GrBallistics::trace(&raw);
        if smoothed.len() >= 2 && gr_trace_visible(&smoothed) {
            let points: Vec<Pos2> = smoothed
                .iter()
                .zip(ages.iter())
                .map(|(gr, age)| {
                    let t = (1.0 - age / window).clamp(0.0, 1.0) as f32;
                    let x = plot.left() + t * plot.width();
                    pos2(
                        x,
                        plot.top() + fx_look::GrBallistics::fraction(*gr) * plot.height() * 0.30,
                    )
                })
                .collect();
            let color = fx_look::tokens::reduction();
            fill_to(painter, &points, plot.top(), color.gamma_multiply(0.12));
            painter.add(Shape::line(
                points,
                Stroke::new(1.0, color.gamma_multiply(0.55)),
            ));
        }
    }
    let step = if shown <= 18.0 {
        3.0
    } else if shown <= 48.0 {
        6.0
    } else {
        12.0
    };
    let mut label_db = -step;
    while label_db >= -shown {
        let db = label_db;
        label_db -= step;
        let y = y_of(db);
        painter.line_segment(
            [pos2(win.left(), y), pos2(win.right(), y)],
            Stroke::new(1.0, fx_look::tokens::grid()),
        );
        painter.text(
            pos2(win.right() - 10.0, y - 2.0),
            Align2::RIGHT_BOTTOM,
            format!("{db:.0}"),
            FontId::monospace(9.5),
            fx_look::tokens::faint(),
        );
    }

    // The knee's threshold, or the limiter's ceiling: the line the transfer curve bends at.
    let (line_name, line_value) = if kind == FxKind::Limiter {
        ("CEILING", params[1].clamp(-span, 0.0))
    } else {
        ("THRESHOLD", params[0].clamp(-span, 0.0))
    };
    let threshold = line_value;
    let threshold_y = y_of(threshold);
    dashed_line(
        &painter,
        [
            pos2(win.left(), threshold_y),
            pos2(win.right(), threshold_y),
        ],
        6.0,
        5.0,
        fx_look::tokens::accent(),
        1.2,
    );
    // The value bubble sits under the range pills, clear of both the pills and the control
    // panel's own knob bubble.
    let bubble_top = (threshold_y - 32.0)
        .min(win.bottom() - 234.0)
        .max(win.top() + 92.0);
    let bubble = Rect::from_min_size(
        pos2(win.left() + 176.0, bubble_top),
        egui::vec2(138.0, 28.0),
    );
    painter.rect_filled(
        bubble,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        fx_look::tokens::bubble(),
    );
    painter.rect_stroke(
        bubble,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        Stroke::new(1.0, fx_look::tokens::accent()),
        StrokeKind::Inside,
    );
    fx_look::tracked_text(
        painter,
        pos2(bubble.left() + 10.0, bubble.center().y),
        line_name,
        FontId::proportional(9.0),
        fx_look::tokens::label(),
        fx_look::SECTION_TRACKING,
        fx_look::TrackAlign::Left,
    );
    fx_look::mono_text(
        painter,
        pos2(bubble.right() - 10.0, bubble.center().y),
        &format!("{line_value:.1} dB"),
        11.0,
        fx_look::tokens::text(),
        fx_look::TrackAlign::Right,
    );

    // The knee / transfer panel, top left: 148×172 at (14, 58).
    let knee = Rect::from_min_size(
        pos2(win.left() + 14.0, win.top() + 58.0),
        egui::vec2(148.0, 172.0),
    );
    let body = fx_look::panel(ui, knee, "Knee · Transfer");
    transfer_plot(
        &painter,
        body.shrink2(egui::vec2(0.0, 0.0)),
        kind,
        params,
        accent,
    );

    // Meters, top right: 116×242 at (right-14-116, 58).
    let meters_rect = Rect::from_min_size(
        pos2(win.right() - 14.0 - 116.0, win.top() + 58.0),
        egui::vec2(116.0, 242.0),
    );
    fx_look::glass(&painter, meters_rect, fx_look::RADIUS_FLOAT);
    let meter_w = 12.0;
    let meter_h = 180.0;
    let top = meters_rect.top() + 30.0;
    for (i, (value, color, label, downward)) in [
        (
            meter.in_db,
            Color32::from_rgb(0x8f, 0xb6, 0xff),
            "IN",
            false,
        ),
        (meter.gr_db, fx_look::tokens::reduction(), "GR", true),
        (
            meter.out_db,
            Color32::from_rgb(0x8f, 0xb6, 0xff),
            "OUT",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        // Three 32 px columns inside the 116 px panel, centred.
        let cx = meters_rect.left() + 26.0 + i as f32 * 32.0;
        fx_look::mono_text(
            painter,
            pos2(cx, meters_rect.top() + 14.0),
            &meter_text(value),
            9.5,
            if downward {
                color
            } else {
                fx_look::tokens::text()
            },
            fx_look::TrackAlign::Center,
        );
        painter.rect_filled(
            Rect::from_center_size(pos2(cx, top + meter_h / 2.0), egui::vec2(meter_w, meter_h)),
            CornerRadius::same(3),
            Color32::from_black_alpha(115),
        );
        let bar = Rect::from_center_size(
            pos2(cx, top + meter_h / 2.0),
            egui::vec2(meter_w - 4.0, meter_h - 4.0),
        );
        if downward {
            // The GR needle runs down from 0 dB, on the face's 30 dB scale.
            let h = fx_look::GrBallistics::fraction(value) * bar.height();
            painter.rect_filled(
                Rect::from_min_size(bar.min, egui::vec2(bar.width(), h)),
                CornerRadius::same(2),
                color,
            );
            // The peak-hold tick: held 200 ms, then falling at 20 dB/s. It is the meter's
            // second needle, and it never sits above the bar.
            let peak = fx_look::GrBallistics::fraction(reading.peak) * bar.height();
            painter.line_segment(
                [
                    pos2(bar.left(), bar.top() + peak),
                    pos2(bar.right(), bar.top() + peak),
                ],
                Stroke::new(1.6, fx_look::tokens::text()),
            );
        } else {
            let norm = ((value.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0);
            let h = norm * bar.height();
            painter.rect_filled(
                Rect::from_min_max(pos2(bar.left(), bar.bottom() - h), bar.max),
                CornerRadius::same(2),
                color,
            );
            // Peak tick.
            painter.line_segment(
                [
                    pos2(bar.left(), bar.bottom() - h),
                    pos2(bar.right(), bar.bottom() - h),
                ],
                Stroke::new(1.6, fx_look::tokens::text()),
            );
        }
        fx_look::tracked_text(
            painter,
            pos2(cx, top + meter_h + 9.0),
            label,
            FontId::proportional(9.0),
            fx_look::tokens::label(),
            fx_look::SECTION_TRACKING,
            fx_look::TrackAlign::Center,
        );
    }

    // The range pills: 9 / 18 / 30 / 48 / 90 dB, the current one lit. They really change the
    // display's vertical scale (the grid, the trace and the threshold line all follow it).
    let range = Rect::from_min_size(
        pos2(win.left() + 176.0, win.top() + 58.0),
        egui::vec2(230.0, 26.0),
    );
    let mut range_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(range)
            .layout(Layout::left_to_right(Align::Center))
            .id_salt("fx_dyn_range"),
    );
    const RANGES: [f32; 5] = [9.0, 18.0, 30.0, 48.0, 90.0];
    let lit = RANGES
        .iter()
        .position(|r| (r - shown).abs() < 0.5)
        .unwrap_or(3);
    if let Some(picked) = fx_look::segmented(
        &mut range_ui,
        egui::Id::unique("fx_dyn_range_seg"),
        &["9", "18", "30", "48", "90"],
        lit,
    ) {
        view.dyn_range = RANGES[picked.min(RANGES.len() - 1)];
    }
}

/// The knee panel's transfer curve, mapped into `rect`.
fn transfer_plot(
    painter: &egui::Painter,
    rect: Rect,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    accent: Color32,
) {
    let plot = rect.shrink2(egui::vec2(4.0, 0.0));
    let span = 60.0f32;
    let to_point = |x: f32, y: f32| {
        pos2(
            plot.left() + (x.clamp(-span, 0.0) + span) / span * plot.width(),
            plot.bottom() - (y.clamp(-span, 0.0) + span) / span * plot.height(),
        )
    };
    // Unity reference.
    dashed_line(
        painter,
        [to_point(-span, -span), to_point(0.0, 0.0)],
        4.0,
        4.0,
        fx_look::tokens::grid_strong(),
        1.0,
    );
    let threshold = params[0];
    let points: Vec<Pos2> = (0..=80)
        .map(|i| {
            let x = -span + span * i as f32 / 80.0;
            let y = match kind {
                FxKind::Compressor => {
                    let ratio = params[1].max(1.0);
                    let makeup = params[4];
                    (if x <= threshold {
                        x
                    } else {
                        threshold + (x - threshold) / ratio
                    }) + makeup
                }
                FxKind::Gate => {
                    let range = params[1];
                    if x >= threshold {
                        x
                    } else {
                        x + range
                    }
                }
                _ => (x + params[0]).min(params[1]),
            };
            to_point(x, y)
        })
        .collect();
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(6.0, accent.gamma_multiply(0.12)),
    ));
    painter.add(Shape::line(
        points,
        Stroke::new(2.0, fx_look::tokens::curve()),
    ));
    let dot = to_point(threshold, threshold);
    painter.circle_filled(dot, 5.0, accent);
    painter.circle_stroke(dot, 5.0, Stroke::new(1.0, fx_look::tokens::curve()));
}

/// Fills the area between a curve and a horizontal line (any shape: thin vertical strips).
fn fill_to(painter: &egui::Painter, points: &[Pos2], base_y: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for p in points {
        let i = mesh.vertices.len() as u32;
        for y in [p.y, base_y] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(p.x, y),
                uv: egui::epaint::WHITE_UV,
                color,
            });
        }
        if i >= 2 {
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn dashed_line(
    painter: &egui::Painter,
    from_to: [Pos2; 2],
    dash: f32,
    gap: f32,
    color: Color32,
    width: f32,
) {
    let (a, b) = (from_to[0], from_to[1]);
    let length = (b - a).length();
    if length <= 0.0 {
        return;
    }
    let dir = (b - a) / length;
    let mut travelled = 0.0;
    while travelled < length {
        let end = (travelled + dash).min(length);
        painter.line_segment(
            [a + dir * travelled, a + dir * end],
            Stroke::new(width, color),
        );
        travelled = end + gap;
    }
}

/// The display's meter floor in dB: a dB conversion of silence (a linear level of 0) reads
/// this, not `-infinity`, so the meter scale has a bottom.
const LEVEL_FLOOR_DB: f32 = -60.0;
/// The largest gain reduction the face shows, in dB: the GR meters' 0..=30 dB scale, shared
/// with the meter ballistics so the number, the needle and the trace agree.
const GR_FACE_MAX_DB: f32 = fx_look::GR_METER_MAX_DB;

/// A value in dB from a linear meter level.
fn level_db(level: f32) -> f32 {
    if level > 0.000_001 {
        20.0 * level.log10()
    } else {
        LEVEL_FLOOR_DB
    }
}

/// Whether the GR trace has anything to draw: a silent history is the display's top edge, so
/// the trace draws nothing at all rather than a line across a silent display.
fn gr_trace_visible(values: &[f32]) -> bool {
    values.iter().any(|gr| *gr > 0.05)
}

/// A gain reduction at or below this reads as exactly 0.00 dB on the face: it is 1/600 of the
/// meter's scale (sub-pixel), and snapping it makes "at rest" an exact number instead of a
/// residue of the last release.
const GR_REST_DB: f32 = 0.05;

/// A gain reduction as the face shows it: silence (and a signal below the threshold) is exactly
/// 0 dB — a compressor cannot add gain by compressing — nothing reads past the 30 dB scale, and
/// a bad number cannot reach the painter.
fn gr_face_db(reduction: f32) -> f32 {
    if !reduction.is_finite() {
        return 0.0;
    }
    let db = reduction.clamp(0.0, GR_FACE_MAX_DB);
    if db < GR_REST_DB {
        0.0
    } else {
        db
    }
}

/// A meter number in the design's own units: whole dB past 10 (the mockup's "−70" at the
/// floor), one decimal below it ("−6.2", "0.0").
fn meter_text(db: f32) -> String {
    let db = if db.is_finite() { db } else { 0.0 };
    if db.abs() >= 9.95 {
        format!("{db:.0}")
    } else {
        format!("{db:.1}")
    }
}

/// The three numbers over a dynamics window's meters.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DynLevels {
    in_db: f32,
    gr_db: f32,
    out_db: f32,
}

/// The IN, GR and OUT numbers of a dynamics window.
///
/// The analyzer tap has the watched insert's own peaks in and out, so those are the IN and OUT
/// numbers while a window is open; silence sits at [`LEVEL_FLOOR_DB`]. The engine's per-track
/// `fx_input` meter is *the Space Designer's* input — its decaying reverb input, 0 for a
/// compressor — and the old code used it for IN anyway, so a compressor at rest could read a
/// stale negative level (Traven's "-8.5 dB without any audio") and OUT, which was that level
/// *minus* the reduction, could go far below the scale. IN and OUT come from the tap only: with
/// no tap there is no measured level, so they stay on the floor rather than reporting a stale
/// number or one floor minus a gain reduction.
fn dyn_levels(reduction: f32, live: &fx_look::analysis::Live) -> DynLevels {
    let gr_db = gr_face_db(reduction);
    match live.history.as_ref() {
        Some(history) => DynLevels {
            in_db: level_db(history.peak()),
            gr_db,
            out_db: level_db(history.output_peak()),
        },
        // No tap yet (the window's first frames, or no audio device): nothing has been
        // measured at this insert, so both meters sit at the floor and GR is the engine's.
        None => DynLevels {
            in_db: LEVEL_FLOOR_DB,
            gr_db,
            out_db: LEVEL_FLOOR_DB,
        },
    }
}

fn divider(painter: &egui::Painter, at: Pos2, height: f32) {
    painter.line_segment(
        [
            at - egui::vec2(0.0, height * 0.2),
            at + egui::vec2(0.0, height * 0.2),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
    );
}

fn chevron(painter: &egui::Painter, c: Pos2, direction: f32, color: Color32) {
    let d = egui::vec2(3.5 * direction, 0.0);
    painter.add(Shape::line(
        vec![
            c + egui::vec2(0.0, -4.0) - d,
            c + egui::vec2(0.0, 0.0),
            c + egui::vec2(0.0, 4.0) - d,
        ],
        Stroke::new(1.5, color),
    ));
}

fn star(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let mut points = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let radius = if i % 2 == 0 { r } else { r * 0.45 };
        points.push(c + egui::vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(Shape::closed_line(points, Stroke::new(1.4, color)));
}

fn close_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    painter.line_segment(
        [c + egui::vec2(-4.5, -4.5), c + egui::vec2(4.5, 4.5)],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [c + egui::vec2(-4.5, 4.5), c + egui::vec2(4.5, -4.5)],
        Stroke::new(1.5, color),
    );
}

fn help_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    painter.circle_stroke(c, 6.0, Stroke::new(1.4, color));
    painter.text(
        c + egui::vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        "?",
        FontId::proportional(9.0),
        color,
    );
}

fn gear_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    // A gear: eight short teeth around a ring with a hole in the middle.
    painter.circle_stroke(c, 4.4, Stroke::new(1.2, color));
    painter.circle_stroke(c, 1.7, Stroke::new(1.1, color));
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        let dir = egui::vec2(a.cos(), a.sin());
        painter.line_segment([c + dir * 4.0, c + dir * 6.3], Stroke::new(1.9, color));
    }
}

/// The mockups' undo arrow: `M5 6H10a3 3 0 0 1 0 6H6` plus the arrowhead at the left.
fn undo_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    let ink = Stroke::new(1.4, color);
    painter.line_segment([c + egui::vec2(-4.5, -3.0), c + egui::vec2(1.5, -3.0)], ink);
    let arc: Vec<Pos2> = (0..=12)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
            c + egui::vec2(1.5 + 3.0 * a.cos(), 3.0 * a.sin())
        })
        .collect();
    painter.add(Shape::line(arc, ink));
    painter.line_segment([c + egui::vec2(1.5, 3.0), c + egui::vec2(-3.0, 3.0)], ink);
    painter.line_segment(
        [c + egui::vec2(-4.5, -3.0), c + egui::vec2(-1.5, -5.5)],
        ink,
    );
    painter.line_segment(
        [c + egui::vec2(-4.5, -3.0), c + egui::vec2(-1.5, -0.5)],
        ink,
    );
}

fn redo_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    let ink = Stroke::new(1.4, color);
    painter.line_segment([c + egui::vec2(4.5, -3.0), c + egui::vec2(-1.5, -3.0)], ink);
    let arc: Vec<Pos2> = (0..=12)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
            c + egui::vec2(-1.5 - 3.0 * a.cos(), 3.0 * a.sin())
        })
        .collect();
    painter.add(Shape::line(arc, ink));
    painter.line_segment([c + egui::vec2(-1.5, 3.0), c + egui::vec2(3.0, 3.0)], ink);
    painter.line_segment([c + egui::vec2(4.5, -3.0), c + egui::vec2(1.5, -5.5)], ink);
    painter.line_segment([c + egui::vec2(4.5, -3.0), c + egui::vec2(1.5, -0.5)], ink);
}

fn power_glyph(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    painter.circle_stroke(c, r, Stroke::new(1.4, color));
    painter.line_segment(
        [c + egui::vec2(0.0, -r + 1.0), c + egui::vec2(0.0, -1.0)],
        Stroke::new(1.4, color),
    );
    painter.circle_filled(c + egui::vec2(0.0, -r + 1.0), 1.6, color);
}

fn midi_glyph(painter: &egui::Painter, c: Pos2, color: Color32) {
    let r = Rect::from_center_size(c, egui::vec2(12.0, 8.0));
    painter.rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.2, color),
        StrokeKind::Inside,
    );
    for i in 0..3 {
        painter.line_segment(
            [
                egui::pos2(r.left() + 3.0 + i as f32 * 3.0, r.top() + 3.0),
                egui::pos2(r.left() + 3.0 + i as f32 * 3.0, r.bottom() - 3.0),
            ],
            Stroke::new(1.0, color),
        );
    }
}

/// Logic's blue of a plug-in that is on (its power button, its slot in the Mixer).
const POWER_BLUE: Color32 = Color32::from_rgb(0x36, 0x6f, 0xd2);

/// The power switch, drawn the same way in the hosted plug-in window's header and in the top
/// bar of every stock effect window (Logic: the blue power at the left of the header): blue
/// while the effect is on, grey while it is bypassed.
fn paint_power(painter: &egui::Painter, rect: Rect, on: bool) {
    let fill = if on {
        POWER_BLUE
    } else {
        Color32::from_gray(0x2f)
    };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    let ink = if on {
        Color32::WHITE
    } else {
        dim()
    };
    let c = rect.center();
    painter.circle_stroke(c + vec2(0.0, 1.0), 4.5, Stroke::new(1.4, ink));
    // The gap at the top of the ring, and the bar through it.
    painter.rect_filled(
        egui::Rect::from_center_size(c - vec2(0.0, 3.5), vec2(4.0, 4.0)),
        0.0,
        fill,
    );
    painter.line_segment(
        [c - vec2(0.0, 5.5), c - vec2(0.0, 0.5)],
        Stroke::new(1.4, ink),
    );
}

/// The power button at the left of a hosted plug-in window's header (Logic: Bypass): blue while
/// the plug-in is on, grey while it is bypassed. Returns whether it was clicked.
fn power_button(ui: &mut Ui, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
    paint_power(ui.painter(), rect, on);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, on, "Bypass")
    });
    response.on_hover_text("Bypass").clicked()
}

/// The top bar's power switch, at the left of every stock effect window (where Space Designer
/// and the hosted plug-in windows have theirs): blue while the effect is on, grey while it is
/// bypassed. Returns whether it was clicked.
fn top_bar_power(ui: &mut Ui, painter: &egui::Painter, win: Rect, bypass: bool, ti: usize, slot: usize) -> bool {
    let rect = Rect::from_center_size(
        pos2(win.left() + 12.0 + 11.0, win.top() + fx_look::TOP_BAR_H / 2.0),
        vec2(22.0, 20.0),
    );
    let on = !bypass;
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("fx_power", ti, slot)),
        Sense::click(),
    );
    paint_power(painter, rect, on);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, on, "Bypass")
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let why = if bypass {
        tr("The effect is bypassed: click to hear it again.")
    } else {
        tr("Bypass the effect: the sound passes through it unchanged.")
    };
    response.on_hover_text(why).clicked()
}

/// A hosted plug-in's own window, as this side follows it: the window belongs to the plug-in's
/// process.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditorWindow {
    /// The plug-in's number in `crate::plugins`.
    plugin: u32,
    /// When it was asked for (egui's clock), and whether it has been seen on screen since.
    asked: f64,
    seen: bool,
}

/// How long a plug-in has to put its own window on screen before its Controls are shown
/// instead.
const EDITOR_GRACE: f64 = 2.0;

impl EditorWindow {
    /// The rack number of the plug-in whose window is open (the engine perf path needs the
    /// track it is on: an editor-open track is a live track).
    pub(crate) fn plugin(&self) -> u32 {
        self.plugin
    }
}

/// Closes the plug-in window that is not the one the Mixer has open any more.
fn forget_editor(s: &mut UiState, keep: Option<u32>) {
    if let Some(editor) = s.mixer.plugin_editor {
        if keep != Some(editor.plugin) {
            if let Some(instance) = crate::hosted_plugins::instance(editor.plugin) {
                instance.close_editor();
            }
            s.mixer.plugin_editor = None;
        }
    }
}

/// A hosted plug-in (CLAP, VST3, Audio Unit) the Mixer opened. As in Logic it has two views:
/// **Editor**, the plug-in's own window (shown by the plug-in's process, see
/// `prowave-plugin-host`), and **Controls**, drawn here: the header with the power button,
/// then every parameter as a row with its name, a slider, and the value in the plug-in's own
/// wording. Double-click a slider for its default. Controls is also what shows for a plug-in
/// without a window of its own, and for one that stopped working, with Reload.
fn plugin_window(
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
) {
    let master = ti == crate::mixer::MASTER_STRIP;
    let owner = if master {
        "Stereo Out".to_string()
    } else {
        p.tracks[ti].name.clone()
    };
    let instance = crate::hosted_plugins::instance(insert.hosted);
    let info = crate::hosted_plugins::info(insert.hosted);
    let crashed = crate::hosted_plugins::crashed(insert.hosted);
    let mut open = true;
    let mut bypass = insert.bypass;
    let mut reload = false;
    let now = ctx.input(|i| i.time);

    // Q30: this window is the plug-in's face. A sandboxed plug-in draws its own window in its
    // process; one that has no editor there is moved In-process here — visibly, once, by name —
    // rather than leaving a Controls-only window with no way to reach the plug-in (his rule: a
    // documented trade-off, never a missing window and never a silent fallback).
    if !crashed && !crate::hosted_plugins::in_process(insert.hosted) {
        if let Some(loaded) = &instance {
            if !loaded.has_editor() {
                if let Some(info) = crate::hosted_plugins::info(insert.hosted) {
                    crate::hosted_plugins::set_in_process_now(&info, true);
                    s.status = Some(crate::i18n::trf(
                        "{} needs In-process to show its window; it is now running in-process",
                        &[&info.name],
                    ));
                }
            }
        }
    }
    // The Editor view: the plug-in's own window, until it is closed there.
    let wants_editor =
        !s.mixer.plugin_controls && !crashed && instance.as_ref().is_some_and(|i| i.has_editor());
    if let (true, Some(instance)) = (wants_editor, &instance) {
        if instance.take_power_click() {
            bypass = !bypass;
            instance.open_editor(&owner, bypass);
        }
        let mut stale = false;
        let (seen, waiting) = {
            let editor = s.mixer.plugin_editor.get_or_insert_with(|| {
                instance.open_editor(&owner, bypass);
                EditorWindow {
                    plugin: insert.hosted,
                    asked: now,
                    seen: false,
                }
            });
            if instance.editor_open() {
                editor.seen = true;
            } else if editor.seen {
                // Closed in its own window: the plug-in is no longer open here either, and the
                // record must go too — otherwise the next double-click finds a stale editor and
                // never asks for a window again.
                open = false;
                stale = true;
            }
            (
                editor.seen,
                !editor.seen && now - editor.asked < EDITOR_GRACE,
            )
        };
        if stale {
            s.mixer.plugin_editor = None;
        }
        if seen || waiting {
            // The window is in another process: look again soon for its close or power button.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            apply_plugin_window(p, s, ti, slot, insert, bypass, open, false);
            return;
        }
    }

    let frame = egui::Frame::NONE
        .fill(win_bg())
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::ZERO);
    let mut edits: Vec<Edit> = Vec::new();
    let mut to_editor = false;
    egui::Window::new(format!("{owner} · {}", insert.name()))
        .id(egui::Id::unique("plugin_window"))
        .open(&mut open)
        .resizable([false, true])
        .default_height(420.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(520.0);
            egui::Frame::NONE
                .fill(head_bg())
                .inner_margin(egui::Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if power_button(ui, !bypass) {
                            bypass = !bypass;
                        }
                        ui.label(RichText::new(insert.name()).size(13.5).color(txt()));
                        if let Some(info) = &info {
                            let about = format!("{} · {}", info.vendor, info.format.name());
                            ui.label(RichText::new(about).size(9.5).color(dim()));
                        }
                        // Its own window can only be drawn where the plug-in runs, so choosing
                        // it moves this plug-in into Pro Wave's process (a crash then closes
                        // Pro Wave, which is why it is off unless asked for).
                        if !crashed {
                            let mut inside = crate::hosted_plugins::in_process(insert.hosted);
                            if ui
                                .checkbox(&mut inside, "In-process")
                                .on_hover_text(
                                    "Run the plug-in inside Pro Wave, as Logic does: its own \
                                     window works and it keeps its GPU path. On but unstable? \
                                     Turn this off to run it in a process of its own.",
                                )
                                .changed()
                            {
                                // The same persisted choice as the Plugin Manager's row: the
                                // policy is a process of its own, and this is the one plug-in
                                // that gives it up (Q30).
                                if let Some(info) = crate::hosted_plugins::info(insert.hosted) {
                                    crate::hosted_plugins::set_in_process_now(&info, inside);
                                } else {
                                    crate::hosted_plugins::set_in_process(insert.hosted, inside);
                                }
                                reload = true;
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Logic's View menu: Controls is this window, Editor the plug-in's.
                            let sandboxed = !crate::hosted_plugins::in_process(insert.hosted);
                            let has_editor =
                                !crashed && instance.as_ref().is_some_and(|i| i.has_editor());
                            if has_editor {
                                let label = RichText::new(tr("Editor")).size(10.5);
                                if ui.add(egui::Button::new(label)).clicked() {
                                    to_editor = true;
                                }
                            } else if sandboxed && !crashed {
                                // A sandboxed plug-in draws its window in its own process (see
                                // `Instance::open_editor` → `sandbox::Remote`). One that has no
                                // editor there can only be shown in-process, and that is a
                                // choice the user makes (the switch above): never silent.
                                ui.label(
                                    RichText::new(tr("Its window needs In-process"))
                                        .size(9.5)
                                        .color(dim()),
                                );
                            }
                            ui.label(RichText::new("Controls").size(10.5).color(dim()));
                        });
                    });
                });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, line());
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    if crashed {
                        ui.label(
                            RichText::new(tr(
                                "The plug-in stopped working. The sound passes through its slot.",
                            ))
                            .color(txt()),
                        );
                        ui.add_space(6.0);
                        reload = ui.button(tr("Reload")).clicked();
                        return;
                    }
                    let Some(instance) = &instance else {
                        // Loaded by the engine's next sync, or not at all: say which.
                        let text = crate::hosted_plugins::error(insert.hosted)
                            .unwrap_or_else(|| tr("Loading…").to_string());
                        ui.label(RichText::new(text).color(dim()));
                        return;
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut s.mixer.plugin_search)
                            .hint_text("Search")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);
                    let track = (!master).then(|| &p.tracks[ti]);
                    let search = s.mixer.plugin_search.clone();
                    let beat = p.position_beats;
                    plugin_controls(ui, instance, &search, track, slot, beat, &mut edits);
                });
        });
    if to_editor {
        s.mixer.plugin_controls = false;
        s.mixer.plugin_editor = None;
    }
    // A slider move goes through the strip's automation, as a built-in effect's knob does: it
    // sets the plug-in, and in Touch, Latch and Write it is written to the lane.
    if !master {
        let (beat, playing) = (p.position_beats, p.playing);
        for e in &edits {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: e.param as u8,
            };
            automation::moved(&mut p.tracks[ti], target, e.value);
            if e.ended {
                automation::released(&mut p.tracks[ti], target, beat, playing);
            }
        }
    }
    apply_plugin_window(p, s, ti, slot, insert, bypass, open, reload);
}

/// What a frame of a hosted plug-in's window changed in the project: Bypass, the window
/// closing, and Reload, which puts a fresh copy of a plug-in that stopped working in its slot.
#[allow(clippy::too_many_arguments)]
fn apply_plugin_window(
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
    bypass: bool,
    open: bool,
    reload: bool,
) {
    let inserts = if ti == crate::mixer::MASTER_STRIP {
        Some(&mut p.master_inserts)
    } else {
        p.tracks.get_mut(ti).map(|t| &mut t.inserts)
    };
    if let Some(found) = inserts.and_then(|list| list.get_mut(slot)) {
        found.bypass = bypass;
        if reload {
            if let Some(fresh) = crate::hosted_plugins::again(insert.hosted) {
                found.hosted = fresh;
            }
        }
    }
    if !open {
        s.mixer.fx_window = None;
        forget_editor(s, None);
    }
}

/// The rows of Logic's Controls view for the parameters whose name has `search` in it: the
/// name, right-aligned as Logic sets it, a slider, and the value in a dark field. A parameter
/// the strip is playing a lane for shows the lane's value and cannot be moved (as a built-in
/// effect's knob); moves of the others are added to `edits`, or go straight to the plug-in when
/// they cannot be automated (the Stereo Out strip, a parameter past the 256th).
fn plugin_controls(
    ui: &mut Ui,
    instance: &crate::hosted_plugins::Instance,
    search: &str,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
    edits: &mut Vec<Edit>,
) {
    const NAME_W: f32 = 170.0;
    const VALUE_W: f32 = 104.0;
    let query = search.trim().to_lowercase();
    let rows: Vec<usize> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(_, param)| query.is_empty() || param.name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect();
    if rows.is_empty() {
        ui.label(RichText::new("No plug-ins match").color(faint()));
        return;
    }
    let height = 20.0;
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        height,
        rows.len(),
        |ui, range| {
            for &index in &rows[range] {
                let param = &instance.params()[index];
                let lane = track.filter(|_| index < 256).map(|t| {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: index as u8,
                    };
                    (t, target)
                });
                let free = lane.is_none_or(|(t, target)| automation::editable(t, target));
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(NAME_W, height),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&param.name).size(11.0).color(txt()),
                                )
                                .truncate(),
                            );
                        },
                    );
                    let mut value = match lane {
                        Some((t, target)) => automation::shown_value(t, target, beat),
                        None => instance.param(index),
                    };
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - VALUE_W - 16.0).max(60.0);
                    let slider = ui.add_enabled(
                        free,
                        egui::Slider::new(&mut value, 0.0..=1.0).show_value(false),
                    );
                    let moved = if slider.double_clicked() {
                        Some(param.default)
                    } else if slider.changed() {
                        Some(value)
                    } else {
                        None
                    };
                    let ended = slider.drag_stopped() || slider.double_clicked();
                    match (moved, lane) {
                        (Some(value), None) => instance.set_param(index, value),
                        (moved, Some(_)) if moved.is_some() || ended => edits.push(Edit {
                            param: index,
                            value: moved.unwrap_or(value),
                            ended,
                        }),
                        _ => {}
                    }
                    egui::Frame::NONE
                        .fill(win_bg())
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(egui::Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.set_width(VALUE_W - 12.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(instance.param_text(index))
                                        .size(10.5)
                                        .color(txt()),
                                )
                                .truncate(),
                            );
                        });
                });
            }
        },
    );
}

/// The title strip: the effect's family, Bypass and Reset.
/// The bespoke visualization of each effect.
#[allow(clippy::too_many_arguments)]
fn visual(
    ui: &mut Ui,
    insert: &Insert,
    reduction: f32,
    _beat: f64,
    bpm: f32,
    slot: usize,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let params = insert.kind.clamp_params(insert.params);
    match insert.kind {
        FxKind::Compressor | FxKind::Gate | FxKind::Limiter | FxKind::DeEsser => {
            transfer_curve(ui, insert.kind, &params, reduction, accent)
        }
        FxKind::Delay => delay_panel(ui, &params, bpm, slot, insert, accent, view, live, edits),
        FxKind::Chorus => chorus_panel(ui, &params, insert, live, accent),
        FxKind::Phaser => phaser_panel(ui, &params, insert, live, accent),
        FxKind::Overdrive => drive_panel(ui, &params, accent),
        FxKind::Filter => filter_panel(ui, &params, accent),
        // The EQs and the Pult EQ have their own displays; the Amp and Space Designer their own
        // windows; the multi-band compressor has its own Pro-MB display in `display`; a hosted
        // plug-in is drawn by its own process.
        FxKind::ChannelEq
        | FxKind::MultiEq
        | FxKind::PultEq
        | FxKind::MultiComp
        | FxKind::Amp
        | FxKind::Reverb
        | FxKind::Plugin
        // The analog set's faceplates are drawn by `crate::analog_ui` in `show`, not here.
        | FxKind::Fet76
        | FxKind::Opto2a
        | FxKind::BusVca
        | FxKind::ClassicVca
        | FxKind::ConsoleEq
        | FxKind::GraphicEq
        // The round-3 set draws its own boards in `crate::round3_ui` in `show`.
        | FxKind::ColourVerb
        | FxKind::SilkVerb
        | FxKind::Flanger
        | FxKind::Spreader
        // Pitch Correction: its own board comes with the approved design; until then the
        // standard knob-and-slider panel.
        | FxKind::PitchCorrection => {}
        // De-esser draws the standard knob-and-slider panel, like the Gate.
    }
}

/// The names of a plug-in's controls as `&'static str`, for [`ParamInfo`]: each distinct name is
/// kept once for the life of the program (a plug-in has a few dozen at most).
fn static_name(name: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = NAMES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(known) = map.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    map.insert(name.to_string(), leaked);
    leaked
}

/// The knobs of a LADSPA effect: one for each control input, in the plug-in's own name and
/// range (a toggle shows On or Off, a whole-number control steps). The settings are kept as
/// positions from 0 to 1, so automation lanes work like those of the built-in effects.
#[allow(clippy::too_many_arguments)]
fn plugin_rack(
    ui: &mut Ui,
    insert: &Insert,
    track: &Track,
    ti: usize,
    slot: usize,
    beat: f64,
    accent: Color32,
    view: &mut FxView,
    edits: &mut Vec<Edit>,
) {
    let Some(id) = insert.plugin else {
        return;
    };
    let Some(info) = crate::plugins::info(id) else {
        ui.label(tr(
            "This plug-in is not on this computer; the sound passes through.",
        ));
        return;
    };
    if info.controls.is_empty() {
        ui.label(tr("This plug-in has no settings."));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (k, c) in info.controls.iter().enumerate() {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            };
            let played = track.auto.played(target, beat);
            let norm = played.unwrap_or(insert.params[k]);
            let value = c.at_norm(norm);
            let locked = played.is_some() || !automation::editable(track, target);
            let automated = !track.auto.lane(target).is_empty();
            let (lo, hi) = c.range();
            let knob = ParamInfo {
                name: static_name(&c.name),
                min: lo,
                max: hi,
                default: c.clamp(c.default),
                unit: "",
                log: c.log && lo > 0.0,
            };
            let text = |v: f32| c.text(c.clamp(v));
            let change = param_knob(
                ui,
                &knob,
                value,
                locked,
                automated,
                accent,
                FxKind::Plugin,
                Some(&text),
                56.0,
                k,
                ti,
                slot,
                view,
            );
            if let Some((v, ended)) = change {
                edits.push(Edit {
                    param: k,
                    value: c.to_norm(v),
                    ended,
                });
            }
        }
    });
}

/// One knob cell: label, knob, value. Returns a change when the user moves it.
#[allow(clippy::too_many_arguments)]
fn param_knob(
    ui: &mut Ui,
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
    accent: Color32,
    kind: FxKind,
    text: Option<&dyn Fn(f32) -> String>,
    size: f32,
    param: usize,
    ti: usize,
    slot: usize,
    view: &mut FxView,
) -> Option<(f32, bool)> {
    // The knob edits a local copy; the caller turns the change into an `Edit`, exactly as the
    // sliders do, so automation, played lanes and the Stereo Out path are untouched.
    let mut edited = value;
    let format = |v: f32| match text {
        Some(f) => f(v),
        None => param_text(kind, info, v),
    };
    let learning = crate::midi_learn::pending_target()
        .is_some_and(|(track, s, p)| track == ti && s == slot as u8 && p == param as u8);
    let help_text = preset_api::describe(info);
    let spec = fx_look::KnobSpec::new(info.name, &mut edited, info.min, info.max, info.default)
        .log(info.log)
        .unit(info.unit)
        .text(&format)
        .enabled(!locked)
        .automated(automated)
        .accent(accent)
        .size(size)
        .width(size)
        .learning(learning)
        .help(&help_text);
    let response = fx_look::knob(ui, spec);
    if automated {
        response.clone().on_hover_text(tr("Automated"));
    }
    let mut change = None;
    if response.changed() {
        change = Some((edited, false));
    }
    if response.drag_stopped() {
        change = Some((edited, true));
    }
    if response.double_clicked() {
        change = Some((edited, true));
    }
    // Right-click: MIDI Learn (visual state until the MIDI agent's mapping lands) and reset.
    let mut midi_learn = false;
    let mut reset = false;
    egui::Popup::context_menu(&response)
        .style(menu_style(ui))
        .show(|ui| {
            ui.set_min_width(180.0);
            ui.label(
                RichText::new(format!("{} · {}", info.name, format(edited)))
                    .size(11.0)
                    .color(dim()),
            );
            if ui
                .button("MIDI Learn")
                .on_hover_text("Then move a knob or fader on your MIDI device.")
                .clicked()
            {
                midi_learn = true;
                ui.close();
            }
            if learning && ui.button("Stop learning").clicked() {
                midi_learn = true;
                ui.close();
            }
            if ui.button("Reset to default").clicked() {
                reset = true;
                ui.close();
            }
        });
    if midi_learn {
        if learning {
            crate::midi_learn::cancel_learn();
        } else {
            crate::midi_learn::begin_learn(ti, slot as u8, param as u8);
        }
    }
    let _ = view;
    if reset {
        change = Some((info.default, true));
    }
    change
}

/// A parameter's value with the units the effect uses (and names for mode switches).
fn param_text(kind: FxKind, info: &ParamInfo, v: f32) -> String {
    if kind == FxKind::Filter && info.name == "Mode" {
        return ["Low Pass", "High Pass", "Band Pass"][(v.round() as usize).min(2)].to_string();
    }
    if kind == FxKind::PultEq {
        if let Some(text) = pult_text(info.name, v) {
            return text;
        }
    }
    if kind == FxKind::PitchCorrection {
        const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        match info.name {
            "Root" => return NOTES[(v.round() as usize).min(11)].to_string(),
            "Scale" => {
                let scales = &prowave_engine::pitch_correct::SCALES;
                return tr(scales[(v.round() as usize).min(scales.len() - 1)].0).to_string();
            }
            "Voice" => {
                let voices = &prowave_engine::pitch_correct::VOICES;
                return tr(voices[(v.round().max(0.0) as usize).min(voices.len() - 1)].0).to_string();
            }
            "Low Latency" => return if v >= 0.5 { "On".into() } else { "Off".into() },
            "Bypass Notes" => {
                let m = v.round().clamp(0.0, 4095.0) as u16;
                let off: Vec<&str> = (0..12).filter(|k| m & (1 << k) != 0).map(|k| NOTES[k]).collect();
                return if off.is_empty() { tr("None").into() } else { off.join(" ") };
            }
            _ => {}
        }
    }
    if matches!(info.name, "Amp" | "Cabinet") {
        return format!("{:.0}", v + 1.0);
    }
    if info.name == "Reverse" {
        return if v >= 0.5 { "On".into() } else { "Off".into() };
    }
    knob_text(info, v)
}

/// Pult EQ's selectors by name (the knob stops at whole positions): the mode, and the frequency
/// of each selector; its dials run 0 to 10 like the hardware's.
fn pult_text(name: &str, v: f32) -> Option<String> {
    use prowave_engine::pult_eq::{atten_freq_hz, high_freq_hz, low_freq_hz, mode_name};
    let hz = |f: f32| {
        if f >= 1000.0 {
            format!("{} kHz", f / 1000.0)
        } else {
            format!("{f} Hz")
        }
    };
    match name {
        "Mode" => Some(tr(mode_name(v)).to_string()),
        "Low Freq" => Some(hz(low_freq_hz(v))),
        "High Freq" => Some(hz(high_freq_hz(v))),
        "Atten Freq" => Some(hz(atten_freq_hz(v))),
        "Input" | "Output" => None,
        _ => Some(format!("{v:.1}")),
    }
}

/// The plot area of the display: `fx_look::panel` has already drawn the panel's gradient and
/// edge behind it, so this only reserves the space and hands the painter to the effect.
fn inset(ui: &mut Ui, add: impl FnOnce(&egui::Painter, Rect)) {
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    add(&ui.painter_at(rect), rect.shrink(1.0));
}

fn graph_grid(g: &egui::Painter, rect: Rect, xs: &[f32], ys: &[f32], color: Color32) {
    for x in xs {
        let x = rect.left() + rect.width() * x;
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, color),
        );
    }
    for y in ys {
        let y = rect.top() + rect.height() * y;
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, color),
        );
    }
}

/// Puts an edited effect and the setting moves of its window into the project (and the
/// automation), and closes the window when it was closed.
#[allow(clippy::too_many_arguments)]
fn finish(
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
    mut edited: Insert,
    edits: Vec<Edit>,
    open: bool,
) {
    let beat = p.position_beats;
    // The plug-in's own undo history records one step per knob gesture. A programmatic change
    // (a preset, an A/B switch, undo itself) arrives with no `edits` and records its own step,
    // so it is not pushed a second time here — which would also wipe the redo stack.
    if !edits.is_empty() {
        let mut view = FxView::load(ctx, ti, slot);
        record_change(&mut view, insert.params, ctx.input(|i| i.time));
        view.store(ctx, ti, slot);
    }
    if edited != insert {
        edited.params = edited.kind.clamp_params(edited.params);
        if ti == crate::mixer::MASTER_STRIP {
            if let Some(i) = p.master_inserts.get_mut(slot) {
                *i = edited;
            }
        } else {
            p.tracks[ti].inserts[slot] = edited;
        }
    }
    if ti == crate::mixer::MASTER_STRIP {
        // No automation lanes on the Stereo Out strip: a knob moves the setting itself.
        if let Some(ins) = p.master_inserts.get_mut(slot) {
            for e in &edits {
                if let Some(info) = ins.kind.params().get(e.param) {
                    if e.value.is_finite() {
                        ins.params[e.param] = e.value.clamp(info.min, info.max);
                    }
                }
            }
        }
        if !open {
            s.mixer.fx_window = None;
        }
        return;
    }
    let playing = p.playing;
    for e in edits {
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: e.param as u8,
        };
        automation::moved(&mut p.tracks[ti], target, e.value);
        if e.ended {
            automation::released(&mut p.tracks[ti], target, beat, playing);
        }
    }
    if !open {
        s.mixer.fx_window = None;
    }
}

/// What a control of the amplifier shows at `beat`: its lane's value while the strip plays
/// one, else the setting the user made.
fn shown(insert: &Insert, track: &Track, slot: usize, param: usize, beat: f64) -> f32 {
    let info = &insert.kind.params()[param];
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: param as u8,
    };
    track
        .auto
        .played(target, beat)
        .map(|n| info.from_norm(n))
        .unwrap_or(insert.params[param])
}

/// A setting under a knob, in its own units.
fn knob_text(info: &ParamInfo, v: f32) -> String {
    if info.unit == "dB" {
        format!("{v:+.1} dB")
    } else if info.unit.is_empty() && info.min >= 0.0 && info.max <= 10.0 {
        format!("{v:.1}")
    } else if info.unit.is_empty() {
        format!("{:.0} %", v * 100.0)
    } else {
        format!("{v:.1} {}", info.unit)
    }
}

/// The Amp Designer's window: the faceplate with its six knobs, the amplifier and cabinet
/// choices and the microphone position. All of it is automatable, like the sliders of the
/// other effects.
fn amp_faceplate(
    ui: &mut Ui,
    insert: &mut Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    edits: &mut Vec<Edit>,
) {
    let model = shown(insert, track, slot, 0, beat).round().clamp(0.0, 4.0) as usize;
    let cab = shown(insert, track, slot, 7, beat).round().clamp(0.0, 3.0) as usize;

    // The amplifier itself: dark tolex, a cream piping and a speaker grille on the right.
    let (rect, _) = ui.allocate_exact_size(vec2(AMP_W, AMP_H), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 7.0, Color32::from_rgb(0x23, 0x21, 0x1e));
    g.rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, Color32::from_gray(0x0c)),
        StrokeKind::Inside,
    );
    g.rect_stroke(
        rect.shrink(4.0),
        5.0,
        Stroke::new(1.0, Color32::from_rgb(0x6d, 0x5f, 0x43)),
        StrokeKind::Inside,
    );
    let cream = Color32::from_rgb(0xf1, 0xe7, 0xcd);
    let dim = Color32::from_rgb(0x9c, 0x8f, 0x74);
    g.text(
        pos2(rect.left() + 18.0, rect.top() + 17.0),
        Align2::LEFT_CENTER,
        "PRO WAVE",
        FontId::proportional(10.0),
        Color32::from_rgb(0xc8, 0xb6, 0x8c),
    );
    g.text(
        pos2(rect.left() + 18.0, rect.top() + 39.0),
        Align2::LEFT_CENTER,
        AMP_MODELS[model],
        FontId::proportional(19.0),
        cream,
    );
    g.text(
        pos2(rect.left() + 18.0, rect.top() + 57.0),
        Align2::LEFT_CENTER,
        AMP_CABS[cab],
        FontId::proportional(10.5),
        dim,
    );

    let grille = Rect::from_min_max(
        pos2(rect.right() - 130.0, rect.top() + 12.0),
        pos2(rect.right() - 12.0, rect.bottom() - 12.0),
    );
    let cloth = g.with_clip_rect(grille);
    cloth.rect_filled(grille, 4.0, Color32::from_rgb(0x3a, 0x32, 0x25));
    let mut x = grille.left() - grille.height();
    while x < grille.right() {
        cloth.line_segment(
            [
                pos2(x, grille.bottom()),
                pos2(x + grille.height(), grille.top()),
            ],
            Stroke::new(1.0, Color32::from_rgb(0x47, 0x3d, 0x2d)),
        );
        x += 5.0;
    }
    let c = grille.center();
    g.circle_filled(c, 40.0, Color32::from_rgb(0x1b, 0x18, 0x13));
    g.circle_stroke(
        c,
        40.0,
        Stroke::new(2.0, Color32::from_rgb(0x5c, 0x50, 0x3a)),
    );
    g.circle_stroke(
        c,
        27.0,
        Stroke::new(1.0, Color32::from_rgb(0x35, 0x2f, 0x24)),
    );
    g.circle_filled(c, 11.0, Color32::from_rgb(0x2a, 0x25, 0x1d));

    // The six knobs: Gain, Bass, Mid, Treble, Presence, Master.
    const KNOBS: [(usize, &str); 6] = [
        (1, "Gain"),
        (2, "Bass"),
        (3, "Mid"),
        (4, "Treble"),
        (5, "Presence"),
        (6, "Master"),
    ];
    for (i, (param, label)) in KNOBS.iter().enumerate() {
        let info = &insert.kind.params()[*param];
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: *param as u8,
        };
        let played = track.auto.played(target, beat);
        let v = shown(insert, track, slot, *param, beat);
        let kc = pos2(rect.left() + 42.0 + i as f32 * 54.0, rect.top() + 104.0);
        g.text(
            pos2(kc.x, rect.top() + 76.0),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(9.5),
            dim,
        );
        g.text(
            pos2(kc.x, rect.top() + 130.0),
            Align2::CENTER_CENTER,
            knob_text(info, v),
            FontId::proportional(9.5),
            cream,
        );
        crate::widgets::draw_knob(&g, kc, 13.0, info.to_norm(v) * 2.0 - 1.0);
        if played.is_none() && automation::editable(track, target) {
            let r = Rect::from_center_size(kc, vec2(32.0, 32.0));
            let resp = ui.interact(
                r,
                ui.scope_id().with(("amp_knob", slot, param)),
                Sense::click_and_drag(),
            );
            if resp.dragged() {
                let n = info.to_norm(v) - resp.drag_delta().y * 0.006;
                edits.push(Edit {
                    param: *param,
                    value: info.from_norm(n),
                    ended: false,
                });
            }
            if resp.drag_stopped() {
                edits.push(Edit {
                    param: *param,
                    value: v,
                    ended: true,
                });
            }
            if resp.double_clicked() {
                edits.push(Edit {
                    param: *param,
                    value: info.default,
                    ended: true,
                });
            }
        }
    }

    // The amplifier and cabinet choices, and where the microphone stands.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let choices = |ui: &mut Ui,
                       param: usize,
                       label: &str,
                       names: &[&'static str],
                       current: usize,
                       edits: &mut Vec<Edit>| {
            ui.label(label);
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: param as u8,
            };
            ui.add_enabled_ui(automation::editable(track, target), |ui| {
                egui::ComboBox::from_id_salt(("amp_choice", slot, param))
                    .width(140.0)
                    .selected_text(names[current])
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            if ui.selectable_label(i == current, *name).clicked() && i != current {
                                edits.push(Edit {
                                    param,
                                    value: i as f32,
                                    ended: true,
                                });
                            }
                        }
                    });
            });
        };
        choices(ui, 0, tr("Amp"), &AMP_MODELS, model, edits);
        ui.add_space(10.0);
        choices(ui, 7, tr("Cabinet"), &AMP_CABS, cab, edits);
        ui.add_space(10.0);
        ui.label(tr("Mic"));
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: 8,
        };
        let mut mic = shown(insert, track, slot, 8, beat);
        let resp = ui.add_enabled(
            automation::editable(track, target),
            egui::Slider::new(&mut mic, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
        );
        if resp.changed() {
            edits.push(Edit {
                param: 8,
                value: mic,
                ended: !resp.dragged(),
            });
        } else if resp.drag_stopped() {
            edits.push(Edit {
                param: 8,
                value: mic,
                ended: true,
            });
        }
        resp.on_hover_text(tr("From the edge of the cone to its centre"));
    });
}

/// Compressor, gate and limiter: the static transfer curve plus live gain reduction.
fn transfer_curve(
    ui: &mut Ui,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    reduction: f32,
    accent: Color32,
) {
    inset(ui, |g, rect| {
        let plot = Rect::from_min_max(
            pos2(rect.left() + 10.0, rect.top() + 12.0),
            pos2(rect.right() - 58.0, rect.bottom() - 12.0),
        );
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            fx_look::tokens::grid(),
        );
        // The unity diagonal, faint.
        g.line_segment(
            [plot.left_bottom(), plot.right_top()],
            Stroke::new(1.0, fx_look::tokens::grid_strong()),
        );
        // A gate's threshold can sit at -80 dB, so it gets the wider scale.
        let span = if kind == FxKind::Gate { 80.0 } else { 60.0 };
        let db_x = |x: f32| plot.left() + ((x.clamp(-span, 0.0) + span) / span) * plot.width();
        let db_y = |y: f32| plot.bottom() - ((y.clamp(-span, 0.0) + span) / span) * plot.height();
        let curve: Vec<Pos2> = (0..=120)
            .map(|i| {
                let x = -span + span * i as f32 / 120.0;
                let y = match kind {
                    FxKind::Compressor => {
                        let threshold = params[0];
                        let ratio = params[1].max(1.0);
                        let makeup = params[4];
                        let y = if x <= threshold {
                            x
                        } else {
                            threshold + (x - threshold) / ratio
                        };
                        y + makeup
                    }
                    FxKind::Gate => {
                        let threshold = params[0];
                        let range = params[1];
                        if x >= threshold {
                            x
                        } else {
                            x + range
                        }
                    }
                    _ => (x + params[0]).min(params[1]),
                };
                pos2(db_x(x), db_y(y))
            })
            .collect();
        g.add(Shape::line(curve, Stroke::new(2.0, accent)));
        // The threshold (dynamics) or ceiling (limiter) that shapes the curve.
        match kind {
            FxKind::Compressor | FxKind::Gate => {
                let threshold = params[0].clamp(-span, 0.0);
                let x = db_x(threshold);
                g.line_segment(
                    [pos2(x, plot.top()), pos2(x, plot.bottom())],
                    Stroke::new(1.0, accent.gamma_multiply(0.35)),
                );
                g.text(
                    pos2(x + 3.0, plot.top() + 2.0),
                    Align2::LEFT_TOP,
                    format!("{threshold:.0} dB"),
                    FontId::monospace(8.0),
                    accent,
                );
            }
            _ => {
                let ceiling = params[1].clamp(-span, 0.0);
                let y = db_y(ceiling);
                g.line_segment(
                    [pos2(plot.left(), y), pos2(plot.right(), y)],
                    Stroke::new(1.0, accent.gamma_multiply(0.35)),
                );
                g.text(
                    pos2(plot.right() - 2.0, y - 2.0),
                    Align2::RIGHT_BOTTOM,
                    format!("{ceiling:.1} dB"),
                    FontId::monospace(8.0),
                    accent,
                );
            }
        }
        // The live gain-reduction meter on the right.
        let meter = Rect::from_min_max(
            pos2(rect.right() - 34.0, plot.top()),
            pos2(rect.right() - 18.0, plot.bottom()),
        );
        g.rect_filled(meter, CornerRadius::same(2), Color32::from_gray(0x0c));
        let amount = fx_look::GrBallistics::fraction(reduction);
        let fill = Rect::from_min_max(
            pos2(meter.left(), meter.top()),
            pos2(meter.right(), meter.top() + meter.height() * amount),
        );
        g.rect_filled(fill, CornerRadius::same(2), fx_look::tokens::reduction());
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            trf(
                "Gain Reduction: {} dB",
                &[&format!("{:.1}", gr_face_db(reduction))],
            ),
            FontId::monospace(8.5),
            accent,
        );
        g.text(
            pos2(plot.left(), plot.top() - 10.0),
            Align2::LEFT_BOTTOM,
            "IN",
            FontId::monospace(8.5),
            faint(),
        );
        g.text(
            pos2(plot.right(), plot.top() - 10.0),
            Align2::RIGHT_BOTTOM,
            "OUT",
            FontId::monospace(8.5),
            faint(),
        );
    });
}

/// One band of the Multi-Band Compressor, in the engine's parameter order.
struct MultiBandSpec {
    /// The engine parameter indices of the band's threshold, ratio and output gain.
    threshold: usize,
    ratio: usize,
    gain: usize,
    /// The engine parameter index of the band's Mute switch (0: passing, 1: silenced).
    mute: usize,
    /// The engine parameter index of the band's Solo switch: a soloed band plays at unity and
    /// the other two are silenced.
    solo: usize,
    /// The band's colour in the design system's six-band palette.
    colour: usize,
}

/// The engine's three bands (see `MULTICOMP_PARAMS` in `prowave-engine/src/fx.rs`).
const MULTI_BANDS: [MultiBandSpec; 3] = [
    MultiBandSpec {
        threshold: 0,
        ratio: 1,
        gain: 2,
        mute: prowave_engine::MULTICOMP_MUTE,
        solo: prowave_engine::MULTICOMP_SOLO,
        colour: 0,
    },
    MultiBandSpec {
        threshold: 4,
        ratio: 5,
        gain: 6,
        mute: prowave_engine::MULTICOMP_MUTE + 1,
        solo: prowave_engine::MULTICOMP_SOLO + 1,
        colour: 3,
    },
    MultiBandSpec {
        threshold: 8,
        ratio: 9,
        gain: 10,
        mute: prowave_engine::MULTICOMP_MUTE + 2,
        solo: prowave_engine::MULTICOMP_SOLO + 2,
        colour: 4,
    },
];
/// A band's name, translated where it is drawn. The literals must stay visible to the i18n
/// scan, which is why this is a match and not a table field.
fn multi_band_name(i: usize) -> &'static str {
    match i {
        0 => tr("Low"),
        1 => tr("Mid"),
        _ => tr("High"),
    }
}

/// The two crossover parameters (low/mid, mid/high).
const MULTI_LOW_MID: usize = 3;
const MULTI_MID_HIGH: usize = 7;
/// The one attack and one release the engine has, shared by all three bands.
const MULTI_ATTACK: usize = 11;
const MULTI_RELEASE: usize = 12;
/// The height of the Pro-MB style band panel at the bottom of the window.
const MULTICOMP_PANEL_H: f32 = 190.0;
/// The display's threshold axis: 0 dB at the top of the band area, -60 dB at the bottom.
const MULTI_THRESHOLD_SPAN: f32 = 60.0;
/// The gain reduction at which a band's GR bar fills the region.
const MULTI_GR_FULL_DB: f32 = 24.0;
/// The height of the band header strip at the top of the display.
const MULTI_HEADER_H: f32 = 30.0;
/// The height of the two self-explaining hint lines at the bottom of the display.
const MULTI_HINT_H: f32 = 44.0;

/// Where the Multi-Band Compressor's plot and its band region sit inside a window. Shared by the
/// display and its layout test, so a change to one cannot leave the other measuring the old
/// rectangle.
fn multicomp_geometry(win: Rect) -> (Rect, Rect) {
    let display = display_rect(win);
    let panel_top = win.bottom() - fx_look::BOTTOM_BAR_H - MULTICOMP_PANEL_H;
    let plot = Rect::from_min_max(
        pos2(display.left() + 14.0, display.top() + 8.0),
        pos2(display.right() - 14.0, panel_top - 8.0),
    );
    // The three regions and nodes live between the band headers and the hint lines.
    let region = Rect::from_min_max(
        pos2(plot.left(), plot.top() + MULTI_HEADER_H),
        pos2(plot.right(), plot.bottom() - MULTI_HINT_H),
    );
    (plot, region)
}

/// Where band `i`'s S (solo) and M (mute) chips sit in the display's header, from the band's
/// left and right edges: shared by the drawing and its test, so a click lands on the chip that
/// is drawn.
fn multi_sm_rects(plot: Rect, left: f32, right: f32) -> [Rect; 2] {
    let head = Rect::from_min_max(
        pos2(left, plot.top()),
        pos2(right.max(left + 1.0), plot.top() + MULTI_HEADER_H - 4.0),
    );
    let mut x = head.right() - 44.0;
    std::array::from_fn(|_| {
        let chip = Rect::from_min_size(pos2(x, head.center().y - 8.0), vec2(18.0, 16.0));
        x += 22.0;
        chip
    })
}

/// The frequency span of a band, from the two crossovers (band 0 starts at 20 Hz, band 2 ends at
/// 20 kHz): the read-out under the band name in the panel.
fn multi_band_range(sel: usize, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> (f32, f32) {
    let low_mid = params[MULTI_LOW_MID].clamp(DISPLAY_LOW_HZ, DISPLAY_HIGH_HZ);
    let mid_high = params[MULTI_MID_HIGH].clamp(low_mid, DISPLAY_HIGH_HZ);
    match sel {
        0 => (DISPLAY_LOW_HZ, low_mid),
        1 => (low_mid, mid_high),
        _ => (mid_high, DISPLAY_HIGH_HZ),
    }
}

/// The Multi-Band Compressor's display, after Pro-MB's `Multipressor-2` board: the three bands
/// are tinted regions across a 20 Hz–20 kHz log axis, the white crossover handles are draggable,
/// each band has a node whose height is its threshold, a GR bar hangs from the top of the
/// region, the band header names the band and its threshold and carries its Solo and Mute
/// switches, and the engine's three fixed bands mean the controls Pro-MB has and this engine
/// does not (a fourth band, per-band power, expand) are drawn disabled with the reason on
/// hover.
#[allow(clippy::too_many_arguments)]
fn multi_display(
    ui: &mut Ui,
    win: Rect,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let kind = insert.kind;
    let params = kind.clamp_params(insert.params);
    let infos = kind.params();
    let painter = &ui.painter_at(win);
    let (plot, region) = multicomp_geometry(win);
    let low_mid = params[MULTI_LOW_MID].clamp(50.0, 2000.0);
    let mid_high = params[MULTI_MID_HIGH].clamp(1000.0, 12000.0);
    let x_of = |hz: f32| x_of_hz(hz, plot);
    let hz_of = |x: f32| hz_of_x(x, plot);
    // The crossover lines never cross each other on screen even while a drag has them close.
    let x_lm = x_of(low_mid);
    let x_mh = x_of(mid_high).max(x_lm + 24.0).min(plot.right() - 24.0);
    let splits = [region.left(), x_lm, x_mh.max(x_lm + 24.0), region.right()];
    let y_of_db = |db: f32| {
        region.top()
            + (-db).clamp(0.0, MULTI_THRESHOLD_SPAN) / MULTI_THRESHOLD_SPAN * region.height()
    };
    let sel = view.selected_band.unwrap_or(0).min(MULTI_BANDS.len() - 1);

    // -----------------------------------------------------------------------------------
    // Background: the analyzer's input spectrum, then the frequency and threshold grids.
    // -----------------------------------------------------------------------------------
    painter.rect_filled(plot, CornerRadius::same(6), Color32::from_black_alpha(70));
    // Pro-MB's display is the spectrum first: the bands are tinted regions sitting over a live
    // analyzer, not over an empty grid. The same mapping, tilt, range and release speed as the
    // EQ feed it (one `smoothed_analyzer` pass serves every effect window), so what is drawn
    // here is the identical curve the Channel EQ shows.
    if view.analyzer_pre {
        if let Some(pre) = live.pre.as_ref() {
            spectrum_fill_mapped(
                painter,
                region,
                pre,
                fx_look::tokens::level().gamma_multiply(0.20),
                &|db, hz| analyzer_y(db, hz, region),
            );
            spectrum_line_mapped(
                painter,
                region,
                pre,
                1.6,
                fx_look::tokens::level(),
                &|db, hz| analyzer_y(db, hz, region),
            );
        }
    }
    const FREQS: [(f32, &str, bool); 10] = [
        (20.0, "20", false),
        (50.0, "50", false),
        (100.0, "100", true),
        (200.0, "200", false),
        (500.0, "500", false),
        (1_000.0, "1k", true),
        (2_000.0, "2k", false),
        (5_000.0, "5k", false),
        (10_000.0, "10k", true),
        (20_000.0, "20k", false),
    ];
    for (hz, label, strong) in FREQS {
        let x = x_of(hz);
        painter.line_segment(
            [pos2(x, region.top()), pos2(x, region.bottom())],
            Stroke::new(
                1.0,
                if strong {
                    fx_look::tokens::grid_strong()
                } else {
                    fx_look::tokens::grid()
                },
            ),
        );
        if hz > 20.0 && hz < 20_000.0 {
            // Inside the region's bottom edge, so the hint lines underneath have the whole
            // strip below the display and the two never share a line.
            painter.text(
                pos2(x + 4.0, region.bottom() - 3.0),
                Align2::LEFT_BOTTOM,
                label,
                FontId::monospace(9.0),
                faint(),
            );
        }
    }
    for db in [-0.0f32, -10.0, -20.0, -30.0, -40.0, -50.0, -60.0] {
        let y = y_of_db(db);
        painter.line_segment(
            [pos2(region.left(), y), pos2(region.right(), y)],
            Stroke::new(
                1.0,
                if db == 0.0 {
                    fx_look::tokens::grid_strong()
                } else {
                    fx_look::tokens::grid()
                },
            ),
        );
        painter.text(
            pos2(region.left() + 4.0, y + 1.0),
            Align2::LEFT_TOP,
            format!("{db:.0}"),
            FontId::monospace(8.0),
            faint(),
        );
    }

    // -----------------------------------------------------------------------------------
    // The bands: tinted region, header strip, node (threshold) and GR bar.
    // -----------------------------------------------------------------------------------
    for (i, spec) in MULTI_BANDS.iter().enumerate() {
        let a = splits[i];
        let b = splits[i + 1].max(a + 1.0);
        let band_rect = Rect::from_min_max(pos2(a, region.top()), pos2(b, region.bottom()));
        let colour = fx_look::tokens::bands(spec.colour);
        painter.rect_filled(
            band_rect.shrink2(vec2(1.0, 0.0)),
            CornerRadius::same(4),
            colour.gamma_multiply(0.10),
        );
        if i == sel {
            painter.rect_stroke(
                band_rect.shrink2(vec2(1.0, 0.0)),
                CornerRadius::same(4),
                Stroke::new(1.2, accent.gamma_multiply(0.75)),
                StrokeKind::Inside,
            );
        }
        // Header strip: the band's name and its threshold, with the Solo and Mute switches.
        let head = Rect::from_min_max(
            pos2(a, plot.top()),
            pos2(b, plot.top() + MULTI_HEADER_H - 4.0),
        );
        painter.rect_filled(head, CornerRadius::same(4), colour.gamma_multiply(0.55));
        let threshold = params[spec.threshold];
        fx_look::tracked_text(
            painter,
            pos2(head.left() + 10.0, head.center().y),
            &format!("{}  {:.1} dB", multi_band_name(i).to_uppercase(), threshold),
            FontId::proportional(9.5),
            Color32::from_rgb(0x0e, 0x11, 0x18),
            fx_look::SECTION_TRACKING,
            fx_look::TrackAlign::Left,
        );
        let chips = multi_sm_rects(plot, a, b);
        // Clicking anywhere in the region edits that band in the panel below. Registered
        // before the chips so a click on a chip reaches the chip (egui gives the topmost,
        // i.e. most recently added, widget the pointer).
        let click = ui.interact(
            band_rect,
            ui.make_persistent_id(("fx_multi_band", i, slot)),
            Sense::click(),
        );
        if click.clicked() {
            view.selected_band = Some(i);
        }
        click.on_hover_text(trf(
            "Band {} ({}): {} dB threshold, {}:1, {} dB output.",
            &[
                &(i + 1),
                &multi_band_name(i),
                &format!("{threshold:.1}"),
                &format!("{:.1}", params[spec.ratio]),
                &format!("{:.1}", params[spec.gain]),
            ],
        ));
        // The two working switches Pro-MB has on its band headers: S solos the band at unity
        // and silences the others, M silences this band. Both are engine parameters, so they
        // automate and save like every other setting.
        for (chip, label, param, why) in [
            (
                chips[0],
                "S",
                spec.solo,
                tr("Solo: turns every other band off."),
            ),
            (chips[1], "M", spec.mute, tr("Mute")),
        ] {
            let lit = params[param] >= 0.5;
            let resp = ui.interact(
                chip,
                ui.make_persistent_id(("fx_multi_sm", i, label, slot)),
                Sense::click(),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            painter.rect_filled(
                chip,
                CornerRadius::same(4),
                if lit {
                    Color32::from_rgba_unmultiplied(236, 242, 252, 240)
                } else {
                    Color32::from_rgba_unmultiplied(10, 13, 19, 90)
                },
            );
            fx_look::mono_text(
                painter,
                chip.center(),
                label,
                9.0,
                if lit {
                    Color32::from_rgb(0x0e, 0x11, 0x18)
                } else {
                    Color32::from_rgba_unmultiplied(14, 17, 24, 150)
                },
                fx_look::TrackAlign::Center,
            );
            if resp.clicked() {
                record_change(view, insert.params, ui.ctx().input(|i| i.time));
                edits.push(Edit {
                    param,
                    value: if lit { 0.0 } else { 1.0 },
                    ended: true,
                });
            }
            resp.on_hover_text(why);
        }
        // The node: its height is the band's threshold; dragging it up or down sets it.
        let node = pos2((a + b) / 2.0, y_of_db(threshold));
        let node_resp = ui.interact(
            Rect::from_center_size(node, vec2(30.0, 30.0)),
            ui.make_persistent_id(("fx_multi_node", i, slot)),
            Sense::drag(),
        );
        if node_resp.hovered() || node_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if node_resp.dragged() {
            if let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let db = (-(pos.y - region.top()) / region.height() * MULTI_THRESHOLD_SPAN)
                    .clamp(infos[spec.threshold].min, infos[spec.threshold].max);
                view.selected_band = Some(i);
                edits.push(Edit {
                    param: spec.threshold,
                    value: db,
                    ended: false,
                });
            }
        }
        if node_resp.drag_stopped() {
            if let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let db = (-(pos.y - region.top()) / region.height() * MULTI_THRESHOLD_SPAN)
                    .clamp(infos[spec.threshold].min, infos[spec.threshold].max);
                edits.push(Edit {
                    param: spec.threshold,
                    value: db,
                    ended: true,
                });
            }
        }
        painter.circle_filled(node, 10.0, colour.gamma_multiply(0.25));
        painter.circle_filled(node, 7.0, colour);
        painter.circle_stroke(
            node,
            7.0,
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 200)),
        );
        if i == sel {
            painter.circle_stroke(node, 11.0, Stroke::new(1.0, accent));
        }
        // The band's GR bar, hanging from the top of the region.
        let gr = live
            .history
            .as_ref()
            .map_or(0.0, |h| h.multicomp_reduction()[i]);
        let bar = Rect::from_min_size(
            pos2(b - 15.0, region.top() + 2.0),
            vec2(9.0, region.height() - 4.0),
        );
        painter.rect_filled(bar, CornerRadius::same(3), Color32::from_black_alpha(80));
        let fill_h = (gr / MULTI_GR_FULL_DB).clamp(0.0, 1.0) * bar.height();
        painter.rect_filled(
            Rect::from_min_size(bar.min, vec2(bar.width(), fill_h)),
            CornerRadius::same(3),
            colour,
        );
        if gr > 0.05 {
            // Right-aligned to the bar, so the number of the last band's bar stays inside the
            // band instead of crossing the display's edge.
            fx_look::mono_text(
                painter,
                pos2(bar.right(), region.top() + fill_h + 10.0),
                &format!("-{gr:.1}"),
                8.5,
                colour,
                fx_look::TrackAlign::Right,
            );
        }
    }

    // -----------------------------------------------------------------------------------
    // The crossover handles: white vertical pills between the bands, dragged left/right.
    // -----------------------------------------------------------------------------------
    for (param, x, why) in [
        (
            MULTI_LOW_MID,
            x_lm,
            tr("Drag to move the low/mid split (50 Hz – 2 kHz)."),
        ),
        (
            MULTI_MID_HIGH,
            x_mh,
            tr("Drag to move the mid/high split (1 – 12 kHz)."),
        ),
    ] {
        let handle = Rect::from_center_size(
            pos2(x, region.center().y),
            vec2(12.0, (region.height() * 0.42).clamp(40.0, 120.0)),
        );
        let resp = ui.interact(
            handle.expand2(vec2(4.0, 0.0)),
            ui.make_persistent_id(("fx_multi_xover", param, slot)),
            Sense::drag(),
        );
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let lit = resp.hovered() || resp.dragged();
        painter.rect_filled(
            handle,
            CornerRadius::same(6),
            if lit {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 220)
            },
        );
        painter.rect_stroke(
            handle,
            CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90)),
            StrokeKind::Inside,
        );
        if resp.dragged() {
            if let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let hz = hz_of(pos.x).clamp(infos[param].min, infos[param].max);
                edits.push(Edit {
                    param,
                    value: hz,
                    ended: false,
                });
            }
        }
        if resp.drag_stopped() {
            if let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let hz = hz_of(pos.x).clamp(infos[param].min, infos[param].max);
                edits.push(Edit {
                    param,
                    value: hz,
                    ended: true,
                });
            }
        }
        resp.on_hover_text(why);
    }

    // -----------------------------------------------------------------------------------
    // The two lines that make the picture explain itself, and the disabled add-band control.
    // -----------------------------------------------------------------------------------
    fx_look::label_text(
        painter,
        pos2(plot.left() + 2.0, plot.bottom() - MULTI_HINT_H + 10.0),
        tr("The tinted regions are the three bands. Drag a white crossover handle to move a split, drag a band's node to set its threshold, click a band to edit it."),
        fx_look::tokens::label(),
        fx_look::TrackAlign::Left,
    );
    fx_look::label_text(
        painter,
        pos2(plot.left() + 2.0, plot.bottom() - MULTI_HINT_H + 26.0),
        tr("One attack and one release are shared by all three bands."),
        fx_look::tokens::faint(),
        fx_look::TrackAlign::Left,
    );
    let add = Rect::from_min_size(
        pos2(plot.right() - 96.0, plot.bottom() - MULTI_HINT_H + 8.0),
        vec2(92.0, 26.0),
    );
    let add_resp = ui.interact(
        add,
        ui.make_persistent_id(("fx_multi_add", slot)),
        Sense::hover(),
    );
    painter.rect_filled(
        add,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        Color32::from_rgba_unmultiplied(255, 255, 255, 8),
    );
    painter.rect_stroke(
        add,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        Stroke::new(1.0, fx_look::tokens::edge()),
        StrokeKind::Inside,
    );
    fx_look::label_text(
        painter,
        add.center(),
        tr("+ Band"),
        fx_look::tokens::faint(),
        fx_look::TrackAlign::Center,
    );
    add_resp.on_hover_text(tr(
        "A fourth band needs a new crossover design; the engine has three fixed bands.",
    ));

    let _ = track;
    let _ = beat;
}

/// The Multi-Band Compressor's Pro-MB band panel: the selected band's threshold, ratio and
/// output, the shared attack and release, the crossover read-outs and the Auto Gain switch.
/// Everything the engine cannot do (per-band power, expand, range, knee, lookahead, a side
/// chain and advanced settings) is drawn disabled with the reason on hover. The band Solo and
/// Mute switches sit on the band headers in the display, where Pro-MB has them.
#[allow(clippy::too_many_arguments)]
fn multicomp_panel(
    ui: &mut Ui,
    win: Rect,
    insert: &mut Insert,
    track: &Track,
    ti: usize,
    slot: usize,
    beat: f64,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    let infos = insert.kind.params();
    let params = insert.kind.clamp_params(insert.params);
    let sel = view.selected_band.unwrap_or(0).min(MULTI_BANDS.len() - 1);
    let band = &MULTI_BANDS[sel];
    let panel = Rect::from_min_max(
        pos2(
            win.left() + fx_look::CONTROL_PANEL_SIDE,
            win.bottom() - fx_look::BOTTOM_BAR_H - MULTICOMP_PANEL_H,
        ),
        pos2(
            win.right() - fx_look::CONTROL_PANEL_SIDE,
            win.bottom() - fx_look::BOTTOM_BAR_H,
        ),
    );
    let painter = &ui.painter_at(win);
    fx_look::glass(painter, panel, fx_look::RADIUS_PANEL);

    // Row 1: the band's power (disabled: no per-band power in the engine), its name, the
    // Compress/Expand pair (Expand disabled), the Advanced/Side-chain stubs (disabled), and the
    // Auto Gain switch on the right.
    let row1 = panel.top() + 8.0;
    let power = Rect::from_min_size(pos2(panel.left() + 18.0, row1), vec2(30.0, 24.0));
    let power_resp = ui.interact(
        power,
        ui.make_persistent_id(("fx_multi_power", slot)),
        Sense::hover(),
    );
    painter.circle_filled(
        power.center(),
        9.0,
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
    );
    painter.circle_stroke(
        power.center(),
        9.0,
        Stroke::new(1.4, fx_look::tokens::faint()),
    );
    painter.line_segment(
        [
            pos2(power.center().x, power.center().y - 6.0),
            pos2(power.center().x, power.center().y + 1.0),
        ],
        Stroke::new(1.4, fx_look::tokens::faint()),
    );
    power_resp.on_hover_text(tr("Per-band power is not in the engine yet."));

    fx_look::tracked_text(
        painter,
        pos2(panel.left() + 60.0, row1 + 12.0),
        &trf("Band {} · {}", &[&(sel + 1), &multi_band_name(sel)]),
        FontId::proportional(10.5),
        fx_look::tokens::text(),
        fx_look::SECTION_TRACKING,
        fx_look::TrackAlign::Left,
    );
    // The band's own frequency span, so the panel says which part of the spectrum the knobs
    // are editing (the engine's crossovers own these two numbers).
    let (f0, f1) = multi_band_range(sel, &params);
    fx_look::label_text(
        painter,
        pos2(panel.left() + 60.0, row1 + 30.0),
        &format!("{} – {}", hz_text(f0), hz_text(f1)),
        fx_look::tokens::faint(),
        fx_look::TrackAlign::Left,
    );

    // Compress (lit, the engine only compresses) and Expand (disabled).
    let seg = Rect::from_min_size(pos2(panel.left() + 224.0, row1), vec2(158.0, 24.0));
    painter.rect_filled(
        seg,
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(0, 0, 0, 70),
    );
    let comp = Rect::from_min_size(seg.min + vec2(2.0, 2.0), vec2(80.0, 20.0));
    let expd = Rect::from_min_size(pos2(seg.left() + 82.0, seg.top() + 2.0), vec2(74.0, 20.0));
    painter.rect_filled(
        comp,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(91, 155, 255, 60),
    );
    painter.rect_stroke(
        comp,
        CornerRadius::same(6),
        Stroke::new(1.0, accent.gamma_multiply(0.7)),
        StrokeKind::Inside,
    );
    fx_look::label_text(
        painter,
        comp.center(),
        tr("Compress"),
        fx_look::tokens::text(),
        fx_look::TrackAlign::Center,
    );
    let exp_resp = ui.interact(
        expd,
        ui.make_persistent_id(("fx_multi_expand", slot)),
        Sense::hover(),
    );
    fx_look::label_text(
        painter,
        expd.center(),
        tr("Expand"),
        fx_look::tokens::faint(),
        fx_look::TrackAlign::Center,
    );
    exp_resp.on_hover_text(tr(
        "Expand is not in the engine yet: each band only compresses.",
    ));

    // Advanced and Side chain: Pro-MB has them, this engine does not.
    let mut stub_x = seg.right() + 12.0;
    for (label, why) in [
        (
            tr("Advanced"),
            tr("The engine has no advanced multi-band settings yet."),
        ),
        (
            tr("Side chain"),
            tr("Side-chain input is not in the engine yet."),
        ),
    ] {
        let rect = Rect::from_min_size(pos2(stub_x, row1 + 1.0), vec2(86.0, 22.0));
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_multi_stub", label, slot)),
            Sense::hover(),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(255, 255, 255, 8),
        );
        fx_look::label_text(
            painter,
            rect.center(),
            label,
            fx_look::tokens::faint(),
            fx_look::TrackAlign::Center,
        );
        resp.on_hover_text(why);
        stub_x += 94.0;
    }

    // Auto Gain, top right.
    let auto_rect = Rect::from_min_size(
        pos2(panel.right() - 196.0, row1 - 1.0),
        egui::vec2(190.0, 24.0),
    );
    if let Some(edit) = auto_gain_widget(ui, auto_rect, insert, track, beat, ti, slot, live) {
        edits.push(edit);
    }

    // Row 2: the disabled Pro-MB sliders (range, knee, lookahead) with their crossovers named.
    let row2 = panel.top() + 54.0;
    let mut disabled_x = panel.left() + 18.0;
    for (label, why) in [
        (
            "RANGE",
            tr("Range, knee and lookahead are not in the engine yet."),
        ),
        (
            "KNEE",
            tr("Range, knee and lookahead are not in the engine yet."),
        ),
        (
            "LOOKAHEAD",
            tr("Range, knee and lookahead are not in the engine yet."),
        ),
    ] {
        let rect = Rect::from_min_size(pos2(disabled_x, row2), vec2(108.0, 22.0));
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_multi_disabled", label, slot)),
            Sense::hover(),
        );
        let track_rect = Rect::from_min_size(
            pos2(rect.left(), rect.top() + 11.0),
            vec2(rect.width(), 8.0),
        );
        painter.rect_filled(
            track_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(0, 0, 0, 80),
        );
        painter.rect_filled(
            Rect::from_min_size(track_rect.min, vec2(3.0, 8.0)),
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        );
        painter.text(
            pos2(rect.left() + 2.0, rect.top() - 1.0),
            Align2::LEFT_BOTTOM,
            label,
            FontId::proportional(8.0),
            fx_look::tokens::faint(),
        );
        resp.on_hover_text(why);
        disabled_x += 120.0;
    }
    // The crossover read-outs: where the band regions split (the white handles move them).
    fx_look::label_text(
        painter,
        pos2(panel.left() + 430.0, row2 + 11.0),
        &trf(
            "X-OVERS {} · {}",
            &[
                &hz_text(params[MULTI_LOW_MID]),
                &hz_text(params[MULTI_MID_HIGH]),
            ],
        ),
        fx_look::tokens::label(),
        fx_look::TrackAlign::Left,
    );

    // Row 3: the selected band's threshold, ratio and output; then the shared attack/release.
    let size = fx_look::KNOB_SIZE;
    let gap = 10.0;
    let row_h = size + 27.0;
    let knobs: [(usize, Option<&'static str>); 5] = [
        (band.threshold, None),
        (band.ratio, None),
        (band.gain, Some("Output")),
        (MULTI_ATTACK, None),
        (MULTI_RELEASE, None),
    ];
    let width = knobs.len() as f32 * size + (knobs.len() - 1) as f32 * gap;
    let left = panel.center().x - width / 2.0;
    let top = panel.bottom() - 8.0 - row_h;
    for (i, (k, rename)) in knobs.iter().enumerate() {
        let info = &infos[*k];
        let mut renamed;
        let info = if let Some(name) = rename {
            renamed = *info;
            renamed.name = name;
            &renamed
        } else {
            info
        };
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: *k as u8,
        };
        let played = track.auto.played(target, beat);
        let value = played
            .map(|n| info.from_norm(n))
            .unwrap_or(insert.params[*k]);
        let locked = played.is_some() || !automation::editable(track, target);
        let automated = !track.auto.lane(target).is_empty();
        let cell = Rect::from_min_size(
            pos2(left + i as f32 * (size + gap), top),
            egui::vec2(size, row_h),
        );
        let mut knob_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cell)
                .layout(Layout::top_down(Align::Center))
                .id_salt(("fx_multi_knob", slot, *k)),
        );
        let change = param_knob(
            &mut knob_ui,
            info,
            value,
            locked,
            automated,
            accent,
            FxKind::MultiComp,
            None,
            size,
            *k,
            ti,
            slot,
            view,
        );
        if let Some((value, ended)) = change {
            edits.push(Edit {
                param: *k,
                value,
                ended,
            });
        }
    }
}

/// The delay line: taps at multiples of the delay, with feedback fading them out.
/// The delay display's readout: the note division and the resulting time while Sync is on, the
/// free time in milliseconds otherwise, then the feedback. Pure, so the tempo behaviour is
/// tested without a window.
fn delay_readout(params: &[f32; prowave_engine::MAX_FX_PARAMS], bpm: f32) -> String {
    let time = delay_time_ms(params, bpm);
    let feedback = params[1].clamp(0.0, 0.95);
    if params[5] >= 0.5 {
        let division = (params[6].round() as usize).min(DELAY_DIVISION_NAMES.len() - 1);
        format!(
            "{} · {:.0} ms · fb {:.0}%",
            DELAY_DIVISION_NAMES[division],
            time,
            feedback * 100.0
        )
    } else {
        format!("{:.0} ms · fb {:.0}%", time, feedback * 100.0)
    }
}

// ---------------------------------------------------------------------------------------------
// The time-based effects' displays: the Tape Delay echo field, the Chorus voice field and the
// Phaser's sweeping response. All three animate with the modulation the audio thread publishes
// (see the engine's `AnalyzerTap::push_motion`), at the display's clock, never per-frame steps.
// ---------------------------------------------------------------------------------------------

/// `color` at `a` of its alpha (0..1).
fn faint_alpha(color: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * a.clamp(0.0, 1.0)) as u8,
    )
}

/// A point on the cubic Bézier the motion mockups use for a travel path: it leaves `from`
/// horizontally and arrives at `to` horizontally.
fn travel_point(from: Pos2, to: Pos2, t: f32) -> Pos2 {
    let dx = to.x - from.x;
    let c1 = pos2(from.x + dx * 0.55, from.y);
    let c2 = pos2(to.x - dx * 0.55, to.y);
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    pos2(
        a * from.x + b * c1.x + c * c2.x + d * to.x,
        a * from.y + b * c1.y + c * c2.y + d * to.y,
    )
}

/// A solid travel path, sampled along the mockup's curve (no per-frame allocation beyond the
/// painter's own shapes).
fn travel_path(painter: &egui::Painter, from: Pos2, to: Pos2, stroke: Stroke) {
    let dx = to.x - from.x;
    if dx.abs() < 4.0 {
        painter.line_segment([from, to], stroke);
        return;
    }
    let mut points: Vec<Pos2> = Vec::with_capacity(21);
    for i in 0..=20 {
        points.push(travel_point(from, to, i as f32 / 20.0));
    }
    painter.add(Shape::line(points, stroke));
}

/// The same path, dashed: the travel of echoes the now line has not reached yet.
fn dashed_travel_path(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    let dx = to.x - from.x;
    if dx.abs() < 4.0 {
        dashed_line(painter, [from, to], dash, gap, stroke.color, stroke.width);
        return;
    }
    let mut previous = from;
    let mut travelled = 0.0f32;
    for i in 1..=40 {
        let point = travel_point(from, to, i as f32 / 40.0);
        let step = (point - previous).length();
        if travelled.rem_euclid(dash + gap) < dash {
            painter.line_segment([previous, point], stroke);
        }
        travelled += step;
        previous = point;
    }
}

/// One echo (or the dry tap) in the Tape Delay field: a soft bloom, a ring and a bright core,
/// at `brightness` 0..1.
fn echo_node(painter: &egui::Painter, at: Pos2, radius: f32, color: Color32, brightness: f32) {
    let b = brightness.clamp(0.0, 1.2);
    painter.circle_filled(at, radius * 1.9, faint_alpha(color, 0.10 * b));
    painter.circle_stroke(
        at,
        radius * 1.15,
        Stroke::new(1.3, faint_alpha(color, 0.42 * b)),
    );
    painter.circle_filled(at, radius * 0.72, faint_alpha(color, 0.88 * b));
    painter.circle_filled(
        at,
        radius * 0.30,
        faint_alpha(Color32::WHITE, 0.65 * b.min(1.0)),
    );
}

/// A linear level in dBFS as the echo field's brightness: -60 dB is dim, 0 dB is full.
fn echo_brightness(db: f32) -> f32 {
    if !db.is_finite() {
        // Not reached yet: the mockups draw those echoes at half strength, over dashed paths.
        return 0.35;
    }
    (0.22 + 0.85 * ((db + 60.0) / 60.0).clamp(0.0, 1.0)).clamp(0.18, 1.1)
}

/// The delay display: the Tape Delay's echo field.
///
/// x is time since the now line's origin (0–2 s), y is the stereo position (L / C / R lanes).
/// The L tap (cyan) and R tap (orange) sit at the smoothed time the audio thread is really
/// playing, in the lanes the engine sends them to; echo k sits at k × that time and, with
/// ping-pong on, swaps sides every repeat. Radius follows the feedback (3 + 7·fb^(k−1) px) and
/// brightness is the level measured on that side when the now line crossed it (50 % while the
/// line has not reached an echo, dashed travel paths). The line restarts at every onset the
/// tap reports (-30 dBFS, 80 ms hold) and wraps after 2 s; at rest (1.5 s without signal) the
/// field dims to 35 % over 600 ms and the window stops asking for repaints. When Sync is on the
/// nodes re-time with the tempo, because the published time is the glided one the ears hear.
#[allow(clippy::too_many_arguments)]
fn delay_panel(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    bpm: f32,
    slot: usize,
    insert: &Insert,
    accent: Color32,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
    edits: &mut Vec<Edit>,
) {
    use fx_look::analysis::MotionKind;

    let sync = params[5] >= 0.5;
    let division = (params[6].round() as usize).min(DELAY_DIVISION_NAMES.len() - 1);
    let param_ms = delay_time_ms(params, bpm).max(1.0);
    let param_feedback = params[1].clamp(0.0, 0.95);
    let param_ping = params[3] >= 0.5;

    // The effect's real state, as the audio thread publishes it; the parameters are the fall
    // back for the first frame (or a strip whose tap has not run yet).
    let motion = live.motion.as_ref().filter(|m| m.kind == MotionKind::Delay);
    let running = motion.is_none_or(|m| m.active) && !insert.bypass;
    let time = motion
        .map(|m| m.delay_ms[0])
        .filter(|ms| ms.is_finite() && *ms > 1.0)
        .unwrap_or(param_ms);
    let feedback = motion
        .map_or(param_feedback, |m| m.feedback)
        .clamp(0.0, 0.95);
    let ping = motion.map_or(param_ping, |m| m.ping_pong >= 0.5);
    let levels = motion.map_or([-120.0f32; 2], |m| m.level_db);
    let input_db = motion.map_or(-120.0, |m| m.input_db);

    let (full, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    // The Sync controls keep a strip at the bottom of the display, as before.
    let controls_h = 84.0;
    let strip = Rect::from_min_max(
        pos2(
            full.left(),
            (full.bottom() - controls_h).max(full.top() + 70.0),
        ),
        full.max,
    );
    let panel = Rect::from_min_max(full.min, pos2(full.right(), strip.top() - 6.0));
    let painter = ui.painter_at(panel);
    fx_look::glass(&painter, panel, fx_look::RADIUS_FLOAT);
    let plot = Rect::from_min_max(
        pos2(panel.left() + 34.0, panel.top() + 18.0),
        pos2(panel.right() - 12.0, panel.bottom() - 22.0),
    );
    let lane_y = |y: f32| plot.top() + (plot.bottom() - plot.top()) * y;
    let x_of = |ms: f32| {
        plot.left() + (ms / (DELAY_FIELD_SECONDS * 1000.0)).clamp(0.0, 1.0) * plot.width()
    };

    // The animation's clock, and the at-rest fade: 35 % after 1.5 s without signal, over 600 ms.
    let now = ui.input(|i| i.time);
    let field_state = &mut view.delay_field;
    let signal = running && (input_db > -60.0 || levels[0] > -60.0 || levels[1] > -60.0);
    if signal {
        field_state.last_signal = now;
    }
    let idle = ((now - field_state.last_signal) as f32 - 1.5).max(0.0) / 0.6;
    let dim = if running {
        1.0 - 0.65 * idle.clamp(0.0, 1.0)
    } else {
        0.4
    };

    // The now line restarts whenever the tap reports a new onset.
    let mut line: Option<f32> = None;
    if running {
        if let Some(m) = motion {
            if m.onset_count != field_state.onset_seen {
                field_state.onset_seen = m.onset_count;
                field_state.onset_at = now;
                field_state.restart();
            }
        }
        let since = (now - field_state.onset_at) as f32;
        if since.is_finite() && (0.0..600.0).contains(&since) {
            let t = since % DELAY_FIELD_SECONDS;
            if t < field_state.line {
                // The line wrapped after 2 s (or an onset restarted it): a new sweep.
                field_state.restart();
            }
            field_state.line = t;
            line = Some(t);
        }
    }

    // The L / C / R lanes and the 0–2 s time grid.
    for (name, frac, strong) in [("L", 0.0f32, false), ("C", 0.5, true), ("R", 1.0, false)] {
        let y = lane_y(frac);
        if strong {
            painter.line_segment(
                [pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(1.0, fx_look::tokens::grid_strong()),
            );
        } else {
            dashed_line(
                &painter,
                [pos2(plot.left(), y), pos2(plot.right(), y)],
                3.0,
                4.0,
                fx_look::tokens::grid(),
                1.0,
            );
        }
        painter.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            name,
            FontId::monospace(9.5),
            if strong { txt() } else { faint() },
        );
    }
    for (ms, label) in [
        (0.0f32, "0"),
        (500.0, "500"),
        (1_000.0, "1000"),
        (1_500.0, "1500"),
        (2_000.0, "2000 ms"),
    ] {
        let x = x_of(ms);
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(
                1.0,
                if ms == 1_000.0 {
                    fx_look::tokens::grid_strong()
                } else {
                    fx_look::tokens::grid()
                },
            ),
        );
        painter.text(
            pos2(x + 3.0, plot.bottom() + 5.0),
            Align2::LEFT_TOP,
            label,
            FontId::monospace(8.5),
            faint(),
        );
    }
    painter.text(
        pos2(panel.right() - 14.0, panel.top() + 8.0),
        Align2::RIGHT_TOP,
        delay_readout(params, bpm),
        FontId::monospace(9.0),
        if sync {
            txt()
        } else {
            fx_look::tokens::label()
        },
    );
    // The insert's input level against the -30 dB onset threshold: it says why the now line
    // restarts, and it is the analyzer's "what goes in" next to the echo field's "what comes
    // back".
    let meter = Rect::from_min_size(
        pos2(panel.left() + 46.0, panel.top() + 7.0),
        egui::vec2(84.0, 3.0),
    );
    painter.rect_filled(meter, 1.0, fx_look::tokens::track());
    let input_frac = ((input_db + 60.0) / 60.0).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_size(
            meter.min,
            egui::vec2(meter.width() * input_frac, meter.height()),
        ),
        1.0,
        fx_look::tokens::level().gamma_multiply(dim),
    );
    let threshold_x = meter.left() + meter.width() * 0.5;
    painter.line_segment(
        [
            pos2(threshold_x, meter.top() - 1.0),
            pos2(threshold_x, meter.bottom() + 1.0),
        ],
        Stroke::new(1.0, accent),
    );
    painter.text(
        pos2(panel.left() + 42.0, meter.center().y),
        Align2::RIGHT_CENTER,
        "IN",
        FontId::monospace(8.0),
        faint(),
    );

    // The nodes, in order: the dry origin (centre lane), each tap at the delay time, then the
    // echoes at 2×, 3×, … the time (the mockups count the tap as echo 0). With ping-pong on,
    // every repeat after the tap crosses to the other side. Travel paths are dashed until the
    // now line reaches their far end.
    let colors = [
        fx_look::tokens::stereo_left(),
        fx_look::tokens::stereo_right(),
    ];
    let origin = pos2(x_of(0.0), lane_y(0.5));
    let lane_of = |tap: usize, echo: usize| -> usize {
        if ping && echo % 2 == 1 {
            1 - tap
        } else {
            tap
        }
    };
    for (tap, color) in colors.iter().copied().enumerate() {
        let tap_at = pos2(x_of(time), lane_y(if tap == 0 { 0.0 } else { 1.0 }));
        let reached_tap = line.is_some_and(|t| t * 1000.0 >= time);
        let stroke = Stroke::new(1.2, faint_alpha(color, 0.34 * dim));
        if reached_tap {
            travel_path(&painter, origin, tap_at, stroke);
        } else {
            dashed_travel_path(&painter, origin, tap_at, 2.0, 3.0, stroke);
        }
        let mut from = tap_at;
        for echo in 1..=DELAY_ECHOES {
            let cross = time * (echo + 1) as f32;
            if cross > DELAY_FIELD_SECONDS * 1000.0 {
                break;
            }
            let to = pos2(
                x_of(cross),
                lane_y(if lane_of(tap, echo) == 0 { 0.0 } else { 1.0 }),
            );
            let reached = line.is_some_and(|t| t * 1000.0 >= cross);
            let a = (0.30 * feedback.powi(echo as i32 - 1) + 0.06) * dim;
            let stroke = Stroke::new(1.2, faint_alpha(color, a));
            if reached {
                travel_path(&painter, from, to, stroke);
            } else {
                dashed_travel_path(&painter, from, to, 2.0, 3.0, stroke);
            }
            from = to;
        }
    }

    // The echoes: brightness from the level measured when the now line crossed them.
    for (tap, color) in colors.iter().copied().enumerate() {
        for echo in 1..=DELAY_ECHOES {
            let cross = time * (echo + 1) as f32;
            if cross > DELAY_FIELD_SECONDS * 1000.0 {
                break;
            }
            let at = pos2(
                x_of(cross),
                lane_y(if lane_of(tap, echo) == 0 { 0.0 } else { 1.0 }),
            );
            if let Some(t) = line {
                if t * 1000.0 >= cross && !field_state.lit_db[tap][echo - 1].is_finite() {
                    // The now line just crossed this echo: light it with the level of the side
                    // it is on, and start its ripple.
                    field_state.lit_db[tap][echo - 1] = levels[lane_of(tap, echo)];
                    field_state.ripple_at[tap][echo - 1] = now;
                }
            }
            let lit = field_state.lit_db[tap][echo - 1];
            let brightness = echo_brightness(lit) * dim;
            let radius = 3.0 + 7.0 * feedback.powi(echo as i32 - 1);
            echo_node(&painter, at, radius, color, brightness);
        }
    }

    // Ripples: a ring growing 0 → 18 px over 160 ms when the now line crosses an echo.
    for (tap, color) in colors.iter().copied().enumerate() {
        for echo in 1..=DELAY_ECHOES {
            let started = field_state.ripple_at[tap][echo - 1];
            if !started.is_finite() {
                continue;
            }
            let p = ((now - started) as f32 / 0.16).clamp(0.0, 1.0);
            if p >= 1.0 {
                continue;
            }
            let at = pos2(
                x_of(time * (echo + 1) as f32),
                lane_y(if lane_of(tap, echo) == 0 { 0.0 } else { 1.0 }),
            );
            let ease = 1.0 - (1.0 - p).powi(3);
            painter.circle_stroke(
                at,
                18.0 * ease,
                Stroke::new(1.6, faint_alpha(color, (1.0 - p) * 0.6 * dim)),
            );
        }
    }

    // The now line, over the field but under the tap orbs.
    if let Some(t) = line {
        let x = x_of(t * 1000.0);
        let ink = fx_look::tokens::accent_light();
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(6.0, faint_alpha(ink, 0.10 * dim)),
        );
        painter.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.2, faint_alpha(ink, 0.85 * dim)),
        );
    }

    // The taps themselves: where the feedback starts, at the delay time actually playing.
    for (tap, color) in colors.iter().copied().enumerate() {
        let at = pos2(x_of(time), lane_y(if tap == 0 { 0.0 } else { 1.0 }));
        let b = echo_brightness(levels[tap]) * dim;
        painter.circle_filled(at, 14.0, faint_alpha(color, 0.12 * b));
        painter.circle_stroke(at, 10.0, Stroke::new(1.2, faint_alpha(color, 0.55 * b)));
        painter.circle_filled(at, 7.0, faint_alpha(color, 0.90 * b));
        painter.text(
            at,
            Align2::CENTER_CENTER,
            if tap == 0 { "L" } else { "R" },
            FontId::proportional(9.0),
            Color32::from_rgb(0x0a, 0x0d, 0x13),
        );
        painter.text(
            pos2(at.x, at.y + 13.0),
            Align2::CENTER_TOP,
            format!("{time:.0}"),
            FontId::monospace(8.0),
            faint(),
        );
    }

    // The Sync toggle, at the left of the controls strip, and the fourteen divisions below it.
    let toggle_rect = Rect::from_min_size(
        pos2(strip.left() + 14.0, strip.top() + 8.0),
        egui::vec2(strip.width() - 28.0, 24.0),
    );
    let mut toggle_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(toggle_rect)
            .layout(Layout::left_to_right(Align::Center))
            .id_salt(("fx_delay_sync", slot)),
    );
    let response = fx_look::toggle(&mut toggle_ui, sync, tr("Sync to tempo"));
    let response = fx_look::help_hover(
        response,
        ui.ctx(),
        tr("The echoes follow the project tempo; the Division sets the note value."),
    );
    if response.clicked() {
        edits.push(Edit {
            param: 5,
            value: if sync { 0.0 } else { 1.0 },
            ended: true,
        });
    }
    let divisions = Rect::from_min_size(
        pos2(strip.left() + 14.0, strip.top() + 38.0),
        egui::vec2(strip.width() - 28.0, 26.0),
    );
    let mut division_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(divisions)
            .layout(Layout::left_to_right(Align::Center))
            .id_salt(("fx_delay_division", slot)),
    );
    if let Some(picked) = fx_look::segmented_help(
        &mut division_ui,
        egui::Id::unique(("fx_delay_division_seg", slot)),
        &DELAY_DIVISION_NAMES,
        division,
        tr("The note value the echoes repeat at."),
    ) {
        edits.push(Edit {
            param: 6,
            value: picked as f32,
            ended: true,
        });
    }

    // Repaint only while the window is open and the effect has signal to animate: at rest the
    // pattern holds still (the mockups' 35 % state) and the window stops asking for frames.
    if signal {
        ui.ctx().request_repaint();
    }
}

/// The Chorus display: each voice is a dot at (its current delay, its pan). The engine
/// publishes the LFO phase, rate, depth and each voice's offset, and the dot's delay is
/// `base + depth·sin(phase + 2πv/N)` exactly as the audio thread reads its lines; a 300 ms
/// trail (24 analytic samples, alpha 0.35 → 0) shows the path. Bypassed: the dots hold still at
/// their base positions, at 40 % alpha. The strip under the field shows the LFO with a dot at
/// the current phase.
fn chorus_panel(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    insert: &Insert,
    live: &fx_look::analysis::Live,
    _accent: Color32,
) {
    use fx_look::analysis::MotionKind;

    let motion = live
        .motion
        .as_ref()
        .filter(|m| m.kind == MotionKind::Chorus);
    let running = motion.is_none_or(|m| m.active) && !insert.bypass;
    let rate = motion.map_or(params[0], |m| m.rate_hz).max(0.01);
    let depth = motion.map_or(params[1], |m| m.depth).clamp(0.0, 8.0);
    let mix = motion.map_or(params[2], |m| m.mix);
    let phase = motion.map_or(0.0, |m| m.phase);
    let voices = motion.map_or(2, |m| m.voices as usize).clamp(1, 4);
    let dim = if running { 1.0 } else { 0.4 };
    let signal = motion.is_some_and(|m| m.has_signal()) && running;
    if signal {
        ui.ctx().request_repaint();
    }

    let colors = [
        fx_look::tokens::stereo_left(),
        fx_look::tokens::stereo_right(),
    ];
    inset(ui, |g, rect| {
        let field = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 34.0));
        fx_look::glass(g, field, fx_look::RADIUS_FLOAT);
        let plot = Rect::from_min_max(
            pos2(field.left() + 30.0, field.top() + 18.0),
            pos2(field.right() - 12.0, field.bottom() - 20.0),
        );
        // x is the voice's delay, 0–25 ms; y is its pan, L / C / R.
        let x_of = |ms: f32| plot.left() + (ms / 25.0).clamp(0.0, 1.0) * plot.width();
        // Pan -1 (left) is the top lane and +1 (right) the bottom lane.
        let y_of = |pan: f32| plot.center().y + pan.clamp(-1.0, 1.0) * plot.height() * 0.42;
        for (ms, label) in [
            (5.0f32, "5"),
            (10.0, "10"),
            (15.0, "15"),
            (20.0, "20"),
            (25.0, "25 ms"),
        ] {
            let x = x_of(ms);
            g.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, fx_look::tokens::grid()),
            );
            g.text(
                pos2(x + 3.0, plot.bottom() + 5.0),
                Align2::LEFT_TOP,
                label,
                FontId::monospace(8.5),
                faint(),
            );
        }
        for (name, pan, strong) in [("L", -1.0f32, false), ("C", 0.0, true), ("R", 1.0, false)] {
            let y = y_of(pan);
            if strong {
                g.line_segment(
                    [pos2(plot.left(), y), pos2(plot.right(), y)],
                    Stroke::new(1.0, fx_look::tokens::grid_strong()),
                );
            } else {
                dashed_line(
                    g,
                    [pos2(plot.left(), y), pos2(plot.right(), y)],
                    3.0,
                    4.0,
                    fx_look::tokens::grid(),
                    1.0,
                );
            }
            g.text(
                pos2(plot.left() - 8.0, y),
                Align2::RIGHT_CENTER,
                name,
                FontId::monospace(9.5),
                if strong { txt() } else { faint() },
            );
        }
        for v in 0..voices {
            let pan = motion.map_or(if v == 0 { -1.0 } else { 1.0 }, |m| m.voice_pan[v.min(3)]);
            let color = if pan < 0.0 { colors[0] } else { colors[1] };
            let offset = if voices == 2 {
                if v == 0 {
                    0.0
                } else {
                    0.25
                }
            } else {
                v as f32 / voices as f32
            };
            let next_delay = |turns: f32, v: usize| -> f32 {
                // The published per-voice offset when there is one; the engine's formula
                // (base 12 ms + depth · sin) otherwise.
                if let Some(m) = motion {
                    if turns == phase {
                        return m.voice_delay_ms[v.min(3)];
                    }
                }
                12.0 + depth * (std::f32::consts::TAU * (turns + offset)).sin()
            };
            // The trail: 24 samples over the last 300 ms, oldest first.
            for i in (1..24).rev() {
                let age = i as f32 * (0.3 / 24.0);
                let turns = (phase - rate * age).rem_euclid(1.0);
                let fade = 0.35 * (1.0 - i as f32 / 24.0) * dim;
                g.circle_filled(
                    pos2(x_of(next_delay(turns, v)), y_of(pan)),
                    2.0,
                    faint_alpha(color, fade),
                );
            }
            let at = pos2(x_of(next_delay(phase, v)), y_of(pan));
            g.circle_filled(at, 9.0, faint_alpha(color, 0.16 * dim));
            g.circle_stroke(at, 5.5, Stroke::new(1.3, faint_alpha(color, 0.6 * dim)));
            g.circle_filled(at, 3.2, faint_alpha(color, 0.92 * dim));
            g.text(
                pos2(at.x, at.y - 9.0),
                Align2::CENTER_BOTTOM,
                if pan < 0.0 { "L" } else { "R" },
                FontId::proportional(9.0),
                faint_alpha(color, dim),
            );
        }
        g.text(
            pos2(field.left() + 12.0, field.top() + 8.0),
            Align2::LEFT_TOP,
            format!(
                "{:.2} Hz · depth {:.1} ms · {} voices · mix {:.0}%",
                rate,
                depth,
                voices,
                mix * 100.0
            ),
            FontId::monospace(9.0),
            fx_look::tokens::label(),
        );
        // The LFO strip: a full cycle per voice and a dot at the current phase.
        let lfo = Rect::from_min_max(
            pos2(rect.left() + 30.0, rect.bottom() - 28.0),
            pos2(rect.right() - 12.0, rect.bottom() - 6.0),
        );
        g.line_segment(
            [
                pos2(lfo.left(), lfo.center().y),
                pos2(lfo.right(), lfo.center().y),
            ],
            Stroke::new(1.0, fx_look::tokens::grid()),
        );
        for v in 0..voices {
            let pan = motion.map_or(if v == 0 { -1.0 } else { 1.0 }, |m| m.voice_pan[v.min(3)]);
            let color = if pan < 0.0 { colors[0] } else { colors[1] };
            let offset = if voices == 2 {
                if v == 0 {
                    0.0
                } else {
                    0.25
                }
            } else {
                v as f32 / voices as f32
            };
            let points: Vec<Pos2> = (0..=96)
                .map(|i| {
                    let t = i as f32 / 96.0;
                    pos2(
                        lfo.left() + t * lfo.width(),
                        lfo.center().y
                            - (std::f32::consts::TAU * (t + offset)).sin() * lfo.height() * 0.4,
                    )
                })
                .collect();
            g.add(Shape::line(
                points,
                Stroke::new(1.2, faint_alpha(color, 0.45 * dim)),
            ));
            let x = lfo.left() + phase * lfo.width();
            let y = lfo.center().y
                - (std::f32::consts::TAU * (phase + offset)).sin() * lfo.height() * 0.4;
            g.circle_filled(pos2(x, y), 4.0, faint_alpha(color, dim));
        }
        g.text(
            pos2(rect.left() + 10.0, lfo.center().y),
            Align2::LEFT_CENTER,
            "LFO",
            FontId::monospace(8.0),
            faint(),
        );
    });
}

/// The Phaser display: the real magnitude response at the current LFO phase, redrawn each
/// frame — four first-order allpass stages in series with feedback, from the coefficient the
/// audio thread publishes, so the notches are where the effect's are. The post spectrum is the
/// analyzer's, so the notches visibly carve it; the strip at the bottom shows the LFO's phase
/// as a dot. Bypassed: the curve holds still, dimmed.
fn phaser_panel(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    insert: &Insert,
    live: &fx_look::analysis::Live,
    accent: Color32,
) {
    use fx_look::analysis::MotionKind;

    let motion = live
        .motion
        .as_ref()
        .filter(|m| m.kind == MotionKind::Phaser);
    let running = motion.is_none_or(|m| m.active) && !insert.bypass;
    let sr = motion.map_or(48_000.0, |m| m.sample_rate).max(8_000.0);
    let feedback = motion.map_or(params[2], |m| m.feedback).clamp(0.0, 0.9);
    let mix = motion.map_or(params[3], |m| m.mix).clamp(0.0, 1.0);
    let phase = motion.map_or(0.0, |m| m.phase);
    let rate = motion.map_or(params[0], |m| m.rate_hz);
    let depth = motion.map_or(params[1], |m| m.depth);
    let stages = motion.map_or(4, |m| m.stages).max(1);
    // The allpass coefficient the audio thread is filtering with; without a published frame,
    // a static response at the bottom of the sweep from the parameters.
    let a = motion
        .map(|m| m.allpass_a)
        .filter(|a| a.is_finite())
        .unwrap_or_else(|| {
            let t = (std::f32::consts::PI * 300.0 / sr).tan();
            (t - 1.0) / (t + 1.0)
        });
    let dim = if running { 1.0 } else { 0.4 };
    let signal = motion.is_some_and(|m| m.has_signal()) && running;
    if signal {
        ui.ctx().request_repaint();
    }

    // One allpass stage's complex response at `hz`: (a + z⁻¹) / (1 + a z⁻¹).
    let cmul = |x: (f32, f32), y: (f32, f32)| (x.0 * y.0 - x.1 * y.1, x.0 * y.1 + x.1 * y.0);
    let cdiv = |x: (f32, f32), y: (f32, f32)| {
        let d = (y.0 * y.0 + y.1 * y.1).max(1e-12);
        ((x.0 * y.0 + x.1 * y.1) / d, (x.1 * y.0 - x.0 * y.1) / d)
    };
    let response = |hz: f32| -> f32 {
        let w = std::f32::consts::TAU * hz / sr;
        let z = (w.cos(), -w.sin());
        let stage = cdiv((a + z.0, z.1), (1.0 + a * z.0, a * z.1));
        let mut chain = stage;
        for _ in 1..stages {
            chain = cmul(chain, stage);
        }
        // Feedback around the chain, then the dry/wet mix the effect applies.
        let wet = cdiv(chain, (1.0 - feedback * chain.0, -feedback * chain.1));
        let total = ((1.0 - mix * 0.5) + mix * 0.5 * wet.0, mix * 0.5 * wet.1);
        (total.0 * total.0 + total.1 * total.1).sqrt().max(1e-6)
    };

    let center_hz = motion.map_or(300.0, |m| m.center_hz);
    inset(ui, |g, rect| {
        let plot = Rect::from_min_max(
            pos2(rect.left() + 12.0, rect.top() + 10.0),
            pos2(rect.right() - 12.0, rect.bottom() - 44.0),
        );
        // The post spectrum under the response: what the notches have to carve.
        if let Some(post) = live.post.as_ref() {
            spectrum_fill_mapped(
                g,
                plot,
                post,
                fx_look::tokens::level().gamma_multiply(0.28 * dim),
                &|db: f32, _hz: f32| {
                    plot.bottom() - ((db + 60.0) / 60.0).clamp(0.0, 1.0) * plot.height()
                },
            );
        }
        // Frequency grid (100 Hz, 1 kHz, 10 kHz) and the 0 dB line.
        for (hz, label, strong) in [
            (100.0f32, "100", false),
            (1_000.0, "1k", true),
            (10_000.0, "10k", false),
        ] {
            let x = x_of_hz(hz, plot);
            g.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(
                    1.0,
                    if strong {
                        fx_look::tokens::grid_strong()
                    } else {
                        fx_look::tokens::grid()
                    },
                ),
            );
            g.text(
                pos2(x + 3.0, plot.bottom() + 4.0),
                Align2::LEFT_TOP,
                label,
                FontId::monospace(8.5),
                faint(),
            );
        }
        for db in [6.0f32, 0.0, -6.0] {
            let y = plot.center().y - db / 12.0 * plot.height() * 0.5;
            g.line_segment(
                [pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(
                    1.0,
                    if db == 0.0 {
                        fx_look::tokens::grid_strong()
                    } else {
                        fx_look::tokens::grid()
                    },
                ),
            );
        }
        // The real response, ±24 dB across the plot.
        let mut points: Vec<Pos2> = Vec::with_capacity(241);
        for i in 0..=240 {
            let t = i as f32 / 240.0;
            let hz = 20.0 * 1000f32.powf(t);
            let db = 20.0 * response(hz).log10();
            points.push(pos2(
                plot.left() + t * plot.width(),
                plot.center().y - (db / 12.0).clamp(-1.0, 1.0) * plot.height() * 0.5,
            ));
        }
        fill_to(
            g,
            &points,
            plot.center().y,
            accent.gamma_multiply(0.10 * dim),
        );
        g.add(Shape::line(
            points,
            Stroke::new(2.0, accent.gamma_multiply(dim)),
        ));
        g.text(
            pos2(plot.left(), rect.top() + 2.0),
            Align2::LEFT_TOP,
            format!(
                "{:.2} Hz · centre {:.0} Hz · {stages} stages · feedback {:.0}% · mix {:.0}%",
                rate,
                center_hz,
                feedback * 100.0,
                mix * 100.0
            ),
            FontId::monospace(9.0),
            fx_look::tokens::label(),
        );
        // The LFO strip: the sweep range with a dot at the current phase.
        let lfo = Rect::from_min_max(
            pos2(rect.left() + 34.0, rect.bottom() - 30.0),
            pos2(rect.right() - 12.0, rect.bottom() - 8.0),
        );
        g.line_segment(
            [
                pos2(lfo.left(), lfo.center().y),
                pos2(lfo.right(), lfo.center().y),
            ],
            Stroke::new(1.0, fx_look::tokens::grid()),
        );
        let lfo_curve: Vec<Pos2> = (0..=96)
            .map(|i| {
                let t = i as f32 / 96.0;
                pos2(
                    lfo.left() + t * lfo.width(),
                    lfo.center().y - (std::f32::consts::TAU * t).sin() * lfo.height() * 0.38,
                )
            })
            .collect();
        g.add(Shape::line(
            lfo_curve,
            Stroke::new(1.2, faint_alpha(accent, 0.5 * dim)),
        ));
        let x = lfo.left() + phase * lfo.width();
        let y = lfo.center().y - (std::f32::consts::TAU * phase).sin() * lfo.height() * 0.38;
        g.circle_filled(pos2(x, y), 4.5, faint_alpha(accent, 0.35 * dim));
        g.circle_filled(pos2(x, y), 2.5, faint_alpha(accent, dim));
        g.text(
            pos2(rect.left() + 10.0, lfo.center().y),
            Align2::LEFT_CENTER,
            "LFO",
            FontId::monospace(8.0),
            faint(),
        );
        g.text(
            pos2(lfo.right(), lfo.bottom()),
            Align2::RIGHT_BOTTOM,
            format!("depth {:.0}%", depth * 100.0),
            FontId::monospace(8.0),
            faint(),
        );
    });
}

/// Overdrive: the waveshaper's transfer curve, from the drive and tone.
fn drive_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, |g, rect| {
        let plot = rect.shrink2(vec2(24.0, 14.0));
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            fx_look::tokens::grid(),
        );
        g.line_segment(
            [plot.left_bottom(), plot.right_top()],
            Stroke::new(1.0, fx_look::tokens::grid_strong()),
        );
        let drive = 10f32.powf(params[0].clamp(0.0, 40.0) / 20.0);
        let norm = drive.tanh().max(1e-3);
        let pts: Vec<Pos2> = (0..=140)
            .map(|i| {
                let x = -1.0 + 2.0 * i as f32 / 140.0;
                let y = (x * drive).tanh() / norm;
                pos2(
                    plot.center().x + x * plot.width() / 2.0,
                    plot.center().y - y * plot.height() / 2.0,
                )
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(2.0, accent)));
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("drive {:.0} dB · tone {:.0} Hz", params[0], params[1]),
            FontId::monospace(8.5),
            dim(),
        );
    });
}

/// Filter: the magnitude response of the selected mode, with a marker at the cutoff.
fn filter_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, |g, rect| {
        let plot = rect.shrink2(vec2(10.0, 12.0));
        let cutoff = params[0].clamp(20.0, 20_000.0);
        let resonance = params[1].clamp(0.5, 10.0);
        let mode = params[2].round().clamp(0.0, 2.0) as usize;
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            fx_look::tokens::grid(),
        );
        let x_of = |hz: f32| plot.left() + (hz / 20.0).log10() / 3.0 * plot.width();
        let pts: Vec<Pos2> = (0..=160)
            .map(|i| {
                let hz = 20.0 * 1000f32.powf(i as f32 / 160.0);
                let x = hz / cutoff;
                let (mut db, peak) = match mode {
                    0 => (-10.0 * (1.0 + x.powi(4)).log10(), 12.0),
                    1 => (-10.0 * (1.0 + (1.0 / x).powi(4)).log10(), 12.0),
                    _ => (-10.0 * (1.0 + ((x - 1.0 / x) * 2.0).powi(2)).log10(), 9.0),
                };
                db += peak * (resonance - 0.5) / 9.5 * (-((hz / cutoff).ln() * 4.0).powi(2)).exp();
                let y = plot.center().y - db.clamp(-36.0, 18.0) / 36.0 * plot.height() / 2.0;
                pos2(x_of(hz), y)
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(2.0, accent)));
        let cx = x_of(cutoff);
        g.line_segment(
            [pos2(cx, plot.top()), pos2(cx, plot.bottom())],
            Stroke::new(1.0, accent.gamma_multiply(0.35)),
        );
        let mode_name = ["Low Pass", "High Pass", "Band Pass"][mode];
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{mode_name} · {cutoff:.0} Hz · Q {resonance:.1}"),
            FontId::monospace(8.5),
            dim(),
        );
    });
}

/// The style of the window's pop-up menus, drawn from the active theme (egui's own default
/// would stay dark in the light theme).
fn menu_style(ui: &Ui) -> egui::Style {
    let p = fx_look::theme::palette();
    let mut style = ui.style().as_ref().clone();
    style.visuals.window_fill = p.bar;
    style.visuals.panel_fill = p.bar;
    style.visuals.extreme_bg_color = p.bg_bottom;
    style.visuals.faint_bg_color = p.grid;
    style.visuals.override_text_color = Some(p.text);
    style.visuals.widgets.inactive.bg_fill = p.grid;
    style.visuals.widgets.inactive.weak_bg_fill = p.grid;
    style.visuals.widgets.hovered.bg_fill = p.accent.gamma_multiply(0.22);
    style.visuals.widgets.hovered.weak_bg_fill = p.accent.gamma_multiply(0.22);
    style.visuals.widgets.active.bg_fill = p.accent.gamma_multiply(0.3);
    style.visuals.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.3);
    style.visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
    style.visuals.window_stroke = egui::Stroke::new(1.0, p.glass_edge);
    style
}

// ---------------------------------------------------------------------------------------------
// Preset library: the plug-in window's front door to it
// ---------------------------------------------------------------------------------------------

/// The window's view of the preset system (`crate::fx_presets`, owned by the preset agent).
///
/// The field, the chevrons and the A/B/C/D buttons all talk to that module: factory presets and
/// user presets on disk come from [`crate::fx_presets::list`], a chosen preset's settings from
/// [`crate::fx_presets::load_params`], and the four snapshots from the module's per-insert
/// registry, which the project file keeps. This wrapper only adds what the window needs on top:
/// search, favourites and the " · " category grouping of the factory names.
pub mod preset_api {
    use prowave_engine::{FxKind, ParamInfo, MAX_FX_PARAMS};

    pub use crate::fx_presets::PresetName as Preset;

    /// The presets of `kind`: factory first, then user presets A–Z.
    pub fn list(kind: FxKind) -> Vec<Preset> {
        crate::fx_presets::list(kind)
    }

    /// The settings of `kind`'s preset `name`.
    pub fn load(kind: FxKind, name: &str) -> Option<[f32; MAX_FX_PARAMS]> {
        crate::fx_presets::load_params(kind, name)
    }

    /// Saves a user preset; a factory name or an invalid name is refused.
    pub fn save(kind: FxKind, name: &str, params: [f32; MAX_FX_PARAMS]) -> Result<(), String> {
        crate::fx_presets::save(kind, name, params).map_err(|e| format!("{e:?}"))
    }

    /// The preset after `current`, wrapping.
    pub fn next(kind: FxKind, current: &str) -> Option<Preset> {
        crate::fx_presets::next(kind, current)
    }

    /// The preset before `current`, wrapping.
    pub fn previous(kind: FxKind, current: &str) -> Option<Preset> {
        crate::fx_presets::previous(kind, current)
    }

    /// The group a preset is listed under: the part before " · " in its name (the factory
    /// library names them "Vocal · Air and Body"), "User" for a saved preset, "General" else.
    pub fn category(preset: &Preset) -> String {
        if let Some((head, _)) = preset.name.split_once(" · ") {
            return head.to_string();
        }
        if preset.factory {
            "General".to_string()
        } else {
            "User".to_string()
        }
    }

    /// The category's place in the menu order.
    fn category_rank(name: &str) -> u8 {
        match name {
            "Vocal" => 0,
            "Drums" => 1,
            "Bass" => 2,
            "Guitar" => 3,
            "Keys" => 4,
            "Bus" => 5,
            "Mastering" => 6,
            "Saturation" => 7,
            "Delay" => 8,
            "Modulation" => 9,
            "Filter" => 10,
            "Creative" => 11,
            "Vintage" => 12,
            "General" => 13,
            "User" => 14,
            _ => 15,
        }
    }

    /// The presets matching a search, favourites first, then by category and name. Pure, so the
    /// field's behaviour can be tested without a window. `only_favourites` narrows the list to
    /// the starred presets, which is the browser's star filter.
    pub fn filter(
        presets: &[Preset],
        search: &str,
        favourites: &[String],
        only_favourites: bool,
    ) -> Vec<Preset> {
        let needle = search.trim().to_ascii_lowercase();
        let mut found: Vec<Preset> = presets
            .iter()
            .filter(|p| {
                (!only_favourites || favourites.iter().any(|f| f == &p.name))
                    && (needle.is_empty()
                        || p.name.to_ascii_lowercase().contains(&needle)
                        || category(p).to_ascii_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        found.sort_by(|a, b| {
            let fa = favourites.iter().any(|f| f == &a.name);
            let fb = favourites.iter().any(|f| f == &b.name);
            fb.cmp(&fa)
                .then_with(|| category_rank(&category(a)).cmp(&category_rank(&category(b))))
                .then_with(|| a.name.cmp(&b.name))
        });
        found
    }

    /// The preset field's name for this insert, as the project keeps it.
    pub fn preset_name(track: usize, slot: usize) -> Option<String> {
        crate::fx_presets::preset_name(track, slot)
    }

    /// Sets (or clears) the preset field's name for this insert.
    pub fn set_preset_name(track: usize, slot: usize, name: Option<&str>) {
        crate::fx_presets::set_preset_name(track, slot, name);
    }

    /// The parameter's name and range, for a control's help text.
    pub fn describe(info: &ParamInfo) -> String {
        format!("{} ({} to {})", info.name, info.min, info.max)
    }

    /// Favourites, per effect kind: the star in the browser is kept in
    /// `<config folder>/prowave/favourites.txt` by [`crate::fx_presets`], so it survives a
    /// restart and every plug-in window sees the same stars.
    pub fn favourites(kind: FxKind) -> Vec<String> {
        crate::fx_presets::favourites(kind)
    }

    /// Turns the star for `kind` and `name` on or off, saving it, and returns the new state.
    pub fn toggle_favourite(kind: FxKind, name: &str) -> bool {
        crate::fx_presets::toggle_favourite(kind, name)
    }
}

// ---------------------------------------------------------------------------------------------
// The window's own state
// ---------------------------------------------------------------------------------------------

/// The tool the EQ display is in: Grab places bands where the user clicks, Sketch lets the user
/// draw the curve they want and fits the bands to it (the Pro-Q style sketch).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EqTool {
    Grab,
    Sketch,
}

/// The result of one sketch fit, shown over the display as a caption: how many bands the fit
/// used, how far the fitted curve is from the drawn one (RMS dB), and how many bands exist.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SketchFit {
    fitted: usize,
    bands: usize,
    rms_db: f32,
    /// When it was made (egui's clock), so the caption can fade out after a few seconds.
    when: f64,
}

/// Echoes the Tape Delay's field draws before the 2 s window runs out.
const DELAY_ECHOES: usize = 8;
/// How far the Tape Delay's now line sweeps before it wraps, in seconds.
const DELAY_FIELD_SECONDS: f32 = 2.0;

/// The Tape Delay echo field's animation state: when the now line restarted, which echoes it
/// has lit (and with what measured level), and when their ripples started. Time-based: the
/// line's position comes from egui's clock, the crossings from the line's own movement, so a
/// dropped frame never steps the animation.
#[derive(Clone, Copy, Debug)]
struct DelayField {
    /// egui time the display last saw signal (for the 1.5 s at-rest dim).
    last_signal: f64,
    /// egui time the now line last restarted (an onset, or a 2 s wrap).
    onset_at: f64,
    /// The onset counter the display last saw, so a new onset restarts the line.
    onset_seen: u32,
    /// The now line's position last frame, in seconds since the restart.
    line: f32,
    /// The level (dBFS) each echo was lit with when the line crossed it, per tap (L, R);
    /// `f32::NEG_INFINITY` means "not reached yet" and draws at 50 %.
    lit_db: [[f32; DELAY_ECHOES]; 2],
    /// egui time each echo's ripple started, per tap; `f64::NEG_INFINITY` for none.
    ripple_at: [[f64; DELAY_ECHOES]; 2],
}

impl Default for DelayField {
    fn default() -> Self {
        Self {
            last_signal: f64::NEG_INFINITY,
            onset_at: f64::NEG_INFINITY,
            onset_seen: 0,
            line: 0.0,
            lit_db: [[f32::NEG_INFINITY; DELAY_ECHOES]; 2],
            ripple_at: [[f64::NEG_INFINITY; DELAY_ECHOES]; 2],
        }
    }
}

impl DelayField {
    /// Forgets which echoes are lit and their ripples: a new sweep starts dark.
    fn restart(&mut self) {
        self.lit_db = [[f32::NEG_INFINITY; DELAY_ECHOES]; 2];
        self.ripple_at = [[f64::NEG_INFINITY; DELAY_ECHOES]; 2];
    }
}

/// Everything a stock plug-in window remembers between frames: the selected band and the display
/// range, the A/B/C/D snapshots, the preset field, the plug-in's undo history and the MIDI-learn
/// state. It lives in egui's memory keyed by (strip, slot), so closing and reopening the window
/// keeps it; the project owns the parameters themselves.
#[derive(Clone, Debug)]
struct FxView {
    /// The selected EQ band, if any.
    selected_band: Option<usize>,
    /// The EQ display's half-height in dB (3/6/12/30).
    eq_range: f32,
    /// Which bands the user placed by hand (a band is free until placed).
    used: [bool; MAX_VIEW_BANDS],
    /// The band being soloed (every other band is turned off while it is set).
    solo: Option<usize>,
    /// Which bands solo turned off, to put them back.
    solo_saved: [bool; MAX_VIEW_BANDS],
    /// The band's dynamics knobs are open above the band panel.
    band_dyn_open: bool,
    /// The band panel was hidden from its ⋯ button (for this band; selecting another shows it).
    band_panel_hidden: Option<usize>,
    /// The EQ display's tool (Grab or Sketch).
    eq_tool: EqTool,
    /// The target curve drawn with Sketch, in (Hz, dB). Kept after the release so the drawn
    /// curve can be compared with the fitted one; a new drag replaces it.
    sketch: Vec<(f32, f32)>,
    /// The report of the last fit, drawn over the display.
    sketch_fit: Option<SketchFit>,
    /// The dynamics display's dB range: 9, 18, 30, 48 or 90.
    dyn_range: f32,
    /// The plug-in's own undo and redo, newest last.
    undo: Vec<[f32; prowave_engine::MAX_FX_PARAMS]>,
    redo: Vec<[f32; prowave_engine::MAX_FX_PARAMS]>,
    /// When the last change was recorded (gestures coalesce inside 0.35 s).
    last_edit: f64,
    /// The preset field's browser text.
    preset_search: String,
    /// The browser's star filter: only the starred presets are listed.
    preset_favourites_only: bool,
    /// Which analyzers the display draws.
    analyzer_pre: bool,
    analyzer_post: bool,
    /// The analyzer's speed smoothing: one smoother per trace (input and output), so the raw
    /// engine FFT is filtered once per frame on the GUI copy, never on the audio thread.
    spectrum_pre: fx_look::analysis::SpectrumSmoother,
    spectrum_post: fx_look::analysis::SpectrumSmoother,
    /// Hold the analyzer's curve where it is until the user clears the Freeze setting.
    analyzer_freeze: bool,
    /// The window size index: 0 S, 1 M, 2 L, 3 XL.
    size: usize,
    /// The compressor's scrolling level history, filled from the live tap each frame.
    level_history: Vec<(f64, f32, f32)>,
    /// The GR meter's movement: fast attack, deliberately slow release, short peak hold.
    gr_meter: fx_look::GrBallistics,
    /// When the history was last appended, so it advances at a steady rate.
    last_history: f64,
    /// The Tape Delay echo field's now line, lit echoes and ripples.
    delay_field: DelayField,
}

impl Default for FxView {
    fn default() -> Self {
        Self {
            selected_band: Some(0),
            eq_range: 12.0,
            used: [false; MAX_VIEW_BANDS],
            solo: None,
            solo_saved: [false; MAX_VIEW_BANDS],
            band_dyn_open: false,
            band_panel_hidden: None,
            eq_tool: EqTool::Grab,
            sketch: Vec::new(),
            sketch_fit: None,
            dyn_range: 48.0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: -10.0,
            preset_search: String::new(),
            preset_favourites_only: false,
            analyzer_pre: true,
            analyzer_post: true,
            spectrum_pre: fx_look::analysis::SpectrumSmoother::default(),
            spectrum_post: fx_look::analysis::SpectrumSmoother::default(),
            analyzer_freeze: false,
            size: 1,
            level_history: Vec::new(),
            gr_meter: fx_look::GrBallistics::default(),
            last_history: -10.0,
            delay_field: DelayField::default(),
        }
    }
}

impl FxView {
    fn key(ti: usize, slot: usize) -> egui::Id {
        egui::Id::unique(("fx_view", ti, slot))
    }

    /// The body rect of the window, as painted last frame.
    fn rect_key(ti: usize, slot: usize) -> egui::Id {
        egui::Id::unique(("fx_window_rect", ti, slot))
    }

    /// The window's state for this strip slot (a fresh one the first time). A fresh window
    /// reads the size from `PROWAVE_FX_SIZE` (an S M L XL letter) so the layout pictures can
    /// photograph each size; a user's click still wins once the window has a state.
    fn load(ctx: &egui::Context, ti: usize, slot: usize) -> Self {
        if let Some(view) = ctx.data_mut(|d| d.get_temp::<FxView>(Self::key(ti, slot))) {
            return view;
        }
        let mut view = Self::default();
        #[cfg(not(test))]
        {
            if let Some(size) = std::env::var("PROWAVE_FX_SIZE")
                .ok()
                .and_then(|size| shot_size_index(&size))
            {
                view.size = size;
            }
            // `PROWAVE_FX_SPECTRUM_FREEZE=1` photographs the frozen curve for the layout pictures.
            if std::env::var("PROWAVE_FX_SPECTRUM_FREEZE").ok().as_deref() == Some("1") {
                view.analyzer_freeze = true;
            }
        }
        view
    }

    fn store(&self, ctx: &egui::Context, ti: usize, slot: usize) {
        ctx.data_mut(|d| d.insert_temp(Self::key(ti, slot), self.clone()));
    }

    fn size_scale(&self) -> f32 {
        [0.82, 1.0, 1.16, 1.34][self.size.min(3)]
    }
    /// Adds one point to the scrolling level history, at most once every 1/60 s.
    fn push_history(&mut self, now: f64, level_db: f32, reduction: f32) {
        if now - self.last_history < 1.0 / 60.0 {
            return;
        }
        self.last_history = now;
        self.level_history.push((now, level_db, reduction));
        if self.level_history.len() > 600 {
            self.level_history.remove(0);
        }
    }

    /// The analyzer's bins, drawn with the selected Speed's release (and building up a maximum
    /// while frozen). Called once a frame with the newest tap snapshot and the frame time; the
    /// ballistics live on the GUI copy so the audio thread never sees them.
    fn smoothed_analyzer(
        &mut self,
        live: &fx_look::analysis::Live,
        dt: f32,
    ) -> fx_look::analysis::Live {
        let release = fx_look::analysis::speed().release_db_per_s();
        let mut out = live.clone();
        out.pre = live.pre.as_ref().map(|raw| {
            self.spectrum_pre
                .update(raw, dt, release, self.analyzer_freeze)
        });
        out.post = live.post.as_ref().map(|raw| {
            self.spectrum_post
                .update(raw, dt, release, self.analyzer_freeze)
        });
        out
    }
}

/// Layout pictures: opens an EQ window with a chosen band selected and a chosen vertical scale,
/// so a shot can show the band panel and a dynamic band's shaded range. Only `--layout-shots`
/// uses it; the window otherwise starts with no band selected.
pub fn shot_select(ctx: &egui::Context, ti: usize, slot: usize, band: Option<usize>, range: f32) {
    let mut view = FxView::load(ctx, ti, slot);
    view.selected_band = band;
    view.eq_range = range;
    view.store(ctx, ti, slot);
}

/// Opens the selected band's dynamics panel for the layout pictures (the `eqspectral` scene),
/// so the spectral toggle's lit state and the processing-resolution control are in the shot.
pub fn shot_open_dynamics(ctx: &egui::Context, ti: usize, slot: usize) {
    let mut view = FxView::load(ctx, ti, slot);
    view.band_dyn_open = true;
    view.store(ctx, ti, slot);
}

/// The window position a layout picture asks for with `PROWAVE_SHOT_FX_POS=x,y` (points).
/// Set by the Slint front end, which shows each effect window as its own OS window: the egui
/// window then sits at the canvas origin (see `egui_host`).
pub(crate) static EMBEDDED_AT_ORIGIN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn shot_window_pos() -> Option<egui::Pos2> {
    if cfg!(test) {
        return None;
    }
    if EMBEDDED_AT_ORIGIN.load(std::sync::atomic::Ordering::Relaxed) {
        return Some(egui::Pos2::ZERO);
    }
    let text = std::env::var("PROWAVE_SHOT_FX_POS").ok()?;
    let (x, y) = text.split_once(',')?;
    Some(pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Insert;

    /// Serialises the tests that install a snapshot in the global `LIVE` slot: tests run in
    /// parallel, and another test's publish or clear must not land between a publish and the
    /// frame that draws it.
    static LIVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn live_guard() -> std::sync::MutexGuard<'static, ()> {
        LIVE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Q34: the I/O entry is in the bottom bar (where the window reserves its height), it
    /// opens the two fields, and dragging one writes the parameter. No face-area geometry is
    /// touched: the entry is inside the bar, below the display.
    #[test]
    fn the_io_entry_sits_in_the_bottom_bar_and_drags_the_trim() {
        use crate::model::Insert;
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Chorus)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1000.0, 860.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        let shapes = h.frame_shapes(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        fn text_pos(shapes: &[egui::Shape], prefix: &str) -> Option<egui::Pos2> {
            for shape in shapes {
                match shape {
                    egui::Shape::Text(t) if t.galley.text() == prefix => {
                        return Some(t.pos);
                    }
                    egui::Shape::Vec(v) => {
                        if let Some(p) = text_pos(v, prefix) {
                            return Some(p);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let entry = {
            fn prefix_pos(shapes: &[egui::Shape], prefix: &str) -> Option<egui::Pos2> {
                for shape in shapes {
                    match shape {
                        egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                            return Some(t.pos);
                        }
                        egui::Shape::Vec(v) => {
                            if let Some(p) = prefix_pos(v, prefix) {
                                return Some(p);
                            }
                        }
                        _ => {}
                    }
                }
                None
            }
            prefix_pos(&shapes, "IN ").expect("the I/O entry is drawn")
        };
        let win = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(FxView::rect_key(0, 0)))
            .expect("the window rect");
        assert!(
            entry.y > win.bottom() - fx_look::BOTTOM_BAR_H,
            "the entry is inside the reserved bottom bar: {entry:?} in {win:?}"
        );
        h.click(entry + egui::vec2(48.0, 6.0), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        let shapes = h.frame_shapes(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        assert!(
            text_pos(&shapes, "In").is_some() && text_pos(&shapes, "Out").is_some(),
            "the popup shows both fields"
        );
        // The first field is the Input; its DragValue starts just right of the "In" label.
        let label = text_pos(&shapes, "In").expect("the In label is drawn");
        let field = egui::Rect::from_min_size(label, egui::vec2(90.0, 20.0));
        let before = p.tracks[0].inserts[0].params[prowave_engine::FxKind::Chorus.io_gains().0.unwrap()];
        h.drag(
            &[
                field.center(),
                field.center() + egui::vec2(60.0, 0.0),
                field.center() + egui::vec2(120.0, 0.0),
            ],
            egui::PointerButton::Primary,
            |ui| show(ui.ctx(), &mut p, &mut s, &meters),
        );
        let after = p.tracks[0].inserts[0].params[prowave_engine::FxKind::Chorus.io_gains().0.unwrap()];
        assert!(
            (after - before).abs() > 0.5,
            "dragging the field wrote the trim: {before} -> {after}"
        );
    }

    #[test]
    fn every_effect_window_draws_without_changing_its_insert() {
        use crate::model::Insert;
        let kinds = [
            FxKind::ChannelEq,
            FxKind::MultiEq,
            FxKind::Compressor,
            FxKind::MultiComp,
            FxKind::Delay,
            FxKind::Chorus,
            FxKind::Phaser,
            FxKind::Overdrive,
            FxKind::Filter,
            FxKind::Gate,
            FxKind::Limiter,
            FxKind::Amp,
            FxKind::Reverb,
        ];
        let mut p = Project::empty();
        p.tracks[0].inserts = kinds.iter().copied().map(Insert::new).collect();
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 860.0);
        for (slot, kind) in kinds.iter().enumerate() {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].inserts[slot],
                Insert::new(*kind),
                "{} changed while it was only looked at",
                kind.name()
            );
            assert_eq!(s.mixer.fx_window, Some((0, slot)));
        }
    }

    #[test]
    fn the_multiband_window_draws_the_live_curve_through_the_shared_mapping() {
        // Traven: the multi-band compressor must show the frequency analyzer too, like Pro-MB,
        // with the bands as tinted regions over a live spectrum. The window reads the same
        // published snapshot the EQ does; this checks that the analyzer fill really is drawn
        // (a 562-vertex mesh, the display's 281 sampled points twice) and that its heights are
        // the shared mapping at the selected 90 dB range, in the band region.
        use crate::model::Insert;
        let _guard = live_guard();
        let vocal = sung_vowel_spectrum(10f32.powf(-12.0 / 20.0));
        let mut live = fx_look::analysis::Live {
            pre: Some(vocal.clone()),
            post: Some(vocal.clone()),
            ..Default::default()
        };
        live.revision = 1;
        fx_look::analysis::publish(live);
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::MultiComp)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 860.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        let shapes = h.frame_shapes(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        fx_look::analysis::clear();
        let mesh = shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Mesh(mesh) if mesh.vertices.len() == 562 => Some(mesh),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no 562-vertex analyzer fill among {} shapes", shapes.len()));
        // The even vertices are the curve, the odd ones the bottom of the fill.
        let (mut x0, mut x1) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut bottom = f32::NEG_INFINITY;
        for (i, v) in mesh.vertices.iter().enumerate() {
            x0 = x0.min(v.pos.x);
            x1 = x1.max(v.pos.x);
            if i % 2 == 1 {
                bottom = bottom.max(v.pos.y);
            }
        }
        assert!(x1 - x0 > 300.0, "the fill spans {:.0} px", x1 - x0);
        // Fit the drawn curve's y against the mapping's (db + tilt): slope = -height / range.
        let (mut n, mut sx, mut sy, mut sxx, mut sxy) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
        for v in mesh.vertices.iter().step_by(2) {
            let t = (v.pos.x - x0) / (x1 - x0);
            let hz = DISPLAY_LOW_HZ * 1000f32.powf(t);
            // Only the drawn part of the curve inside the bands: below the window's floor the
            // fill is clamped to the bottom and says nothing about the mapping.
            if !(60.0..=8_000.0).contains(&hz) || (v.pos.y - bottom).abs() < 1.0 {
                continue;
            }
            let tilt = fx_look::analysis::tilt().db_per_oct() * (hz.max(1.0) / 1_000.0).log2();
            let level_db = vocal.at(hz) + tilt;
            n += 1.0;
            sx += level_db;
            sy += v.pos.y;
            sxx += level_db * level_db;
            sxy += level_db * v.pos.y;
        }
        assert!(n > 100.0, "only {n} drawn points to fit");
        let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
        let win = Rect::from_min_size(Pos2::ZERO, window_size(FxKind::MultiComp));
        let (_, region) = multicomp_geometry(win);
        let want = -region.height() / fx_look::analysis::range().db();
        assert!(
            (slope - want).abs() < want.abs() * 0.02,
            "the multiband curve's slope is {slope:.4} px/dB, the shared 90 dB mapping is {want:.4}"
        );
        // The fill is drawn inside the band region whose geometry the bands use, not over the
        // whole window: the regions sit on top of it.
        assert!(bottom < win.bottom(), "the fill runs past the window");
        let _ = bottom;
    }

    #[test]
    fn the_delay_sync_toggle_turns_the_engine_parameter_on() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1000.0, 900.0);
        let mut frame =
            |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .unwrap_or(Rect::NOTHING);
        assert!(win.width() > 800.0, "the window laid out: {win:?}");
        // The Sync toggle sits in the display's controls strip: display top at the top bar's
        // 44 px plus 8, the strip 84 px above the display's bottom (window bottom - 178).
        let toggle = pos2(win.left() + 58.0, win.bottom() - 242.0);
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(toggle)],
        );
        frame(&mut h, &mut p, &mut s, vec![press(toggle, true)]);
        frame(&mut h, &mut p, &mut s, vec![press(toggle, false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        assert_eq!(
            p.tracks[0].inserts[0].params[5], 1.0,
            "the Sync toggle did not write parameter 5"
        );
        // Sync is off again after a second click, and the free time parameters are untouched.
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(toggle)],
        );
        frame(&mut h, &mut p, &mut s, vec![press(toggle, true)]);
        frame(&mut h, &mut p, &mut s, vec![press(toggle, false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        assert_eq!(p.tracks[0].inserts[0].params[5], 0.0, "sync stayed on");
        assert_eq!(p.tracks[0].inserts[0].params[0], 375.0, "the time moved");
    }

    /// The merged Compressor's model menu (Logic's Compressor model selector): the digital
    /// Compressor and the four analog circuits are the one plug-in, and the window's header
    /// chooses the circuit. Switching swaps the circuit and its faceplate in the same insert
    /// slot; the settings that mean the same thing in both circuits come along.
    #[test]
    fn the_compressor_model_menu_swaps_the_circuit_in_place() {
        use crate::ui_test::Harness;
        let _fx = crate::fx_presets::test_lock();
        crate::fx_presets::clear();
        let mut p = Project::empty();
        let mut comp = Insert::new(FxKind::Compressor);
        comp.params[0] = -31.0; // Threshold, dB: does not exist on the FET
        comp.params[4] = 7.5; // Make-up, dB: does not exist on the FET either
        p.tracks[0].inserts = vec![comp];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1200.0, 1000.0);
        h.record_widgets();
        let mut frame =
            |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let chip = h
            .ctx
            .data(|d| d.get_temp::<Rect>(model_chip_key(0, 0)))
            .expect("the Compressor window has a model chip");
        assert!(
            chip.width() >= 84.0 && chip.top() > 0.0,
            "the model chip is not in the top bar: {chip:?}"
        );
        // Click the chip: the five single-band circuits are listed.
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(chip.center())],
        );
        frame(&mut h, &mut p, &mut s, vec![press(chip.center(), true)]);
        frame(&mut h, &mut p, &mut s, vec![press(chip.center(), false)]);
        for _ in 0..2 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "clicking the model chip did not open the model menu"
        );
        for model in ["Compressor", "FET 76", "Opto 2A", "Bus VCA", "Classic VCA"] {
            assert!(
                h.find_label_rect(model).is_some(),
                "the model menu does not list {model}"
            );
        }
        assert!(
            h.find_label_rect("Multi-Band Compressor").is_none(),
            "the Multi-Band Compressor is its own plug-in, not a model of this one"
        );
        // Choose FET 76: the insert stays put, the circuit changes, and the digital controls
        // the FET does not have keep the FET's defaults.
        let row = h.find_label_rect("FET 76").expect("the FET row is in the menu");
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(row.1.center())],
        );
        frame(&mut h, &mut p, &mut s, vec![press(row.1.center(), true)]);
        frame(&mut h, &mut p, &mut s, vec![press(row.1.center(), false)]);
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        assert_eq!(p.tracks[0].inserts.len(), 1, "no second insert appeared");
        assert_eq!(p.tracks[0].inserts[0].kind, FxKind::Fet76);
        assert_eq!(
            p.tracks[0].inserts[0].params,
            FxKind::Fet76.defaults(),
            "no FET control corresponds to a digital one by name and unit"
        );
        assert_eq!(s.mixer.fx_window, Some((0, 0)), "the window follows the slot");
        // The FET 76's window is the analog faceplate, not the digital compressor's panel.
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .expect("the new circuit's window laid out");
        // The FET 76 window is now drawn from its design kit: an 892x390 surface plus the window
        // chrome (the vector faceplates of the other analog units stay 1180 wide).
        assert!(
            (880.0..=980.0).contains(&win.width()) && (430.0..=560.0).contains(&win.height()),
            "the FET kit window did not replace the digital panel: {win:?}"
        );
        // The stepped Attack/Release/Ratio positions are the same kind of control on the FET
        // and the bus VCA, so a model switch carries those over.
        p.tracks[0].inserts[0].params[2] = 4.0; // Attack step
        p.tracks[0].inserts[0].params[3] = 2.0; // Release step
        p.tracks[0].inserts[0].params[4] = 1.0; // Ratio step
        for _ in 0..2 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let chip = h
            .ctx
            .data(|d| d.get_temp::<Rect>(model_chip_key(0, 0)))
            .expect("the faceplate window has a model chip");
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(chip.center())],
        );
        frame(&mut h, &mut p, &mut s, vec![press(chip.center(), true)]);
        frame(&mut h, &mut p, &mut s, vec![press(chip.center(), false)]);
        for _ in 0..2 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let row = h
            .find_label_rect("Bus VCA")
            .expect("the bus VCA row is in the menu");
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(row.1.center())],
        );
        frame(&mut h, &mut p, &mut s, vec![press(row.1.center(), true)]);
        frame(&mut h, &mut p, &mut s, vec![press(row.1.center(), false)]);
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        assert_eq!(p.tracks[0].inserts[0].kind, FxKind::BusVca);
        let bus = p.tracks[0].inserts[0].params;
        assert_eq!(bus[2], 4.0, "the stepped attack carried over");
        assert_eq!(bus[3], 2.0, "the stepped release carried over");
        assert_eq!(bus[1], 1.0, "the stepped ratio carried over");
        let want = FxKind::BusVca.defaults();
        assert_eq!(bus[0], want[0], "the bus VCA threshold keeps its default");
        assert_eq!(bus[4], want[4], "the bus VCA make-up keeps its default");
        // No preset from the old circuit is left showing in the new one's field.
        assert_eq!(preset_api::preset_name(0, 0), None);
    }

    #[test]
    fn the_bottom_bar_selector_sets_the_oversampling_parameter() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1000.0, 900.0);
        let mut frame =
            |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .unwrap_or(Rect::NOTHING);
        assert!(win.width() > 700.0, "the window laid out: {win:?}");
        // The selector follows MIDI Learn, Channel/Stereo and the "OS" label: track at
        // win.left + 270, and the 2× item is centred about 60 px into it.
        // The round-3 Compressor's bar also carries the In / Out entry before the selector.
        let two_times = pos2(win.left() + 553.0, win.bottom() - 17.0);
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &mut h,
            &mut p,
            &mut s,
            vec![egui::Event::PointerMoved(two_times)],
        );
        frame(&mut h, &mut p, &mut s, vec![press(two_times, true)]);
        frame(&mut h, &mut p, &mut s, vec![press(two_times, false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        assert_eq!(
            p.tracks[0].inserts[0].params[5], 1.0,
            "the 2× position did not write the Oversampling parameter"
        );
    }

    #[test]
    fn the_window_edits_the_insert_and_closes_with_it() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::Compressor),
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::MultiEq),
            Insert::new(FxKind::Limiter),
            Insert::new(FxKind::Gate),
        ];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(800.0, 700.0);
        for slot in 0..5 {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(s.mixer.fx_window, Some((0, slot)));
        }
        // Nothing was changed by looking.
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Compressor));
        assert_eq!(p.tracks[0].inserts[2], Insert::new(FxKind::MultiEq));
        // The insert goes away: the window closes.
        p.tracks[0].inserts.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        assert_eq!(s.mixer.fx_window, None);
    }

    #[test]
    fn the_space_designer_window_draws_and_changes_nothing_by_looking() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Reverb));
    }

    #[test]
    fn a_knob_of_a_stereo_out_effect_moves_its_setting() {
        let mut p = Project::empty();
        p.master_inserts = vec![Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        let insert = p.master_inserts[0];
        let edit = |param, value| Edit {
            param,
            value,
            ended: true,
        };
        let ctx = egui::Context::default();
        finish(
            &ctx,
            &mut p,
            &mut s,
            crate::mixer::MASTER_STRIP,
            0,
            insert,
            insert,
            // Out of range, not finite, or a parameter the effect does not have.
            vec![
                edit(0, -30.0),
                edit(1, 1000.0),
                edit(2, f32::NAN),
                edit(30, 1.0),
            ],
            true,
        );
        let infos = FxKind::Compressor.params();
        let after = p.master_inserts[0];
        assert_eq!(after.params[0], -30.0);
        assert_eq!(after.params[1], infos[1].max);
        assert_eq!(after.params[2], insert.params[2]);
    }

    #[test]
    fn a_ladspa_effect_window_draws_a_missing_plugin_and_a_real_one() {
        let mut p = Project::empty();
        let gone = crate::plugins::intern(&crate::plugins::PluginRef {
            library: "/nowhere/ui.so".into(),
            label: "gone".into(),
            unique_id: 1,
            name: "Gone Plugin".into(),
        });
        p.tracks[0].inserts = vec![Insert::new_plugin(gone)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)), "it stays open");
        assert_eq!(p.tracks[0].inserts[0].label(), "Gone Plugin");
        // A plug-in the catalogue knows draws its controls.
        let known = crate::plugins::PluginInfo {
            library: "/plugins/ui_known.so".into(),
            index: 0,
            unique_id: 2,
            label: "known".into(),
            name: "Known Plugin".into(),
            maker: "m".into(),
            audio_in: 1,
            audio_out: 1,
            controls: vec![crate::plugins::ControlInfo {
                name: "Drive".into(),
                port: 0,
                min: 0.0,
                max: 10.0,
                default: 5.0,
                toggled: false,
                integer: false,
                log: false,
            }],
            latency_port: None,
        };
        let id = crate::plugins::intern(&known.plugin_ref());
        crate::plugins::set_catalog(crate::plugins::Catalog {
            plugins: vec![known],
            scanned: true,
            ..Default::default()
        });
        p.tracks[0].inserts = vec![Insert::new_plugin(id)];
        assert_eq!(
            p.tracks[0].inserts[0].params[0], 0.5,
            "the default is half way"
        );
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(p.tracks[0].inserts[0].label(), "Known Plugin");
    }

    #[test]
    fn the_pult_eq_window_draws_names_its_selectors_and_survives_a_save() {
        let mut p = Project::empty();
        let mut ins = Insert::new(FxKind::PultEq);
        ins.params[prowave_engine::pult_eq::idx::LOW_BOOST] = 6.0;
        ins.params[prowave_engine::pult_eq::idx::HIGH_FREQ] = 5.0;
        p.tracks[0].inserts = vec![ins];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(pult_text("Mode", 1.0).as_deref(), Some("Stereo"));
        assert_eq!(pult_text("Low Freq", 3.0).as_deref(), Some("100 Hz"));
        assert_eq!(pult_text("High Freq", 6.0).as_deref(), Some("16 kHz"));
        assert_eq!(pult_text("Low Boost", 6.0).as_deref(), Some("6.0"));
        assert_eq!(pult_text("Output", 1.0), None);
        // It is saved by name and opens again with the same settings. The unit's shipped name
        // is the register's "Tube EQ" (the faceplate prints the board's model name, TUBE EQP).
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Tube EQ");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
        // A project written before the rename still loads as the same unit and setting.
        let mut old = doc.clone();
        old.tracks[0].fx[0].kind = "Pult EQ".into();
        let (old_back, _) =
            crate::project_io::from_doc(&old, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(old_back.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn the_stereo_out_effect_window_opens_edits_and_closes() {
        let mut p = Project::empty();
        p.master_inserts = vec![Insert::new(FxKind::Reverb), Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for slot in 0..2 {
            s.mixer.fx_window = Some((crate::mixer::MASTER_STRIP, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(s.mixer.fx_window, Some((crate::mixer::MASTER_STRIP, slot)));
        }
        assert_eq!(
            p.master_inserts[0],
            Insert::new(FxKind::Reverb),
            "looking changes nothing"
        );
        // The effect goes away: the window closes.
        p.master_inserts.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        assert_eq!(s.mixer.fx_window, None);
    }

    #[test]
    fn the_amp_designer_window_draws_and_locks_its_automated_knobs() {
        use crate::model::AutoMode;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Amp)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(900.0, 760.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        // Looking at the faceplate changes nothing.
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Amp));
        // A played Gain lane locks the knob in Read mode, as the sliders are locked.
        let gain = AutoTarget::Fx { slot: 0, param: 1 };
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(gain, 0.0, 0.25);
        assert!(!automation::editable(&p.tracks[0], gain));
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(p.tracks[0].inserts[0].params[1], 12.0);
        assert_eq!(p.tracks[0].auto.lane(gain).len(), 1);
    }

    #[test]
    fn a_played_lane_moves_the_slider_and_locks_it_in_read_mode() {
        use crate::model::AutoMode;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        let thr = AutoTarget::Fx { slot: 0, param: 0 };
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(thr, 0.0, 0.25);
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        // Looking at a played lane changes neither the setting nor the lane.
        assert_eq!(p.tracks[0].inserts[0].params[0], -18.0);
        assert_eq!(p.tracks[0].auto.lane(thr).len(), 1);
        assert_eq!(p.tracks[0].auto.held, None);
        assert!(!automation::editable(&p.tracks[0], thr));
    }

    // -------------------------------------------------------------------------------------
    // Analyzer, EQ interaction, presets/A-B, history, theme, oversampling, MIDI learn
    // -------------------------------------------------------------------------------------

    #[test]
    fn the_engine_spectrum_maps_to_the_display() {
        use fx_look::analysis::Spectrum;
        let s = Spectrum::fixture();
        assert_eq!(s.bins().len(), 512);
        // Log-spaced bins: 20 Hz at the first, 20 kHz at the last, monotonic in between.
        assert!((s.hz_of_bin(0) - 20.0).abs() < 0.01);
        assert!((s.hz_of_bin(511) - 20_000.0).abs() < 1.0);
        assert!(s.hz_of_bin(100) > s.hz_of_bin(99));
        // The levels are finite and inside the dBFS range.
        for db in s.bins() {
            assert!(db.is_finite() && *db <= 0.0 && *db >= -120.0);
        }
        // Reading between bins interpolates rather than jumping.
        let a = s.at(400.0);
        let b = s.at(410.0);
        assert!((a - b).abs() < 6.0, "a {a} b {b}");
        // The EQ display's scale: the default 90 dB window, 0 dBFS at the top and -90 at the
        // bottom, monotonic in between.
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        assert!((analyzer_y(0.0, 1_000.0, plot) - plot.top()).abs() < 0.01);
        assert!((analyzer_y(-90.0, 1_000.0, plot) - plot.bottom()).abs() < 0.01);
        assert!(analyzer_y(-30.0, 1_000.0, plot) > analyzer_y(-10.0, 1_000.0, plot));
        // Tilt lifts the highs: the same level sits higher at 10 kHz than at 100 Hz.
        assert!(analyzer_y(-30.0, 10_000.0, plot) < analyzer_y(-30.0, 100.0, plot));
        // The axis labels are the range's thirds, at 1 kHz where the tilt is zero, and they are
        // the mapping the curve is drawn through.
        let marks = analyzer_scale_marks(plot);
        assert_eq!(marks.map(|(db, _)| db), [0.0, -30.0, -60.0, -90.0]);
        let height = plot.height();
        for (i, (db, y)) in marks.into_iter().enumerate() {
            assert!(
                (y - (plot.top() + i as f32 / 3.0 * height)).abs() < 0.01,
                "mark {db} dB sits at {y}, not {}",
                plot.top() + i as f32 / 3.0 * height
            );
        }
    }

    /// A sung vowel, synthesized here and pushed through the engine's own analyzer tap, so the
    /// mapping tests measure what the EQ window actually receives: a harmonic series on a 110 Hz
    /// voice, shaped by the formants of an "ah" (700 / 1220 / 2600 Hz) and a -12 dB/octave
    /// glottal slope, with vibrato. `peak` is the waveform's peak, full scale.
    fn sung_vowel_spectrum(peak: f32) -> fx_look::analysis::Spectrum {
        use prowave_engine::analyzer::AnalyzerTap;
        let rate = 48_000.0f32;
        let (mut tap, mut analyzer) = AnalyzerTap::new(rate);
        let f0 = 110.0f32;
        // The harmonic series and its amplitudes, then a coherent phase-modulated render: every
        // harmonic gets the same 5 Hz vibrato, so the voice is one waveform and not a smear.
        let mut harmonics: Vec<(f32, f32)> = Vec::new();
        for k in 1..=90u32 {
            let f = f0 * k as f32;
            if f > 9_000.0 {
                break;
            }
            // Glottal source: -12 dB/octave.
            let mut a = 1.0 / k as f32;
            // Formants: a resonance of 10-15 dB with a 90-140 Hz bandwidth.
            for (fc, gain, bw) in [
                (700.0f32, 1.0f32, 90.0f32),
                (1_220.0, 0.8, 110.0),
                (2_600.0, 0.5, 140.0),
            ] {
                let width = (f / fc - 1.0) * fc / bw;
                let octaves = (f / fc).ln() * 2.5;
                let bump = gain / (1.0 + 2.0 * width * width + octaves * octaves);
                a *= 1.0 + bump;
            }
            a *= (-f / 6_000.0).exp();
            harmonics.push((f, a));
        }
        // A steady part of the note only: the analyzer publishes the newest FFT window, so the
        // samples must end in the sustained part, not on the note's release.
        let n = (rate * 1.5) as usize;
        let mut samples = Vec::with_capacity(n);
        let mut phases = vec![0.0f32; harmonics.len()];
        for i in 0..n {
            let t = i as f32 / rate;
            let vibrato = 1.0 + 0.012 * (std::f32::consts::TAU * 5.0 * t).sin();
            let mut s = 0.0f32;
            for ((f, a), phase) in harmonics.iter().zip(phases.iter_mut()) {
                *phase += std::f32::consts::TAU * f * vibrato / rate;
                s += a * phase.sin();
            }
            samples.push(s);
        }
        let max = samples.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-9);
        for s in &samples {
            let x = s / max * peak;
            tap.push((x, x), (x, x), 0.0);
        }
        analyzer.update();
        fx_look::analysis::Spectrum::log_spaced(
            analyzer.spectrum.bins().to_vec(),
            analyzer.spectrum.sample_rate(),
        )
    }

    /// The heights the display draws for `spectrum` across `lo`–`hi` Hz, sampled the way
    /// [`spectrum_fill_mapped`] samples it (280 even log steps across the axis).
    fn drawn_heights(
        spectrum: &fx_look::analysis::Spectrum,
        plot: Rect,
        lo: f32,
        hi: f32,
    ) -> Vec<f32> {
        let steps = 280;
        (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let hz = lo * (hi / lo).powf(t);
                analyzer_y(spectrum.at(hz), hz, plot)
            })
            .collect()
    }

    #[test]
    fn a_mid_level_vocal_sits_in_the_middle_third_of_the_display() {
        // -18 dBFS peak is a healthy vocal take in a mix. Drawing the synthetic vowel's measured
        // bins through the analyzer_y mapping, the curve reads in the middle third of the
        // display: the whole voice is visible, centred, not at the floor. (Individual harmonic
        // nulls sit lower; the curve's typical height is what "sits centred" means.)
        let spectrum = sung_vowel_spectrum(10f32.powf(-18.0 / 20.0));
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut heights = drawn_heights(&spectrum, plot, 100.0, 8_000.0);
        heights.sort_by(|a, b| a.total_cmp(b));
        let median = heights[heights.len() / 2];
        let loudest = heights[0];
        let third = plot.height() / 3.0;
        assert!(
            (plot.top() + third..plot.top() + 2.0 * third).contains(&median),
            "the vocal's curve draws at a median y={median:.1}, outside the middle third [{:.1}, {:.1}]",
            plot.top() + third,
            plot.top() + 2.0 * third
        );
        assert!(
            loudest < plot.center().y,
            "the vocal's loudest content is at y={loudest:.1}, not in the upper half"
        );
        // It uses a real share of the height rather than sitting as a flat line at one level.
        assert!(
            heights[heights.len() * 9 / 10] - loudest > plot.height() * 0.10,
            "the voice only spans {:.1} px",
            heights[heights.len() * 9 / 10] - loudest
        );
    }

    #[test]
    fn a_voice_fills_the_display_at_loud_and_quiet_levels() {
        // The window must suit normal programme material, not just one level: a loud take (-6
        // dBFS peak) still fits under the top, a quiet one (-30 dBFS peak) stays well above the
        // floor. FabFilter's 90 dB default is chosen for exactly this range.
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        for peak_db in [-6.0f32, -18.0, -30.0] {
            let spectrum = sung_vowel_spectrum(10f32.powf(peak_db / 20.0));
            let mut heights = drawn_heights(&spectrum, plot, 100.0, 8_000.0);
            heights.sort_by(|a, b| a.total_cmp(b));
            let loudest = heights[0];
            let median = heights[heights.len() / 2];
            assert!(
                loudest > plot.top(),
                "a {peak_db} dBFS voice is clipped at the top"
            );
            assert!(
                heights[heights.len() * 9 / 10] < plot.bottom() - plot.height() * 0.15,
                "a {peak_db} dBFS voice is already in the bottom 15 % of the display"
            );
            // A normal take reads in the middle third; a -30 dBFS-peak one is 12 dB quieter and
            // reads lower-middle rather than at the floor (the Range setting is there to zoom).
            let limit = if peak_db >= -18.0 {
                plot.top() + plot.height() * 2.0 / 3.0
            } else {
                plot.top() + plot.height() * 3.0 / 4.0
            };
            assert!(
                median < limit,
                "a {peak_db} dBFS voice draws at a median y={median:.1}, below {limit:.1}"
            );
            if peak_db >= -18.0 {
                assert!(
                    loudest < plot.center().y,
                    "a normal {peak_db} dBFS voice's loudest content is at y={loudest:.1}, not in the upper half"
                );
            }
        }
    }

    /// The peak x of a published spectrum, read the way the display draws it: sample the log
    /// frequency axis across the full width, take the dB level at each x and keep the loudest.
    fn drawn_peak(spectrum: &fx_look::analysis::Spectrum, plot: Rect) -> (f32, f32) {
        let steps = 4_096;
        let (mut db, mut hz) = (f32::NEG_INFINITY, DISPLAY_LOW_HZ);
        for i in 0..=steps {
            let f = DISPLAY_LOW_HZ * 1_000f32.powf(i as f32 / steps as f32);
            let level = spectrum.at(f);
            if level > db {
                db = level;
                hz = f;
            }
        }
        (x_of_hz(hz, plot), hz)
    }

    /// The engine tap fed a steady sine, as the EQ window gets it while audio runs.
    fn sine_through_the_tap(rate: f32, hz: f32) -> fx_look::analysis::Live {
        let (mut tap, mut analyzer) = prowave_engine::analyzer::AnalyzerTap::new(rate);
        let n = (rate * 0.25) as usize;
        for i in 0..n {
            let s = 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate).sin();
            tap.push((s, s), (s, s), 0.0);
        }
        analyzer.update();
        fx_look::analysis::Live::from_engine(
            &analyzer.spectrum,
            &analyzer.history,
            &analyzer.spectral,
            &analyzer.motion,
        )
    }

    /// E0: every analyzer spans 20 Hz–20 kHz on a log axis across the full display width. A sine
    /// through the engine tap must land at the log x of its own frequency — 1 kHz and 10 kHz
    /// within a pixel — at both 44.1 and 48 kHz. The reported bug drew a 1 kHz tone at about
    /// 30 Hz because the linear engine bins were labelled as log bins.
    #[test]
    fn a_sine_lands_at_the_log_x_of_its_frequency() {
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(920.0, 482.0));
        for rate in [44_100.0f32, 48_000.0] {
            for tone in [1_000.0f32, 10_000.0] {
                let live = sine_through_the_tap(rate, tone);
                let spectrum = live.pre.as_ref().expect("the tap publishes a spectrum");
                let (got, peak_hz) = drawn_peak(spectrum, plot);
                let want = x_of_hz(tone, plot);
                assert!(
                    (got - want).abs() <= 1.0,
                    "a {tone} Hz sine at {rate} Hz peaks at {peak_hz} Hz, x = {got:.1} px; \
                     the log x of {tone} Hz is {want:.1} px (plot {} px wide)",
                    plot.width()
                );
            }
        }
    }

    /// E0: a rising sine sweep moves the drawn peak monotonically from the left edge to the
    /// right, across the whole width, at both rates.
    #[test]
    fn a_sine_sweep_moves_the_peak_left_to_right() {
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(920.0, 482.0));
        const LOW: f32 = 200.0;
        const HIGH: f32 = 15_000.0;
        const STEPS: usize = 20;
        for rate in [44_100.0f32, 48_000.0] {
            let (mut tap, mut analyzer) = prowave_engine::analyzer::AnalyzerTap::new(rate);
            let block = (rate * 0.08) as usize;
            let mut phase = 0.0f32;
            let mut xs: Vec<f32> = Vec::with_capacity(STEPS);
            for step in 0..STEPS {
                let hz = LOW * (HIGH / LOW).powf((step + 1) as f32 / STEPS as f32);
                for _ in 0..block {
                    let s = 0.5 * phase.sin();
                    phase = (phase + std::f32::consts::TAU * hz / rate) % std::f32::consts::TAU;
                    tap.push((s, s), (s, s), 0.0);
                }
                analyzer.update();
                let live = fx_look::analysis::Live::from_engine(
                    &analyzer.spectrum,
                    &analyzer.history,
                    &analyzer.spectral,
                    &analyzer.motion,
                );
                let spectrum = live.pre.as_ref().expect("the tap publishes a spectrum");
                xs.push(drawn_peak(spectrum, plot).0);
            }
            assert_eq!(xs.len(), STEPS);
            for (i, pair) in xs.windows(2).enumerate() {
                assert!(
                    pair[1] > pair[0],
                    "the sweep went backwards at {rate} Hz, step {i}: {:.1} px then {:.1} px",
                    pair[0],
                    pair[1]
                );
            }
            assert!(
                xs[0] < plot.width() * 0.45 && xs[STEPS - 1] > plot.width() * 0.9,
                "the sweep runs from {:.1} px to {:.1} px of the {} px display",
                xs[0],
                xs[STEPS - 1],
                plot.width()
            );
            assert!(
                xs[STEPS - 1] - xs[0] > plot.width() * 0.5,
                "the sweep covers only {:.1} px of the {} px display",
                xs[STEPS - 1] - xs[0],
                plot.width()
            );
        }
    }

    #[test]
    fn the_history_fixture_has_a_real_level_envelope() {
        let h = fx_look::analysis::History::fixture();
        assert!(h.trace().len() > 60);
        assert_eq!(h.trace().len(), h.level_trace().len());
        let min = h
            .level_trace()
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min);
        let max = h
            .level_trace()
            .iter()
            .map(|p| p.1)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(max - min > 12.0, "flat level history: {min}..{max}");
        assert!(h.reduction_db() > 0.0);
    }

    #[test]
    fn the_analyzer_and_history_draw_without_a_tap() {
        let _live = live_guard();
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1100.0, 900.0);
        for slot in 0..2 {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].inserts[slot],
                Insert::new(p.tracks[0].inserts[slot].kind)
            );
        }
        // With a published tap snapshot the same windows draw the spectrum, the level history
        // and the GR trace.
        fx_look::analysis::publish(fx_look::analysis::Live {
            pre: Some(fx_look::analysis::Spectrum::fixture()),
            post: Some(fx_look::analysis::Spectrum::fixture()),
            history: Some(fx_look::analysis::History::fixture()),
            spectral: Some(fx_look::analysis::SpectralCurve::fixture()),
            motion: None,
            revision: 1,
        });
        for slot in 0..2 {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].inserts[slot],
                Insert::new(p.tracks[0].inserts[slot].kind),
                "drawing the analyzer changed the insert"
            );
        }
        fx_look::analysis::clear();
    }

    /// A live tap snapshot: the insert's input and output peaks (linear) and its reduction.
    fn tap_live(in_peak: f32, out_peak: f32, reduction_db: f32) -> fx_look::analysis::Live {
        let history = fx_look::analysis::History::new(
            in_peak,
            in_peak,
            out_peak,
            reduction_db,
            (0..120)
                .map(|i| (-(i as f32) / 60.0, reduction_db))
                .collect(),
        );
        fx_look::analysis::Live {
            history: Some(history),
            ..Default::default()
        }
    }

    #[test]
    fn silence_reads_exactly_zero_gain_reduction_in_the_number_the_needle_and_the_trace() {
        // Traven: "there was just a point where it was showing negative 8.5 without any audio
        // ... and obviously a compressor should be at zero dB unless you're doing compression."
        // At rest the number is exactly 0.0, the needle has no length and the trace has nothing
        // above the top edge -- in the first frames before the tap publishes, and on a live tap
        // whose engine says 0 dB of reduction.
        let no_tap = fx_look::analysis::Live::default();
        let levels = dyn_levels(0.0, &no_tap);
        assert_eq!(levels.gr_db, 0.0_f32);
        assert_eq!(meter_text(levels.gr_db), "0.0");
        let reading = fx_look::GrBallistics::default().update(levels.gr_db, 1.0 / 60.0);
        assert_eq!(reading.level, 0.0_f32);
        assert_eq!(reading.peak, 0.0_f32);
        assert_eq!(fx_look::GrBallistics::fraction(reading.level), 0.0_f32);
        // A live tap on silence: 0 peaks and 0 dB of reduction.
        let live = tap_live(0.0, 0.0, 0.0);
        let levels = dyn_levels(0.0, &live);
        assert_eq!(
            levels,
            DynLevels {
                in_db: LEVEL_FLOOR_DB,
                gr_db: 0.0,
                out_db: LEVEL_FLOOR_DB,
            }
        );
        assert_eq!(meter_text(levels.gr_db), "0.0");
        let trace: Vec<f32> = live
            .history
            .as_ref()
            .map(|h| h.trace().iter().map(|(_, gr)| *gr).collect())
            .unwrap_or_default();
        assert!(!trace.is_empty());
        assert!(!gr_trace_visible(&fx_look::GrBallistics::trace(&trace)));
    }

    #[test]
    fn a_signal_below_the_threshold_reads_exactly_zero_gain_reduction() {
        // The "unless you're doing compression" half: audio is present (-40 dBFS) but the
        // engine's compressor is under its threshold, so its reduction is exactly 0 dB and the
        // face reads 0.0 -- number, needle and trace.
        let live = tap_live(10f32.powf(-40.0 / 20.0), 10f32.powf(-40.0 / 20.0), 0.0);
        let levels = dyn_levels(0.0, &live);
        assert_eq!(levels.gr_db, 0.0_f32);
        assert_eq!(meter_text(levels.gr_db), "0.0");
        assert_eq!(fx_look::GrBallistics::fraction(levels.gr_db), 0.0_f32);
        // The meter still knows there is audio (IN is real), it just is not compressing.
        assert!((levels.in_db + 40.0).abs() < 0.01, "IN {}", levels.in_db);
        let trace: Vec<f32> = live
            .history
            .as_ref()
            .map(|h| h.trace().iter().map(|(_, gr)| *gr).collect())
            .unwrap_or_default();
        assert!(!gr_trace_visible(&fx_look::GrBallistics::trace(&trace)));
        // A reduction that is only a residue of the last release is snapped to exact rest.
        assert_eq!(gr_face_db(0.02), 0.0);
        assert!((gr_face_db(0.2) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_compressor_meters_never_show_a_stale_level_at_rest() {
        // The old IN number came from the engine's `fx_input` meter, which is the Space
        // Designer's decaying input: a compressor at rest could read its leftover negative
        // level (Traven's -8.5 dB) and OUT was that level minus the reduction. With no tap
        // there is no measured level, so both sit on the floor; with a tap they are the
        // insert's own peaks.
        let no_tap = fx_look::analysis::Live::default();
        let levels = dyn_levels(28.5, &no_tap);
        assert_eq!(levels.in_db, LEVEL_FLOOR_DB);
        assert_eq!(levels.out_db, LEVEL_FLOOR_DB);
        assert_eq!(levels.gr_db, 28.5);
        // Live: -6 dB in and -20 dB out read as those numbers, whatever the reduction is.
        let live = tap_live(10f32.powf(-6.0 / 20.0), 10f32.powf(-20.0 / 20.0), 14.0);
        let levels = dyn_levels(14.0, &live);
        assert!((levels.in_db + 6.0).abs() < 0.01, "IN {}", levels.in_db);
        assert!((levels.out_db + 20.0).abs() < 0.01, "OUT {}", levels.out_db);
        assert!((levels.gr_db - 14.0).abs() < 1e-4);
    }

    #[test]
    fn a_bad_reduction_number_reads_as_silence_not_a_number() {
        let no_tap = fx_look::analysis::Live::default();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -12.0] {
            let levels = dyn_levels(bad, &no_tap);
            assert_eq!(levels.gr_db, 0.0, "{bad} became {}", levels.gr_db);
            assert_eq!(meter_text(levels.gr_db), "0.0");
        }
    }

    /// What the engine's motion snapshot maps to on the display side: each effect's kind and
    /// the values the windows draw (the engine type is tested in the engine crate).
    #[test]
    fn the_engine_motion_maps_into_the_display_snapshot() {
        use fx_look::analysis::{Motion, MotionKind};
        use prowave_engine::{FxMotion, MotionData, MotionSource};
        let data = MotionData {
            motion: FxMotion {
                source: MotionSource::Chorus,
                active: true,
                phase: 0.25,
                rate_hz: 0.6,
                depth: 3.0,
                voices: 2,
                voice_delay_ms: [13.0, 10.0, 0.0, 0.0],
                voice_pan: [-1.0, 1.0, 0.0, 0.0],
                ..FxMotion::default()
            },
            level_db: [-9.0, -11.0],
            input_db: -20.0,
            onset_count: 3,
            sample_rate: 44_100.0,
        };
        let m = Motion::from_engine(&data);
        assert_eq!(m.kind, MotionKind::Chorus);
        assert!(m.active && m.has_signal());
        assert!((m.phase - 0.25).abs() < 1e-6);
        assert!((m.voice_delay_ms[1] - 10.0).abs() < 1e-6);
        assert_eq!(m.onset_count, 3);
        assert!((m.sample_rate - 44_100.0).abs() < 1e-3);
        // Silence has nothing to animate, so a window at rest asks for no repaints.
        let quiet = Motion {
            level_db: [-120.0, -120.0],
            input_db: -120.0,
            ..m
        };
        assert!(!quiet.has_signal());
        // A different effect reports its own kind.
        let delay = Motion::from_engine(&MotionData {
            motion: FxMotion {
                source: MotionSource::Delay,
                active: true,
                delay_ms: [375.0, 375.0],
                feedback: 0.35,
                ..FxMotion::default()
            },
            level_db: [-120.0; 2],
            input_db: -120.0,
            ..MotionData::default()
        });
        assert_eq!(delay.kind, MotionKind::Delay);
        assert!((delay.delay_ms[0] - 375.0).abs() < 1e-6);
        assert!(!delay.has_signal(), "no level yet: nothing to animate");
    }

    /// The Tape Delay's echo field is driven by the published motion: the now line restarts on
    /// an onset, the echoes are lit when the line crosses them (with the measured level of the
    /// side they are on), and a new onset starts a fresh, dark sweep.
    #[test]
    fn the_delay_echo_field_animates_from_the_published_motion() {
        let _live = live_guard();
        use fx_look::analysis::{Live, Motion, MotionKind};
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay)];
        p.tracks[0].inserts[0].params[0] = 375.0;
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1100.0, 900.0);
        s.mixer.fx_window = Some((0, 0));
        let motion = |onset: u32| Motion {
            kind: MotionKind::Delay,
            active: true,
            delay_ms: [375.0, 375.0],
            feedback: 0.35,
            ping_pong: 1.0,
            mix: 0.3,
            level_db: [-12.0, -18.0],
            input_db: -20.0,
            onset_count: onset,
            sample_rate: 48_000.0,
            ..Motion::default()
        };
        let publish = |m: Motion| {
            fx_look::analysis::publish(Live {
                pre: None,
                post: None,
                history: None,
                spectral: None,
                motion: Some(m),
                revision: 1,
            });
        };
        let mut frame = |h: &mut crate::ui_test::Harness| {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        };
        // The first onset starts the now line at zero; no echo is lit yet.
        publish(motion(1));
        frame(&mut h);
        let field = FxView::load(&h.ctx, 0, 0).delay_field;
        assert_eq!(field.onset_seen, 1);
        assert!(
            field.line < 0.02,
            "the line starts at the onset: {}",
            field.line
        );
        assert!(field.lit_db[0].iter().all(|db| !db.is_finite()));
        // The tap sits at the delay time; the first echo at twice it. Nearly a second later
        // the line has crossed both, so the 750 ms echo is lit with the level of the side
        // ping-pong moved it to (the right, -18 dBFS here).
        for _ in 0..55 {
            frame(&mut h);
        }
        let field = FxView::load(&h.ctx, 0, 0).delay_field;
        assert!(
            field.line > 0.85 && field.line < 1.05,
            "line {}",
            field.line
        );
        assert!(
            (field.lit_db[0][0] - (-18.0)).abs() < 1.0,
            "first echo on the right: {}",
            field.lit_db[0][0]
        );
        assert!(
            field.ripple_at[0][0].is_finite(),
            "the crossing made a ripple"
        );
        // The other tap's first echo stays on the left and carries the left level.
        assert!((field.lit_db[1][0] - (-12.0)).abs() < 1.0);
        // A new onset restarts the line and clears the sweep.
        publish(motion(2));
        frame(&mut h);
        let field = FxView::load(&h.ctx, 0, 0).delay_field;
        assert_eq!(field.onset_seen, 2);
        assert!(field.line < 0.02, "a new onset restarts the line");
        assert!(field.lit_db[0].iter().all(|db| !db.is_finite()));
        fx_look::analysis::clear();
    }

    /// Both modulation displays draw from the published LFO without touching the insert:
    /// the chorus voice field and the phaser's response curve, on the same window harness as
    /// the real app.
    #[test]
    fn the_chorus_and_phaser_displays_draw_from_the_published_lfo() {
        let _live = live_guard();
        use fx_look::analysis::{Live, Motion};
        for (kind, motion) in [
            (FxKind::Chorus, Motion::chorus_fixture()),
            (FxKind::Phaser, Motion::phaser_fixture()),
        ] {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(kind)];
            let mut s = UiState::new();
            let meters = Meters::default();
            let mut h = crate::ui_test::Harness::new(1100.0, 900.0);
            s.mixer.fx_window = Some((0, 0));
            fx_look::analysis::publish(Live {
                pre: None,
                post: Some(fx_look::analysis::Spectrum::fixture()),
                history: None,
                spectral: None,
                motion: Some(motion),
                revision: 1,
            });
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].inserts[0],
                Insert::new(kind),
                "{:?} drawing changed the insert",
                kind
            );
            fx_look::analysis::clear();
        }
    }

    #[test]
    fn the_sketch_shapes_and_target_interpolate_like_the_curve_that_was_drawn() {
        // The unit shapes: a bell is 1 at its centre and falls away; shelves go from 1 to 0.
        assert!((bell_unit(1_000.0, 1_000.0, 1.0) - 1.0).abs() < 1e-6);
        assert!(bell_unit(2_000.0, 1_000.0, 1.0) < 0.5);
        assert!(bell_unit(1_000.0, 1_000.0, 8.0) > bell_unit(1_500.0, 1_000.0, 8.0));
        assert!((low_shelf_unit(100.0, 1_000.0) - 1.0).abs() < 0.02);
        assert!(low_shelf_unit(10_000.0, 1_000.0) < 0.02);
        assert!(high_shelf_unit(10_000.0, 1_000.0) > 0.98);
        assert!((low_shelf_unit(1_000.0, 1_000.0) - 0.5).abs() < 1e-6);
        // The drawn curve is read in log frequency, held flat outside the drawn points.
        let drawn = [(100.0, 3.0), (1_000.0, -6.0), (10_000.0, 4.0)];
        assert!((sketch_target_at(&drawn, 10.0) - 3.0).abs() < 1e-6);
        assert!((sketch_target_at(&drawn, 100_000.0) - 4.0).abs() < 1e-6);
        assert!((sketch_target_at(&drawn, 1_000.0) + 6.0).abs() < 1e-6);
        // Halfway between 100 Hz and 1 kHz in log space is between the two heights.
        let midway = sketch_target_at(&drawn, (100.0f32 * 1_000.0).sqrt());
        assert!(midway < 2.0 && midway > -6.0, "midway {midway}");
        // The resampled grid covers the display range, in order.
        let grid = sketch_grid(&drawn, 32);
        assert_eq!(grid.len(), 33);
        assert!((grid[0].0 - 20.0).abs() < 0.01);
        assert!((grid[32].0 - 20_000.0).abs() < 1.0);
        assert!(grid.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn the_sketch_fit_recovers_the_shapes_the_curve_was_drawn_with() {
        let kind = FxKind::ChannelEq;
        let specs = band_specs(kind);
        let infos = kind.params();
        // Draw a curve the engine itself can make: a low shelf, a bell and a high shelf.
        let mut source = kind.defaults();
        source[prowave_engine::eq::index(0, prowave_engine::eq::field::TYPE)] =
            shape_value(prowave_engine::eq::BandKind::LowShelf);
        source[prowave_engine::eq::index(0, prowave_engine::eq::field::GAIN)] = 5.0;
        source[prowave_engine::eq::index(0, prowave_engine::eq::field::FREQ)] = 120.0;
        source[prowave_engine::eq::index(1, prowave_engine::eq::field::TYPE)] =
            shape_value(prowave_engine::eq::BandKind::Bell);
        source[prowave_engine::eq::index(1, prowave_engine::eq::field::GAIN)] = -6.0;
        source[prowave_engine::eq::index(1, prowave_engine::eq::field::FREQ)] = 900.0;
        source[prowave_engine::eq::index(1, prowave_engine::eq::field::Q)] = 1.4;
        source[prowave_engine::eq::index(2, prowave_engine::eq::field::TYPE)] =
            shape_value(prowave_engine::eq::BandKind::HighShelf);
        source[prowave_engine::eq::index(2, prowave_engine::eq::field::GAIN)] = 4.0;
        source[prowave_engine::eq::index(2, prowave_engine::eq::field::FREQ)] = 8_000.0;
        let source = kind.clamp_params(source);
        let drawn: Vec<(f32, f32)> = (0..=64)
            .map(|i| {
                let hz = DISPLAY_LOW_HZ * 1000f32.powf(i as f32 / 64.0);
                (hz, 0.0)
            })
            .collect();
        let freqs: Vec<f32> = drawn.iter().map(|(hz, _)| *hz).collect();
        let curve = prowave_engine::response_db(kind, source, &freqs, CURVE_RATE);
        let drawn: Vec<(f32, f32)> = freqs.iter().copied().zip(curve).collect();
        let (fits, rms) = sketch_fit_bands(kind, specs, infos, &drawn);
        assert_eq!(fits.len(), prowave_engine::eq::BANDS);
        assert!(
            rms < 1.0,
            "the engine's own curve should fit well, RMS {rms}"
        );
        // The gains stay inside the engine's ±30 dB limit for every band.
        for fit in &fits {
            let info = &infos[prowave_engine::eq::index(0, prowave_engine::eq::field::GAIN)];
            assert!(fit.gain >= info.min && fit.gain <= info.max);
        }
        // A wildly loud target is clamped rather than written out of range.
        let loud: Vec<(f32, f32)> = drawn.iter().map(|(hz, _)| (*hz, 40.0)).collect();
        let (loud_fits, _) = sketch_fit_bands(kind, specs, infos, &loud);
        for fit in &loud_fits {
            assert!(fit.gain <= 30.0 + 1e-4, "gain {} left the limit", fit.gain);
        }
    }

    #[test]
    fn the_sketch_tool_draws_and_fits_the_bands_as_one_gesture() {
        use prowave_engine::eq::{self, field};
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::ChannelEq)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        let show_all = |h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState| {
            h.frame(vec![], |ui| show(ui.ctx(), p, s, &meters));
        };
        for _ in 0..4 {
            show_all(&mut h, &mut p, &mut s);
        }
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .expect("the window is on screen");
        let plot = display_rect(win);
        // Click the Sketch pill (top left of the display) to take the pencil.
        let pill = pos2(
            win.left() + 14.0 + 46.0,
            win.top() + fx_look::TOP_BAR_H + 25.0,
        );
        h.click(pill, |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        for _ in 0..2 {
            show_all(&mut h, &mut p, &mut s);
        }
        let view = h
            .ctx
            .data(|d| d.get_temp::<FxView>(FxView::key(0, 0)))
            .expect("view state");
        assert_eq!(view.eq_tool, EqTool::Sketch, "the pencil is out");
        // Draw a broad low bump across the display: the fit has to place bands on it.
        let y = plot.center().y - plot.height() * 0.15;
        let path = [
            pos2(plot.left() + 40.0, plot.center().y),
            pos2(plot.left() + plot.width() * 0.35, y),
            pos2(plot.left() + plot.width() * 0.60, y),
            pos2(plot.right() - 40.0, plot.center().y),
        ];
        h.drag(&path, egui::PointerButton::Primary, |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        show_all(&mut h, &mut p, &mut s);
        let after = p.tracks[0].inserts[0].params;
        let any_gain = (0..eq::BANDS).any(|band| {
            after[eq::index(band, field::GAIN)].abs() > 0.5
                && after[eq::index(band, field::ON)] >= 0.5
        });
        assert!(any_gain, "the fitted bands set a gain somewhere");
        let view = h
            .ctx
            .data(|d| d.get_temp::<FxView>(FxView::key(0, 0)))
            .expect("view state");
        let fit = view.sketch_fit.expect("a fit confirmation");
        assert!(fit.fitted > 0, "the fit used no bands");
        assert!(fit.rms_db.is_finite());
        // One gesture is one undo step in the plug-in's own history.
        assert_eq!(view.undo.len(), 1, "the whole fit is one undo step");
    }

    #[test]
    fn spectral_bands_are_not_drawn_as_broadband_dynamic_bands() {
        use prowave_engine::eq::{self, field};
        let kind = FxKind::ChannelEq;
        let specs = band_specs(kind);
        let mut p = kind.defaults();
        // Band 0 is a low shelf with a -12 dB range: a normal dynamic band.
        p[eq::index(0, field::DYN_RANGE)] = -12.0;
        assert!(band_dynamic(&specs[0], &p));
        assert!(!band_spectral(&specs[0], &p));
        assert!(!any_spectral(&p));
        // In spectral mode it moves per frequency instead: no broadband shade, and the window
        // shows the processing resolution.
        p[eq::SPECTRAL_MODE] = 1.0;
        assert!(!band_dynamic(&specs[0], &p));
        assert!(band_spectral(&specs[0], &p));
        assert!(any_spectral(&p));
        for resolution in prowave_engine::spectral::Resolution::ALL {
            p[eq::SPECTRAL_RESOLUTION] = resolution.value();
            assert_eq!(eq::spectral_resolution(&p), resolution);
            assert!(!resolution_name(resolution).is_empty());
        }
    }

    #[test]
    fn the_spectral_toggle_and_resolution_are_real_controls() {
        use prowave_engine::eq::{self, field};
        let kind = FxKind::ChannelEq;
        let mut p = Project::empty();
        let mut insert = Insert::new(kind);
        // One bell at 1 kHz, static, selected so the band panel is on screen.
        insert.params[eq::index(0, field::ON)] = 1.0;
        insert.params[eq::index(0, field::TYPE)] = 0.0;
        insert.params[eq::index(0, field::FREQ)] = 1_000.0;
        insert.params[eq::index(0, field::GAIN)] = 0.0;
        insert.params[eq::index(0, field::Q)] = 2.0;
        p.tracks[0].inserts = vec![insert];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        shot_select(&egui::Context::default(), 0, 0, Some(0), 12.0);
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .expect("the window is on screen");
        // The round-3 band panel floats by its node: below it when it fits, else above, else
        // beside it at the display's bottom (band_panel). SPECTRAL sits in its dynamics row.
        let plot = display_rect(win);
        let spec0 = band_specs(FxKind::ChannelEq)[0];
        let node = band_point(&spec0, &p.tracks[0].inserts[0].params, plot, 12.0);
        let (pw, ph) = (500.0f32, 232.0f32);
        let mut px = (node.x - pw * 0.5).clamp(plot.left() + 8.0, plot.right() - pw - 8.0);
        let py = if node.y + 22.0 + ph <= plot.bottom() - 4.0 {
            node.y + 22.0
        } else if node.y - 22.0 - ph >= plot.top() + 40.0 {
            node.y - 22.0 - ph
        } else {
            px = if node.x + 30.0 + pw <= plot.right() - 8.0 { node.x + 30.0 } else { node.x - 30.0 - pw };
            plot.bottom() - ph - 8.0
        };
        let panel = Rect::from_min_size(pos2(px, py), egui::vec2(pw, ph));
        let dy = panel.top() + 130.0;
        let spectral_btn = pos2(panel.left() + 310.0 + 42.0, dy + 22.0 + 12.0);
        h.click(spectral_btn, |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        let on = p.tracks[0].inserts[0].params;
        assert_eq!(
            on[eq::SPECTRAL_MODE],
            1.0,
            "the bars button turns spectral on"
        );
        assert!(
            (on[eq::index(0, field::DYN_RANGE)] + 6.0).abs() < 1e-4,
            "a static band gets a gentle range when it is made spectral, got {}",
            on[eq::index(0, field::DYN_RANGE)]
        );
        // Clicking it again turns the mode off and leaves the range alone.
        h.click(spectral_btn, |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        let off = p.tracks[0].inserts[0].params;
        assert_eq!(off[eq::SPECTRAL_MODE], 0.0);
        assert!((off[eq::index(0, field::DYN_RANGE)] + 6.0).abs() < 1e-4);

        // With spectral on and the dynamics panel open, the resolution control sets the shared
        // FFT resolution parameter.
        p.tracks[0].inserts[0].params[eq::SPECTRAL_MODE] = 1.0;
        p.tracks[0].inserts[0].params[eq::SPECTRAL_RESOLUTION] = 1.0;
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        // The round-3 panel shows its dynamics row always; the resolution control sits under
        // SPECTRAL while spectral is on (Low / Medium / High).
        let rx = panel.left() + 310.0;
        h.click(pos2(rx + 130.0, dy + 56.0 + 13.0), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(
            p.tracks[0].inserts[0].params[eq::SPECTRAL_RESOLUTION],
            2.0,
            "clicking High sets the processing resolution parameter"
        );
    }

    #[test]
    fn the_eq_bands_drag_add_and_off() {
        use prowave_engine::eq::{self, field};
        let kind = FxKind::ChannelEq;
        let specs = band_specs(kind);
        // Both EQ windows are the engine's one twelve-band table.
        assert_eq!(specs.len(), eq::BANDS);
        assert_eq!(kind.params().len(), eq::PARAMS);
        assert_eq!(band_specs(FxKind::MultiEq).len(), eq::BANDS);
        let infos = kind.params();
        let mut raw = kind.defaults();
        raw[eq::index(1, field::FREQ)] = 600.0;
        raw[eq::index(1, field::GAIN)] = -3.5;
        raw[eq::index(1, field::Q)] = 1.4;
        let params = kind.clamp_params(raw);
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0));
        let range = 12.0;
        // The bell's node is at its own frequency and gain, and hit-testing finds it.
        let bell = specs[1];
        let at = band_point(&bell, &params, plot, range);
        assert_eq!(
            band_at(kind, &params, &[false; MAX_VIEW_BANDS], at, plot, range),
            Some(1)
        );
        assert_eq!(
            band_at(
                kind,
                &params,
                &[false; MAX_VIEW_BANDS],
                at + egui::vec2(40.0, 0.0),
                plot,
                range
            ),
            None
        );
        // Dragging right moves the frequency up, dragging down lowers the gain.
        let writes = drag_band(&bell, &params, infos, 30.0, 10.0, plot, range, false, false);
        let freq_index = eq::index(1, field::FREQ);
        let gain_index = eq::index(1, field::GAIN);
        let q_index = eq::index(1, field::Q);
        let freq = writes
            .iter()
            .find(|(p, _)| *p == freq_index)
            .map(|(_, v)| *v)
            .unwrap();
        let gain = writes
            .iter()
            .find(|(p, _)| *p == gain_index)
            .map(|(_, v)| *v)
            .unwrap();
        assert!(freq > params[freq_index], "freq {freq}");
        assert!(gain < params[gain_index], "gain {gain}");
        // A Cmd-drag writes Q, not frequency.
        let q = drag_band(&bell, &params, infos, 0.0, 20.0, plot, range, false, true);
        assert!(q.iter().all(|(p, _)| *p == q_index), "{q:?}");
        // Shift is finer than a plain drag.
        let plain = drag_band(&bell, &params, infos, 0.0, 40.0, plot, range, false, false);
        let fine = drag_band(&bell, &params, infos, 0.0, 40.0, plot, range, true, false);
        let plain_gain = plain.iter().find(|(p, _)| *p == gain_index).unwrap().1;
        let fine_gain = fine.iter().find(|(p, _)| *p == gain_index).unwrap().1;
        let change = plain_gain - params[gain_index];
        let expected = -40.0 * range / (plot.height() * 0.42);
        assert!(
            (change - expected).abs() < 1e-3,
            "change {change} expected {expected}"
        );
        assert!((fine_gain - params[gain_index] - change * 0.25).abs() < 1e-3);

        // A click in the middle of a fresh EQ places a bell on the first free band, and the
        // click marks that band as used.
        let mut view = FxView::default();
        let mut all_used = [true; MAX_VIEW_BANDS];
        assert_eq!(
            free_band(
                specs,
                &params,
                &all_used,
                hz_of_x(plot.center().x, plot),
                plot
            ),
            None
        );
        let hz = hz_of_x(plot.center().x, plot);
        let flat = kind.defaults();
        let shape = click_shape(hz, plot);
        assert_eq!(shape, prowave_engine::eq::BandKind::Bell);
        let mut edits = Vec::new();
        let index = free_band(specs, &flat, &[false; MAX_VIEW_BANDS], hz, plot).unwrap();
        assert_eq!(specs[index].kind(&flat), shape);
        place_band(
            &mut view,
            &specs[index],
            &flat,
            infos,
            hz,
            3.0,
            shape,
            &mut edits,
        );
        assert!(view.used[index]);
        assert!(edits
            .iter()
            .any(|e| { e.param == eq::index(index, field::GAIN) && (e.value - 3.0).abs() < 1e-4 }));
        assert!(edits
            .iter()
            .any(|e| e.param == eq::index(index, field::FREQ)));
        assert!(edits.iter().any(|e| e.param == eq::index(index, field::ON)));
        // The click near the low edge wants a low shelf, so the first band takes it.
        let low = click_shape(hz_of_x(plot.left() + 4.0, plot), plot);
        assert_eq!(low, prowave_engine::eq::BandKind::LowShelf);
        // Off turns the band off; on brings its settings back (they are not cleared).
        let mut off_edits = Vec::new();
        band_off(&mut view, &specs[1], &params, &mut off_edits);
        assert_eq!(off_edits.last().map(|e| e.value), Some(0.0));
        assert_eq!(
            off_edits.last().map(|e| e.param),
            Some(eq::index(1, field::ON))
        );
        let mut back = params;
        back[eq::index(1, field::ON)] = 0.0;
        let mut on_edits = Vec::new();
        band_off(&mut view, &specs[1], &back, &mut on_edits);
        assert_eq!(on_edits.last().map(|e| e.value), Some(1.0));
        all_used[0] = false;
        assert_eq!(
            free_band(
                specs,
                &params,
                &all_used,
                hz_of_x(plot.center().x, plot),
                plot
            ),
            Some(0)
        );
    }

    #[test]
    fn one_drag_on_the_ring_makes_a_band_dynamic() {
        use prowave_engine::eq::{self, field, AUTO_THRESHOLD};
        let kind = FxKind::ChannelEq;
        let specs = band_specs(kind);
        let infos = kind.params();
        let bell = specs[1];
        let mut raw = kind.defaults();
        raw[eq::index(1, field::GAIN)] = -3.0;
        let params = kind.clamp_params(raw);
        let range_index = eq::index(1, field::DYN_RANGE);
        let thr_index = eq::index(1, field::DYN_THRESHOLD);
        let read = |writes: &[(usize, f32)], p: usize| {
            writes.iter().find(|(q, _)| *q == p).map(|(_, v)| *v)
        };
        // Pulling the ring down compresses: a negative range, and the band gets the Auto
        // threshold (the default a new Pro-Q dynamic band has).
        let writes = drag_dyn_range(&bell, &params, infos, 20.0, 0.5, false);
        let range = read(&writes, range_index).unwrap();
        assert!((range + 10.0).abs() < 1e-3, "{range}");
        assert_eq!(read(&writes, thr_index), Some(AUTO_THRESHOLD));
        // Pulling it up expands: the same gesture, a positive range.
        let writes = drag_dyn_range(&bell, &params, infos, -12.0, 0.5, false);
        let range = read(&writes, range_index).unwrap();
        assert!((range - 6.0).abs() < 1e-3, "{range}");
        // Shift is a quarter of the speed and stops on 0 crossing it, so static is easy to hit.
        let writes = drag_dyn_range(&bell, &params, infos, 20.0, 0.5, true);
        assert!((read(&writes, range_index).unwrap() + 2.5).abs() < 1e-3);
        let mut dynamic = params;
        dynamic[range_index] = -2.0;
        let writes = drag_dyn_range(&bell, &dynamic, infos, -8.0, 0.5, false);
        assert_eq!(
            read(&writes, range_index),
            Some(0.0),
            "crossing stops on static"
        );
        // A shape without a gain has no dynamic range.
        let mut cut = kind.defaults();
        cut[eq::index(0, field::TYPE)] = shape_value(prowave_engine::eq::BandKind::LowCut);
        assert!(drag_dyn_range(&specs[0], &cut, infos, 20.0, 0.5, false).is_empty());
        // The band menu's Make dynamic is a gentle -6 dB compression at the Auto threshold.
        assert_eq!(
            make_dynamic(&bell),
            [(range_index, -6.0), (thr_index, AUTO_THRESHOLD)]
        );
        // The drawn move is held inside the band's own range.
        assert_eq!(live_dyn(-6.0, -12.0), -6.0);
        assert_eq!(live_dyn(-6.0, 4.0), 0.0);
        assert_eq!(live_dyn(0.0, -3.0), 0.0);
        assert!(band_dynamic(&bell, &params) == false);
        assert!(band_dynamic(&bell, &dynamic));
    }

    #[test]
    fn dragging_an_eq_node_in_the_window_moves_the_band() {
        use prowave_engine::eq::{self, field};
        let mut p = Project::empty();
        let mut insert = Insert::new(FxKind::ChannelEq);
        // A bell on band 1, 1 kHz and 0 dB, so it is drawn and can be grabbed.
        insert.params[eq::index(1, field::FREQ)] = 1_000.0;
        insert.params[eq::index(1, field::GAIN)] = 6.0;
        p.tracks[0].inserts = vec![insert];
        // Band 1 is the selected band, so its node is live even before the drag.
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        let show_all = |h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState| {
            h.frame(vec![], |ui| show(ui.ctx(), p, s, &meters));
        };
        for _ in 0..4 {
            show_all(&mut h, &mut p, &mut s);
        }
        // Select band 1 (the band panel's next arrow), then find its node in the display.
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .expect("the window is on screen");
        let plot = Rect::from_min_max(
            pos2(win.left(), win.top() + fx_look::TOP_BAR_H),
            pos2(win.right(), win.bottom() - fx_look::BOTTOM_BAR_H),
        );
        let params = p.tracks[0].inserts[0].params;
        let freq_index = eq::index(1, field::FREQ);
        let gain_index = eq::index(1, field::GAIN);
        assert_eq!(params[freq_index], 1_000.0);
        let node = pos2(
            x_of_hz(params[freq_index], plot),
            y_of_db(params[gain_index], plot, 12.0),
        );
        let path = [
            node,
            node + egui::vec2(30.0, 0.0),
            node + egui::vec2(60.0, 30.0),
        ];
        h.drag(&path, egui::PointerButton::Primary, |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        show_all(&mut h, &mut p, &mut s);
        let after = p.tracks[0].inserts[0].params;
        assert!(
            after[freq_index] > 1_000.0,
            "frequency stayed at {}",
            after[freq_index]
        );
        assert!(
            after[gain_index] < 5.0,
            "gain stayed at {}",
            after[gain_index]
        );
        assert_eq!(p.tracks[0].inserts[0].kind, FxKind::ChannelEq);
    }

    #[test]
    fn presets_filter_step_and_apply() {
        use preset_api;
        let presets = preset_api::list(FxKind::ChannelEq);
        assert!(presets.len() >= 3, "no factory presets: {}", presets.len());
        // Search matches the name and the " · " category.
        let vocal = preset_api::filter(&presets, "vocal", &[], false);
        assert!(!vocal.is_empty());
        assert!(vocal.iter().all(|p| p.name.to_lowercase().contains("vocal")
            || preset_api::category(p).to_lowercase().contains("vocal")));
        // A favourite sorts first.
        let favourite = presets.last().unwrap().name.clone();
        let sorted = preset_api::filter(&presets, "", std::slice::from_ref(&favourite), false);
        assert_eq!(sorted.first().map(|p| p.name.clone()), Some(favourite));
        // Steps wrap in both directions.
        let first = preset_api::list(FxKind::ChannelEq)
            .first()
            .unwrap()
            .name
            .clone();
        let last = preset_api::list(FxKind::ChannelEq)
            .last()
            .unwrap()
            .name
            .clone();
        assert_eq!(
            preset_api::previous(FxKind::ChannelEq, &first).map(|p| p.name),
            Some(last.clone())
        );
        assert_eq!(
            preset_api::next(FxKind::ChannelEq, &last).map(|p| p.name),
            Some(first)
        );
        // Applying a preset writes its parameters and remembers its name.
        let preset = presets[0].clone();
        let mut insert = Insert::new(FxKind::ChannelEq);
        let mut view = FxView::default();
        apply_preset(&mut insert, 97, 0, &mut view, &preset, 100.0);
        let expected = preset_api::load(FxKind::ChannelEq, &preset.name).unwrap();
        assert_eq!(insert.params, expected);
        assert_eq!(
            preset_api::preset_name(97, 0).as_deref(),
            Some(preset.name.as_str())
        );
        assert_eq!(view.undo.len(), 1, "one undo step for the preset change");
        preset_api::set_preset_name(97, 0, None);
    }

    #[test]
    fn the_preset_browser_filters_and_sorts_by_the_persisted_favourites() {
        use preset_api;
        let presets = preset_api::list(FxKind::Limiter);
        assert!(presets.len() >= 2);
        let favourite = presets[1].name.clone();
        // The favourites-only filter leaves exactly the starred presets.
        let only = preset_api::filter(&presets, "", std::slice::from_ref(&favourite), true);
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].name, favourite);
        assert!(
            preset_api::filter(&presets, "", &[], true).is_empty(),
            "no favourites, nothing to list"
        );
        // The star writes the same list the browser reads (the module persists it on disk).
        preset_api::toggle_favourite(FxKind::Limiter, &favourite);
        assert!(preset_api::favourites(FxKind::Limiter).contains(&favourite));
        let now = preset_api::filter(&presets, "", &preset_api::favourites(FxKind::Limiter), true);
        assert_eq!(now.len(), 1);
        assert_eq!(now[0].name, favourite);
        preset_api::toggle_favourite(FxKind::Limiter, &favourite);
        assert!(preset_api::favourites(FxKind::Limiter).is_empty());
    }

    #[test]
    fn the_snapshot_buttons_switch_and_copy() {
        // A/B/C/D live in `crate::fx_presets`, keyed by strip and slot: use a slot no other
        // test touches.
        let (ti, slot) = (96, 1);
        let mut insert = Insert::new(FxKind::Compressor);
        insert.params[0] = -20.0;
        let mut view = FxView::default();
        let mut now = 100.0;
        // Storing B keeps A as it is; switching restores the stored sound.
        switch_snapshot(ti, slot, &mut view, &mut insert, 1, now);
        assert_eq!(crate::fx_presets::ab_active(ti, slot), 1);
        assert_eq!(insert.params[0], -20.0, "an empty slot keeps the sound");
        insert.params[0] = -35.0;
        now += 1.0;
        switch_snapshot(ti, slot, &mut view, &mut insert, 0, now);
        assert_eq!(insert.params[0], -20.0);
        now += 1.0;
        switch_snapshot(ti, slot, &mut view, &mut insert, 1, now);
        assert_eq!(insert.params[0], -35.0);
        // Copy A to C and switch to it.
        assert!(crate::fx_presets::ab_copy(ti, slot, 0, 2, &insert.params));
        switch_snapshot(ti, slot, &mut view, &mut insert, 2, now + 1.0);
        assert_eq!(insert.params[0], -20.0);
        crate::fx_presets::set_insert_state(ti, slot, Default::default());
    }

    #[test]
    fn the_plugin_undo_history_records_one_step_per_gesture() {
        let mut view = FxView::default();
        let start = Insert::new(FxKind::Limiter).params;
        let mut changed = start;
        changed[0] = 6.0;
        record_change(&mut view, start, 10.0);
        assert_eq!(view.undo.len(), 1);
        // A second change inside the same gesture is folded into it.
        record_change(&mut view, changed, 10.1);
        assert_eq!(view.undo.len(), 1);
        // A new gesture, after a pause, is its own step.
        let mut later = changed;
        later[0] = 9.0;
        record_change(&mut view, changed, 11.0);
        assert_eq!(view.undo.len(), 2);
        assert_eq!(undo_params(&mut view, later), Some(changed));
        assert_eq!(view.redo.len(), 1);
        assert_eq!(redo_params(&mut view, changed), Some(later));
    }

    #[test]
    fn a_programmatic_change_does_not_push_the_undo_stack() {
        // `finish` records a step only when the frame carried knob edits. Undo, presets and
        // A/B changes set the parameters directly and record their own step, so finishing
        // them must not push another one (and must not clear redo).
        let mut view = FxView::default();
        let start = Insert::new(FxKind::Compressor).params;
        let mut drag = start;
        drag[0] = -40.0;
        record_change(&mut view, start, 1.0);
        assert_eq!(view.undo.len(), 1);
        let back = undo_params(&mut view, drag).unwrap();
        assert_eq!(view.redo.len(), 1);
        // A programmatic frame (no edits) leaves both stacks alone.
        assert_eq!(back, start);
        assert_eq!(view.undo.len(), 0);
        assert_eq!(view.redo.len(), 1);
    }

    #[test]
    fn the_theme_has_two_real_palettes() {
        use fx_look::theme::{self, Theme};
        let dark = theme::palette_for(Theme::Dark);
        let light = theme::palette_for(Theme::Light);
        // Light is a daylight palette: bright surfaces, dark ink. Not a recoloured dark one.
        assert!(light.bg_top.r() > dark.bg_top.r() + 100);
        assert!(light.text.r() < dark.text.r());
        assert!(light.curve.r() < light.bg_top.r());
        assert_eq!(dark.bands.len(), 6);
        assert_eq!(light.bands.len(), 6);
        assert_ne!(dark.accent, light.accent);
        // Every surface is distinct within a palette, so nothing disappears into the window.
        for (a, b) in [
            (dark.text, dark.bg_top),
            (dark.label, dark.bg_top),
            (light.text, light.bg_top),
            (light.label, light.bg_top),
        ] {
            assert_ne!(a, b);
        }
    }

    #[test]
    fn oversampling_is_offered_only_where_the_engine_has_it() {
        // The two effects with the engine's Oversampling parameter get the selector, at that
        // parameter's own index (4 for Overdrive, 5 for Compressor): nothing is renumbered.
        assert_eq!(
            oversampling_support(FxKind::Overdrive),
            Some(Oversampling::Selector(4))
        );
        assert_eq!(
            oversampling_support(FxKind::Compressor),
            Some(Oversampling::Selector(5))
        );
        // The Amp Designer's 2× is built in, so it is a fixed note rather than a choice.
        assert_eq!(
            oversampling_support(FxKind::Amp),
            Some(Oversampling::Fixed("2× around the valves, built in"))
        );
        for kind in [
            FxKind::Delay,
            FxKind::Limiter,
            FxKind::ChannelEq,
            FxKind::MultiEq,
            FxKind::MultiComp,
            FxKind::Gate,
            FxKind::Filter,
            FxKind::Chorus,
            FxKind::Phaser,
            FxKind::Reverb,
            FxKind::PultEq,
        ] {
            assert_eq!(oversampling_support(kind), None, "{}", kind.name());
        }
        // The tooltip's latency comes from the engine's table at the output rate: Off adds
        // nothing and the factors add their half-band filters' delay.
        let latencies = oversampling_latencies(48_000.0);
        assert_eq!(latencies[0], 0);
        assert_eq!(&latencies[1..], &[36, 42, 44, 45]);
    }

    #[test]
    fn the_knob_rack_leaves_the_window_drawn_controls_out() {
        // The bottom bar's selector owns the Oversampling parameter, so it is not a knob too...
        assert!(drawn_elsewhere(FxKind::Overdrive, 4));
        assert!(drawn_elsewhere(FxKind::Compressor, 5));
        // ... and the delay display owns Sync and Division (5 and 6); 0..=4 stay knobs, so old
        // five-parameter projects keep their controls.
        for param in 0..5 {
            assert!(!drawn_elsewhere(FxKind::Delay, param), "delay {param}");
        }
        assert!(drawn_elsewhere(FxKind::Delay, 5));
        assert!(drawn_elsewhere(FxKind::Delay, 6));
        // Every other effect keeps all of its knobs.
        assert!(!drawn_elsewhere(FxKind::Filter, 2));
        assert!(!drawn_elsewhere(FxKind::MultiComp, 5));
        assert!(!drawn_elsewhere(FxKind::Compressor, 4));
    }

    #[test]
    fn the_delay_readout_follows_the_tempo_only_when_synced() {
        let free = FxKind::Delay.defaults();
        // Free mode: the Time knob in milliseconds. The division and the tempo do not matter.
        assert_eq!(delay_readout(&free, 120.0), "375 ms · fb 35%");
        let mut moved = free;
        moved[6] = 8.0;
        assert_eq!(delay_readout(&moved, 90.0), "375 ms · fb 35%");
        // Synced: the readout names the division and the resulting time. 1/4 D is one and a
        // half quarter notes, so 750 ms at 120 BPM and 1500 ms at 60 BPM.
        let mut synced = free;
        synced[5] = 1.0;
        synced[6] = 7.0; // DELAY_DIVISION_NAMES[7] == "1/4 D"
        assert_eq!(delay_readout(&synced, 120.0), "1/4 D · 750 ms · fb 35%");
        assert_eq!(delay_readout(&synced, 60.0), "1/4 D · 1500 ms · fb 35%");
        // A triplet at 120 BPM: 1/4 T is two thirds of a quarter note.
        synced[6] = 11.0; // DELAY_DIVISION_NAMES[11] == "1/4 T"
        assert_eq!(delay_readout(&synced, 120.0), "1/4 T · 333 ms · fb 35%");
        // The free time is untouched by all of that.
        assert_eq!(delay_readout(&free, 60.0), "375 ms · fb 35%");
    }

    #[test]
    fn the_auto_gain_switch_writes_the_appended_parameter() {
        use crate::ui_test::Harness;
        // Every mixing plug-in that got Auto Gain: the switch sits in the control panel for the
        // dynamics, and in the bottom bar for the EQs (they have no knob rack).
        for kind in [
            FxKind::Compressor,
            FxKind::Gate,
            FxKind::Limiter,
            FxKind::ChannelEq,
            FxKind::MultiEq,
        ] {
            let auto = kind
                .auto_gain_param()
                .unwrap_or_else(|| panic!("{kind:?} has no Auto Gain"));
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(kind)];
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let meters = Meters::default();
            let mut h = Harness::new(1200.0, 900.0);
            let mut frame =
                |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                    h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
                };
            for _ in 0..3 {
                frame(&mut h, &mut p, &mut s, vec![]);
            }
            let win = h
                .ctx
                .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
                .unwrap_or(Rect::NOTHING);
            assert!(
                win.width() > 700.0,
                "{kind:?}: the window laid out: {win:?}"
            );
            // The switch is right-aligned in its 190 px strip: the panel's top right for the
            // dynamics, the bottom bar's Auto Gain item for the EQs.
            let switch = if matches!(kind, FxKind::ChannelEq | FxKind::MultiEq) {
                pos2(win.left() + 310.0, win.bottom() - 17.0)
            } else if kind == FxKind::Compressor {
                // The round-3 board: the Auto Gain chip in the Character strip.
                pos2(win.left() + 585.0, win.top() + 44.0 + 462.0 + 38.0)
            } else {
                let panel_top = win.bottom() - 48.0 - fx_look::CONTROL_PANEL_H;
                pos2(win.right() - 14.0 - 135.0, panel_top + 20.0)
            };
            assert_eq!(
                p.tracks[0].inserts[0].params[auto], 0.0,
                "{kind:?}: on by default"
            );
            h.click(switch, |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            assert_eq!(
                p.tracks[0].inserts[0].params[auto], 1.0,
                "{kind:?}: the Auto Gain switch did not write parameter {auto}"
            );
            h.click(switch, |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            assert_eq!(
                p.tracks[0].inserts[0].params[auto], 0.0,
                "{kind:?}: the Auto Gain switch stayed on"
            );
        }
    }

    #[test]
    fn the_multiband_display_writes_its_nodes_and_crossovers() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::MultiComp)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1200.0, 900.0);
        let mut frame =
            |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let win = h
            .ctx
            .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
            .unwrap_or(Rect::NOTHING);
        assert!(win.width() > 800.0, "the window laid out: {win:?}");
        // The same geometry the display uses: the band regions between the header and the hint
        // lines, 0 dB at the top of the region and -60 dB at the bottom.
        let (plot, region) = multicomp_geometry(win);
        assert!(region.height() > 150.0, "the band region: {region:?}");
        // The default mid band's node: -18 dB threshold.
        let node = pos2(
            (x_of_hz(250.0, plot) + x_of_hz(3_000.0, plot)) / 2.0,
            region.top() + 18.0 / 60.0 * region.height(),
        );
        let before = p.tracks[0].inserts[0].params[4];
        h.drag(
            &[node, node + vec2(0.0, 40.0), node + vec2(0.0, 80.0)],
            egui::PointerButton::Primary,
            |ui| show(ui.ctx(), &mut p, &mut s, &meters),
        );
        let after = p.tracks[0].inserts[0].params[4];
        assert!(
            after < before - 5.0,
            "dragging the mid node down lowered its threshold from {before} to {after}"
        );
        // The low/mid crossover handle, dragged right, moves the split frequency up.
        let low_mid = x_of_hz(250.0, plot);
        let handle = pos2(low_mid, region.center().y);
        let before = p.tracks[0].inserts[0].params[3];
        h.drag(
            &[handle, handle + vec2(30.0, 0.0), handle + vec2(70.0, 0.0)],
            egui::PointerButton::Primary,
            |ui| show(ui.ctx(), &mut p, &mut s, &meters),
        );
        let after = p.tracks[0].inserts[0].params[3];
        assert!(
            after > before + 50.0,
            "dragging the low/mid handle right moved the split from {before} to {after}"
        );
        // The band headers' S and M switches are real: clicking them writes the engine's
        // per-band solo and mute parameters, and clicking again puts them back.
        let low_mid = p.tracks[0].inserts[0].params[3].clamp(50.0, 2_000.0);
        let mid_high = p.tracks[0].inserts[0].params[7].clamp(1_000.0, 12_000.0);
        let x_lm = x_of_hz(low_mid, plot);
        let x_mh = x_of_hz(mid_high, plot)
            .max(x_lm + 24.0)
            .min(plot.right() - 24.0);
        let splits = [
            region.left(),
            x_lm,
            x_mh.max(x_lm + 24.0),
            region.right(),
        ];
        let (solo, mute) = (
            prowave_engine::MULTICOMP_SOLO,
            prowave_engine::MULTICOMP_MUTE,
        );
        let chips = multi_sm_rects(plot, splits[0], splits[1].max(splits[0] + 1.0));
        assert!(
            chips[0].right() <= splits[1] + 1.0,
            "the chips sit inside their band: {chips:?}"
        );
        h.click(chips[1].center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(
            p.tracks[0].inserts[0].params[mute], 1.0,
            "the M chip must mute the low band"
        );
        h.click(chips[1].center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(
            p.tracks[0].inserts[0].params[mute], 0.0,
            "a second click must unmute the low band"
        );
        // The mid band's S chip: soloing writes the mid band's solo parameter.
        let mid_chips = multi_sm_rects(plot, splits[1], splits[2]);
        h.click(mid_chips[0].center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(
            p.tracks[0].inserts[0].params[solo + 1], 1.0,
            "the S chip must solo the mid band"
        );
        h.click(mid_chips[0].center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(p.tracks[0].inserts[0].params[solo + 1], 0.0);
    }

    /// Every stock effect window carries the power switch in its top bar (like the hosted
    /// plug-in window and Space Designer have always had), and it really toggles the insert's
    /// bypass — the control Traven could not find.
    #[test]
    fn every_stock_effect_window_power_switch_toggles_the_insert_bypass() {
        use crate::ui_test::Harness;
        // Plugin is a hosted plug-in's window (its own test below).
        let kinds = FxKind::ALL
            .iter()
            .copied()
            .filter(|k| *k != FxKind::Plugin);
        for kind in kinds {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(kind)];
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let meters = Meters::default();
            let mut h = Harness::new(1200.0, 900.0);
            h.record_widgets();
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            let (_, power) = h
                .find_label_rect("Bypass")
                .unwrap_or_else(|| panic!("{kind:?}: the window has no power switch"));
            h.click(power.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert!(
                p.tracks[0].inserts[0].bypass,
                "{kind:?}: the power switch did not bypass the insert"
            );
            h.click(power.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert!(
                !p.tracks[0].inserts[0].bypass,
                "{kind:?}: the power switch did not bring the effect back"
            );
        }
    }

    /// The modulation effects' tempo sync, in the bottom bar: the Sync switch turns the note
    /// division on, the division menu picks a note value, and with Sync off the menu stays shut.
    #[test]
    fn the_chorus_and_phaser_sync_controls_write_their_parameters() {
        use crate::ui_test::Harness;
        for kind in [FxKind::Chorus, FxKind::Phaser] {
            let (sync_param, division_param) = if kind == FxKind::Chorus {
                (
                    prowave_engine::CHORUS_SYNC,
                    prowave_engine::CHORUS_DIVISION,
                )
            } else {
                (
                    prowave_engine::PHASER_SYNC,
                    prowave_engine::PHASER_DIVISION,
                )
            };
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(kind)];
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let meters = Meters::default();
            let mut h = Harness::new(1000.0, 900.0);
            h.record_widgets();
            let mut frame = |h: &mut Harness,
                             p: &mut Project,
                             s: &mut UiState,
                             events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
            for _ in 0..3 {
                frame(&mut h, &mut p, &mut s, vec![]);
            }
            let sync_rect = h
                .ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::unique(("fx_mod_sync_rect", 0))))
                .unwrap_or_else(|| panic!("{kind:?}: the bottom bar has no Sync switch"));
            h.click(sync_rect.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert_eq!(
                p.tracks[0].inserts[0].params[sync_param], 1.0,
                "{kind:?}: the Sync switch did not turn sync on"
            );
            // The division pill opens the fourteen notes; pick 1/8 (the fourth name).
            let div_rect = h
                .ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::unique(("fx_mod_division_rect", 0))))
                .expect("no division pill");
            let eighth = DELAY_DIVISION_NAMES
                .iter()
                .position(|d| *d == "1/8")
                .expect("1/8 is a division");
            h.click(div_rect.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert!(
                egui::Popup::is_any_open(&h.ctx),
                "{kind:?}: clicking the division did not open the note menu"
            );
            let row = h
                .find_label_rect("1/8")
                .unwrap_or_else(|| panic!("{kind:?}: the menu does not list 1/8"));
            h.click(row.1.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert_eq!(
                p.tracks[0].inserts[0].params[division_param], eighth as f32,
                "{kind:?}: the division was not written"
            );
            // Sync off again: the division menu stays shut (nothing dead, it says why on hover).
            h.click(sync_rect.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert_eq!(
                p.tracks[0].inserts[0].params[sync_param], 0.0,
                "{kind:?}: Sync stayed on"
            );
            h.click(div_rect.center(), |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            assert!(
                !egui::Popup::is_any_open(&h.ctx),
                "{kind:?}: the division menu opened while Sync was off"
            );
        }
    }

    /// Space Designer's ♪ note button is the Predelay's tempo sync (as on Logic's): it switches
    /// the free knob to the synced note division.
    #[test]
    fn the_space_designer_predelay_sync_button_turns_the_parameter_on() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1200.0, 900.0);
        let mut frame = |h: &mut Harness, p: &mut Project, s: &mut UiState| {
            h.frame(vec![], |ui| show(ui.ctx(), p, s, &meters));
        };
        for _ in 0..3 {
            frame(&mut h, &mut p, &mut s);
        }
        let sync_rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("sd_predelay_sync_rect", 0))))
            .expect("Space Designer's predelay has no note button");
        h.click(sync_rect.center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(
            p.tracks[0].inserts[0].params[prowave_engine::sd::PREDELAY_SYNC],
            1.0,
            "the note button did not turn the Predelay sync on"
        );
        h.click(sync_rect.center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(
            p.tracks[0].inserts[0].params[prowave_engine::sd::PREDELAY_SYNC],
            0.0,
            "the note button did not turn it off"
        );
    }

    #[test]
    fn the_hosted_plugin_window_power_switch_toggles_the_insert_bypass() {
        use crate::ui_test::Harness;
        let missing = crate::hosted_plugins::PluginInfo {
            format: crate::hosted_plugins::Format::Vst3,
            id: "org.test.quickfixes-bypass".into(),
            name: "Bypass Test".into(),
            vendor: "Test".into(),
            path: std::path::PathBuf::from("/nonexistent/bypass-test.vst3"),
            instrument: false,
        };
        let plugin = crate::hosted_plugins::add(&missing, None);
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new_hosted(plugin)];
        let mut s = UiState::new();
        // Controls, not the plug-in's own window: the plug-in is not installed.
        s.mixer.plugin_controls = true;
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1200.0, 900.0);
        h.record_widgets();
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        let (_, power) = h
            .find_label_rect("Bypass")
            .expect("the hosted plug-in window has a power switch");
        h.click(power.center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert!(
            p.tracks[0].inserts[0].bypass,
            "the hosted window's power switch did not bypass the insert"
        );
        h.click(power.center(), |ui| {
            show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert!(!p.tracks[0].inserts[0].bypass);
    }

    /// A press on an analog faceplate control must never move the window: dragging a knob
    /// turns the knob and leaves the window where it is; the window moves only from its top
    /// bar. (Before the fix, a title-bar-less `Window` fell back to drag-anywhere, so the same
    /// press moved the whole window and the knob read as frozen.)
    #[test]
    fn a_knob_press_never_moves_the_analog_window_but_the_top_bar_does() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Fet76)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        // Room for the window to move in: a narrower screen pins it against the edge.
        let mut h = Harness::new(1400.0, 1000.0);
        let mut frame =
            |h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<egui::Event>| {
                h.frame(events, |ui| show(ui.ctx(), p, s, &meters));
            };
        for _ in 0..4 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        let rect = |h: &Harness| {
            h.ctx
                .data(|d| d.get_temp::<Rect>(FxView::rect_key(0, 0)))
                .unwrap_or(Rect::NOTHING)
        };
        let before = rect(&h);
        // The FET 76 is the kit: its window is the kit's 892-wide surface, not the board's 1208.
        let kit_w = crate::analog_ui::plate_width(FxKind::Fet76) + 2.0 * crate::analog_ui::SIDE;
        assert!(
            (before.width() - kit_w).abs() < 1.0,
            "the kit window laid out: {before:?}"
        );
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        // The FET 76's INPUT knob, from the kit manifest → its screen position in the window
        // (the kit is centred with SIDE padding and sits PAD below the 44-point top bar).
        let (input_x, input_y) =
            crate::analog_ui::kit_knob_center("input_gain").expect("the kit's INPUT knob");
        let knob = pos2(
            before.left() + crate::analog_ui::SIDE + input_x,
            before.top() + fx_look::TOP_BAR_H + 7.0 + input_y,
        );
        let path: Vec<Pos2> = (0..=8).map(|i| knob - vec2(0.0, i as f32 * 5.0)).collect();
        for _ in 0..2 {
            frame(&mut h, &mut p, &mut s, vec![]);
        }
        frame(&mut h, &mut p, &mut s, vec![press(path[0], true)]);
        let mut edits_seen = 0.0f32;
        for pos in &path[1..] {
            frame(&mut h, &mut p, &mut s, vec![egui::Event::PointerMoved(*pos)]);
            edits_seen = p.tracks[0].inserts[0].params[0];
        }
        frame(&mut h, &mut p, &mut s, vec![press(*path.last().unwrap(), false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        let after_knob = rect(&h);
        assert!(
            (after_knob.min - before.min).length() < 0.5,
            "dragging the INPUT knob moved the window: {before:?} → {after_knob:?}"
        );
        assert!(
            (edits_seen - 0.0).abs() > 0.5,
            "dragging the INPUT knob did not turn it: {edits_seen}"
        );
        // Empty plate artwork is not a window handle either: press and drag there (the kit's
        // top-left corner has no control).
        let art = pos2(
            after_knob.left() + crate::analog_ui::SIDE + 40.0,
            after_knob.top() + fx_look::TOP_BAR_H + 7.0 + 60.0,
        );
        let path: Vec<Pos2> = (0..=5).map(|i| art + vec2(0.0, i as f32 * 8.0)).collect();
        frame(&mut h, &mut p, &mut s, vec![egui::Event::PointerMoved(path[0])]);
        frame(&mut h, &mut p, &mut s, vec![press(path[0], true)]);
        for pos in &path[1..] {
            frame(&mut h, &mut p, &mut s, vec![egui::Event::PointerMoved(*pos)]);
        }
        frame(&mut h, &mut p, &mut s, vec![press(*path.last().unwrap(), false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        let after_art = rect(&h);
        assert!(
            (after_art.min - after_knob.min).length() < 0.5,
            "dragging empty faceplate art moved the window: {after_knob:?} → {after_art:?}"
        );
        // The top bar's free area (between the name and the preset field) moves the window.
        let bar = pos2(after_art.left() + 300.0, after_art.top() + 22.0);
        let path: Vec<Pos2> = (0..=6).map(|i| bar + vec2(i as f32 * 10.0, 0.0)).collect();
        frame(&mut h, &mut p, &mut s, vec![egui::Event::PointerMoved(path[0])]);
        frame(&mut h, &mut p, &mut s, vec![press(path[0], true)]);
        for pos in &path[1..] {
            frame(&mut h, &mut p, &mut s, vec![egui::Event::PointerMoved(*pos)]);
        }
        frame(&mut h, &mut p, &mut s, vec![press(*path.last().unwrap(), false)]);
        frame(&mut h, &mut p, &mut s, vec![]);
        let after_bar = rect(&h);
        let moved = after_bar.min.x - after_art.min.x;
        assert!(
            (moved - 60.0).abs() < 3.0,
            "dragging the top bar moved the window by {moved} px, not 60: {after_art:?} → {after_bar:?}"
        );
        assert!(
            (p.tracks[0].inserts[0].params[0] - edits_seen).abs() < 1e-6,
            "dragging the top bar moved a parameter"
        );
    }

    #[test]
    fn midi_learn_waits_for_a_controller_and_cancels() {
        // The plug-in window's right-click entry calls these; the mapping itself and the CC
        // input path belong to `crate::midi_learn`.
        crate::midi_learn::cancel_learn();
        assert!(!crate::midi_learn::pending());
        crate::midi_learn::begin_learn(95, 2, 4);
        assert!(crate::midi_learn::pending());
        assert_eq!(crate::midi_learn::pending_target(), Some((95, 2, 4)));
        crate::midi_learn::cancel_learn();
        assert!(!crate::midi_learn::pending());
    }
}
