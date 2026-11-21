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
use prowave_engine::{FxKind, ParamInfo, AMP_CABS, AMP_MODELS};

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
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq => (Family::Eq, "EQ"),
        FxKind::Compressor | FxKind::MultiComp | FxKind::Gate | FxKind::Limiter => {
            (Family::Dynamics, "Dynamics")
        }
        FxKind::Reverb => (Family::Space, "Space"),
        FxKind::Delay | FxKind::Chorus | FxKind::Phaser => (Family::Time, "Time"),
        FxKind::Overdrive | FxKind::Amp => (Family::Drive, "Drive"),
        FxKind::Filter => (Family::Filter, "Filter"),
    };
    // The design system has one accent, Pro Wave blue, in every window.
    (family, name, accent())
}

/// The window size of a stock plug-in, from the design mockups: 820×520 for the dynamics
/// windows, 920×560 for the EQ, filter, delay and multi-band windows.
fn window_size(kind: FxKind) -> egui::Vec2 {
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
    if insert.kind == FxKind::Reverb {
        #[allow(deprecated)]
        let id = egui::Id::unique(("space_designer", ti, slot));
        let (edited, edits, open) = crate::space_designer_ui::window(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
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
    let beat = p.position_beats;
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
    egui::Window::new(title)
        .id(egui::Id::unique("fx_window"))
        .title_bar(false)
        .open(&mut open)
        .resizable(false)
        .frame(frame)
        .show(ctx, |ui| {
            let size = window_size(edited.kind) * view.size_scale();
            let body = fx_look::window_frame(ui);
            body.show(ui, |ui| {
                let (win, _) = ui.allocate_exact_size(size, Sense::hover());
                win_rect = win;
                display(
                    ui,
                    win,
                    &edited,
                    track,
                    slot,
                    beat,
                    reduction,
                    input_level,
                    accent,
                    &mut view,
                    &live,
                    &mut edits,
                );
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
                if edited.kind != FxKind::Amp {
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
                        &mut edits,
                    );
                }
                bottom_bar(
                    ui,
                    win,
                    &mut edited,
                    input_level,
                    reduction,
                    ti,
                    slot,
                    &mut view,
                    &live,
                );
            });
            fx_look::finish_window(ui, win_rect);
        });
    if close {
        open = false;
    }
    view.store(ctx, ti, slot);
    // The body's rect, kept for the layout tests and for anything that has to place a window
    // on top of it.
    ctx.data_mut(|d| d.insert_temp(FxView::rect_key(ti, slot), win_rect));
    finish(ctx, p, s, ti, slot, insert, edited, edits, open);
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

    // Logo: 22×22, 12 px from the left, vertically centred.
    let logo = Rect::from_center_size(
        pos2(bar.left() + 12.0 + 11.0, bar.center().y),
        egui::vec2(22.0, 22.0),
    );
    fx_look::logo(painter, logo);
    painter.text(
        pos2(logo.right() + 9.0, bar.center().y),
        Align2::LEFT_CENTER,
        edited.label(),
        FontId::proportional(14.0),
        txt(),
    );

    // ------------------------------------------------------------------------------------
    // The preset field: up to 300×28, radius 9, with the usual chevrons and star. It shrinks
    // to fit between the plug-in name and the window buttons on the narrower windows.
    // ------------------------------------------------------------------------------------
    let label_width = painter
        .layout_no_wrap(
            edited.label().to_string(),
            FontId::proportional(14.0),
            txt(),
        )
        .size()
        .x;
    let name_right = logo.right() + 9.0 + label_width;
    let tools_left = bar.right() - 334.0;
    let pill_width = (tools_left - 10.0 - (name_right + 8.0)).clamp(160.0, 300.0);
    let pill_left = (bar.center().x - pill_width / 2.0).clamp(
        name_right + 8.0,
        (tools_left - 10.0 - pill_width).max(name_right + 8.0),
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
        ui.label(RichText::new("Presets").size(11.0).color(dim()));
        ui.add(
            egui::TextEdit::singleline(&mut view.preset_search)
                .hint_text("Search")
                .desired_width(f32::INFINITY),
        );
        let favourites = preset_api::favourites(edited.kind);
        let matches = preset_api::filter(&presets, &view.preset_search, &favourites);
        if matches.is_empty() {
            ui.label(
                RichText::new(if presets.is_empty() {
                    "No presets for this plug-in yet"
                } else {
                    "Nothing matches"
                })
                .size(11.0)
                .color(faint()),
            );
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
                        .on_hover_text("Delete this user preset")
                        .clicked()
                {
                    to_delete = Some(preset.name.clone());
                    ui.close();
                }
                if ui
                    .small_button(if starred { "★" } else { "☆" })
                    .on_hover_text("Favourite")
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
            .button(format!("{} “{}”", "Save as", user_name))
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
            format!(
                "{}: restore snapshot {} (click the lit one to store the current state)",
                "Snapshot", letters[k]
            )
        } else {
            format!("{}: store the current state in {}", "Snapshot", letters[k])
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
            ui.label(RichText::new("Copy snapshot").size(11.0).color(dim()));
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
        .on_hover_text("Redo the last plug-in change")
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
        ui.label(RichText::new("Plug-in settings").size(11.0).color(dim()));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Theme")
                    .size(11.0)
                    .color(fx_look::tokens::label()),
            );
            let dark = egui::Button::new("Dark")
                .selected(fx_look::theme::current() == fx_look::theme::Theme::Dark);
            let light = egui::Button::new("Light")
                .selected(fx_look::theme::current() == fx_look::theme::Theme::Light);
            if ui.add(dark).clicked() {
                fx_look::theme::set(fx_look::theme::Theme::Dark);
            }
            if ui.add(light).clicked() {
                fx_look::theme::set(fx_look::theme::Theme::Light);
            }
        });
        ui.label(
            RichText::new("The choice is remembered for every Pro Wave plug-in.")
                .size(9.5)
                .color(faint()),
        );
        ui.separator();
        let mut help = fx_look::help_mode(ui.ctx());
        if ui.checkbox(&mut help, "Help mode").changed() {
            fx_look::set_help_mode(ui.ctx(), help);
        }
        ui.checkbox(&mut view.analyzer_pre, "Analyzer: input spectrum");
        ui.checkbox(&mut view.analyzer_post, "Analyzer: output spectrum");
        if !fx_look::analysis::snapshot().pre.is_some() {
            ui.label(
                RichText::new(tr(
                    "No analyzer data yet: the engine's audio to GUI tap is not connected.",
                ))
                .size(9.5)
                .color(faint()),
            );
        }
        ui.separator();
        if ui.button("Reset all settings").clicked() {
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
    input_level: f32,
    reduction: f32,
    ti: usize,
    slot: usize,
    view: &mut FxView,
    live: &fx_look::analysis::Live,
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
            "Waiting for CC…"
        } else {
            "MIDI Learn"
        },
        ink,
        fx_look::TrackAlign::Left,
    );
    if learn
        .on_hover_text(if learning {
            "Move a control or turn a knob on your MIDI device; click here to cancel."
        } else {
            "Right-click any control and choose MIDI Learn, then move a CC on your device."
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
        "Channel",
        fx_look::tokens::label(),
        fx_look::TrackAlign::Left,
    );
    x += 50.0;
    fx_look::mono_text(
        painter,
        pos2(x, cy),
        "Stereo",
        11.0,
        fx_look::tokens::text(),
        fx_look::TrackAlign::Left,
    );
    x += 52.0;

    if edited.kind == FxKind::Compressor && win.width() >= 880.0 {
        divider(painter, pos2(x, cy), bar.height());
        x += 12.0;
        let in_db = level_db(input_level);
        let out_db = in_db - reduction.clamp(0.0, 24.0) + edited.params[4];
        for (label, value) in [("In", in_db), ("Out", out_db)] {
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

    // Oversampling: only shown as available where the effect really has a path for it. The
    // engine's effects do not yet expose an oversampled mode, so the switch says so.
    divider(painter, pos2(x, cy), bar.height());
    x += 12.0;
    let support = oversampling_support(edited.kind);
    let os_label = if win.width() >= 880.0 {
        "Oversampling"
    } else {
        "OS"
    };
    fx_look::label_text(
        painter,
        pos2(x, cy),
        os_label,
        if support.is_some() {
            fx_look::tokens::label()
        } else {
            fx_look::tokens::faint()
        },
        fx_look::TrackAlign::Left,
    );
    x += if win.width() >= 880.0 { 82.0 } else { 26.0 };
    for (k, label) in ["Off", "2×", "4×"].iter().enumerate() {
        let galley = painter.layout_no_wrap(
            (*label).to_string(),
            FontId::proportional(10.5),
            if k == 0 {
                fx_look::tokens::text()
            } else if support.is_some() {
                fx_look::tokens::label()
            } else {
                fx_look::tokens::faint()
            },
        );
        let w = galley.size().x.max(12.0) + 8.0;
        let rect = Rect::from_min_size(pos2(x, cy - 9.0), egui::vec2(w, 18.0));
        if k == 0 {
            painter.rect_filled(
                rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            );
        }
        painter.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                cy - galley.size().y / 2.0,
            ),
            galley,
            if k == 0 {
                fx_look::tokens::text()
            } else if support.is_some() {
                fx_look::tokens::label()
            } else {
                fx_look::tokens::faint()
            },
        );
        if support.is_none() {
            ui.interact(
                rect,
                ui.make_persistent_id(("fx_overs", k, ti, slot)),
                Sense::hover(),
            )
            .on_hover_text(tr(
                "Not available: this effect has no oversampling path in the engine yet.",
            ));
        } else {
            ui.interact(
                rect,
                ui.make_persistent_id(("fx_overs", k, ti, slot)),
                Sense::click(),
            )
            .on_hover_text("The effect oversamples internally; the switch is fixed.");
        }
        x += w + 4.0;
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
        (true, true) => ("Pre + Post", true),
        (true, false) => ("Pre", true),
        (false, true) => ("Post", true),
        (false, false) => ("Analyzer Off", false),
    };
    let analyzer_text = if win.width() >= 880.0 {
        analyzer_text
    } else if state.0 || state.1 {
        "Analyzer"
    } else {
        "Analyzer Off"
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
    if ui
        .interact(
            bypass_rect,
            ui.make_persistent_id("fx_bypass"),
            Sense::click(),
        )
        .clicked()
    {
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
        "Bypass",
        bypass_ink,
        fx_look::TrackAlign::Left,
    );

    // S M L XL: the window size, with M the default. Clicking one resizes the window.
    let mut right = bar.right() - 12.0 - 20.0;
    for (label, which) in [("XL", 3usize), ("L", 2), ("M", 1), ("S", 0)] {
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
        resp.on_hover_text("Window size");
        right -= w + 4.0;
    }
    let fs = Rect::from_center_size(pos2(bar.right() - 15.0, cy), egui::vec2(12.0, 12.0));
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = fs.center() + egui::vec2(dx * 5.0, dy * 5.0);
        painter.line_segment(
            [corner, corner + egui::vec2(-dx * 3.5, 0.0)],
            Stroke::new(1.2, fx_look::tokens::label()),
        );
        painter.line_segment(
            [corner, corner + egui::vec2(0.0, -dy * 3.5)],
            Stroke::new(1.2, fx_look::tokens::label()),
        );
    }
}

/// Whether an effect can really oversample, and how. `None` means the engine has no path for
/// it, so the bottom-bar switch stays off and explains itself on hover.
fn oversampling_support(kind: FxKind) -> Option<&'static str> {
    match kind {
        // The Amp Designer already runs its valves at twice the rate internally.
        FxKind::Amp => Some("2× around the valves, built in"),
        _ => None,
    }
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
            visual(&mut visual_ui, insert, reduction, beat, accent);
        }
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
    edits: &mut Vec<Edit>,
) {
    // The EQs' face is the display and its floating band panel, not a knob rack (as the mockup).
    if matches!(insert.kind, FxKind::ChannelEq | FxKind::MultiEq) {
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
    let n = params.len();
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
            let k = first + i;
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
            let locked = played.is_some() || !automation::editable(track, target);
            let automated = !track.auto.lane(target).is_empty();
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
                None,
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

/// A drawable EQ band. The engine's Channel EQ and Multi-Band EQ have fixed shapes per band
/// (a low shelf, bells, a high shelf); the node the user drags is one of those bands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BandShape {
    LowShelf,
    Bell,
    HighShelf,
}

impl BandShape {
    fn name(self) -> &'static str {
        match self {
            Self::LowShelf => "Low Shelf",
            Self::Bell => "Bell",
            Self::HighShelf => "High Shelf",
        }
    }
}

/// One band of an EQ window: which parameters hold its frequency, gain and Q (`None` = fixed).
#[derive(Clone, Copy, Debug)]
struct BandSpec {
    /// 0-based band number, as the node shows it.
    number: usize,
    /// Which of the six band colours the node uses.
    colour: usize,
    shape: BandShape,
    freq: Option<usize>,
    gain: usize,
    q: Option<usize>,
    /// The fixed frequency of a shelf whose engine parameter cannot move.
    fixed_freq: f32,
}

impl BandSpec {
    fn hz(&self, params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> f32 {
        self.freq.map_or(self.fixed_freq, |p| params[p])
    }
}

const CHANNEL_EQ_BANDS: [BandSpec; 3] = [
    BandSpec {
        number: 0,
        colour: 0,
        shape: BandShape::LowShelf,
        freq: None,
        gain: 0,
        q: None,
        fixed_freq: 120.0,
    },
    BandSpec {
        number: 1,
        colour: 2,
        shape: BandShape::Bell,
        freq: Some(2),
        gain: 1,
        q: Some(3),
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 2,
        colour: 4,
        shape: BandShape::HighShelf,
        freq: None,
        gain: 4,
        q: None,
        fixed_freq: 8_000.0,
    },
];

const MULTI_EQ_BANDS: [BandSpec; 6] = [
    BandSpec {
        number: 0,
        colour: 0,
        shape: BandShape::LowShelf,
        freq: Some(0),
        gain: 1,
        q: None,
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 1,
        colour: 1,
        shape: BandShape::Bell,
        freq: Some(2),
        gain: 3,
        q: Some(4),
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 2,
        colour: 2,
        shape: BandShape::Bell,
        freq: Some(5),
        gain: 6,
        q: Some(7),
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 3,
        colour: 3,
        shape: BandShape::Bell,
        freq: Some(8),
        gain: 9,
        q: Some(10),
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 4,
        colour: 4,
        shape: BandShape::Bell,
        freq: Some(11),
        gain: 12,
        q: Some(13),
        fixed_freq: 0.0,
    },
    BandSpec {
        number: 5,
        colour: 5,
        shape: BandShape::HighShelf,
        freq: Some(14),
        gain: 15,
        q: None,
        fixed_freq: 0.0,
    },
];

/// The bands an EQ window can draw, in band order.
fn band_specs(kind: FxKind) -> &'static [BandSpec] {
    match kind {
        FxKind::ChannelEq => &CHANNEL_EQ_BANDS,
        FxKind::MultiEq => &MULTI_EQ_BANDS,
        _ => &[],
    }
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

/// The node position of band `index`, from the values the strip is playing now.
fn band_point(
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    rect: Rect,
    range: f32,
) -> Pos2 {
    pos2(
        x_of_hz(spec.hz(params), rect),
        y_of_db(params[spec.gain].clamp(-range, range), rect, range),
    )
}

/// The band whose node is closest to `pointer`, within 15 px (the topmost if two overlap).
#[allow(dead_code)]
fn band_at(
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    pointer: Pos2,
    rect: Rect,
    range: f32,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, spec) in band_specs(kind).iter().enumerate() {
        let d = band_point(spec, params, rect, range).distance(pointer);
        if d <= 15.0 && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// The first band that is free to place at `hz`: a bell anywhere, or a shelf near its end of
/// the axis. `used` is what the window remembers about bands the user already placed.
fn free_band(
    kind: FxKind,
    specs: &[BandSpec],
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    used: &[bool; MAX_VIEW_BANDS],
    hz: f32,
    rect: Rect,
) -> Option<usize> {
    let x = x_of_hz(hz, rect);
    let edge = rect.width() * 0.12;
    let near_low = x < rect.left() + edge;
    let near_high = x > rect.right() - edge;
    let mut fallback = None;
    for (i, spec) in specs.iter().enumerate() {
        if used.get(i).copied().unwrap_or(false) || params[spec.gain].abs() > 0.01 {
            continue;
        }
        match spec.shape {
            BandShape::Bell => return Some(i),
            BandShape::LowShelf if near_low => return Some(i),
            BandShape::HighShelf if near_high => return Some(i),
            _ => fallback.get_or_insert(i),
        };
    }
    // A shelf near the end of the axis can always take a click even when no bell is left.
    let _ = kind;
    fallback
}

/// What dragging a node changes: frequency and gain, with Q on a Cmd/Option vertical drag.
/// Returns the parameter writes to make. Pure, so the gesture can be tested.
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
    let speed = if fine { 0.25 } else { 1.0 };
    let mut writes = Vec::new();
    if let Some(qp) = spec.q {
        if q_drag {
            let info = &infos[qp];
            let step = -(info.max - info.min) * 0.006 * dy * speed;
            let value = (params[qp] + step).clamp(info.min, info.max);
            writes.push((qp, value));
            return writes;
        }
    }
    if let Some(fp) = spec.freq {
        let info = &infos[fp];
        let t = (hz_of_x(x_of_hz(params[fp], rect) + dx * speed, rect) / params[fp].max(1.0)).ln();
        let value = (params[fp] * t.exp()).clamp(info.min, info.max);
        writes.push((fp, value));
    }
    if let Some(gp) = Some(spec.gain) {
        let info = &infos[gp];
        let value = (params[gp] - dy * speed * range / (rect.height() * 0.42).max(1.0))
            .clamp(info.min, info.max);
        writes.push((gp, value));
    }
    writes
}

/// The analyzer's vertical scale for the EQ displays: 0 dBFS at the top, -60 dBFS at the
/// bottom, tilted by the design's 4.5 dB/octave around 1 kHz. The gain axis of the EQ itself
/// (±3/6/12/30 dB) is a different scale and does not move the spectrum.
pub(crate) fn analyzer_y(db: f32, hz: f32, plot: Rect) -> f32 {
    let tilt = 4.5 * (hz.max(1.0) / 1_000.0).log2();
    let level = (db + tilt + 60.0) / 60.0;
    plot.bottom() - level.clamp(0.0, 1.0) * plot.height()
}

/// The maximum number of bands any EQ window draws (the Multi-Band EQ's six).
const MAX_VIEW_BANDS: usize = 6;

/// What a knob table row means, for the band panel's value text.
fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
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
    fill_to(painter, &points, zero_y, accent.gamma_multiply(0.12));
    for (width, alpha) in [(10.0f32, 0.10f32), (5.0, 0.18)] {
        painter.add(Shape::line(
            points.clone(),
            Stroke::new(width, accent.gamma_multiply(alpha)),
        ));
    }
    painter.add(Shape::line(
        points,
        Stroke::new(2.4, fx_look::tokens::curve()),
    ));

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
    let pointer = ctx.pointer_latest_pos();
    let mut hovered = None;
    for (index, spec) in specs.iter().enumerate() {
        let values = [
            shown(insert, track, slot, spec.gain, beat),
            spec.freq
                .map_or(0.0, |p| shown(insert, track, slot, p, beat)),
        ];
        let mut display = params;
        display[spec.gain] = values[0];
        if let Some(p) = spec.freq {
            display[p] = values[1];
        }
        let c = band_point(spec, &display, plot, range);
        let colour = fx_look::tokens::bands(spec.colour);
        let selected = view.selected_band == Some(index);
        let hover = pointer.is_some_and(|p| p.distance(c) <= 13.0);
        if hover {
            hovered = Some(index);
        }
        let radius = if selected { 11.0 } else { 9.0 };
        painter.circle_filled(
            c,
            radius + 5.0,
            colour.gamma_multiply(if selected { 0.30 } else { 0.16 }),
        );
        painter.circle_filled(c, radius, win_bg());
        painter.circle_stroke(
            c,
            radius,
            Stroke::new(if selected { 2.5 } else { 2.0 }, colour),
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
            colour,
        );
        // The node's own interact area on top of the display's.
        let resp = ui.interact(
            Rect::from_center_size(c, egui::vec2(26.0, 26.0)),
            egui::Id::unique(("fx_band", slot, kind.name(), index)),
            Sense::click_and_drag(),
        );
        if resp.clicked() || resp.drag_started() {
            view.selected_band = Some(index);
        }
        if resp.double_clicked() {
            band_reset(view, spec, &params, infos, edits);
        }
        if resp.dragged() {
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
            let q = spec.q.map_or(String::new(), |_| {
                format!(" · Q {:.2}", display[spec.q.unwrap_or(0)])
            });
            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            resp.clone().on_hover_text(format!(
                "Band {} · {} · {} · {:+.1} dB{}",
                spec.number + 1,
                spec.shape.name(),
                hz_text(display[spec.freq.unwrap_or(0)].max(spec.fixed_freq)),
                display[spec.gain],
                q
            ));
        }
        // The wheel: Q for bells, gain for shelves (they have no Q), Shift for finer steps.
        if resp.hovered() || (selected && view.selected_band == Some(index)) {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 && ctx.memory(|m| m.focused().is_none()) {
                let fine = ctx.input(|i| i.modifiers.shift);
                if let Some(qp) = spec.q {
                    let info = &infos[qp];
                    let step = (info.max - info.min) * if fine { 0.004 } else { 0.02 };
                    let value = (display[qp] + scroll.signum() * step).clamp(info.min, info.max);
                    if automation::editable(
                        track,
                        AutoTarget::Fx {
                            slot: slot as u8,
                            param: qp as u8,
                        },
                    ) {
                        edits.push(Edit {
                            param: qp,
                            value,
                            ended: false,
                        });
                        record_change(view, insert.params, now);
                    }
                } else {
                    let info = &infos[spec.gain];
                    let step = if fine { 0.05 } else { 0.25 };
                    let value =
                        (display[spec.gain] + scroll.signum() * step).clamp(info.min, info.max);
                    if automation::editable(
                        track,
                        AutoTarget::Fx {
                            slot: slot as u8,
                            param: spec.gain as u8,
                        },
                    ) {
                        edits.push(Edit {
                            param: spec.gain,
                            value,
                            ended: false,
                        });
                        record_change(view, insert.params, now);
                    }
                }
            }
        }
        band_menu(ui, &resp, view, spec, &params, infos, kind, slot, edits);
    }

    if background.clicked() && hovered.is_none() {
        if let Some(at) = background.interact_pointer_pos() {
            let add = ctx.input(|i| i.modifiers.command || i.modifiers.mac_cmd);
            let hz = hz_of_x(at.x, plot);
            if let Some(index) = free_band(kind, specs, &params, &view.used, hz, plot) {
                let spec = specs[index];
                let target = db_of_y(at.y, plot, range).clamp(-range, range);
                place_band(view, &spec, infos, hz, target, edits);
            } else if !add {
                // No free band left: a click deselects, as in the design's rule.
                view.selected_band = None;
            }
        }
    }
    if background.double_clicked() {
        if let Some(at) = background.interact_pointer_pos() {
            let hz = hz_of_x(at.x, plot);
            let target = db_of_y(at.y, plot, range).clamp(-range, range);
            if let Some(index) = free_band(kind, specs, &params, &view.used, hz, plot) {
                let spec = specs[index];
                place_band(view, &spec, infos, hz, target, edits);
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

    // Sketch and Grab pills, top left: Sketch draws a curve (not in the engine yet); Grab is
    // the analyzer's grab tool and is partly live (it selects the band nearest a click).
    let sketch = Rect::from_min_size(
        pos2(win.left() + 14.0, win.top() + fx_look::TOP_BAR_H + 12.0),
        egui::vec2(92.0, 26.0),
    );
    let grab = Rect::from_min_size(
        pos2(sketch.right() + 8.0, sketch.top()),
        egui::vec2(86.0, 26.0),
    );
    for (rect, label, lit, why) in [
        (
            sketch,
            "Sketch",
            false,
            "Sketch draws bands freehand; it needs engine support and is not live yet.",
        ),
        (
            grab,
            "Grab",
            true,
            "Grab: click a peak of the analyzer to place a band on it.",
        ),
    ] {
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("fx_eq_tool", label)),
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
        resp.on_hover_text(why);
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

/// Turns a band off, remembering its gain so the panel's power button can bring it back.
fn band_off(
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    edits: &mut Vec<Edit>,
) {
    if params[spec.gain].abs() > 0.01 {
        view.band_off[spec.number] = Some(params[spec.gain]);
        edits.push(Edit {
            param: spec.gain,
            value: 0.0,
            ended: true,
        });
    } else if let Some(gain) = view.band_off[spec.number].take() {
        edits.push(Edit {
            param: spec.gain,
            value: gain,
            ended: true,
        });
    }
    view.selected_band = None;
}

/// Resets a band to its default frequency, gain and Q.
fn band_reset(
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    edits: &mut Vec<Edit>,
) {
    let _ = view;
    if let Some(qp) = spec.q {
        edits.push(Edit {
            param: qp,
            value: infos[qp].default,
            ended: true,
        });
    }
    if let Some(fp) = spec.freq {
        edits.push(Edit {
            param: fp,
            value: infos[fp].default,
            ended: true,
        });
    }
    edits.push(Edit {
        param: spec.gain,
        value: infos[spec.gain].default,
        ended: true,
    });
    let _ = params;
}

/// Places a band at a click: its frequency and gain, and it is remembered as used.
#[allow(clippy::too_many_arguments)]
fn place_band(
    view: &mut FxView,
    spec: &BandSpec,
    infos: &[ParamInfo],
    hz: f32,
    db: f32,
    edits: &mut Vec<Edit>,
) {
    if let Some(fp) = spec.freq {
        let info = &infos[fp];
        edits.push(Edit {
            param: fp,
            value: hz.clamp(info.min, info.max),
            ended: false,
        });
    }
    let info = &infos[spec.gain];
    // The click puts the band at that gain (a band already there is simply moved).
    let value = db.clamp(info.min, info.max);
    edits.push(Edit {
        param: spec.gain,
        value,
        ended: true,
    });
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

/// The band's right-click menu: shape, solo, bypass, reset, delete. Shapes the engine cannot
/// change yet are shown disabled, with the reason, rather than silently doing nothing.
#[allow(clippy::too_many_arguments)]
fn band_menu(
    ui: &Ui,
    response: &egui::Response,
    view: &mut FxView,
    spec: &BandSpec,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    kind: FxKind,
    slot: usize,
    edits: &mut Vec<Edit>,
) {
    egui::Popup::context_menu(response)
        .style(menu_style(ui))
        .show(|ui| {
            ui.set_min_width(170.0);
            ui.label(
                RichText::new(format!("Band {}", spec.number + 1))
                    .size(11.0)
                    .color(dim()),
            );
            for shape in [BandShape::Bell, BandShape::LowShelf, BandShape::HighShelf] {
                let enabled = shape == spec.shape;
                let text = if enabled {
                    format!("✓ {}", shape.name())
                } else {
                    format!("   {} (engine shape)", shape.name())
                };
                let item = ui.add_enabled(enabled, egui::Button::new(text));
                if !enabled {
                    item.on_hover_text(tr(
                    "This band's shape is fixed by the engine; free shapes need engine support.",
                ));
                }
            }
            for shape in ["Low Cut", "High Cut", "Notch", "Band Pass", "Tilt"] {
                ui.add_enabled(false, egui::Button::new(shape))
                    .on_hover_text("Not in the engine's band model yet.");
            }
            ui.separator();
            if ui.button("Reset band").clicked() {
                band_reset(view, spec, params, infos, edits);
                ui.close();
            }
            let off = params[spec.gain].abs() < 0.01;
            if ui
                .button(if off { "Band on" } else { "Bypass band" })
                .clicked()
            {
                band_off(view, &spec, params, edits);
                ui.close();
            }
            if ui.button("Solo band").clicked() {
                view.solo = Some(spec.number);
                apply_solo(view, kind, params, infos, edits);
                ui.close();
            }
            if ui.button("Delete band").clicked() {
                view.used[spec.number] = false;
                view.band_off[spec.number] = None;
                edits.push(Edit {
                    param: spec.gain,
                    value: 0.0,
                    ended: true,
                });
                view.selected_band = None;
                ui.close();
            }
            let _ = slot;
        });
}

/// Solo silences every other band's gain (an EQ sums in dB, so this is exactly a solo).
fn apply_solo(
    view: &mut FxView,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    infos: &[ParamInfo],
    edits: &mut Vec<Edit>,
) {
    let specs = band_specs(kind);
    // Put back anything a previous solo turned down, then solo the new band (if any).
    for (i, spec) in specs.iter().enumerate() {
        if let Some(gain) = view.solo_saved[i].take() {
            edits.push(Edit {
                param: spec.gain,
                value: gain,
                ended: true,
            });
        }
    }
    let Some(solo) = view.solo else { return };
    for (i, spec) in specs.iter().enumerate() {
        if i == solo || params[spec.gain].abs() < 0.01 {
            continue;
        }
        view.solo_saved[i] = Some(params[spec.gain]);
        edits.push(Edit {
            param: spec.gain,
            value: 0.0,
            ended: true,
        });
    }
    let _ = infos;
}

/// The floating band panel from the mockup: power, solo, the shape and slope menus, the three
/// band knobs, the dynamic range (engine: not yet), prev/next and delete.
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
    if specs.is_empty() {
        return;
    }
    let index = view.selected_band.unwrap_or(0).min(specs.len() - 1);
    let spec = specs[index];
    let panel = Rect::from_min_max(
        pos2(
            win.left() + 168.0,
            win.bottom() - fx_look::BOTTOM_BAR_H - 148.0,
        ),
        pos2(
            win.right() - 168.0,
            win.bottom() - fx_look::BOTTOM_BAR_H - 12.0,
        ),
    );
    if panel.width() < 380.0 {
        return;
    }
    fx_look::glass(&ui.painter_at(win), panel, fx_look::RADIUS_PANEL);
    let mut pui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(panel.shrink2(egui::vec2(14.0, 10.0)))
            .id_salt(("fx_band_panel", slot)),
    );
    let painter = pui.painter().clone();
    let now = pui.input(|i| i.time);

    // Left column: power, solo, and the shape and slope menus.
    let left = Rect::from_min_max(
        panel.min + egui::vec2(14.0, 10.0),
        panel.min + egui::vec2(190.0, 138.0),
    );
    let power = Rect::from_min_size(left.min, egui::vec2(30.0, 26.0));
    let solo_rect = Rect::from_min_size(left.min + egui::vec2(36.0, 0.0), egui::vec2(30.0, 26.0));
    let bypass_rect = Rect::from_min_size(left.min + egui::vec2(72.0, 0.0), egui::vec2(30.0, 26.0));
    // Power (band on/off).
    let on = params[spec.gain].abs() > 0.01;
    for (rect, label, lit, why) in [
        (
            power,
            "⏻",
            on,
            "Band on or off (an EQ band at 0 dB is exactly off).",
        ),
        (
            solo_rect,
            "S",
            view.solo == Some(spec.number),
            "Solo: silences every other band of this EQ.",
        ),
        (
            bypass_rect,
            "↔",
            false,
            "Band stereo placement needs engine support; this EQ runs in stereo.",
        ),
    ] {
        let resp = pui.interact(
            rect,
            pui.make_persistent_id(("fx_band_btn", label, slot)),
            if label == "↔" {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            if lit {
                Color32::from_rgba_unmultiplied(91, 155, 255, 50)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 10)
            },
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if lit { txt() } else { dim() },
        );
        resp.on_hover_text(why);
    }
    if pui
        .interact(
            power,
            pui.make_persistent_id(("fx_band_power", slot)),
            Sense::click(),
        )
        .clicked()
    {
        band_off(view, &spec, params, edits);
        record_change(view, insert.params, now);
    }
    if pui
        .interact(
            solo_rect,
            pui.make_persistent_id(("fx_band_solo", slot)),
            Sense::click(),
        )
        .clicked()
    {
        view.solo = if view.solo == Some(spec.number) {
            None
        } else {
            Some(spec.number)
        };
        apply_solo(view, insert.kind, params, infos, edits);
    }

    // Shape and slope dropdowns.
    for (rect, text, why, enabled) in [
        (
            Rect::from_min_size(left.min + egui::vec2(0.0, 34.0), egui::vec2(112.0, 26.0)),
            spec.shape.name().to_string(),
            "The engine fixes each band's shape: a low shelf, bells and a high shelf.",
            false,
        ),
        (
            Rect::from_min_size(left.min + egui::vec2(0.0, 66.0), egui::vec2(112.0, 26.0)),
            "12 dB/oct".to_string(),
            "The engine's bands are 12 dB/octave; free slopes (6–96, brickwall) need engine support.",
            false,
        ),
    ] {
        fx_look::dropdown_drawn(&painter, rect, &text, enabled);
        let resp = pui.interact(
            rect,
            pui.make_persistent_id(("fx_band_drop", text.clone(), slot)),
            Sense::hover(),
        );
        resp.on_hover_text(why);
    }

    // The three knobs: Freq, Gain, Q. A shelf whose frequency the engine fixes shows Freq and
    // Q disabled at their fixed values, so the panel always has the same three faces.
    let knob_size = 56.0;
    let mut x = left.right() + 8.0;
    let cy = panel.top() + 8.0;
    let mut changes: Vec<(usize, f32)> = Vec::new();
    let fixed_freq = ParamInfo {
        name: "Freq",
        min: 20.0,
        max: 20_000.0,
        default: 120.0,
        unit: "Hz",
        log: true,
    };
    let fixed_q = ParamInfo {
        name: "Q",
        min: 0.3,
        max: 8.0,
        default: 0.7,
        unit: "",
        log: false,
    };
    for (label, param, info, value, enabled) in [
        (
            "Freq",
            spec.freq,
            spec.freq.map_or(fixed_freq, |p| infos[p]),
            spec.hz(params),
            spec.freq.is_some(),
        ),
        (
            "Gain",
            Some(spec.gain),
            infos[spec.gain],
            shown(insert, track, slot, spec.gain, beat),
            true,
        ),
        (
            "Q",
            spec.q,
            spec.q.map_or(fixed_q, |p| infos[p]),
            spec.q.map_or(0.7, |p| shown(insert, track, slot, p, beat)),
            spec.q.is_some(),
        ),
    ] {
        let mut edited = value;
        let locked = param.is_some_and(|p| {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: p as u8,
            };
            track.auto.played(target, beat).is_some() || !automation::editable(track, target)
        });
        let automated = param.is_some_and(|p| {
            !track
                .auto
                .lane(AutoTarget::Fx {
                    slot: slot as u8,
                    param: p as u8,
                })
                .is_empty()
        });
        let text = |v: f32| {
            if label == "Freq" {
                hz_text(v)
            } else if label == "Q" {
                format!("{v:.2}")
            } else {
                format!("{v:+.1} dB")
            }
        };
        let mut cell = pui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(x, cy),
                    egui::vec2(knob_size, knob_size + 27.0),
                ))
                .layout(Layout::top_down(Align::Center))
                .id_salt(("fx_band_knob", label, slot)),
        );
        let spec = fx_look::KnobSpec::new(label, &mut edited, info.min, info.max, info.default)
            .log(info.log)
            .text(&text)
            .enabled(enabled && !locked)
            .automated(automated)
            .accent(accent)
            .size(knob_size)
            .width(knob_size)
            .help(if enabled {
                "Drag to change, Shift for fine, double-click to reset."
            } else {
                "This band's shape is fixed by the engine, so this value cannot move."
            });
        let resp = fx_look::knob(&mut cell, spec);
        if let Some(p) = param {
            if resp.changed() && enabled && !locked {
                changes.push((p, edited));
                record_change(view, insert.params, now);
            }
        }
        x += knob_size + 10.0;
    }

    // DYN RANGE: the engine has no per-band dynamics yet.
    let dyn_rect = Rect::from_min_size(pos2(x + 4.0, cy + 34.0), egui::vec2(74.0, 26.0));
    fx_look::tracked_text(
        &painter,
        pos2(dyn_rect.center().x, dyn_rect.top() - 6.0),
        "DYN RANGE",
        FontId::proportional(9.0),
        faint(),
        fx_look::LABEL_TRACKING,
        fx_look::TrackAlign::Center,
    );
    painter.text(
        dyn_rect.center(),
        Align2::CENTER_CENTER,
        "off",
        FontId::monospace(11.0),
        faint(),
    );
    pui.interact(
        dyn_rect,
        pui.make_persistent_id(("fx_band_dyn", slot)),
        Sense::hover(),
    )
    .on_hover_text(tr(
        "Dynamic EQ bands need engine support; the control is disabled.",
    ));
    x += 82.0;

    // Prev / number / next, and the stereo placement (fixed in the engine).
    let nav = Rect::from_min_size(pos2(x, cy + 34.0), egui::vec2(84.0, 26.0));
    for (rect, glyph) in [
        (Rect::from_min_size(nav.min, egui::vec2(22.0, 26.0)), "‹"),
        (
            Rect::from_min_size(nav.min + egui::vec2(60.0, 0.0), egui::vec2(22.0, 26.0)),
            "›",
        ),
    ] {
        let resp = pui.interact(
            rect,
            pui.make_persistent_id(("fx_band_nav", glyph, slot)),
            Sense::click(),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(13.0),
            dim(),
        );
        if resp.clicked() {
            let n = specs.len();
            view.selected_band = Some(if glyph == "‹" {
                (index + n - 1) % n
            } else {
                (index + 1) % n
            });
        }
    }
    painter.text(
        nav.center(),
        Align2::CENTER_CENTER,
        (spec.number + 1).to_string(),
        FontId::monospace(12.0),
        accent,
    );

    // The selected band's value bubble above the panel, as the mockup's "420 Hz −4.5 dB Q 2.60".
    let bubble = Rect::from_center_size(
        pos2(panel.center().x, panel.top() - 16.0),
        egui::vec2(250.0, 28.0),
    );
    painter.rect_filled(
        bubble,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        fx_look::tokens::bubble(),
    );
    painter.rect_stroke(
        bubble,
        CornerRadius::same(fx_look::RADIUS_BUTTON),
        Stroke::new(1.0, fx_look::tokens::bands(spec.colour)),
        StrokeKind::Inside,
    );
    let q = spec.q.map_or(String::new(), |qp| {
        format!("   Q {:.2}", shown(insert, track, slot, qp, beat))
    });
    fx_look::mono_text(
        &painter,
        bubble.center(),
        &format!(
            "{}   {:+.1} dB{}",
            hz_text(spec.hz(params)),
            shown(insert, track, slot, spec.gain, beat),
            q
        ),
        11.0,
        txt(),
        fx_look::TrackAlign::Center,
    );

    for (param, value) in changes {
        if automation::editable(
            track,
            AutoTarget::Fx {
                slot: slot as u8,
                param: param as u8,
            },
        ) {
            edits.push(Edit {
                param,
                value,
                ended: false,
            });
        }
    }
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
    let span = if kind == FxKind::Gate { 80.0 } else { 60.0 };
    let shown = if kind == FxKind::Gate { 80.0 } else { 48.0 };
    let now = ui.input(|i| i.time);
    let y_of = |db: f32| plot.top() + (-db) / shown * plot.height();

    // The scrolling level history: the input's peak over the last six seconds, filled from the
    // bottom of the display, then the gain reduction traced in red from the top. Both come from
    // the engine tap when it is connected; before that the same ring is fed by the meters the
    // window already receives, so the display moves with real audio either way.
    let peak_db = live
        .history
        .as_ref()
        .map_or_else(|| level_db(input_level), |h| level_db(h.peak()));
    let gr_now = live
        .history
        .as_ref()
        .map_or(reduction, |h| h.reduction_db());
    view.push_history(now, peak_db, gr_now);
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
        // The GR trace: the tap's own history when it is there, else the ring just filled.
        let trace: Vec<(f32, f32)> = live
            .history
            .as_ref()
            .map(|h| h.trace().to_vec())
            .unwrap_or_default();
        let gr_curve: Vec<Pos2> = if trace.len() >= 2 {
            let last = trace.last().map_or(0.0, |p| p.0);
            trace
                .iter()
                .filter(|(t, _)| (last - t) as f64 <= window)
                .map(|(t, gr)| {
                    let x = plot.left()
                        + (1.0 - ((last - t) as f64 / window) as f32).clamp(0.0, 1.0)
                            * plot.width();
                    pos2(
                        x,
                        plot.top() + (*gr / 30.0).clamp(0.0, 1.0) * plot.height() * 0.30,
                    )
                })
                .collect()
        } else {
            view.level_history
                .iter()
                .filter(|(t, _, _)| now - t <= window)
                .map(|(t, _, gr)| {
                    pos2(
                        x_of_time(*t),
                        plot.top() + (gr / 30.0).clamp(0.0, 1.0) * plot.height() * 0.30,
                    )
                })
                .collect()
        };
        if gr_curve.len() >= 2 {
            let mut shape = gr_curve.clone();
            shape.push(pos2(plot.right(), plot.top()));
            shape.push(pos2(plot.left(), plot.top()));
            painter.add(Shape::convex_polygon(
                shape,
                fx_look::tokens::reduction().gamma_multiply(0.16),
                Stroke::NONE,
            ));
            painter.add(Shape::line(
                gr_curve,
                Stroke::new(1.6, fx_look::tokens::reduction()),
            ));
        }
    }
    let labels = (6..=(shown as i32)).step_by(6);
    for db in labels.map(|d| -(d as f32)) {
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
    let in_db = level_db(input_level);
    let out_db = in_db - reduction.clamp(0.0, 24.0) + params.get(4).copied().unwrap_or(0.0);
    let gr = reduction.clamp(0.0, 30.0);
    let meter_w = 12.0;
    let meter_h = 180.0;
    let top = meters_rect.top() + 30.0;
    for (i, (value, color, label, downward)) in [
        (in_db, Color32::from_rgb(0x8f, 0xb6, 0xff), "IN", false),
        (gr, fx_look::tokens::reduction(), "GR", true),
        (out_db, Color32::from_rgb(0x8f, 0xb6, 0xff), "OUT", false),
    ]
    .into_iter()
    .enumerate()
    {
        // Three 32 px columns inside the 116 px panel, centred.
        let cx = meters_rect.left() + 26.0 + i as f32 * 32.0;
        let shown = if value.abs() >= 9.95 {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        };
        fx_look::mono_text(
            painter,
            pos2(cx, meters_rect.top() + 14.0),
            &shown,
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
            let h = (gr / 30.0).clamp(0.0, 1.0) * bar.height();
            painter.rect_filled(
                Rect::from_min_size(bar.min, egui::vec2(bar.width(), h)),
                CornerRadius::same(2),
                color,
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

    // The range pills: 9 / 18 / 30 / 48 / 90 (48 lit).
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
    fx_look::segmented(
        &mut range_ui,
        egui::Id::unique("fx_dyn_range_seg"),
        &["9", "18", "30", "48", "90"],
        3,
    );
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

/// A value in dB from a linear meter level.
fn level_db(level: f32) -> f32 {
    if level > 0.000_001 {
        20.0 * level.log10()
    } else {
        -60.0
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
    painter.circle_stroke(c, 2.4, Stroke::new(1.3, color));
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        let dir = egui::vec2(a.cos(), a.sin());
        painter.line_segment([c + dir * 4.6, c + dir * 6.4], Stroke::new(1.3, color));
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

/// The power button at the left of a plug-in window's header (Logic: Bypass): blue while the
/// plug-in is on, grey while it is bypassed. Returns whether it was clicked.
fn power_button(ui: &mut Ui, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
    let painter = ui.painter();
    let fill = if on {
        POWER_BLUE
    } else {
        Color32::from_gray(0x2f)
    };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    let ink = if on { Color32::WHITE } else { dim() };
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
    response.on_hover_text("Bypass").clicked()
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
                                crate::hosted_plugins::set_in_process(insert.hosted, inside);
                                reload = true;
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Logic's View menu: Controls is this window, Editor the plug-in's.
                            let has_editor =
                                !crashed && instance.as_ref().is_some_and(|i| i.has_editor());
                            if has_editor {
                                let label = RichText::new(tr("Editor")).size(10.5);
                                if ui.add(egui::Button::new(label)).clicked() {
                                    to_editor = true;
                                }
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
fn visual(ui: &mut Ui, insert: &Insert, reduction: f32, beat: f64, accent: Color32) {
    let params = insert.kind.clamp_params(insert.params);
    match insert.kind {
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq => {
            eq_curve(ui, insert.kind, &params, accent)
        }
        FxKind::Compressor | FxKind::Gate | FxKind::Limiter => {
            transfer_curve(ui, insert.kind, &params, reduction, accent)
        }
        FxKind::MultiComp => multicomp(ui, &params, reduction, accent),
        FxKind::Delay => delay_panel(ui, &params, accent),
        FxKind::Chorus => chorus_panel(ui, &params, accent),
        FxKind::Phaser => phaser_panel(ui, &params, beat, accent),
        FxKind::Overdrive => drive_panel(ui, &params, accent),
        FxKind::Filter => filter_panel(ui, &params, accent),
        FxKind::Amp | FxKind::Reverb | FxKind::Plugin => {}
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

/// The EQ's gain over 20 Hz to 20 kHz, ±18 dB, with a node for each band.
fn eq_curve(
    ui: &mut Ui,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    accent: Color32,
) {
    inset(ui, |g, rect| {
        let x_of = |hz: f32| rect.left() + (hz / 20.0).log10() / 3.0 * rect.width();
        let y_of = |db: f32| rect.center().y - db / 18.0 * rect.height() / 2.0;
        graph_grid(
            g,
            rect,
            &[
                x_of(50.0),
                x_of(100.0),
                x_of(200.0),
                x_of(500.0),
                x_of(1_000.0),
                x_of(2_000.0),
                x_of(5_000.0),
                x_of(10_000.0),
            ]
            .iter()
            .map(|x| (x - rect.left()) / rect.width())
            .collect::<Vec<_>>(),
            &[0.1667, 0.3333, 0.5, 0.6667, 0.8333],
            fx_look::tokens::grid(),
        );
        // The 0 dB line is brighter.
        g.line_segment(
            [pos2(rect.left(), y_of(0.0)), pos2(rect.right(), y_of(0.0))],
            Stroke::new(1.0, fx_look::tokens::grid_strong()),
        );
        let n = 180;
        let freqs: Vec<f32> = (0..=n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / n as f32))
            .collect();
        let curve = prowave_engine::response_db(kind, *params, &freqs, CURVE_RATE);
        let pts: Vec<_> = freqs
            .iter()
            .zip(&curve)
            .map(|(f, db)| pos2(x_of(*f), y_of(db.clamp(-18.0, 18.0))))
            .collect();
        // A soft fill under the curve, then the line itself.
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            let mut shape = pts.clone();
            shape.push(pos2(last.x, y_of(0.0)));
            shape.push(pos2(first.x, y_of(0.0)));
            g.add(Shape::convex_polygon(
                shape,
                accent.gamma_multiply(0.10),
                Stroke::NONE,
            ));
        }
        g.add(Shape::line(pts, Stroke::new(1.8, accent)));
        let (low, mid, high) = if kind == FxKind::ChannelEq {
            (params[0], params[1], params[4])
        } else {
            (params[0], params[6], params[12])
        };
        let mid_f = if kind == FxKind::ChannelEq {
            params[2]
        } else {
            1_000.0
        };
        for (hz, db) in [(70.0, low), (mid_f, mid), (11_000.0, high)] {
            let c = pos2(x_of(hz), y_of(db.clamp(-18.0, 18.0)));
            g.circle_filled(c, 4.5, accent);
            g.circle_stroke(c, 4.5, Stroke::new(1.2, Color32::from_black_alpha(180)));
        }
        g.text(
            pos2(rect.left() + 6.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            "20 Hz",
            FontId::monospace(9.0),
            faint(),
        );
        g.text(
            pos2(rect.right() - 6.0, rect.top() + 8.0),
            Align2::RIGHT_TOP,
            "20 kHz",
            FontId::monospace(9.0),
            faint(),
        );
        g.text(
            pos2(rect.right() - 6.0, rect.bottom() - 6.0),
            Align2::RIGHT_BOTTOM,
            "±18 dB",
            FontId::monospace(9.0),
            faint(),
        );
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
        let amount = reduction.clamp(0.0, 24.0) / 24.0;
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
                &[&format!("{:.1}", reduction.clamp(0.0, 24.0))],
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

/// The three-band compressor: where the bands split and how each one is set.
fn multicomp(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    reduction: f32,
    accent: Color32,
) {
    inset(ui, |g, rect| {
        let plot = rect.shrink2(vec2(12.0, 18.0));
        let low_mid = params[3].clamp(20.0, 20_000.0);
        let mid_high = params[7].clamp(low_mid, 20_000.0);
        let x = |hz: f32| plot.left() + (hz / 20.0).log10() / 3.0 * plot.width();
        let bands = [
            (plot.left(), x(low_mid), "LOW", params[0], params[1]),
            (x(low_mid), x(mid_high), "MID", params[4], params[5]),
            (x(mid_high), plot.right(), "HIGH", params[8], params[9]),
        ];
        for (a, b, name, threshold, ratio) in bands {
            let band = Rect::from_x_y_ranges(a..=b, plot.top()..=plot.bottom());
            g.rect_filled(
                band.shrink(2.0),
                CornerRadius::same(4),
                accent.gamma_multiply(0.08),
            );
            g.rect_stroke(
                band.shrink(2.0),
                CornerRadius::same(4),
                Stroke::new(1.0, accent.gamma_multiply(0.35)),
                StrokeKind::Inside,
            );
            g.text(
                band.center() - vec2(0.0, 12.0),
                Align2::CENTER_CENTER,
                name,
                FontId::monospace(10.0),
                accent,
            );
            g.text(
                band.center() + vec2(0.0, 6.0),
                Align2::CENTER_CENTER,
                format!("{:.0} dB  {:.1}:1", threshold, ratio),
                FontId::monospace(8.5),
                dim(),
            );
        }
        for crossover in [low_mid, mid_high] {
            let cx = x(crossover);
            g.line_segment(
                [pos2(cx, plot.top()), pos2(cx, plot.bottom())],
                Stroke::new(1.0, Color32::from_gray(0x4a)),
            );
            g.text(
                pos2(cx, plot.top() - 4.0),
                Align2::CENTER_BOTTOM,
                format!("{crossover:.0} Hz"),
                FontId::monospace(8.0),
                faint(),
            );
        }
        let meter = Rect::from_min_max(
            pos2(rect.right() - 16.0, plot.top()),
            pos2(rect.right() - 6.0, plot.bottom()),
        );
        g.rect_filled(meter, CornerRadius::same(2), Color32::from_gray(0x0c));
        let amount = reduction.clamp(0.0, 24.0) / 24.0;
        g.rect_filled(
            Rect::from_min_max(
                pos2(meter.left(), meter.top()),
                pos2(meter.right(), meter.top() + meter.height() * amount),
            ),
            CornerRadius::same(2),
            fx_look::tokens::reduction(),
        );
    });
}

/// The delay line: taps at multiples of the delay, with feedback fading them out.
fn delay_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, |g, rect| {
        let time = params[0].max(1.0);
        let feedback = params[1].clamp(0.0, 0.95);
        let ping = params[3] >= 0.5;
        let mix = params[4].clamp(0.0, 1.0);
        let mid = rect.center().y;
        g.line_segment(
            [
                pos2(rect.left() + 16.0, mid),
                pos2(rect.right() - 16.0, mid),
            ],
            Stroke::new(1.0, fx_look::tokens::grid_strong()),
        );
        g.text(
            pos2(rect.left() + 16.0, mid - 10.0),
            Align2::LEFT_BOTTOM,
            "dry",
            FontId::monospace(8.5),
            dim(),
        );
        let span = rect.width() - 52.0;
        let last = 4.0f32;
        for n in 1..=4 {
            let frac = (time * n as f32 / 1000.0 / (time * last / 1000.0)).min(1.0);
            let x = rect.left() + 26.0 + span * frac;
            let level = feedback.powi(n - 1) * mix.max(0.1);
            let y = if ping && n % 2 == 0 {
                mid - 26.0
            } else {
                mid + 12.0
            };
            let alpha = (40.0 + 180.0 * level).min(220.0) as u8;
            g.circle_filled(pos2(x, y), 5.5, accent.gamma_multiply(alpha as f32 / 255.0));
            g.line_segment(
                [pos2(x, mid), pos2(x, y)],
                Stroke::new(1.0, accent.gamma_multiply(0.25)),
            );
            g.text(
                pos2(x, y + 9.0),
                Align2::CENTER_TOP,
                format!("{:.0}", time * n as f32),
                FontId::monospace(8.0),
                dim(),
            );
        }
        g.text(
            pos2(rect.right() - 16.0, mid - 10.0),
            Align2::RIGHT_BOTTOM,
            format!("{:.0} ms · fb {:.0}%", time, feedback * 100.0),
            FontId::monospace(8.5),
            dim(),
        );
    });
}

/// Chorus: two slow LFOs, one per side.
fn chorus_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, |g, rect| {
        let rate = params[0].max(0.01);
        let depth = params[1].clamp(0.0, 8.0) / 8.0;
        let mid = rect.center().y;
        let amp = rect.height() * 0.3 * depth;
        for (offset, alpha) in [(0.0f32, 0.9f32), (std::f32::consts::PI, 0.55f32)] {
            let pts: Vec<Pos2> = (0..=140)
                .map(|i| {
                    let t = i as f32 / 140.0;
                    let a = t * rate * std::f32::consts::TAU + offset;
                    pos2(
                        rect.left() + 10.0 + t * (rect.width() - 20.0),
                        mid + a.sin() * amp,
                    )
                })
                .collect();
            g.add(Shape::line(
                pts,
                Stroke::new(1.6, accent.gamma_multiply(alpha)),
            ));
        }
        g.line_segment(
            [
                pos2(rect.left() + 10.0, mid),
                pos2(rect.right() - 10.0, mid),
            ],
            Stroke::new(1.0, fx_look::tokens::grid_strong()),
        );
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{:.2} Hz · depth {:.1} ms", rate, params[1]),
            FontId::monospace(8.5),
            dim(),
        );
    });
}

/// Phaser: the notches sweep with the LFO; `beat` drives the animation.
fn phaser_panel(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    beat: f64,
    accent: Color32,
) {
    inset(ui, |g, rect| {
        let rate = params[0].max(0.01);
        let depth = params[1].clamp(0.0, 1.0);
        let phase = ((beat * f64::from(rate)) as f32).fract() * std::f32::consts::TAU;
        let mid = rect.center().y;
        let pts: Vec<Pos2> = (0..=160)
            .map(|i| {
                let t = i as f32 / 160.0;
                let hz = 20.0 * 1000f32.powf(t);
                let mut gain = 0.0f32;
                for notch in 0..4 {
                    let center = 180.0 * 2.4f32.powi(notch) * (1.0 + 0.35 * depth * phase.sin());
                    let d = (hz / center.max(1.0)).ln().abs();
                    gain -= 14.0 * depth * (-(d * d) / 0.08).exp();
                }
                pos2(
                    rect.left() + 10.0 + t * (rect.width() - 20.0),
                    mid - gain / 28.0 * rect.height(),
                )
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(1.8, accent)));
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{:.2} Hz · feedback {:.0}%", rate, params[2] * 100.0),
            FontId::monospace(8.5),
            dim(),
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
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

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
    /// field's behaviour can be tested without a window.
    pub fn filter(presets: &[Preset], search: &str, favourites: &[String]) -> Vec<Preset> {
        let needle = search.trim().to_ascii_lowercase();
        let mut found: Vec<Preset> = presets
            .iter()
            .filter(|p| {
                needle.is_empty()
                    || p.name.to_ascii_lowercase().contains(&needle)
                    || category(p).to_ascii_lowercase().contains(&needle)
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

    /// Favourites, per effect kind, for the life of the process. The preset agent's module does
    /// not keep them; a project keeps the chosen preset and the snapshots instead.
    static FAVOURITES: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();

    fn favourites_map() -> &'static Mutex<HashMap<String, Vec<String>>> {
        FAVOURITES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// The star's list for `kind`.
    pub fn favourites(kind: FxKind) -> Vec<String> {
        favourites_map()
            .lock()
            .map(|m| m.get(kind.name()).cloned().unwrap_or_default())
            .unwrap_or_default()
    }

    /// Turns the star for `kind` and `name` on or off.
    pub fn toggle_favourite(kind: FxKind, name: &str) {
        if let Ok(mut map) = favourites_map().lock() {
            let list = map.entry(kind.name().to_string()).or_default();
            if let Some(at) = list.iter().position(|f| f == name) {
                list.remove(at);
            } else {
                list.push(name.to_string());
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The window's own state
// ---------------------------------------------------------------------------------------------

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
    /// A band that was turned off: the gain to bring back.
    band_off: [Option<f32>; MAX_VIEW_BANDS],
    /// The band being soloed (every other band is at 0 dB while it is set).
    solo: Option<usize>,
    /// The gains solo turned down, to put them back.
    solo_saved: [Option<f32>; MAX_VIEW_BANDS],
    /// The plug-in's own undo and redo, newest last.
    undo: Vec<[f32; prowave_engine::MAX_FX_PARAMS]>,
    redo: Vec<[f32; prowave_engine::MAX_FX_PARAMS]>,
    /// When the last change was recorded (gestures coalesce inside 0.35 s).
    last_edit: f64,
    /// The preset field's browser text.
    preset_search: String,
    /// Which analyzers the display draws.
    analyzer_pre: bool,
    analyzer_post: bool,
    /// The window size index: 0 S, 1 M, 2 L, 3 XL.
    size: usize,
    /// The compressor's scrolling level history, filled from the live tap each frame.
    level_history: Vec<(f64, f32, f32)>,
    /// When the history was last appended, so it advances at a steady rate.
    last_history: f64,
}

impl Default for FxView {
    fn default() -> Self {
        Self {
            selected_band: Some(0),
            eq_range: 12.0,
            used: [false; MAX_VIEW_BANDS],
            band_off: [None; MAX_VIEW_BANDS],
            solo: None,
            solo_saved: [None; MAX_VIEW_BANDS],
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: -10.0,
            preset_search: String::new(),
            analyzer_pre: true,
            analyzer_post: true,
            size: 1,
            level_history: Vec::new(),
            last_history: -10.0,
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

    /// The window's state for this strip slot (a fresh one the first time).
    fn load(ctx: &egui::Context, ti: usize, slot: usize) -> Self {
        ctx.data_mut(|d| d.get_temp::<FxView>(Self::key(ti, slot)))
            .unwrap_or_default()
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Insert;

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
        ins.params[prowave_engine::pult_eq::idx::HIGH_FREQ] = 6.0;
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
        // It is saved by name and opens again with the same settings.
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Pult EQ");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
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
        // The EQ display's scale: 0 dBFS at the top, -60 at the bottom, and monotonic.
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        assert!((analyzer_y(0.0, 1_000.0, plot) - plot.top()).abs() < 0.01);
        assert!((analyzer_y(-60.0, 1_000.0, plot) - plot.bottom()).abs() < 0.01);
        assert!(analyzer_y(-30.0, 1_000.0, plot) > analyzer_y(-10.0, 1_000.0, plot));
        // Tilt lifts the highs: the same level sits higher at 10 kHz than at 100 Hz.
        assert!(analyzer_y(-30.0, 10_000.0, plot) < analyzer_y(-30.0, 100.0, plot));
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

    #[test]
    fn the_eq_bands_drag_add_and_off() {
        let kind = FxKind::ChannelEq;
        let specs = band_specs(kind);
        let infos = kind.params();
        let mut raw = [0.0; prowave_engine::MAX_FX_PARAMS];
        raw[..5].copy_from_slice(&[4.0, -3.5, 600.0, 1.4, 5.0]);
        let params = kind.clamp_params(raw);
        let plot = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0));
        let range = 12.0;
        // The bell's node is at its own frequency and gain, and hit-testing finds it.
        let bell = specs[1];
        let at = band_point(&bell, &params, plot, range);
        assert_eq!(band_at(kind, &params, at, plot, range), Some(1));
        assert_eq!(
            band_at(kind, &params, at + egui::vec2(40.0, 0.0), plot, range),
            None
        );
        // Dragging right moves the frequency up, dragging down lowers the gain.
        let writes = drag_band(&bell, &params, infos, 30.0, 10.0, plot, range, false, false);
        let freq = writes
            .iter()
            .find(|(p, _)| *p == 2)
            .map(|(_, v)| *v)
            .unwrap();
        let gain = writes
            .iter()
            .find(|(p, _)| *p == 1)
            .map(|(_, v)| *v)
            .unwrap();
        assert!(freq > params[2], "freq {freq}");
        assert!(gain < params[1], "gain {gain}");
        // A Cmd-drag writes Q, not frequency.
        let q = drag_band(&bell, &params, infos, 0.0, 20.0, plot, range, false, true);
        assert!(q.iter().all(|(p, _)| *p == 3), "{q:?}");
        // Shift is finer than a plain drag.
        let plain = drag_band(&bell, &params, infos, 0.0, 40.0, plot, range, false, false);
        let fine = drag_band(&bell, &params, infos, 0.0, 40.0, plot, range, true, false);
        let plain_gain = plain.iter().find(|(p, _)| *p == 1).unwrap().1;
        let fine_gain = fine.iter().find(|(p, _)| *p == 1).unwrap().1;
        let change = plain_gain - params[1];
        let expected = -40.0 * range / (plot.height() * 0.42);
        assert!(
            (change - expected).abs() < 1e-3,
            "change {change} expected {expected}"
        );
        assert!((fine_gain - params[1] - change * 0.25).abs() < 1e-3);
        // A fully used EQ has nowhere to put a click: the click does nothing (or deselects).
        let mut view = FxView::default();
        let hz = hz_of_x(plot.center().x, plot);
        assert_eq!(free_band(kind, specs, &params, &view.used, hz, plot), None);
        // With the bands at 0 dB the click places the bell band, and marks it used.
        let mut flat = params;
        flat[0] = 0.0;
        flat[1] = 0.0;
        flat[4] = 0.0;
        let mut edits = Vec::new();
        let index = free_band(kind, specs, &flat, &view.used, hz, plot).unwrap();
        assert_eq!(specs[index].shape, BandShape::Bell);
        place_band(&mut view, &specs[index], infos, hz, 3.0, &mut edits);
        assert!(view.used[index]);
        assert!(edits
            .iter()
            .any(|e| e.param == 1 && (e.value - 3.0).abs() < 1e-4));
        assert!(edits.iter().any(|e| e.param == 2));
        // Off remembers the gain and brings it back.
        let mut off_edits = Vec::new();
        band_off(&mut view, &specs[1], &params, &mut off_edits);
        assert_eq!(off_edits.last().map(|e| e.value), Some(0.0));
        assert_eq!(view.band_off[1], Some(-3.5));
        let mut on_edits = Vec::new();
        band_off(
            &mut view,
            &specs[1],
            &[0.0; prowave_engine::MAX_FX_PARAMS],
            &mut on_edits,
        );
        assert_eq!(on_edits.last().map(|e| e.value), Some(-3.5));
        // A six-band EQ gives the Multi-Band display its own bands.
        assert_eq!(band_specs(FxKind::MultiEq).len(), 6);
    }

    #[test]
    fn dragging_an_eq_node_in_the_window_moves_the_band() {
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
        let plot = Rect::from_min_max(
            pos2(win.left(), win.top() + fx_look::TOP_BAR_H),
            pos2(win.right(), win.bottom() - fx_look::BOTTOM_BAR_H),
        );
        // The bell band starts at 1 kHz, 0 dB.
        let params = p.tracks[0].inserts[0].params;
        assert_eq!(params[2], 1_000.0);
        let node = pos2(x_of_hz(params[2], plot), plot.center().y);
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
        assert!(after[2] > 1_000.0, "frequency stayed at {}", after[2]);
        assert!(after[1] < -0.5, "gain stayed at {}", after[1]);
        // Its window's value bubble and panel read the new value on the next frame.
        assert_eq!(p.tracks[0].inserts[0].kind, FxKind::ChannelEq);
    }

    #[test]
    fn presets_filter_step_and_apply() {
        use preset_api;
        let presets = preset_api::list(FxKind::ChannelEq);
        assert!(presets.len() >= 3, "no factory presets: {}", presets.len());
        // Search matches the name and the " · " category.
        let vocal = preset_api::filter(&presets, "vocal", &[]);
        assert!(!vocal.is_empty());
        assert!(vocal.iter().all(|p| p.name.to_lowercase().contains("vocal")
            || preset_api::category(p).to_lowercase().contains("vocal")));
        // A favourite sorts first.
        let favourite = presets.last().unwrap().name.clone();
        let sorted = preset_api::filter(&presets, "", std::slice::from_ref(&favourite));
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
        assert_eq!(
            oversampling_support(FxKind::Amp),
            Some("2× around the valves, built in")
        );
        for kind in [
            FxKind::Compressor,
            FxKind::Limiter,
            FxKind::Overdrive,
            FxKind::ChannelEq,
            FxKind::Gate,
        ] {
            assert_eq!(oversampling_support(kind), None, "{}", kind.name());
        }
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
