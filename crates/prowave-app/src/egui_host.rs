//! The original egui windows inside the Slint front end.
//!
//! The Slint shell redraws only the screens Traven approved for the facelift (main window,
//! tracks, mixer strips, Channel EQ, Compressor). Every other window (the analog faceplates,
//! the plug-in picker, and the rest) must look and work exactly as it did. Rather than
//! rewriting those thousands of lines, the egui code runs here unchanged: each host owns an
//! `egui::Context`, runs one pass of the original drawing code, and paints the result into a
//! pixel buffer with a small CPU rasterizer. Slint shows that buffer as an image and sends its
//! pointer, wheel and key events back in.
//!
//! The rasterizer draws epaint's meshes as they are: vertex colours (premultiplied), one
//! texture per mesh (the font atlas or a loaded image), clip rectangles. epaint feathers its
//! edges with alpha, so no extra anti-aliasing is needed.

use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{Color32, Event, Modifiers, Pos2, RawInput, Rect, TextureId, Vec2};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;

struct Tex {
    w: usize,
    h: usize,
    px: Vec<Color32>,
    linear: bool,
}

pub struct PassOut {
    shapes: Vec<egui::epaint::ClippedShape>,
    ppp: f32,
    free: Vec<TextureId>,
    pub wants_paint: bool,
    /// This pass's texture changes, for a GPU painter (the CPU textures are already updated).
    pub textures: egui::TexturesDelta,
    pub background: Color32,
    /// The app asked to close its window (File > Quit, Cmd-Q).
    pub close: bool,
}

pub struct EguiHost {
    pub ctx: egui::Context,
    textures: HashMap<TextureId, Tex>,
    events: Vec<Event>,
    /// A release that came in the same frame as its press waits a frame, so a quick click
    /// is seen as a press and then a release (egui's menus open on the press).
    deferred: Vec<Event>,
    /// The canvas in points.
    pub size: Vec2,
    /// Pixels per point of the buffer (2 on a Retina screen).
    pub ppp: f32,
    modifiers: Modifiers,
    start: std::time::Instant,
    /// Set by an event or by egui asking for a repaint; the frame loop redraws only then.
    dirty: bool,
    pub cursor: egui::CursorIcon,
}

impl EguiHost {
    pub fn new(w: f32, h: f32, ppp: f32) -> Self {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        crate::theme::apply(&ctx);
        Self {
            ctx,
            textures: HashMap::new(),
            events: Vec::new(),
            deferred: Vec::new(),
            size: Vec2::new(w, h),
            ppp: ppp.max(1.0),
            modifiers: Modifiers::default(),
            start: std::time::Instant::now(),
            dirty: true,
            cursor: egui::CursorIcon::Default,
        }
    }

    pub fn resize(&mut self, w: f32, h: f32) {
        if (self.size.x - w).abs() > 0.5 || (self.size.y - h).abs() > 0.5 {
            self.size = Vec2::new(w.max(1.0), h.max(1.0));
            self.dirty = true;
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Pointer events from the Slint image, in points. `kind`: 0 move, 1 down, 2 up, 3 gone.
    /// `button`: 0 left, 1 right, 2 middle.
    pub fn pointer(&mut self, kind: i32, x: f32, y: f32, button: i32, mods: Modifiers) {
        self.modifiers = mods;
        let pos = Pos2::new(x, y);
        let button = match button {
            1 => egui::PointerButton::Secondary,
            2 => egui::PointerButton::Middle,
            _ => egui::PointerButton::Primary,
        };
        match kind {
            0 => self.events.push(Event::PointerMoved(pos)),
            1 | 2 => {
                let ev = Event::PointerButton { pos, button, pressed: kind == 1, modifiers: mods };
                let pressed_now = self.events.iter().any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
                if kind == 2 && (pressed_now || !self.deferred.is_empty()) {
                    self.deferred.push(Event::PointerMoved(pos));
                    self.deferred.push(ev);
                } else {
                    self.events.push(Event::PointerMoved(pos));
                    self.events.push(ev);
                }
            }
            _ => self.events.push(Event::PointerGone),
        }
        self.dirty = true;
    }

    pub fn wheel(&mut self, dx: f32, dy: f32, mods: Modifiers) {
        self.events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(dx, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: mods,
        });
        self.dirty = true;
    }

    /// A key from Slint's FocusScope: printable text goes in as text, the named keys as keys.
    pub fn key(&mut self, text: &str, pressed: bool, mods: Modifiers) {
        self.modifiers = mods;
        let named = match text {
            "\u{8}" => Some(egui::Key::Backspace),
            "\u{7f}" => Some(egui::Key::Delete),
            "\n" | "\r" => Some(egui::Key::Enter),
            "\t" => Some(egui::Key::Tab),
            "\u{1b}" => Some(egui::Key::Escape),
            "\u{F700}" => Some(egui::Key::ArrowUp),
            "\u{F701}" => Some(egui::Key::ArrowDown),
            "\u{F702}" => Some(egui::Key::ArrowLeft),
            "\u{F703}" => Some(egui::Key::ArrowRight),
            " " => Some(egui::Key::Space),
            _ => None,
        };
        let key = named.or_else(|| egui::Key::from_name(&text.to_uppercase()));
        if let Some(key) = key {
            self.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: mods });
        }
        if pressed && named.is_none() && !text.is_empty() && !mods.command && !mods.ctrl {
            if text.chars().all(|c| !c.is_control()) {
                self.events.push(Event::Text(text.to_string()));
            }
        }
        self.dirty = true;
    }

    /// One pass of `draw`, painted into a buffer of `size * ppp` pixels.
    pub fn run(&mut self, background: Color32, draw: impl FnMut(&mut egui::Ui)) -> SharedPixelBuffer<Rgba8Pixel> {
        let mut out = self.pass(draw);
        out.background = background;
        self.paint(out)
    }

    /// One pass of `draw` without painting: the caller decides from `wants_paint` (input
    /// this frame, or egui asking for a repaint) whether the picture must be redrawn.
    pub fn pass(&mut self, draw: impl FnMut(&mut egui::Ui)) -> PassOut {
        let had_events = !self.events.is_empty();
        let deferred = std::mem::take(&mut self.deferred);
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.start.elapsed().as_secs_f64()),
            focused: true,
            events: std::mem::take(&mut self.events),
            max_texture_side: Some(8192),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.ppp);
        crate::theme::apply_if_needed(&self.ctx);
        let mut out = self.ctx.run_ui(raw, draw);
        self.cursor = out.platform_output.cursor_icon;
        let repaint = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|v| v.repaint_delay < std::time::Duration::from_millis(100));
        let close = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)));
        let textures_changed = !out.textures_delta.set.is_empty();
        let textures = out.textures_delta.clone();
        for (id, deltas) in std::mem::take(&mut out.textures_delta.set) {
            for d in deltas {
                self.apply_texture(id, d);
            }
        }
        self.events.extend(deferred);
        if !self.events.is_empty() {
            self.dirty = true;
        }
        let free: Vec<TextureId> = std::mem::take(&mut out.textures_delta.free).into_iter().collect();
        let wants_paint = had_events || repaint || textures_changed || self.dirty;
        self.dirty = !self.events.is_empty();
        PassOut {
            shapes: std::mem::take(&mut out.shapes),
            ppp: out.pixels_per_point,
            free,
            wants_paint,
            textures,
            background: Color32::TRANSPARENT,
            close,
        }
    }

    /// The pass's shapes as GPU meshes (for `egui_glow`), and its texture changes.
    pub fn tessellate(&mut self, out: PassOut) -> (Vec<ClippedPrimitive>, egui::TexturesDelta) {
        let prims = self.ctx.tessellate(out.shapes, out.ppp);
        for id in &out.free {
            self.textures.remove(id);
        }
        (prims, out.textures)
    }

    pub fn paint(&mut self, out: PassOut) -> SharedPixelBuffer<Rgba8Pixel> {
        let prims = self.ctx.tessellate(out.shapes, out.ppp);
        let pw = (self.size.x * self.ppp).round().max(1.0) as u32;
        let ph = (self.size.y * self.ppp).round().max(1.0) as u32;
        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(pw, ph);
        {
            let px = buf.make_mut_slice();
            let b = out.background;
            px.fill(Rgba8Pixel { r: b.r(), g: b.g(), b: b.b(), a: b.a() });
            self.paint_into(px, pw as usize, ph as usize, out.ppp, &prims);
        }
        for id in out.free {
            self.textures.remove(&id);
        }
        buf
    }

    fn apply_texture(&mut self, id: TextureId, d: egui::epaint::ImageDelta) {
        let egui::ImageData::Color(img) = &d.image;
        let (w, h) = (img.size[0], img.size[1]);
        let linear = d.options.magnification == egui::TextureFilter::Linear;
        match d.pos {
            None => {
                self.textures.insert(id, Tex { w, h, px: img.pixels.clone(), linear });
            }
            Some([x0, y0]) => {
                if let Some(t) = self.textures.get_mut(&id) {
                    for y in 0..h {
                        for x in 0..w {
                            let (tx, ty) = (x0 + x, y0 + y);
                            if tx < t.w && ty < t.h {
                                t.px[ty * t.w + tx] = img.pixels[y * w + x];
                            }
                        }
                    }
                }
            }
        }
    }

    fn paint_into(&self, px: &mut [Rgba8Pixel], pw: usize, ph: usize, ppp: f32, prims: &[ClippedPrimitive]) {
        for cp in prims {
            let Primitive::Mesh(mesh) = &cp.primitive else { continue };
            let tex = self.textures.get(&mesh.texture_id);
            let clip = cp.clip_rect;
            let cx0 = ((clip.min.x * ppp).floor().max(0.0)) as i32;
            let cy0 = ((clip.min.y * ppp).floor().max(0.0)) as i32;
            let cx1 = ((clip.max.x * ppp).ceil().min(pw as f32)) as i32;
            let cy1 = ((clip.max.y * ppp).ceil().min(ph as f32)) as i32;
            if cx0 >= cx1 || cy0 >= cy1 {
                continue;
            }
            for tri in mesh.indices.chunks_exact(3) {
                let v = [
                    &mesh.vertices[tri[0] as usize],
                    &mesh.vertices[tri[1] as usize],
                    &mesh.vertices[tri[2] as usize],
                ];
                let p = [v[0].pos * ppp, v[1].pos * ppp, v[2].pos * ppp];
                let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
                if area.abs() < 1e-6 {
                    continue;
                }
                let x0 = (p[0].x.min(p[1].x).min(p[2].x).floor() as i32).max(cx0);
                let x1 = (p[0].x.max(p[1].x).max(p[2].x).ceil() as i32).min(cx1);
                let y0 = (p[0].y.min(p[1].y).min(p[2].y).floor() as i32).max(cy0);
                let y1 = (p[0].y.max(p[1].y).max(p[2].y).ceil() as i32).min(cy1);
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                let inv = 1.0 / area;
                let c = [v[0].color.to_array(), v[1].color.to_array(), v[2].color.to_array()];
                let same_colour = c[0] == c[1] && c[1] == c[2];
                let uv_const = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
                let const_texel = if uv_const { tex.map(|t| sample(t, v[0].uv.x, v[0].uv.y)) } else { None };
                for y in y0..y1 {
                    let fy = y as f32 + 0.5;
                    for x in x0..x1 {
                        let fx = x as f32 + 0.5;
                        let w0 = ((p[1].x - fx) * (p[2].y - fy) - (p[2].x - fx) * (p[1].y - fy)) * inv;
                        let w1 = ((p[2].x - fx) * (p[0].y - fy) - (p[0].x - fx) * (p[2].y - fy)) * inv;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let mut s = if same_colour {
                            [c[0][0] as f32, c[0][1] as f32, c[0][2] as f32, c[0][3] as f32]
                        } else {
                            let mut o = [0.0f32; 4];
                            for k in 0..4 {
                                o[k] = c[0][k] as f32 * w0 + c[1][k] as f32 * w1 + c[2][k] as f32 * w2;
                            }
                            o
                        };
                        if let Some(t) = tex {
                            let texel = match const_texel {
                                Some(tx) => tx,
                                None => {
                                    let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                                    let vv = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                                    sample(t, u, vv)
                                }
                            };
                            for k in 0..4 {
                                s[k] = s[k] * texel[k] / 255.0;
                            }
                        }
                        if s[3] <= 0.5 {
                            continue;
                        }
                        let d = &mut px[y as usize * pw + x as usize];
                        let ia = 1.0 - s[3] / 255.0;
                        d.r = (s[0] + d.r as f32 * ia).min(255.0) as u8;
                        d.g = (s[1] + d.g as f32 * ia).min(255.0) as u8;
                        d.b = (s[2] + d.b as f32 * ia).min(255.0) as u8;
                        d.a = (s[3] + d.a as f32 * ia).min(255.0) as u8;
                    }
                }
            }
        }
    }
}

/// A premultiplied texel, bilinear for linear textures (images, the font atlas) and nearest
/// otherwise.
fn sample(t: &Tex, u: f32, v: f32) -> [f32; 4] {
    if t.w == 0 || t.h == 0 {
        return [255.0; 4];
    }
    let at = |x: i32, y: i32| {
        let x = x.clamp(0, t.w as i32 - 1) as usize;
        let y = y.clamp(0, t.h as i32 - 1) as usize;
        t.px[y * t.w + x].to_array()
    };
    let fx = u * t.w as f32 - 0.5;
    let fy = v * t.h as f32 - 0.5;
    if !t.linear {
        let c = at(fx.round() as i32, fy.round() as i32);
        return [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32];
    }
    let x0 = fx.floor();
    let y0 = fy.floor();
    let (ax, ay) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as i32, y0 as i32);
    let c00 = at(x0, y0);
    let c10 = at(x0 + 1, y0);
    let c01 = at(x0, y0 + 1);
    let c11 = at(x0 + 1, y0 + 1);
    let mut o = [0.0f32; 4];
    for k in 0..4 {
        let top = c00[k] as f32 * (1.0 - ax) + c10[k] as f32 * ax;
        let bot = c01[k] as f32 * (1.0 - ax) + c11[k] as f32 * ax;
        o[k] = top * (1.0 - ay) + bot * ay;
    }
    o
}
