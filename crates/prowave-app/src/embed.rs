//! The egui app running inside the Slint front end (`slint_ui`, `egui_host`).
//!
//! Traven's rule for the Slint facelift: only the screens he approved are redrawn (main
//! window, tracks, mixer strips, Library, Inspector, Channel EQ, Compressor); everything else
//! keeps its egui look and behaviour. So the whole egui `App` runs every frame, unchanged,
//! except that its panels for the redrawn screens are left out. What it still draws (menus,
//! editors, every window and dialog) goes to a transparent layer over the Slint window, and
//! everything it does (file commands, recording, bounce, freeze, MIDI, audio settings) works
//! as it always did.
use crate::model::Project;
use crate::UiState;
use egui::{Rect, UiBuilder};
use std::cell::RefCell;

/// Where the Slint window leaves room for egui this frame, in points.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// The dock's body when it shows an egui editor (the Piano Roll and its tabs).
    pub editor: Option<Rect>,
    /// The dock's body when it shows the Event List.
    pub lists: Option<Rect>,
    /// The tracks area, for the side panes (File Browser, Notes) along its right edge.
    pub body: Rect,
}

thread_local! {
    static LAYOUT: RefCell<Option<Layout>> = const { RefCell::new(None) };
}

pub fn set_layout(l: Option<Layout>) {
    LAYOUT.with(|c| *c.borrow_mut() = l);
}

pub fn layout() -> Option<Layout> {
    LAYOUT.with(|c| *c.borrow())
}

/// The menu bar's height in the window (0 where the menus are the system's, on macOS).
pub fn menubar_height() -> f32 {
    if crate::menus::IN_WINDOW {
        26.0
    } else {
        0.0
    }
}

pub fn panels(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState, lay: &Layout) {
    if crate::menus::IN_WINDOW {
        let frame = egui::Frame::side_top_panel(ui.style()).fill(crate::menus::bar_fill(s.light_menus));
        egui::Panel::top("menu")
            .exact_size(26.0)
            .frame(frame)
            .show(ui, |ui| crate::menus::menu_bar(ui, p, s));
    }
    if let Some(r) = lay.editor {
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r);
            crate::piano_roll::show(ui, p, s);
        });
    }
    if let Some(r) = lay.lists {
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r);
            crate::event_list::show(ui, p, s);
        });
    }
    let mut right = lay.body.right();
    if s.browser.open.is_some() {
        let w = crate::file_browser::fitted_width(s.browser.width, lay.body.width());
        let r = Rect::from_min_max(egui::pos2(right - w, lay.body.top()), egui::pos2(right, lay.body.bottom()));
        right -= w;
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.painter().rect_filled(r, 0.0, crate::palette::palette().panel);
            crate::file_browser::show(ui, s);
        });
    }
    if s.show_notes {
        let w = crate::side_panes::NOTES_WIDTH;
        let r = Rect::from_min_max(egui::pos2(right - w, lay.body.top()), egui::pos2(right, lay.body.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.painter().rect_filled(r, 0.0, crate::palette::palette().panel);
            crate::side_panes::note_pad(ui, p);
        });
    }
}

/// The rectangles egui is drawing on this frame that should take the pointer: windows,
/// menus and popups (any layer above the background), plus the regions the layout hands it.
pub fn hit_rects(ctx: &egui::Context, lay: &Layout, s: &UiState) -> Vec<Rect> {
    let mut out: Vec<Rect> = ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| !matches!(l.order, egui::Order::Background | egui::Order::Tooltip))
            .filter_map(|l| m.area_rect(l.id))
            .collect()
    });
    let mb = menubar_height();
    if mb > 0.0 {
        out.push(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10_000.0, mb)));
    }
    out.extend(lay.editor);
    out.extend(lay.lists);
    let mut right = lay.body.right();
    if s.browser.open.is_some() {
        let w = crate::file_browser::fitted_width(s.browser.width, lay.body.width());
        out.push(Rect::from_min_max(egui::pos2(right - w, lay.body.top()), egui::pos2(right, lay.body.bottom())));
        right -= w;
    }
    if s.show_notes {
        let w = crate::side_panes::NOTES_WIDTH;
        out.push(Rect::from_min_max(egui::pos2(right - w, lay.body.top()), egui::pos2(right, lay.body.bottom())));
    }
    out
}
