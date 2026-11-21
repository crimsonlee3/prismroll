//! The shared look of the stock plug-in windows, after the design mockups in
//! `claude/plugin-design/` (the Pro Wave design system).
//!
//! The mockups are the source of truth for geometry and surface values; the numbers here are
//! copied from their CSS/SVG rather than eyeballed:
//!
//! - window 820×520 (dynamics) or 920×560 (EQ, filter, delay, multi-band), radius 12,
//!   background `radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,.10), transparent 60%),
//!   linear-gradient(180deg, #141a26, #07090d)`;
//! - translucent top bar 44 px and bottom bar 34 px, with 14 px backdrop blur (the blur is a GPU
//!   pass the mockups use; egui cannot blur behind a shape, so the fill alpha stands in);
//! - glass panels: `rgba(19,25,35,.66)`, 1 px `rgba(255,255,255,.08)`, radius 16, and a 1 px
//!   inner top highlight;
//! - knobs: 80 px in the simple windows (76 in the component sheet, 66 in the EQ band panel),
//!   track radius `size * 0.425`, 3.2 px round-cap arc, a `size * 0.3375` cap whose radial fill
//!   runs `#4a5468 → #2a3140 → #151a23`, a 2.4 px indicator, label 9 px semibold tracked
//!   `.14em`, value 12 px JetBrains Mono.
//!
//! Everything is drawn with egui shapes; no new crates, no images, no shaders, and all artwork
//! is our own. The value maths is kept in pure functions so it can be tested without a GPU.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Mesh, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui,
};

#[allow(dead_code)]
/// The design system's colours, taken from the mockups' CSS (and the component sheet's swatch
/// row). The written design doc lists slightly different approximations; the mockups win here.
pub mod tokens {
    use egui::Color32;

    /// Window background gradient, top (`#141a26`).
    pub const BG_TOP: Color32 = Color32::from_rgb(0x14, 0x1a, 0x26);
    /// Window background gradient, bottom (`#07090d`).
    pub const BG_BOTTOM: Color32 = Color32::from_rgb(0x07, 0x09, 0x0d);
    /// Opaque bar colour, for windows and the title bar.
    pub const BAR: Color32 = Color32::from_rgb(0x0c, 0x0f, 0x16);
    /// Top bar gradient top: `rgba(12,15,22,.92)`.
    pub const TOP_BAR_TOP: Color32 = Color32::from_rgba_unmultiplied_const(12, 15, 22, 235);
    /// Top bar gradient bottom: `rgba(12,15,22,.70)`.
    pub const TOP_BAR_BOTTOM: Color32 = Color32::from_rgba_unmultiplied_const(12, 15, 22, 179);
    /// Bottom bar gradient top: `rgba(10,13,19,.94)`.
    pub const BOTTOM_BAR_TOP: Color32 = Color32::from_rgba_unmultiplied_const(10, 13, 19, 240);
    /// Bottom bar gradient bottom: `rgba(10,13,19,.72)`.
    pub const BOTTOM_BAR_BOTTOM: Color32 = Color32::from_rgba_unmultiplied_const(10, 13, 19, 184);
    /// Glass panel fill: `rgba(19,25,35,.66)`.
    pub const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(19, 25, 35, 168);
    /// Glass panel edge: `rgba(255,255,255,.08)`.
    pub const GLASS_EDGE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
    /// A 1 px divider or bar highlight: `rgba(255,255,255,.05)`.
    pub const HAIRLINE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 13);
    /// The dim grid of the displays: `rgba(255,255,255,.045)`.
    pub const GRID: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 11);
    /// Zero/decade lines: `rgba(255,255,255,.08)`.
    pub const GRID_STRONG: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
    /// The knob track: `rgba(255,255,255,.08)`.
    pub const TRACK: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
    /// Panel and control outlines (`#2c3647` in the doc; the mockups use white at 8 %).
    pub const EDGE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
    /// Values (`#eef2f8`).
    pub const TEXT: Color32 = Color32::from_rgb(0xee, 0xf2, 0xf8);
    /// Names and labels (`#97a3b8`).
    pub const LABEL: Color32 = Color32::from_rgb(0x97, 0xa3, 0xb8);
    /// Scale numbers and disabled controls (`#7c889c`).
    pub const FAINT: Color32 = Color32::from_rgb(0x7c, 0x88, 0x9c);
    /// Pro Wave blue (`#5b9bff` in the mockups; the doc's `#4f8cff` is within a hair).
    pub const ACCENT: Color32 = Color32::from_rgb(0x5b, 0x9b, 0xff);
    /// The blue's deeper end, for gradients and glows (`#2f6fd8`).
    pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xd8);
    /// The blue's light end, for the logo gradient (`#7fb2ff`).
    pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0x7f, 0xb2, 0xff);
    /// The summed curve (`#f4f7ff`).
    pub const CURVE: Color32 = Color32::from_rgb(0xf4, 0xf7, 0xff);
    /// Input level history / pre spectrum fill (`#6f86ad`).
    pub const LEVEL: Color32 = Color32::from_rgb(0x6f, 0x86, 0xad);
    /// Gain reduction (`#ff5468`).
    pub const REDUCTION: Color32 = Color32::from_rgb(0xff, 0x54, 0x68);
    /// Near clip (`#ffb547`).
    pub const WARN: Color32 = Color32::from_rgb(0xff, 0xb5, 0x47);
    /// Clip.
    pub const CLIP: Color32 = Color32::from_rgb(0xff, 0x3b, 0x3b);
    /// True peak OK / loudness on target (`#5ee39a`).
    pub const OK: Color32 = Color32::from_rgb(0x5e, 0xe3, 0x9a);
    /// The six band colours, as the mockups' swatch row.
    pub const BANDS: [Color32; 6] = [
        Color32::from_rgb(0xff, 0x5f, 0x86),
        Color32::from_rgb(0xff, 0xa1, 0x4a),
        Color32::from_rgb(0xf5, 0xd9, 0x4a),
        Color32::from_rgb(0x5f, 0xe3, 0x9a),
        Color32::from_rgb(0x45, 0xc9, 0xff),
        Color32::from_rgb(0xa8, 0x8b, 0xff),
    ];
}

/// The window corner radius (mockup: 12 px).
pub const RADIUS_WINDOW: u8 = 12;
/// A glass panel's radius (mockup: 16 px).
pub const RADIUS_PANEL: u8 = 16;
/// The smaller floating panels (knee, meters): 14 px.
pub const RADIUS_FLOAT: u8 = 14;
/// Buttons and dropdowns: 7 px.
pub const RADIUS_BUTTON: u8 = 7;
/// Toggle track radius: 8 px.
#[allow(dead_code)]
pub const RADIUS_TOGGLE: u8 = 8;
/// Top bar height (mockup: 44 px).
pub const TOP_BAR_H: f32 = 44.0;
/// Bottom bar height (mockup: 34 px).
pub const BOTTOM_BAR_H: f32 = 34.0;
/// The simple windows' control panel (mockup: height 124, 14 px side margins, 48 px from the
/// bottom so the bottom bar and its 14 px gap fit below it).
pub const CONTROL_PANEL_H: f32 = 124.0;
pub const CONTROL_PANEL_SIDE: f32 = 14.0;
pub const CONTROL_PANEL_BOTTOM: f32 = 48.0;
/// The knob used in a simple window's control panel (mockup: 80 px).
pub const KNOB_SIZE: f32 = 80.0;
/// How many pixels of vertical drag cover the whole range (without Shift). The mockups call the
/// drag speed-sensitive; 180 px per full range matches the old windows' feel.
pub const DRAG_PX_FULL_RANGE: f32 = 180.0;
/// Shift makes a drag this many times slower.
pub const FINE_SPEED: f32 = 0.1;
/// The knob arc starts at 7 o'clock and sweeps 270° clockwise to 5 o'clock.
pub const ARC_START_DEG: f32 = 135.0;
/// The knob arc's sweep in degrees.
pub const ARC_SWEEP_DEG: f32 = 270.0;
/// Knob label tracking, `.14em` of the 9 px label.
pub const LABEL_TRACKING: f32 = 1.26;
/// Section title tracking, `.16em` of the 9 px title.
pub const SECTION_TRACKING: f32 = 1.44;

// ---------------------------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------------------------

/// Blends two sRGB colours, `t` from 0 (`a`) to 1 (`b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied_const(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        channel(a.a(), b.a()),
    )
}

fn side_inset(rect: Rect, radius: CornerRadius, y0: f32, y1: f32, right: bool) -> f32 {
    let at = |y: f32| {
        let near_top = if right { radius.ne } else { radius.nw };
        let near_bottom = if right { radius.se } else { radius.sw };
        let mut inset: f32 = 0.0;
        let top = f32::from(near_top);
        if top > 0.0 && y < rect.top() + top {
            let dy = (rect.top() + top - y).abs();
            if dy < top {
                inset = inset.max(top - (top * top - dy * dy).sqrt());
            }
        }
        let bottom = f32::from(near_bottom);
        if bottom > 0.0 && y > rect.bottom() - bottom {
            let dy = (y - (rect.bottom() - bottom)).abs();
            if dy < bottom {
                inset = inset.max(bottom - (bottom * bottom - dy * dy).sqrt());
            }
        }
        inset
    };
    at(y0).max(at(y1))
}

/// A vertical gradient inside a rounded rectangle, built from one-pixel bands so it works with
/// plain egui shapes (no shader, no texture).
pub fn gradient_shape(rect: Rect, top: Color32, bottom: Color32, radius: CornerRadius) -> Shape {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Shape::Noop;
    }
    let slices = (rect.height().ceil() as usize).clamp(1, 400);
    let step = rect.height() / slices as f32;
    let mut shapes = Vec::with_capacity(slices);
    for i in 0..slices {
        let y0 = rect.top() + step * i as f32;
        let y1 = y0 + step;
        let t = (i as f32 + 0.5) / slices as f32;
        let left = side_inset(rect, radius, y0, y1, false);
        let right = side_inset(rect, radius, y0, y1, true);
        if left + right >= rect.width() {
            continue;
        }
        let band = Rect::from_min_max(
            pos2(rect.left() + left, y0.min(rect.bottom())),
            pos2(rect.right() - right, y1.min(rect.bottom())),
        );
        shapes.push(Shape::rect_filled(band, 0.0, mix(top, bottom, t)));
    }
    Shape::Vec(shapes)
}

/// The window background: the mockups' radial blue wash over the vertical slate gradient.
pub fn window_background(rect: Rect) -> Shape {
    let mut shapes = vec![gradient_shape(
        rect,
        tokens::BG_TOP,
        tokens::BG_BOTTOM,
        CornerRadius::same(RADIUS_WINDOW),
    )];
    // radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,.10), transparent 60%)
    shapes.push(ellipse_glow(
        pos2(rect.center().x, rect.top()),
        rect.width() * 0.60,
        rect.height() * 0.35,
        Color32::from_rgba_unmultiplied_const(91, 155, 255, 26),
        Color32::TRANSPARENT,
    ));
    Shape::Vec(shapes)
}

/// A soft elliptical glow, drawn as a triangle mesh fading to nothing at its edge.
fn ellipse_glow(center: Pos2, rx: f32, ry: f32, inner: Color32, outer: Color32) -> Shape {
    if rx <= 0.0 || ry <= 0.0 {
        return Shape::Noop;
    }
    const SEGMENTS: usize = 48;
    const RINGS: usize = 8;
    let mut mesh = Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: inner,
    });
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let color = mix(inner, outer, t);
        for segment in 0..SEGMENTS {
            let angle = segment as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: center + vec2(angle.cos() * rx * t, angle.sin() * ry * t),
                uv: egui::epaint::WHITE_UV,
                color,
            });
        }
    }
    let ring_start = |ring: usize| 1u32 + (ring as u32 - 1) * SEGMENTS as u32;
    for segment in 0..SEGMENTS {
        let a = ring_start(1) + segment as u32;
        let b = ring_start(1) + ((segment + 1) % SEGMENTS) as u32;
        mesh.add_triangle(0, a, b);
    }
    for ring in 2..=RINGS {
        for segment in 0..SEGMENTS {
            let a = ring_start(ring - 1) + segment as u32;
            let b = ring_start(ring - 1) + ((segment + 1) % SEGMENTS) as u32;
            let c = ring_start(ring) + segment as u32;
            let d = ring_start(ring) + ((segment + 1) % SEGMENTS) as u32;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    Shape::mesh(mesh)
}

/// Paints the window's top or bottom bar: a translucent vertical gradient with a hairline.
pub fn paint_bar(painter: &Painter, rect: Rect, top: bool) {
    let (a, b) = if top {
        (tokens::TOP_BAR_TOP, tokens::TOP_BAR_BOTTOM)
    } else {
        (tokens::BOTTOM_BAR_BOTTOM, tokens::BOTTOM_BAR_TOP)
    };
    let radius = if top {
        CornerRadius {
            nw: RADIUS_WINDOW,
            ne: RADIUS_WINDOW,
            sw: 0,
            se: 0,
        }
    } else {
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: RADIUS_WINDOW,
            se: RADIUS_WINDOW,
        }
    };
    let shape = gradient_shape(rect, a, b, radius);
    painter.add(shape);
    let hairline = if top {
        pos2(rect.bottom() - 0.5, rect.left())
    } else {
        pos2(rect.top() + 0.5, rect.left())
    };
    painter.line_segment(
        [hairline, hairline + vec2(rect.width(), 0.0)],
        Stroke::new(1.0, tokens::HAIRLINE),
    );
}

/// Paints a glass panel: `rgba(19,25,35,.66)`, a 1 px white 8 % edge, a 1 px inner top highlight
/// and a soft drop shadow.
pub fn glass(painter: &Painter, rect: Rect, radius: u8) {
    let rounded = CornerRadius::same(radius);
    // The mockup's `0 18px 40px rgba(0,0,0,.45)` shadow, approximated by a few soft layers.
    for (offset, alpha) in [(10.0, 10u8), (6.0, 14), (3.0, 18)] {
        painter.rect_filled(
            rect.translate(vec2(0.0, offset)),
            rounded,
            Color32::from_black_alpha(alpha),
        );
    }
    painter.rect_filled(rect, rounded, tokens::GLASS);
    painter.rect_stroke(
        rect,
        rounded,
        Stroke::new(1.0, tokens::GLASS_EDGE),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(rect.left() + f32::from(radius), rect.top() + 1.0),
            pos2(rect.right() - f32::from(radius), rect.top() + 1.0),
        ],
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 18),
        ),
    );
}

/// Draws a panel with a low-contrast caps title: a glass panel whose body sits below the title.
/// The body starts 8 px in from the sides and below the title, as the mockups' floating panels.
pub fn panel(ui: &Ui, rect: Rect, title: &str) -> Rect {
    glass(ui.painter(), rect, RADIUS_FLOAT);
    let title_pos = pos2(rect.left() + 10.0, rect.top() + 8.0);
    if !title.is_empty() {
        tracked_text(
            ui.painter(),
            pos2(title_pos.x, title_pos.y + 5.0),
            &title.to_uppercase(),
            FontId::proportional(9.0),
            tokens::LABEL,
            SECTION_TRACKING,
            TrackAlign::Left,
        );
    }
    Rect::from_min_max(
        pos2(rect.left() + 10.0, title_pos.y + 15.0),
        pos2(rect.right() - 10.0, rect.bottom() - 8.0),
    )
}

/// Where [`tracked_text`] anchors its run.
#[derive(Clone, Copy)]
pub enum TrackAlign {
    Left,
    Center,
    Right,
}

/// Paints text with letter spacing (`0.14em` / `0.16em` in the mockups), which egui's text API
/// does not expose. The glyphs are drawn one by one, so tracking is exact and kerning is skipped.
pub fn tracked_width(painter: &Painter, text: &str, font: &FontId, tracking: f32) -> f32 {
    let widths: f32 = text
        .chars()
        .map(|c| {
            painter
                .layout_no_wrap(c.to_string(), font.clone(), tokens::TEXT)
                .size()
                .x
        })
        .sum();
    widths + tracking * text.chars().count().saturating_sub(1) as f32
}

pub fn tracked_text(
    painter: &Painter,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
    align: TrackAlign,
) {
    let width = tracked_width(painter, text, &font, tracking);
    let mut x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - width / 2.0,
        TrackAlign::Right => at.x - width,
    };
    for c in text.chars() {
        let galley = painter.layout_no_wrap(c.to_string(), font.clone(), color);
        let w = galley.size().x;
        painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
        x += w + tracking;
    }
}

/// A mono value line (`JetBrains Mono` in the mockups; egui's monospace stands in).
pub fn mono_text(
    painter: &Painter,
    at: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    align: TrackAlign,
) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::monospace(size), color);
    let x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - galley.size().x / 2.0,
        TrackAlign::Right => at.x - galley.size().x,
    };
    painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
}

/// An 11 px Inter-style label line.
pub fn label_text(painter: &Painter, at: Pos2, text: &str, color: Color32, align: TrackAlign) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - galley.size().x / 2.0,
        TrackAlign::Right => at.x - galley.size().x,
    };
    painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
}

/// The Pro Wave mark: a rounded blue tile with our own white wave. Drawn at `size` px.
pub fn logo(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same((rect.width() * 6.5 / 22.0).round() as u8);
    painter.add(gradient_shape(
        rect,
        tokens::ACCENT_LIGHT,
        tokens::ACCENT_DEEP,
        radius,
    ));
    let w = rect.width();
    let h = rect.height();
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            // The mockup's two-hump wave: a damped sine in a 22-unit view Box.
            let x = rect.left() + w * (3.5 + 15.0 * t) / 22.0;
            let y = rect.top()
                + h * (11.0 - 4.5 * (t * std::f32::consts::TAU).sin() * (1.0 - 0.35 * t)) / 22.0;
            pos2(x, y)
        })
        .collect();
    painter.add(Shape::line(
        points,
        Stroke::new((w * 2.0 / 22.0).max(1.6), Color32::WHITE),
    ));
}

/// A 26×26 icon button (`rgba(255,255,255,.035)`, radius 7). The caller draws the glyph.
pub fn icon_button(ui: &mut Ui, rect: Rect, id: egui::Id) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), response.hovered(), 0.09);
    let painter = ui.painter();
    let fill = mix(
        Color32::from_rgba_unmultiplied_const(255, 255, 255, 9),
        Color32::from_rgba_unmultiplied_const(255, 255, 255, 22),
        hover,
    );
    painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), fill);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A small, quiet button in the mockups' style (`rgba(255,255,255,.035)`, 24 px, radius 7).
#[allow(dead_code)]
pub fn button(ui: &mut Ui, text: &str) -> Response {
    button_sized(ui, text, 11.0, 24.0)
}

/// [`button`] with a chosen text size and height, for the primary/Advanced buttons.
pub fn button_sized(ui: &mut Ui, text: &str, size: f32, height: f32) -> Response {
    let font = FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, tokens::TEXT);
    let width = galley.size().x + 20.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.09);
    let painter = ui.painter();
    let fill = mix(
        Color32::from_rgba_unmultiplied_const(255, 255, 255, 9),
        Color32::from_rgba_unmultiplied_const(255, 255, 255, 24),
        hover,
    );
    painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), fill);
    let ink = mix(tokens::LABEL, tokens::TEXT, hover);
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A dropdown-shaped button (`rgba(0,0,0,.28)`, radius 8) with a chevron; returns the response.
#[allow(dead_code)]
pub fn dropdown(ui: &mut Ui, text: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied_const(0, 0, 0, 71),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 15),
        ),
        StrokeKind::Inside,
    );
    tracked_text(
        painter,
        pos2(rect.left() + 11.0, rect.center().y),
        text,
        FontId::proportional(12.0),
        tokens::TEXT,
        0.0,
        TrackAlign::Left,
    );
    let c = pos2(rect.right() - 14.0, rect.center().y);
    painter.add(Shape::line(
        vec![
            c + vec2(-3.5, -2.0),
            c + vec2(0.0, 1.5),
            c + vec2(3.5, -2.0),
        ],
        Stroke::new(1.5, tokens::LABEL),
    ));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A low-contrast caps section heading: 9 px, `label`, `.16em` tracking (mockup).
#[allow(dead_code)]
pub fn section_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    tracked_text(
        ui.painter(),
        pos2(rect.left(), rect.center().y),
        &text.to_uppercase(),
        FontId::proportional(9.0),
        tokens::LABEL,
        SECTION_TRACKING,
        TrackAlign::Left,
    );
}

// ---------------------------------------------------------------------------------------------
// Knob value maths (pure, testable)
// ---------------------------------------------------------------------------------------------

/// The position (0..=1) of `value` along `min..=max`; the inverse of [`from_norm`]. A `log`
/// range moves in equal steps of the logarithm (frequencies, times), as the engine's
/// `ParamInfo::to_norm` does.
pub fn to_norm(value: f32, min: f32, max: f32, log: bool) -> f32 {
    if !(max > min) {
        return 0.0;
    }
    let value = if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    };
    let norm = if log && min > 0.0 {
        (value / min).ln() / (max / min).ln()
    } else {
        (value - min) / (max - min)
    };
    norm.clamp(0.0, 1.0)
}

/// The value at position `norm` (0..=1) along `min..=max`; the inverse of [`to_norm`].
pub fn from_norm(norm: f32, min: f32, max: f32, log: bool) -> f32 {
    let norm = if norm.is_finite() {
        norm.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !(max > min) {
        return min;
    }
    if log && min > 0.0 {
        min * (max / min).powf(norm)
    } else {
        min + (max - min) * norm
    }
}

/// Puts `value` on the nearest whole step counted from `min` (a knob with a step, such as a
/// 0/1/2 mode switch). A step of zero or less leaves the value alone.
pub fn snap_value(value: f32, min: f32, step: f32) -> f32 {
    if step <= 0.0 || !value.is_finite() {
        value
    } else {
        min + ((value - min) / step).round() * step
    }
}

/// The value after dragging `dy` screen pixels (down is positive) from `value`.
pub fn drag_value(
    value: f32,
    dy: f32,
    fine: bool,
    min: f32,
    max: f32,
    log: bool,
    step: Option<f32>,
) -> f32 {
    let speed = if fine { FINE_SPEED } else { 1.0 };
    let norm = (to_norm(value, min, max, log) - dy / DRAG_PX_FULL_RANGE * speed).clamp(0.0, 1.0);
    let dragged = from_norm(norm, min, max, log);
    let snapped = step.map_or(dragged, |step| snap_value(dragged, min, step));
    snapped.clamp(min, max)
}

/// Where a knob's filled arc lies (0 = minimum or centre for a bipolar range, 1 = maximum).
pub fn arc_fraction(value: f32, min: f32, max: f32, log: bool) -> f32 {
    to_norm(value, min, max, log)
}

/// Whether a range is bipolar (a centre value reads better than a minimum).
pub fn bipolar(min: f32, max: f32) -> bool {
    min < 0.0 && max > 0.0
}

/// The point on the knob's 270° arc at `fraction` (0 = 7 o'clock, 0.5 = 12 o'clock, 1 = 5 o'clock).
pub fn arc_point(center: Pos2, radius: f32, fraction: f32) -> Pos2 {
    let degrees = ARC_START_DEG + ARC_SWEEP_DEG * fraction.clamp(0.0, 1.0);
    let angle = degrees.to_radians();
    center + vec2(angle.cos(), angle.sin()) * radius
}

fn arc_points(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let (from, to) = (from.min(to), from.max(to));
    let steps = (((to - from) * 90.0).ceil() as usize).clamp(2, 48);
    (0..=steps)
        .map(|i| arc_point(center, radius, from + (to - from) * i as f32 / steps as f32))
        .collect()
}

/// A round-capped arc, as the mockups' `stroke-linecap="round"`.
fn painted_arc(painter: &Painter, center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) {
    if (to - from).abs() < 0.001 {
        return;
    }
    let points = arc_points(center, radius, from, to);
    let cap = stroke.width / 2.0;
    let color = stroke.color;
    painter.add(Shape::line(points.clone(), stroke));
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        painter.circle_filled(*first, cap, color);
        painter.circle_filled(*last, cap, color);
    }
}

/// The value text under a knob when the caller does not format it itself.
pub fn format_value(value: f32, unit: &str) -> String {
    match unit {
        "" => format!("{value:.2}"),
        "dB" => format!("{value:+.1} dB"),
        "Hz" if value.abs() >= 1000.0 => format!("{:.2} kHz", value / 1000.0),
        _ => format!("{value:.1} {unit}"),
    }
}

// ---------------------------------------------------------------------------------------------
// The knob
// ---------------------------------------------------------------------------------------------

/// What one [`knob`] shows and does.
pub struct KnobSpec<'a> {
    pub label: &'a str,
    pub value: &'a mut f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub log: bool,
    pub step: Option<f32>,
    pub unit: &'a str,
    /// The caller's own value text (the stock windows keep their existing wording).
    pub text: Option<&'a dyn Fn(f32) -> String>,
    /// The knob diameter, in points (the SVG's width in the mockups).
    pub size: f32,
    /// The arc colour; the mockups colour each EQ band's knob its band colour.
    pub accent: Color32,
    /// The cell width reserved in the knob rack; defaults to `size`.
    pub width: f32,
    pub enabled: bool,
    pub automated: bool,
}

#[allow(dead_code)]
impl<'a> KnobSpec<'a> {
    pub fn new(label: &'a str, value: &'a mut f32, min: f32, max: f32, default: f32) -> Self {
        Self {
            label,
            value,
            min,
            max,
            default,
            log: false,
            step: None,
            unit: "",
            text: None,
            size: KNOB_SIZE,
            accent: tokens::ACCENT,
            width: 0.0,
            enabled: true,
            automated: false,
        }
    }

    pub fn log(mut self, log: bool) -> Self {
        self.log = log;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    pub fn text(mut self, text: &'a dyn Fn(f32) -> String) -> Self {
        self.text = Some(text);
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = accent;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn automated(mut self, automated: bool) -> Self {
        self.automated = automated;
        self
    }
}

/// The house knob, at the mockups' geometry: a lit cap inside a glowing 270° arc, a short line
/// indicator, a tracked caps label and a mono value below. Drag up/down to change, Shift-drag
/// for fine, double-click (or Cmd/Option-click) for the default, wheel for a step.
pub fn knob(ui: &mut Ui, spec: KnobSpec<'_>) -> Response {
    let KnobSpec {
        label,
        value,
        min,
        max,
        default,
        log,
        step,
        unit,
        text,
        size,
        accent,
        width,
        enabled,
        automated,
    } = spec;

    let size = size.clamp(28.0, 96.0);
    let width = if width > 0.0 { width } else { size };
    // Mockup: SVG (size square), then a 1 px gap, the 9 px caps label and the 12 px mono value.
    let cell = vec2(width, size + 27.0);
    let (rect, mut response) = ui.allocate_exact_size(
        cell,
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );

    let mut v = *value;
    let mut changed = false;
    if enabled {
        if response.dragged() {
            let dy = response.drag_delta().y;
            if dy != 0.0 {
                let fine = ui.input(|input| input.modifiers.shift);
                v = drag_value(v, dy, fine, min, max, log, step);
                changed = true;
            }
        }
        let clicked_reset = response.clicked()
            && ui.input(|input| {
                input.modifiers.command || input.modifiers.mac_cmd || input.modifiers.alt
            });
        if response.double_clicked() || clicked_reset {
            v = step.map_or(default, |step| snap_value(default, min, step));
            changed = true;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                if let Some(step) = step {
                    v = snap_value(v + scroll.signum() * step, min, step);
                } else {
                    let step = if ui.input(|input| input.modifiers.shift) {
                        0.004
                    } else {
                        0.02
                    };
                    let norm = (to_norm(v, min, max, log) + scroll.signum() * step).clamp(0.0, 1.0);
                    v = from_norm(norm, min, max, log);
                }
                changed = true;
            }
        }
        if changed {
            v = v.clamp(min, max);
            *value = v;
            response.mark_changed();
        }
    }

    let hot = enabled && (response.hovered() || response.dragged());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("knob_hover"), hot, 0.09);
    if hover > 0.0 && hover < 1.0 {
        ui.ctx().request_repaint();
    }

    let painter = ui.painter_at(rect);
    let center = pos2(rect.center().x, rect.top() + size / 2.0);
    let radius = size * 0.425; // mockup: 34 for an 80 px knob
    let cap = size * 0.3375; // mockup: 27 for an 80 px knob
    let norm = arc_fraction(v, min, max, log);
    let start = if bipolar(min, max) {
        arc_fraction(0.0, min, max, log)
    } else {
        0.0
    };
    let arc_color = if enabled { accent } else { tokens::FAINT };
    let label_color = if !enabled {
        tokens::FAINT
    } else {
        tokens::LABEL
    };
    let value_color = if !enabled {
        tokens::FAINT
    } else if hot {
        tokens::CURVE
    } else {
        tokens::TEXT
    };

    // Shadow under the whole knob (`circle r38 fill rgba(0,0,0,.30)`).
    painter.circle_filled(
        center + vec2(0.0, 1.0),
        size * 0.475,
        Color32::from_black_alpha(77),
    );
    // Track: the full 270°, `rgba(255,255,255,.08)`, 3.2 px, round caps.
    painted_arc(
        &painter,
        center,
        radius,
        ARC_START_DEG,
        ARC_START_DEG + ARC_SWEEP_DEG,
        Stroke::new(3.2, tokens::TRACK),
    );
    // Value glow: 5 px, opacity .60 idle / .90 hot, then the 3.2 px arc.
    let (from, to) = (start.min(norm), start.max(norm));
    if (to - from).abs() > 0.001 {
        painted_arc(
            &painter,
            center,
            radius,
            from,
            to,
            Stroke::new(5.0, arc_color.gamma_multiply(0.60 + 0.30 * hover)),
        );
        painted_arc(
            &painter,
            center,
            radius,
            from,
            to,
            Stroke::new(3.2, arc_color),
        );
    }
    // The hover ring: r = cap + 1, 2 px, accent at 35 %, blurred in the mockup.
    if hover > 0.01 {
        painter.circle_stroke(
            center,
            cap + 1.0,
            Stroke::new(2.0, arc_color.gamma_multiply(0.35 * hover)),
        );
    }
    // Cap: shadow (`cy + 2`), then the radial fill #4a5468 → #2a3140 → #151a23.
    painter.circle_filled(center + vec2(0.0, 2.0), cap, Color32::from_black_alpha(140));
    painter.circle_filled(center, cap, Color32::from_rgb(0x15, 0x1a, 0x23));
    let lit_center = center - vec2(cap * 0.12, cap * 0.22); // cx 38 %, cy 28 %
    for (fraction, color) in [
        (0.95, Color32::from_rgb(0x23, 0x2a, 0x37)),
        (0.78, Color32::from_rgb(0x2a, 0x31, 0x40)),
        (0.52, Color32::from_rgb(0x33, 0x3c, 0x4e)),
        (0.28, Color32::from_rgb(0x41, 0x4b, 0x5f)),
        (0.10, Color32::from_rgb(0x4a, 0x54, 0x68)),
    ] {
        painter.circle_filled(lit_center, cap * fraction, color);
    }
    // Rim: 1 px, `rgba(255,255,255,.22)` at the top fading to `.02` (approximated by 40 alpha).
    painter.circle_stroke(
        center,
        cap - 0.5,
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 40),
        ),
    );
    // Indicator: 2.4 px, from 0.667 r to 0.907 r, round caps.
    let angle = (ARC_START_DEG + ARC_SWEEP_DEG * norm).to_radians();
    let direction = vec2(angle.cos(), angle.sin());
    let line_from = center + direction * (cap * 0.667);
    let line_to = center + direction * (cap * 0.907);
    let ink = if enabled { tokens::TEXT } else { tokens::LABEL };
    painter.line_segment([line_from, line_to], Stroke::new(2.4, ink));
    painter.circle_filled(line_from, 1.2, ink);
    painter.circle_filled(line_to, 1.2, ink);

    if automated {
        // The mockup's dot sits at the top-right of the cell (67, 9 of 76).
        painter.circle_filled(
            pos2(rect.right() - 9.0, rect.top() + 9.0),
            3.0,
            tokens::ACCENT,
        );
    }

    // Below the knob, as in every mockup: TRACKED CAPS label, then the mono value.
    tracked_text(
        &painter,
        pos2(center.x, rect.top() + size + 7.0),
        &label.to_uppercase(),
        FontId::proportional(9.0),
        label_color,
        LABEL_TRACKING,
        TrackAlign::Center,
    );
    let shown = match text {
        Some(format) => format(v),
        None => format_value(v, unit),
    };
    mono_text(
        &painter,
        pos2(center.x, rect.top() + size + 19.0),
        &shown,
        12.0,
        value_color,
        TrackAlign::Center,
    );

    if enabled {
        response = response.on_hover_text(format!("{label}: {shown}"));
    }
    response
}

// ---------------------------------------------------------------------------------------------
// Toggle and segmented control
// ---------------------------------------------------------------------------------------------

/// The family pill toggle: 28×16 track, 12 px white knob, accent gradient when on, label after
/// the switch (mockups' `[switch] On`). Animates the knob over 90 ms.
#[allow(dead_code)]
pub fn toggle(ui: &mut Ui, on: bool, label: &str) -> Response {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font,
        if on { tokens::TEXT } else { tokens::LABEL },
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2(28.0 + 8.0 + galley.size().x, 20.0), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("toggle"), on, 0.09);
    let painter = ui.painter();
    let switch = Rect::from_min_size(pos2(rect.left(), rect.center().y - 8.0), vec2(28.0, 16.0));
    let track = CornerRadius::same(RADIUS_TOGGLE);
    if t > 0.01 {
        // `0 0 10px rgba(91,155,255,.45)` glow, approximated by soft rounded layers.
        for (grow, alpha) in [(4.0, 18), (2.0, 30), (0.0, 45)] {
            painter.rect_filled(
                switch.expand(grow),
                track,
                Color32::from_rgba_unmultiplied_const(91, 155, 255, (alpha as f32 * t) as u8),
            );
        }
    }
    painter.rect_filled(
        switch,
        track,
        if t > 0.0 {
            mix(
                Color32::from_rgba_unmultiplied_const(255, 255, 255, 26),
                tokens::ACCENT_DEEP,
                t,
            )
        } else {
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 26)
        },
    );
    if t > 0.0 {
        painter.rect_filled(
            switch,
            track,
            mix(tokens::ACCENT, tokens::ACCENT_DEEP, 0.5).gamma_multiply(t),
        );
    }
    let knob_x = switch.left() + 8.0 + t * 12.0;
    painter.circle_filled(pos2(knob_x, switch.center().y), 6.0, Color32::WHITE);
    painter.galley(
        pos2(
            switch.right() + 8.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        mix(tokens::LABEL, tokens::TEXT, t),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A segmented control in the mockups' style: a sunken track (height 26, radius 8) with a lit
/// item (height 22, radius 6). Returns the item clicked.
pub fn segmented(ui: &mut Ui, id: egui::Id, items: &[&str], lit: usize) -> Option<usize> {
    let font = FontId::proportional(11.0);
    let widths: Vec<f32> = items
        .iter()
        .map(|t| {
            ui.painter()
                .layout_no_wrap(t.to_string(), font.clone(), tokens::TEXT)
                .size()
                .x
                + 22.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 26.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied_const(0, 0, 0, 71),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 10),
        ),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + 2.0;
    let mut picked = None;
    for (k, (item, w)) in items.iter().zip(&widths).enumerate() {
        let item_rect = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(*w, 22.0));
        let response = ui.interact(item_rect, id.with(k), Sense::click());
        if k == lit {
            painter.add(gradient_shape(
                item_rect,
                Color32::from_rgba_unmultiplied_const(91, 155, 255, 87),
                Color32::from_rgba_unmultiplied_const(47, 111, 216, 77),
                CornerRadius::same(6),
            ));
            painter.line_segment(
                [
                    pos2(item_rect.left() + 4.0, item_rect.top() + 1.0),
                    pos2(item_rect.right() - 4.0, item_rect.top() + 1.0),
                ],
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied_const(255, 255, 255, 36),
                ),
            );
        } else if response.hovered() {
            painter.rect_filled(
                item_rect,
                CornerRadius::same(6),
                Color32::from_white_alpha(10),
            );
        }
        painter.text(
            item_rect.center(),
            Align2::CENTER_CENTER,
            *item,
            font.clone(),
            if k == lit {
                tokens::TEXT
            } else {
                tokens::LABEL
            },
        );
        if response.clicked() {
            picked = Some(k);
        }
        x += w;
    }
    picked
}

// ---------------------------------------------------------------------------------------------
// Window frame
// ---------------------------------------------------------------------------------------------

/// The key a window's reserved background shape is kept under, for [`finish_window`].
fn background_key(ui: &Ui) -> egui::Id {
    ui.scope_id().with("fx_look_window_background")
}

/// Starts a stock plug-in window's body: reserves the background behind the content and returns
/// the frame the content sits in. It has no padding; the window lays its own top bar out at the
/// very edge. Call [`finish_window`] with the body's rect once the content is laid out.
pub fn window_frame(ui: &mut Ui) -> Frame {
    let index = ui.painter().add(Shape::Noop).0;
    ui.ctx()
        .data_mut(|data| data.insert_temp(background_key(ui), index));
    Frame::NONE
}

/// Fills in the window background reserved by [`window_frame`] and paints the 1 px inset ring
/// (`rgba(255,255,255,.06)`) on top of the content, as the mockups' root box-shadow does.
pub fn finish_window(ui: &Ui, body: Rect) {
    let Some(index) = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<usize>(background_key(ui)))
    else {
        return;
    };
    ui.painter()
        .set(egui::layers::ShapeIdx(index), window_background(body));
    ui.painter().rect_stroke(
        body,
        CornerRadius::same(RADIUS_WINDOW),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 15),
        ),
        StrokeKind::Inside,
    );
}

/// The outer chrome of a stock plug-in window: an opaque dark fill and the 12 px radius. The
/// background gradient and the ring are drawn by [`finish_window`].
pub fn window_chrome() -> Frame {
    Frame::NONE
        .fill(tokens::BG_BOTTOM)
        .corner_radius(CornerRadius::same(RADIUS_WINDOW))
        .inner_margin(egui::Margin::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_range_maps_back_and_forth() {
        assert!((to_norm(0.0, -18.0, 18.0, false) - 0.5).abs() < 1e-6);
        assert!((to_norm(-18.0, -18.0, 18.0, false) - 0.0).abs() < 1e-6);
        assert!((to_norm(18.0, -18.0, 18.0, false) - 1.0).abs() < 1e-6);
        assert!((from_norm(0.5, -18.0, 18.0, false) - 0.0).abs() < 1e-6);
        for i in 0..=20 {
            let norm = i as f32 / 20.0;
            let value = from_norm(norm, -30.0, 30.0, false);
            assert!((to_norm(value, -30.0, 30.0, false) - norm).abs() < 1e-5);
        }
    }

    #[test]
    fn a_log_range_moves_in_equal_ratios() {
        let middle = from_norm(0.5, 20.0, 20_000.0, true);
        assert!((middle - 632.455_5).abs() < 0.01, "middle was {middle}");
        assert!((to_norm(632.455_5, 20.0, 20_000.0, true) - 0.5).abs() < 1e-4);
        let a = from_norm(0.25, 20.0, 20_000.0, true);
        let b = from_norm(0.35, 20.0, 20_000.0, true);
        let c = from_norm(0.45, 20.0, 20_000.0, true);
        assert!(((b / a) - (c / b)).abs() < 1e-3);
    }

    #[test]
    fn mapping_clamps_and_survives_non_finite_values() {
        assert_eq!(to_norm(100.0, 0.0, 10.0, false), 1.0);
        assert_eq!(to_norm(-100.0, 0.0, 10.0, false), 0.0);
        assert_eq!(to_norm(f32::NAN, 0.0, 10.0, false), 0.0);
        assert_eq!(from_norm(-1.0, 0.0, 10.0, false), 0.0);
        assert_eq!(from_norm(2.0, 0.0, 10.0, false), 10.0);
        assert_eq!(from_norm(f32::NAN, 0.0, 10.0, false), 0.0);
    }

    #[test]
    fn dragging_up_raises_the_value_and_shift_is_ten_times_finer() {
        let up = drag_value(0.0, -18.0, false, -18.0, 18.0, false, None);
        assert!((up - 3.6).abs() < 1e-4, "up was {up}");
        let fine = drag_value(0.0, -18.0, true, -18.0, 18.0, false, None);
        assert!((fine - 0.36).abs() < 1e-4, "fine was {fine}");
        assert!(drag_value(0.0, 18.0, false, -18.0, 18.0, false, None) < 0.0);
        assert_eq!(
            drag_value(-18.0, -180.0, false, -18.0, 18.0, false, None),
            18.0
        );
        assert_eq!(
            drag_value(17.0, -100.0, false, -18.0, 18.0, false, None),
            18.0
        );
        assert_eq!(
            drag_value(-17.0, 100.0, false, -18.0, 18.0, false, None),
            -18.0
        );
    }

    #[test]
    fn a_stepped_knob_snaps_and_stays_in_range() {
        assert_eq!(snap_value(1.4, 0.0, 1.0), 1.0);
        assert_eq!(snap_value(1.6, 0.0, 1.0), 2.0);
        assert_eq!(snap_value(-0.4, 0.0, 1.0), -0.0);
        assert_eq!(snap_value(4.4, 2.0, 2.0), 4.0);
        for dy in [-200.0, -37.0, -1.0, 1.0, 37.0, 200.0] {
            let v = drag_value(1.0, dy, false, 0.0, 2.0, false, Some(1.0));
            assert_eq!(v, v.round(), "drag {dy} landed on {v}");
            assert!((0.0..=2.0).contains(&v));
        }
        assert_eq!(
            drag_value(0.2, -1000.0, false, 0.0, 2.0, false, Some(1.0)),
            2.0
        );
    }

    #[test]
    fn the_arc_starts_at_seven_oclock_and_tops_out_at_five() {
        let c = Pos2::ZERO;
        let start = arc_point(c, 10.0, 0.0);
        let top = arc_point(c, 10.0, 0.5);
        let end = arc_point(c, 10.0, 1.0);
        assert!(start.x < 0.0 && start.y > 0.0, "start was {start:?}");
        assert!(top.y < 0.0 && top.x.abs() < 1e-4, "top was {top:?}");
        assert!(end.x > 0.0 && end.y > 0.0, "end was {end:?}");
        assert_eq!(arc_fraction(0.0, -18.0, 18.0, false), 0.5);
        assert_eq!(arc_fraction(-18.0, -18.0, 18.0, false), 0.0);
        assert!(bipolar(-18.0, 18.0));
        assert!(!bipolar(0.0, 24.0));
    }

    #[test]
    fn a_double_click_returns_the_default() {
        use crate::ui_test::Harness;
        let mut harness = Harness::new(320.0, 240.0);
        let mut value = 0.8f32;
        let mut seen = false;
        {
            let mut run = |harness: &mut Harness, events: Vec<egui::Event>| -> Pos2 {
                let mut center = Pos2::ZERO;
                harness.frame(events, |ui| {
                    let spec = KnobSpec::new("Gain", &mut value, 0.0, 1.0, 0.25);
                    let response = knob(ui, spec);
                    center = response.rect.center();
                    seen |= response.changed();
                });
                center
            };
            let click = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let center = run(&mut harness, vec![]);
            run(&mut harness, vec![egui::Event::PointerMoved(center)]);
            run(
                &mut harness,
                vec![click(center, true), click(center, false)],
            );
            run(
                &mut harness,
                vec![click(center, true), click(center, false)],
            );
            run(&mut harness, vec![]);
        }
        assert!(seen, "the knob did not report a change");
        assert!(
            (value - 0.25).abs() < 1e-6,
            "double-click must return the default, got {value}"
        );
    }

    #[test]
    fn a_locked_knob_shows_but_does_not_move() {
        use crate::ui_test::Harness;
        let mut harness = Harness::new(320.0, 240.0);
        let mut value = 0.8f32;
        {
            let mut run = |harness: &mut Harness, events: Vec<egui::Event>| -> Pos2 {
                let mut center = Pos2::ZERO;
                harness.frame(events, |ui| {
                    let spec = KnobSpec::new("Gain", &mut value, 0.0, 1.0, 0.25).enabled(false);
                    let response = knob(ui, spec);
                    center = response.rect.center();
                    assert!(!response.changed());
                });
                center
            };
            let click = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let center = run(&mut harness, vec![]);
            run(&mut harness, vec![egui::Event::PointerMoved(center)]);
            run(&mut harness, vec![click(center, true)]);
            run(&mut harness, vec![click(center, false)]);
        }
        assert!((value - 0.8).abs() < 1e-6, "a locked knob moved to {value}");
    }
}
