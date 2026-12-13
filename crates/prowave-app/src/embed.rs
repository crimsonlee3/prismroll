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
    /// The dock's body when it shows the egui editors (the Piano Roll and its tabs).
    pub editor: Option<Rect>,
    /// The main area under the top bar (none while the mixer fills it): the egui Library,
    /// Inspector, toolbar, side panes and Tracks area, laid out as the egui window lays them.
    pub body: Option<Rect>,
    /// Where the Slint top bar leaves the LCD's place: the egui LCD goes there (tempo, signature,
    /// key and position edit as they did; CPU / disk meters).
    pub lcd: Option<Rect>,
    /// While the dock is open: the left columns (Library, Inspector) from under the top bar
    /// down to the dock's bottom, beside the dock as in Logic. `body` then starts to their right.
    pub side: Option<Rect>,
}

/// The Library column's width.
pub const LIBRARY_WIDTH: f32 = 232.0;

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
/// The menus are always drawn in the window here: inside the Slint front end the system menu
/// bar only gets the app menu (macOS), so Settings and every other menu would be unreachable.
pub fn menubar_height() -> f32 {
    26.0
}

pub fn panels(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState, meters: &crate::mixer::Meters, lay: &Layout) {
    use crate::{event_list, file_browser, inspector, library, side_panes, tracks_area};
    {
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
    if let Some(r) = lay.lcd {
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            let g = ui.painter().clone();
            let (cpu, hd) = (s.cpu_load, s.hd_load);
            crate::transport::lcd(ui, &g, p, s, r, cpu, hd);
        });
    }
    if let Some(side) = lay.side {
        ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
            ui.set_clip_rect(side);
            // The Inspector paints its own ground and leaves its channel strips' spot clear:
            // the egui layer is drawn over Slint's scene, and the R3 strips are Slint's.
            if s.show_library {
                let lib = egui::Rect::from_min_size(side.min, egui::vec2(LIBRARY_WIDTH, side.height()));
                ui.painter().rect_filled(lib, 0.0, crate::palette::palette().panel);
            }
            if s.show_library {
                egui::Panel::left("library")
                    .exact_size(LIBRARY_WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| library::show(ui, p, s));
            }
            if s.show_inspector {
                egui::Panel::left("inspector")
                    .exact_size(inspector::WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| inspector::show(ui, p, s, meters));
            }
        });
    }
    let Some(body) = lay.body else { return };
    // The egui window's own panels (main.rs), in its order, inside the body.
    ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
        ui.set_clip_rect(body);
        ui.painter().rect_filled(body, 0.0, crate::palette::palette().panel);
        if lay.side.is_none() {
            if s.show_library {
                egui::Panel::left("library")
                    .exact_size(LIBRARY_WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| library::show(ui, p, s));
            }
            if s.show_inspector {
                egui::Panel::left("inspector")
                    .exact_size(inspector::WIDTH)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| inspector::show(ui, p, s, meters));
            }
        }
        if s.show_toolbar {
            egui::Panel::top("toolbar")
                .exact_size(side_panes::TOOLBAR_HEIGHT)
                .show(ui, |ui| side_panes::toolbar(ui, p, s));
        }
        if s.browser.open.is_some() {
            let room = ui.available_width();
            s.browser.room = room;
            s.browser.width = file_browser::fitted_width(s.browser.width, room);
            egui::Panel::right("browser")
                .exact_size(s.browser.width)
                .show(ui, |ui| file_browser::show(ui, s));
        }
        if s.show_notes {
            egui::Panel::right("notes")
                .exact_size(side_panes::NOTES_WIDTH)
                .show(ui, |ui| side_panes::note_pad(ui, p));
        }
        if s.show_lists {
            egui::Panel::right("lists")
                .exact_size(event_list::WIDTH)
                .frame(egui::Frame::new())
                .show(ui, |ui| event_list::show(ui, p, s));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                // Its regions run on past the visible lanes: clip the input to the area too, or
                // a region under the side panes takes their clicks (the browser's divider).
                let r = ui.max_rect().intersect(ui.clip_rect());
                ui.set_clip_rect(r);
                tracks_area::show(ui, p, s, meters)
            });
    });
}

/// The rectangles egui is drawing on this frame that should take the pointer: windows,
/// menus and popups (any layer above the background), plus the regions the layout hands it.
pub fn hit_rects(ctx: &egui::Context, lay: &Layout, _s: &UiState) -> Vec<Rect> {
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
    out.extend(lay.lcd);
    out.extend(lay.body);
    // The Library and the Inspector take the pointer too (their section arrows, fields and
    // lists), all but the Inspector's channel strips, which are Slint's own.
    if let Some(side) = lay.side {
        let strips = crate::inspector::STRIPS_RECT.lock().ok().and_then(|r| *r);
        match strips {
            Some([x, y, w, h]) if w > 0.0 && h > 0.0 => {
                let sr = Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                // Above, left of, right of and below the strips.
                let parts = [
                    Rect::from_min_max(side.min, egui::pos2(side.max.x, sr.min.y)),
                    Rect::from_min_max(egui::pos2(side.min.x, sr.min.y), egui::pos2(sr.min.x, side.max.y)),
                    Rect::from_min_max(egui::pos2(sr.max.x, sr.min.y), egui::pos2(side.max.x, side.max.y)),
                    Rect::from_min_max(egui::pos2(sr.min.x, sr.max.y), egui::pos2(sr.max.x, side.max.y)),
                ];
                out.extend(parts.into_iter().filter(|r| r.width() > 1.0 && r.height() > 1.0));
            }
            _ => out.push(side),
        }
    }
    out
}
