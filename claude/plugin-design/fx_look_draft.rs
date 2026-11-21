//! The look of Pro Wave's own effect windows: modern and sleek, after the style of FabFilter's
//! plug-ins (our own drawing, no artwork of theirs). A deep slate background with a soft
//! gradient, one large interactive display that carries the effect, then a strip of round
//! knobs with a glowing value arc. Everything is drawn with egui shapes, so it is crisp at any
//! interface size and costs a few hundred microseconds a frame.
use egui::{
    epaint::Vertex, pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui,
};
use prowave_engine::ParamInfo;

// The palette.
/// Top and bottom of the window's background gradient.
pub const BG_TOP: Color32 = Color32::from_rgb(0x22, 0x2a, 0x38);
pub const BG_BOTTOM: Color32 = Color32::from_rgb(0x13, 0x18, 0x21);
/// The top bar.
pub const BAR: Color32 = Color32::from_rgb(0x15, 0x1a, 0x23);
/// The large display: near black with a hint of blue.
pub const DISPLAY_TOP: Color32 = Color32::from_rgb(0x0e, 0x13, 0x1b);
pub const DISPLAY_BOTTOM: Color32 = Color32::from_rgb(0x08, 0x0b, 0x10);
pub const GRID: Color32 = Color32::from_rgb(0x1b, 0x23, 0x30);
pub const GRID_STRONG: Color32 = Color32::from_rgb(0x2a, 0x35, 0x47);
pub const EDGE: Color32 = Color32::from_rgb(0x2c, 0x36, 0x47);
pub const TEXT: Color32 = Color32::from_rgb(0xe3, 0xea, 0xf4);
pub const LABEL: Color32 = Color32::from_rgb(0x8c, 0x9a, 0xb0);
pub const FAINT: Color32 = Color32::from_rgb(0x56, 0x63, 0x77);
/// The knob's body and the track its arc runs on.
const KNOB_BODY: Color32 = Color32::from_rgb(0x1d, 0x24, 0x31);
const KNOB_TOP: Color32 = Color32::from_rgb(0x2b, 0x34, 0x45);
const KNOB_TRACK: Color32 = Color32::from_rgb(0x2a, 0x33, 0x44);
/// The curve every band adds up to, and the level history in the dynamics displays.
pub const CURVE: Color32 = Color32::from_rgb(0xf2, 0xf6, 0xff);
pub const LEVEL: Color32 = Color32::from_rgb(0x5b, 0x6e, 0x8c);
/// Gain reduction is red, as in every dynamics display.
pub const REDUCTION: Color32 = Color32::from_rgb(0xff, 0x4d, 0x5e);

/// The colours of EQ bands, low to high.
pub const BANDS: [Color32; 6] = [
    Color32::from_rgb(0xff, 0x5e, 0x7e),
    Color32::from_rgb(0xff, 0x9f, 0x43),
    Color32::from_rgb(0xf4, 0xd5, 0x3c),
    Color32::from_rgb(0x5c, 0xe0, 0x8a),
    Color32::from_rgb(0x3c, 0xc8, 0xff),
    Color32::from_rgb(0xa7, 0x82, 0xff),
];

/// Fills `rect` with a vertical gradient from `top` to `bottom`, with rounded look given by
/// the caller's clip (egui meshes have square corners).
pub fn gradient(g: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let i = mesh.vertices.len() as u32;
    for (p, c) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        mesh.vertices.push(Vertex {
            pos: p,
            uv: egui::epaint::WHITE_UV,
            color: c,
        });
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    g.add(Shape::mesh(mesh));
}

/// The window's background: the slate gradient with a faint light along the top.
pub fn window_background(g: &Painter, rect: Rect) {
    gradient(g, rect, BG_TOP, BG_BOTTOM);
    g.line_segment(
        [rect.left_top() + vec2(1.0, 0.5), rect.right_top() + vec2(-1.0, 0.5)],
        Stroke::new(1.0, Color32::from_white_alpha(18)),
    );
}

/// The large display: a dark rounded panel with an inner edge. Returns the area to draw in.
pub fn display(ui: &mut Ui, height: f32) -> (Rect, Painter) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let g = ui.painter_at(rect);
    gradient(&g, rect, DISPLAY_TOP, DISPLAY_BOTTOM);
    g.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, EDGE),
        StrokeKind::Inside,
    );
    // A soft shadow along the top edge, as if the display sat below the panel.
    for k in 0..4 {
        let y = rect.top() + 1.0 + k as f32;
        g.line_segment(
            [pos2(rect.left() + 2.0, y), pos2(rect.right() - 2.0, y)],
            Stroke::new(1.0, Color32::from_black_alpha(60 - 14 * k)),
        );
    }
    (rect, g)
}

/// A rounded panel the knobs sit on, a shade lighter than the background.
pub fn control_panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(0x2a, 0x33, 0x44, 90))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x3a, 0x46, 0x5a, 120)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// An arc around `c` from angle `from` to `to` (radians, screen space).
pub fn arc(g: &Painter, c: Pos2, r: f32, from: f32, to: f32, color: Color32, width: f32) {
    let n = ((to - from).abs() * 18.0).ceil().max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    g.add(Shape::line(pts, Stroke::new(width, color)));
}

/// A line drawn twice: a wide faint glow, then the line itself.
pub fn glow_line(g: &Painter, pts: Vec<Pos2>, color: Color32, width: f32) {
    g.add(Shape::line(
        pts.clone(),
        Stroke::new(width * 4.0, color.gamma_multiply(0.10)),
    ));
    g.add(Shape::line(
        pts.clone(),
        Stroke::new(width * 2.2, color.gamma_multiply(0.18)),
    ));
    g.add(Shape::line(pts, Stroke::new(width, color)));
}

/// Fills the area between a curve and a horizontal line at `base_y` (any shape: drawn as
/// thin vertical strips, so it need not be convex).
pub fn fill_to(g: &Painter, pts: &[Pos2], base_y: f32, color: Color32) {
    if pts.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in pts {
        let i = mesh.vertices.len() as u32;
        for y in [p.y, base_y] {
            mesh.vertices.push(Vertex {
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
    g.add(Shape::mesh(mesh));
}

/// A small rounded bubble with text, as FabFilter shows a value next to what is dragged.
pub fn bubble(g: &Painter, at: Pos2, text: &str, color: Color32, bounds: Rect) {
    let font = FontId::monospace(10.5);
    let galley = g.layout_no_wrap(text.to_string(), font, TEXT);
    let size = galley.size() + vec2(14.0, 8.0);
    let mut rect = Rect::from_min_size(at + vec2(12.0, -size.y - 10.0), size);
    // Keep it inside the display.
    if rect.right() > bounds.right() - 4.0 {
        rect = rect.translate(vec2(-(size.x + 24.0), 0.0));
    }
    if rect.top() < bounds.top() + 4.0 {
        rect = rect.translate(vec2(0.0, size.y + 20.0));
    }
    g.rect_filled(rect, CornerRadius::same(5), Color32::from_rgba_unmultiplied(8, 11, 16, 235));
    g.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, color.gamma_multiply(0.7)),
        StrokeKind::Inside,
    );
    g.galley(rect.min + vec2(7.0, 4.0), galley, TEXT);
}

/// How a knob was moved this frame.
pub struct KnobChange {
    pub value: f32,
    /// The gesture is over (mouse let go, a double-click, a wheel step).
    pub ended: bool,
}

/// What a knob shows.
pub struct KnobLook<'a> {
    pub label: &'a str,
    pub text: String,
    pub accent: Color32,
    /// Locked by automation being played: drawn dim and not draggable.
    pub locked: bool,
    /// Has an automation lane: a small dot by the label.
    pub automated: bool,
    /// Knob diameter.
    pub size: f32,
}

/// The knob: a round dark body with a pointer, on a track arc of 270°; the value arc glows in
/// the accent colour from the left end, or from the top for a setting that runs both ways
/// (−18 … +18 dB). Drag up or down (Shift: fine), turn the mouse wheel, double-click or
/// Option-click for the default. The label sits above, the value below.
pub fn knob(ui: &mut Ui, id_salt: impl std::hash::Hash, info: &ParamInfo, value: f32, look: KnobLook) -> Option<KnobChange> {
    let size = look.size;
    let cell = vec2((size + 34.0).max(70.0), size + 36.0);
    let mut change = None;
    let (cell_rect, _) = ui.allocate_exact_size(cell, Sense::hover());
    let g = ui.painter_at(cell_rect.expand(4.0));
    let c = pos2(cell_rect.center().x, cell_rect.top() + 15.0 + size / 2.0);
    let r = size / 2.0;
    let hit = Rect::from_center_size(c, vec2(size + 8.0, size + 8.0));
    let id = ui.id().with(("fx_knob", id_salt));
    let resp = ui.interact(hit, id, Sense::click_and_drag());
    let norm = info.to_norm(value).clamp(0.0, 1.0);
    if !look.locked {
        let (shift, alt, scroll) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.raw_scroll_delta.y));
        if resp.dragged() {
            let speed = if shift { 0.0012 } else { 0.0055 };
            let n = (norm - resp.drag_delta().y * speed + resp.drag_delta().x * speed * 0.3)
                .clamp(0.0, 1.0);
            change = Some(KnobChange {
                value: info.from_norm(n),
                ended: false,
            });
        } else if resp.drag_stopped() {
            change = Some(KnobChange { value, ended: true });
        } else if resp.double_clicked() || (resp.clicked() && alt) {
            change = Some(KnobChange {
                value: info.default,
                ended: true,
            });
        } else if resp.hovered() && scroll != 0.0 {
            let step = if shift { 0.004 } else { 0.02 };
            let n = (norm + scroll.signum() * step).clamp(0.0, 1.0);
            change = Some(KnobChange {
                value: info.from_norm(n),
                ended: true,
            });
        }
    }
    let shown = change.as_ref().map_or(norm, |k| info.to_norm(k.value));
    let hot = resp.hovered() || resp.dragged();
    let accent = if look.locked {
        look.accent.gamma_multiply(0.45)
    } else {
        look.accent
    };
    // The track and the value arc (from the middle for a setting that runs both ways).
    let start = -225f32.to_radians();
    let sweep = 270f32.to_radians();
    let ring = r + 4.0;
    arc(&g, c, ring, start, start + sweep, KNOB_TRACK, 3.0);
    let bipolar = info.min < 0.0 && info.max > 0.0 && info.min == -info.max;
    let origin = if bipolar { 0.5 } else { 0.0 };
    let (a0, a1) = (start + sweep * origin, start + sweep * shown);
    if (a1 - a0).abs() > 0.001 {
        arc(&g, c, ring, a0, a1, accent.gamma_multiply(0.22), 7.0);
        arc(&g, c, ring, a0, a1, accent, 3.0);
    }
    // The body: a darker rim, a lighter top, the pointer.
    g.circle_filled(c + vec2(0.0, 1.5), r, Color32::from_black_alpha(110));
    g.circle_filled(c, r, KNOB_BODY);
    g.circle_filled(c - vec2(0.0, r * 0.12), r * 0.82, KNOB_TOP);
    g.circle_filled(c, r * 0.80, KNOB_BODY);
    g.circle_stroke(
        c,
        r,
        Stroke::new(1.0, if hot { Color32::from_gray(0x5a) } else { Color32::from_gray(0x0d) }),
    );
    let a = start + sweep * shown;
    let dir = vec2(a.cos(), a.sin());
    g.line_segment(
        [c + dir * (r * 0.30), c + dir * (r * 0.78)],
        Stroke::new(2.2, if look.locked { LABEL } else { TEXT }),
    );
    // The label above and the value below.
    let label_col = if look.locked { FAINT } else { LABEL };
    g.text(
        pos2(c.x, cell_rect.top() + 4.0),
        Align2::CENTER_TOP,
        look.label,
        FontId::proportional(10.5),
        label_col,
    );
    if look.automated {
        let w = g.layout_no_wrap(look.label.to_string(), FontId::proportional(10.5), label_col).size().x;
        g.circle_filled(pos2(c.x - w / 2.0 - 6.0, cell_rect.top() + 10.0), 2.5, look.accent);
    }
    g.text(
        pos2(c.x, c.y + r + 9.0),
        Align2::CENTER_TOP,
        &look.text,
        FontId::monospace(10.5),
        if resp.dragged() { accent } else if look.locked { FAINT } else { TEXT },
    );
    if look.automated {
        resp.on_hover_text(crate::i18n::tr("Automated"));
    }
    change
}

/// A row of small pill buttons, one lit: a mode switch (Low Pass / High Pass / Band Pass).
/// Returns the one clicked.
pub fn segmented(ui: &mut Ui, id_salt: impl std::hash::Hash, items: &[&str], lit: usize, accent: Color32, locked: bool) -> Option<usize> {
    let mut picked = None;
    let font = FontId::proportional(11.0);
    let widths: Vec<f32> = items
        .iter()
        .map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), TEXT).size().x + 22.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 26.0), Sense::hover());
    let g = ui.painter_at(rect.expand(1.0));
    g.rect_filled(rect, CornerRadius::same(13), Color32::from_rgb(0x0f, 0x14, 0x1c));
    g.rect_stroke(rect, CornerRadius::same(13), Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let mut x = rect.left() + 3.0;
    let base = ui.id().with(("fx_seg", id_salt));
    for (k, (item, w)) in items.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, rect.height() - 6.0));
        let resp = ui.interact(r, base.with(k), Sense::click());
        if k == lit {
            g.rect_filled(r, CornerRadius::same(10), accent.gamma_multiply(if locked { 0.4 } else { 0.9 }));
        } else if resp.hovered() && !locked {
            g.rect_filled(r, CornerRadius::same(10), Color32::from_white_alpha(10));
        }
        let ink = if k == lit { Color32::from_rgb(0x08, 0x0c, 0x12) } else { LABEL };
        g.text(r.center(), Align2::CENTER_CENTER, *item, font.clone(), ink);
        if resp.clicked() && !locked {
            picked = Some(k);
        }
        x += w;
    }
    picked
}

/// A frequency as a short label: 80 Hz, 1.2 kHz, 10 kHz.
pub fn hz_text(hz: f32) -> String {
    if hz >= 10_000.0 {
        format!("{:.1} kHz", hz / 1000.0)
    } else if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// Short labels for the frequency grid.
pub const FREQ_GRID: [(f32, &str); 10] = [
    (20.0, "20"),
    (50.0, "50"),
    (100.0, "100"),
    (200.0, "200"),
    (500.0, "500"),
    (1_000.0, "1k"),
    (2_000.0, "2k"),
    (5_000.0, "5k"),
    (10_000.0, "10k"),
    (20_000.0, "20k"),
];

/// Draws the frequency grid and labels of a 20 Hz – 20 kHz display.
pub fn freq_grid(g: &Painter, plot: Rect, x_of: &dyn Fn(f32) -> f32) {
    for (hz, label) in FREQ_GRID {
        let x = x_of(hz);
        let strong = matches!(label, "100" | "1k" | "10k");
        g.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, if strong { GRID_STRONG } else { GRID }),
        );
        if hz > 20.0 && hz < 20_000.0 {
            g.text(
                pos2(x, plot.bottom() - 4.0),
                Align2::CENTER_BOTTOM,
                label,
                FontId::monospace(9.5),
                FAINT,
            );
        }
    }
}
