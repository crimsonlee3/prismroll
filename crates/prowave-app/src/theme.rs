//! The main window's egui look, built from the palette chosen in Settings (see [`crate::palette`]).
//!
//! Every generic widget — menus, pop-ups, text fields, scroll bars, windows — takes its
//! colours and metrics from the active palette here. The areas that paint themselves (control
//! bar, tracks, mixer, inspector) read the same palette directly. The four palettes are Dark,
//! Light, Black and Pro Wave Classic (the app's own look before the design pass, on the same
//! structure and metrics as the other three).
use egui::{Color32, CornerRadius, Stroke};
use std::sync::atomic::{AtomicU8, Ordering};

/// Which palette generation the current egui style was built for.
static APPLIED: AtomicU8 = AtomicU8::new(255);

/// Builds the egui visuals for the palette in use.
pub fn apply(ctx: &egui::Context) {
    let p = crate::palette::palette();
    let light = crate::palette::light();
    let mut v = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.panel_fill = p.panel;
    v.window_fill = p.raise_;
    v.extreme_bg_color = p.well;
    v.faint_bg_color = if light { p.lane_alt } else { p.lane };
    v.override_text_color = Some(p.text);
    // Popups and tooltips stand off the page with a visible edge (Traven: the Undo / Redo
    // helper got lost over the playlist).
    v.window_stroke = Stroke::new(1.0, p.dim.gamma_multiply(0.8));
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_corner_radius = CornerRadius::same(10);
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if light { 70 } else { 190 }),
    };
    v.window_shadow = v.popup_shadow;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.accent_text);
    v.hyperlink_color = p.accent;
    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.weak_bg_fill = p.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.hair);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.label);
    v.widgets.inactive.bg_fill = p.ctrl;
    v.widgets.inactive.weak_bg_fill = p.ctrl;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.hair2);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_fill = p.ctrl_hi;
    v.widgets.hovered.weak_bg_fill = p.ctrl_hi;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.hair2);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.accent_text);
    v.widgets.open.bg_fill = p.raise_;
    v.widgets.open.weak_bg_fill = p.raise_;
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.hair2);
    v.widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    // Buttons and fields: the design system's 5 px (panels 8, floating panels 10 below).
    let r = CornerRadius::same(5);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        // 4 px grid: control gap 8 (two cells), row gap 4 (one cell), as the design system.
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.button_padding = egui::vec2(6.0, 2.0);
        // The design system's type scale (11 / 12 / 13 / 15 px): Inter for words, JetBrains
        // Mono for numbers that change (see `fonts`). 13 px is for values (see `fonts::VALUE`).
        use egui::{FontId, TextStyle};
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(11.0));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(12.0));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(12.0));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.0));
        s.text_styles
            .insert(TextStyle::Heading, crate::fonts::semibold(15.0));
    });
    APPLIED.store(crate::palette::generation(), Ordering::Relaxed);
}

/// Re-applies the style when Settings changed the palette (cheap: one atomic compare per frame).
pub fn apply_if_needed(ctx: &egui::Context) {
    if APPLIED.load(Ordering::Relaxed) != crate::palette::generation() {
        apply(ctx);
    }
}
