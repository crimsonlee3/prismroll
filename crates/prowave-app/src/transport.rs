//! Control bar (Logic Pro: "Control Bar"): view buttons, transport, LCD, count-in/metronome,
//! master volume, and the editor/browser buttons on the right.
//!
//! Every icon is drawn with vector shapes here (no bitmap or font glyphs), so it renders the
//! same on Windows, Linux and macOS.
use crate::file_browser::Tab;
use crate::i18n::{tr, trf};
use crate::palette;
use crate::{
    model::{Project, SigPart},
    Bottom, UiState,
};
use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};

/// The bar's fill (design handoff §2: the palette's `bar`).
fn bar_bg() -> Color32 {
    palette::palette().bar
}
/// A button's resting fill.
fn seg_bg() -> Color32 {
    palette::palette().ctrl
}
fn seg_border() -> Color32 {
    palette::palette().hair
}
fn icon() -> Color32 {
    palette::palette().label
}
fn icon_on() -> Color32 {
    palette::palette().text
}
fn icon_dim() -> Color32 {
    palette::palette().dim
}
/// The LCD while recording turns red, as in Logic.
const LCD_REC_BG: Color32 = Color32::from_rgb(19, 10, 10);
const LCD_REC_TEXT: Color32 = Color32::from_rgb(244, 98, 86);
const LCD_REC_MID: Color32 = Color32::from_rgb(170, 62, 54);
const LCD_REC_DIM: Color32 = Color32::from_rgb(84, 30, 28);
/// The record button's background while recording.
const REC_BUTTON_ON: Color32 = Color32::from_rgb(165, 26, 22);

/// The LCD's colours: normal or recording.
struct LcdColors {
    bg: Color32,
    text: Color32,
    mid: Color32,
    dim: Color32,
}

impl LcdColors {
    fn new(recording: bool) -> Self {
        let p = palette::palette();
        if recording {
            Self {
                bg: LCD_REC_BG,
                text: LCD_REC_TEXT,
                mid: LCD_REC_MID,
                dim: LCD_REC_DIM,
            }
        } else {
            Self {
                bg: p.lcd_bottom,
                text: p.text,
                mid: p.label,
                dim: p.dim,
            }
        }
    }
}

/// The record glyph (arm red, handoff §2's fixed colours).
fn rec_red() -> Color32 {
    palette::ARM
}
/// The cycle state's yellow.
fn cycle_yellow() -> Color32 {
    palette::CYCLE
}
/// Count-in and metronome, Logic's purple.
fn purple() -> Color32 {
    palette::VCA
}

fn stroke(c: Color32) -> Stroke {
    Stroke::new(1.4, c)
}

fn clicked(ui: &Ui, rect: Rect, key: &str) -> bool {
    let resp = ui.interact(rect, egui::Id::unique(("control_bar", key)), Sense::click());
    tip(&resp, key);
    resp.clicked()
}

/// Shows what the button with `key` does when the pointer rests on it (issue #118).
fn tip(resp: &egui::Response, key: &str) {
    if let Some(text) = crate::tooltips::bar_tip(key) {
        resp.clone().on_hover_text(tr(text));
    }
}

// ---------------------------------------------------------------- icons

type IconFn = fn(&Painter, Rect, Color32);

fn icon_library(g: &Painter, r: Rect, c: Color32) {
    // Inbox tray.
    let b = Rect::from_center_size(r.center(), vec2(14.0, 11.0));
    g.rect_stroke(b, 2.0, stroke(c), StrokeKind::Middle);
    let y = b.top() + 6.0;
    g.add(Shape::line(
        vec![
            pos2(b.left(), y),
            pos2(b.left() + 4.0, y),
            pos2(b.left() + 5.0, y + 2.0),
            pos2(b.right() - 5.0, y + 2.0),
            pos2(b.right() - 4.0, y),
            pos2(b.right(), y),
        ],
        stroke(c),
    ));
}

fn icon_inspector(g: &Painter, r: Rect, c: Color32) {
    let ctr = r.center();
    g.circle_stroke(ctr, 7.0, stroke(c));
    g.circle_filled(ctr + vec2(0.0, -3.4), 1.1, c);
    g.line_segment(
        [ctr + vec2(0.0, -1.0), ctr + vec2(0.0, 4.0)],
        Stroke::new(1.6, c),
    );
}

fn icon_help(g: &Painter, r: Rect, c: Color32) {
    let ctr = r.center();
    g.circle_stroke(ctr, 7.0, stroke(c));
    g.text(
        ctr + vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        "?",
        FontId::proportional(10.5),
        c,
    );
}

fn icon_toolbar(g: &Painter, r: Rect, c: Color32) {
    let b = Rect::from_center_size(r.center(), vec2(15.0, 11.0));
    g.rect_stroke(b, 1.5, stroke(c), StrokeKind::Middle);
    g.line_segment(
        [
            pos2(b.left(), b.top() + 3.5),
            pos2(b.right(), b.top() + 3.5),
        ],
        stroke(c),
    );
    g.line_segment(
        [
            pos2(b.left() + 4.0, b.top() + 6.5),
            pos2(b.right() - 4.0, b.top() + 6.5),
        ],
        Stroke::new(1.0, c),
    );
}

fn icon_smart_controls(g: &Painter, r: Rect, c: Color32) {
    let ctr = r.center();
    g.circle_stroke(ctr, 3.6, stroke(c));
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let d = vec2(a.cos(), a.sin());
        g.line_segment([ctr + d * 5.6, ctr + d * 7.6], stroke(c));
    }
}

fn icon_mixer(g: &Painter, r: Rect, c: Color32) {
    let ctr = r.center();
    for (i, knob) in [2.5f32, -3.0, 1.0].iter().enumerate() {
        let x = ctr.x + (i as f32 - 1.0) * 4.5;
        g.line_segment(
            [pos2(x, ctr.y - 7.0), pos2(x, ctr.y + 7.0)],
            Stroke::new(1.2, c),
        );
        g.rect_filled(
            Rect::from_center_size(pos2(x, ctr.y + knob), vec2(4.0, 2.4)),
            0.5,
            c,
        );
    }
}

fn icon_editors(g: &Painter, r: Rect, c: Color32) {
    // Scissors.
    let ctr = r.center();
    g.circle_stroke(ctr + vec2(-3.5, 4.5), 2.2, stroke(c));
    g.circle_stroke(ctr + vec2(3.5, 4.5), 2.2, stroke(c));
    g.line_segment([ctr + vec2(-2.4, 2.6), ctr + vec2(3.0, -7.0)], stroke(c));
    g.line_segment([ctr + vec2(2.4, 2.6), ctr + vec2(-3.0, -7.0)], stroke(c));
}

fn tri(g: &Painter, pts: [Pos2; 3], c: Color32) {
    g.add(Shape::convex_polygon(pts.to_vec(), c, Stroke::NONE));
}

fn icon_rewind(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    tri(
        g,
        [p + vec2(-8.0, 0.0), p + vec2(0.0, -6.0), p + vec2(0.0, 6.0)],
        c,
    );
    tri(
        g,
        [p + vec2(0.0, 0.0), p + vec2(8.0, -6.0), p + vec2(8.0, 6.0)],
        c,
    );
}

fn icon_forward(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    tri(
        g,
        [
            p + vec2(-8.0, -6.0),
            p + vec2(0.0, 0.0),
            p + vec2(-8.0, 6.0),
        ],
        c,
    );
    tri(
        g,
        [p + vec2(0.0, -6.0), p + vec2(8.0, 0.0), p + vec2(0.0, 6.0)],
        c,
    );
}

fn icon_to_start(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    g.rect_filled(
        Rect::from_center_size(p + vec2(-5.5, 0.0), vec2(2.4, 12.0)),
        0.5,
        c,
    );
    tri(
        g,
        [p + vec2(-4.0, 0.0), p + vec2(5.5, -6.0), p + vec2(5.5, 6.0)],
        c,
    );
}

fn icon_play(g: &Painter, r: Rect, c: Color32) {
    let p = r.center() + vec2(1.0, 0.0);
    tri(
        g,
        [
            p + vec2(-5.0, -7.0),
            p + vec2(7.0, 0.0),
            p + vec2(-5.0, 7.0),
        ],
        c,
    );
}

fn icon_cycle(g: &Painter, r: Rect, c: Color32) {
    // Two half-loops with arrow heads (loop/cycle symbol).
    let p = r.center();
    let (rx, ry) = (7.5f32, 4.5f32);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=12)
            .map(|i| {
                let a = from + (to - from) * i as f32 / 12.0;
                p + vec2(a.cos() * rx, a.sin() * ry)
            })
            .collect()
    };
    use std::f32::consts::PI;
    g.add(Shape::line(arc(PI * 1.05, PI * 1.95), Stroke::new(1.6, c)));
    g.add(Shape::line(arc(PI * 0.05, PI * 0.95), Stroke::new(1.6, c)));
    // heads: top-right pointing right, bottom-left pointing left
    let tr = p + vec2(rx * 0.95, -ry * 0.3);
    tri(
        g,
        [
            tr + vec2(-3.5, -3.0),
            tr + vec2(1.8, -0.2),
            tr + vec2(-2.0, 2.5),
        ],
        c,
    );
    let bl = p + vec2(-rx * 0.95, ry * 0.3);
    tri(
        g,
        [
            bl + vec2(3.5, 3.0),
            bl + vec2(-1.8, 0.2),
            bl + vec2(2.0, -2.5),
        ],
        c,
    );
}

/// The record glyph: a filled red dot (handoff §1: Record = #ff5468 glyph).
fn icon_rec(g: &Painter, r: Rect, c: Color32) {
    g.circle_filled(r.center(), 6.5, c);
}

/// Capture Recording: a red dot inside a ring.
fn icon_capture(g: &Painter, r: Rect, c: Color32) {
    g.circle_stroke(r.center(), 7.5, stroke(c));
    g.circle_filled(r.center(), 4.8, rec_red());
}

fn icon_low_latency(g: &Painter, r: Rect, c: Color32) {
    // Shield with a check mark.
    let p = r.center();
    let pts = vec![
        p + vec2(-6.0, -6.5),
        p + vec2(6.0, -6.5),
        p + vec2(6.0, 0.0),
        p + vec2(0.0, 7.0),
        p + vec2(-6.0, 0.0),
        p + vec2(-6.0, -6.5),
    ];
    g.add(Shape::line(pts, stroke(c)));
    g.add(Shape::line(
        vec![
            p + vec2(-3.0, -0.5),
            p + vec2(-0.5, 2.0),
            p + vec2(3.5, -3.0),
        ],
        stroke(c),
    ));
}

fn icon_tuner(g: &Painter, r: Rect, c: Color32) {
    // Tuning fork.
    let p = r.center();
    g.add(Shape::line(
        vec![
            p + vec2(-3.0, -7.0),
            p + vec2(-3.0, 0.0),
            p + vec2(0.0, 2.5),
            p + vec2(3.0, 0.0),
            p + vec2(3.0, -7.0),
        ],
        stroke(c),
    ));
    g.line_segment([p + vec2(0.0, 2.5), p + vec2(0.0, 7.5)], stroke(c));
}

fn icon_metronome(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    let body = vec![
        p + vec2(-6.0, 7.0),
        p + vec2(-2.5, -7.0),
        p + vec2(2.5, -7.0),
        p + vec2(6.0, 7.0),
        p + vec2(-6.0, 7.0),
    ];
    g.add(Shape::line(body, stroke(c)));
    g.line_segment([p + vec2(-4.8, 3.0), p + vec2(4.8, 3.0)], stroke(c));
    g.line_segment([p + vec2(0.0, 3.0), p + vec2(4.5, -6.0)], stroke(c));
}

fn icon_list_editors(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    for i in -1..=1 {
        let y = p.y + i as f32 * 4.5;
        g.circle_filled(pos2(p.x - 6.0, y), 1.1, c);
        g.line_segment([pos2(p.x - 3.0, y), pos2(p.x + 7.0, y)], stroke(c));
    }
}

fn icon_note_pad(g: &Painter, r: Rect, c: Color32) {
    let b = Rect::from_center_size(r.center(), vec2(13.0, 13.0));
    g.rect_stroke(b, 2.0, stroke(c), StrokeKind::Middle);
    g.line_segment(
        [
            b.left_top() + vec2(0.0, 4.0),
            b.right_top() + vec2(0.0, 4.0),
        ],
        stroke(c),
    );
    g.line_segment(
        [
            b.left_top() + vec2(3.0, 8.0),
            b.right_top() + vec2(-3.0, 8.0),
        ],
        Stroke::new(1.0, c),
    );
}

fn icon_loops(g: &Painter, r: Rect, c: Color32) {
    // Speech-bubble-like loop (Apple Loops browser).
    let p = r.center() + vec2(0.0, -1.0);
    g.circle_stroke(p, 6.5, stroke(c));
    g.add(Shape::line(
        vec![
            p + vec2(-4.0, 5.0),
            p + vec2(-6.5, 8.5),
            p + vec2(-1.0, 6.3),
        ],
        stroke(c),
    ));
}

fn icon_browsers(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    let back = Rect::from_center_size(p + vec2(2.5, -2.0), vec2(11.0, 9.0));
    let front = Rect::from_center_size(p + vec2(-2.0, 2.5), vec2(11.0, 9.0));
    g.rect_stroke(back, 1.5, stroke(c), StrokeKind::Middle);
    g.rect_filled(front, 1.5, bar_bg());
    g.rect_stroke(front, 1.5, stroke(c), StrokeKind::Middle);
}

// ---------------------------------------------------------------- widgets

/// The seven view toggles on the bar's left (design handoff §1: 26 px squares, radius 7,
/// 2 px apart; on = `sel` fill with a 1 px accent ring). Returns the clicked index.
fn view_toggles(ui: &Ui, g: &Painter, left: f32, cy: f32, items: &[(IconFn, bool)]) -> Option<usize> {
    let side = 26.0;
    let gap = 2.0;
    let mut hit = None;
    for (i, (draw, on)) in items.iter().enumerate() {
        let x = left + i as f32 * (side + gap);
        let r = Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(side, side));
        let p = palette::palette();
        if *on {
            g.rect_filled(r, 7.0, p.sel);
            g.rect_stroke(
                r,
                7.0,
                Stroke::new(1.0, p.accent.gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
            draw(g, r, p.text);
        } else {
            if ui
                .interact(r, egui::Id::unique(("control_bar", "view", i)), Sense::click())
                .hovered()
            {
                g.rect_filled(r, 7.0, p.hover);
            }
            draw(g, r, p.label);
        }
        if clicked(ui, r, &format!("view{i}")) {
            hit = Some(i);
        }
    }
    hit
}

/// Transport-style button: icon only, or icon on a tinted rounded square when active
/// (design handoff §1: 34 × 30, radius 8, 4 px apart; a lit state is the state colour at
/// 16 % with a 1 px ring at 55 %).
fn tbutton(
    ui: &Ui,
    g: &Painter,
    center: Pos2,
    key: &str,
    draw: IconFn,
    active_bg: Option<Color32>,
    icon: Color32,
) -> bool {
    let r = Rect::from_center_size(center, vec2(34.0, 30.0));
    let resp = ui.interact(r, egui::Id::unique(("control_bar", key)), Sense::click());
    tip(&resp, key);
    if let Some(bg) = active_bg {
        // 16 % fill, 55 % ring of the state colour (handoff §1's transport states).
        let fill = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 41);
        let ring = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 140);
        g.rect_filled(r, 8.0, fill);
        g.rect_stroke(r, 8.0, Stroke::new(1.0, ring), StrokeKind::Inside);
    } else if resp.hovered() {
        g.rect_filled(r, 8.0, palette::palette().hover);
    }
    draw(g, r, icon);
    resp.clicked()
}

/// Appends `text`, drawing the first `dim` characters in the dim LCD colour.
fn lcd_seg(
    job: &mut LayoutJob,
    text: &str,
    dim: usize,
    size: f32,
    color: Color32,
    dim_color: Color32,
) {
    let split = text.char_indices().nth(dim).map_or(text.len(), |(i, _)| i);
    let font = FontId::proportional(size);
    if split > 0 {
        job.append(
            &text[..split],
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: dim_color,
                ..Default::default()
            },
        );
    }
    job.append(
        &text[split..],
        0.0,
        TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
}

/// "009 1 1 001"-style position with dim leading zeros.
fn position_job(
    bbdt: (u32, u32, u32, u32),
    size: f32,
    color: Color32,
    dim_color: Color32,
) -> LayoutJob {
    let (bar, beat, div, tick) = bbdt;
    let mut job = LayoutJob::default();
    let bar_s = format!("{bar:03}");
    let bar_dim = bar_s.len() - bar.to_string().len();
    lcd_seg(&mut job, &bar_s, bar_dim, size, color, dim_color);
    lcd_seg(
        &mut job,
        &format!("  {beat}  {div}  "),
        0,
        size,
        color,
        dim_color,
    );
    let tick_s = format!("{tick:03}");
    let tick_dim = tick_s.len() - tick.to_string().len();
    lcd_seg(&mut job, &tick_s, tick_dim, size, color, dim_color);
    job
}

/// Pixels of vertical drag per step when editing the time signature.
const SIG_PX_PER_STEP: f32 = 10.0;

/// Adds `delta_px` to the drag in progress and takes out the whole steps it now holds, keeping
/// the remainder for the next frame so slow drags still add up.
fn take_steps(leftover: &mut f32, delta_px: f32, px_per_step: f32) -> i32 {
    *leftover += delta_px;
    let steps = (*leftover / px_per_step).trunc();
    *leftover -= steps * px_per_step;
    steps as i32
}

/// The LCD: 42 px tall, radius 10, a `lcd` gradient with a 1 px inset `hair2` edge and a soft
/// inner shadow; cells split by `hair`, 12 px side padding (design handoff §1). Position is
/// 20 px mono over the 10.5 px time; tempo, signature and key are 15 px mono over a 9.5 px
/// caps label; CPU and DSK are 46 × 4 bars.
fn lcd(
    ui: &mut Ui,
    g: &Painter,
    p: &mut Project,
    s: &mut UiState,
    rect: Rect,
    cpu_load: f32,
    hd_load: f32,
) {
    let pal = LcdColors::new(p.recording);
    let th = palette::palette();
    g.rect_filled(rect, 10.0, pal.bg);
    // The gradient's lit top half (the design's `lcd` runs from #06090e to #0a0f16 in Dark).
    if !p.recording {
        let top_half = Rect::from_min_max(rect.min, pos2(rect.right(), rect.center().y));
        g.rect_filled(
            top_half,
            CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            },
            th.lcd_top,
        );
    }
    g.rect_stroke(rect, 10.0, Stroke::new(1.0, th.hair2), StrokeKind::Inside);
    g.rect_stroke(
        rect.shrink(2.0),
        8.0,
        Stroke::new(1.0, Color32::from_black_alpha(45)),
        StrokeKind::Inside,
    );

    // Cell edges: position, locators, tempo, signature, key, load meters. 12 px inner padding.
    let scale = rect.width() / LCD_WIDTH;
    let at = |x: f32| rect.left() + x * scale;
    let cells = [
        at(0.0),
        at(148.0),
        at(244.0),
        at(322.0),
        at(378.0),
        at(436.0),
        at(550.0),
    ];
    for x in &cells[1..cells.len() - 1] {
        g.line_segment(
            [pos2(*x, rect.top() + 7.0), pos2(*x, rect.bottom() - 7.0)],
            Stroke::new(1.0, th.hair),
        );
    }
    let mids = |i: usize| {
        Rect::from_min_max(
            pos2(cells[i], rect.top()),
            pos2(cells[i + 1], rect.bottom()),
        )
    };
    let mono = |size: f32| FontId::monospace(size);
    let small_caps = FontId::proportional(9.5);
    let top = rect.top() + 4.0;
    let bot = rect.center().y + 1.0;

    // Column 1: SMPTE over bars/beats. Right-click the time for its frame rate and the MIDI
    // Time Code ports.
    let pos_cell = mids(0);
    let smpte = ui
        .interact(
            pos_cell,
            egui::Id::unique(("control_bar", "smpte")),
            Sense::click(),
        )
        .on_hover_text(tr("Right-click for the SMPTE and synchronization settings"));
    crate::widgets::context_menu(&smpte, |ui| crate::sync_menu::items(ui, p));
    let (bar, beat, div, tick) = p.bbdt(p.position_beats);
    let position = format!("{bar} . {beat} . {div} . {tick:03}");
    let fit = |text: &str, size: f32, max_w: f32| -> FontId {
        let w = g
            .layout_no_wrap(text.to_owned(), mono(size), pal.text)
            .size()
            .x;
        if w > max_w {
            mono((size * max_w / w).max(8.0))
        } else {
            mono(size)
        }
    };
    let inner_w = pos_cell.width() - 24.0;
    g.text(
        pos2(pos_cell.left() + 12.0, top),
        Align2::LEFT_TOP,
        &position,
        fit(&position, 20.0, inner_w),
        pal.text,
    );
    let time = p.timecode();
    g.text(
        pos2(pos_cell.left() + 12.0, bot),
        Align2::LEFT_TOP,
        &time,
        fit(&time, 10.5, inner_w),
        pal.mid,
    );

    // Column 2: the cycle locators, dim.
    let loc = mids(1);
    let (l, r) = (p.bbdt(p.cycle_start), p.bbdt(p.cycle_end));
    for (row, (b, be, dv, tk)) in [(0, l), (1, r)] {
        let text = format!("{b} . {be} . {dv} . {tk:03}");
        g.text(
            pos2(loc.left() + 10.0, if row == 0 { top + 2.0 } else { bot }),
            Align2::LEFT_TOP,
            &text,
            fit(&text, 11.0, loc.width() - 20.0),
            pal.dim,
        );
    }
    // The locators' bracket shape, so the two numbers read as a range.
    g.line_segment(
        [
            pos2(loc.left() + 3.0, rect.top() + 10.0),
            pos2(loc.left() + 3.0, rect.bottom() - 10.0),
        ],
        Stroke::new(1.0, th.hair2),
    );

    // Column 3: tempo (drag vertically to change it, like Logic).
    let tempo_cell = mids(2);
    let resp = ui.interact(
        tempo_cell,
        egui::Id::unique(("control_bar", "tempo")),
        Sense::click_and_drag(),
    );
    if resp.double_clicked() {
        s.tempo_edit = Some(format!("{:.2}", p.tempo_at(p.position_beats)));
        s.tempo_edit_fresh = true;
    }
    if s.tempo_edit.is_some() {
        let edit = Rect::from_min_size(
            pos2(tempo_cell.center().x - 34.0, tempo_cell.top() + 3.0),
            vec2(68.0, 20.0),
        );
        let fresh = std::mem::take(&mut s.tempo_edit_fresh);
        let mut text = s.tempo_edit.take().unwrap_or_default();
        let mut keep = true;
        let field = ui.put(
            edit,
            egui::TextEdit::singleline(&mut text)
                .id(egui::Id::unique(("control_bar", "tempo_edit")))
                .align(egui::Align2::CENTER_CENTER)
                .font(egui::TextStyle::Body)
                .desired_width(66.0),
        );
        if fresh {
            field.request_focus();
            // The field opens on the old tempo: select the whole value, so the first keystroke
            // replaces it instead of being typed into "120.00".
            let mut state = egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
            state.cursor = egui::text::CCursorRange::select_all_str(&text).into();
            egui::TextEdit::store_state(ui.ctx(), field.id, state);
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            keep = false;
        } else if enter {
            if let Ok(bpm) = text.trim().parse::<f32>() {
                p.set_tempo_at(p.position_beats, bpm.clamp(5.0, 999.0));
            }
            keep = false;
        } else if !field.has_focus() && fresh {
            keep = false;
        }
        if keep {
            s.tempo_edit = Some(text);
        }
    }
    let tempo_now = p.tempo_at(p.position_beats);
    if resp.dragged() {
        p.set_tempo_at(p.position_beats, tempo_now - resp.drag_delta().y * 0.5);
    }
    let tempo = format!("{:.2}", tempo_now);
    g.text(
        pos2(tempo_cell.center().x, top),
        Align2::CENTER_TOP,
        &tempo,
        fit(&tempo, 15.0, tempo_cell.width() - 10.0),
        pal.text,
    );
    g.text(
        pos2(tempo_cell.center().x, bot + 1.0),
        Align2::CENTER_TOP,
        tr("Keep Tempo").to_uppercase(),
        small_caps.clone(),
        pal.dim,
    );

    // Column 4: time signature / division. Drag the numerator or the denominator up or down,
    // like the tempo.
    let sig_cell = mids(3);
    let sig_x = sig_cell.center().x;
    let half = vec2(sig_cell.width() / 2.0, sig_cell.height());
    for (part, left) in [
        (SigPart::Numerator, sig_cell.left()),
        (SigPart::Denominator, sig_x),
    ] {
        let id = egui::Id::unique(("control_bar", "signature", part as u8));
        let resp = ui
            .interact(Rect::from_min_size(pos2(left, rect.top()), half), id, Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(tr("Drag to change the time signature"));
        let mut leftover = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
        if resp.drag_started() {
            leftover = 0.0;
        }
        let steps = if resp.dragged() {
            take_steps(&mut leftover, -resp.drag_delta().y, SIG_PX_PER_STEP)
        } else {
            0
        };
        ui.data_mut(|d| d.insert_temp(id, leftover));
        if steps != 0 {
            let bar0 = p.beats_to_bar(p.position_beats) as u32;
            p.step_signature_at(bar0, part, steps);
        }
    }
    let (num, den) = p.signature_of_bar(p.beats_to_bar(p.position_beats) as u32);
    let sig = format!("{num}/{den}");
    g.text(
        pos2(sig_x, top),
        Align2::CENTER_TOP,
        &sig,
        fit(&sig, 15.0, sig_cell.width() - 8.0),
        pal.text,
    );
    g.text(
        pos2(sig_x, bot + 1.0),
        Align2::CENTER_TOP,
        "1/16",
        small_caps.clone(),
        pal.dim,
    );

    // Column 5: the project key.
    let key_cell = mids(4);
    let key = key_text(p.key);
    g.text(
        pos2(key_cell.center().x, top),
        Align2::CENTER_TOP,
        &key,
        fit(&key, 15.0, key_cell.width() - 8.0),
        pal.text,
    );
    g.text(
        pos2(key_cell.center().x, bot + 1.0),
        Align2::CENTER_TOP,
        tr("Key").to_uppercase(),
        small_caps,
        pal.dim,
    );

    // Column 6: CPU (audio-callback DSP load) and DSK (disk streaming load) bars, 46 × 4.
    let cpu_cell = mids(5);
    for (i, (label, load, hint)) in [
        ("CPU", cpu_load, tr("Audio DSP load: {}%")),
        ("DSK", hd_load, tr("Disk streaming load: {}%")),
    ]
    .into_iter()
    .enumerate()
    {
        let y = rect.top() + 13.0 + i as f32 * 15.0;
        let label_x = cpu_cell.left() + 8.0;
        g.text(
            pos2(label_x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(9.0),
            pal.dim,
        );
        let m = Rect::from_min_size(pos2(label_x + 26.0, y - 2.0), vec2(46.0, 4.0));
        if label == "CPU" {
            // Clicking the CPU meter shows how the machine's cores are being used.
            let hit = m.expand2(vec2(10.0, 6.0));
            let r = ui.interact(hit, egui::Id::unique("control_bar_cores"), Sense::click());
            if r.clicked() {
                s.show_cores = !s.show_cores;
            }
            r.on_hover_text(tr("CPU load: click for the cores"));
        }
        g.rect_filled(m, 2.0, th.hair);
        let load = if load.is_finite() {
            load.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill = Rect::from_min_size(m.min, vec2(m.width() * load, m.height()));
        g.rect_filled(
            fill,
            2.0,
            if load >= 0.9 {
                palette::ARM
            } else {
                palette::PLAY
            },
        );
        let hover = m
            .expand2(vec2(4.0, 4.0))
            .with_min_x(label_x - 2.0)
            .with_max_x(m.right());
        ui.interact(
            hover,
            egui::Id::unique(("lcd", "meter", label)),
            egui::Sense::hover(),
        )
        .on_hover_text(trf(hint, &[&format!("{:.0}", load * 100.0)]));
    }
}

/// "Cmaj" as the LCD's "C maj".
fn key_text(key: &str) -> String {
    match key.strip_suffix("maj") {
        Some(root) => format!("{root} maj"),
        None => match key.strip_suffix("min") {
            Some(root) => format!("{root} min"),
            None => key.to_string(),
        },
    }
}

/// Master volume (design handoff §1): a 112 px track, 4 px tall, the accent fill (a gradient
/// from 50 % to 100 %), and a 16 px near-white thumb with a drop shadow.
pub(crate) fn master_volume(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    rect: Rect,
    _peaks: Option<(f32, f32)>,
    id: egui::Id,
) {
    let th = palette::palette();
    let track = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.center().y - 2.0),
        pos2(rect.right() - 8.0, rect.center().y + 2.0),
    );
    let travel = (track.left(), track.right());
    let resp = ui.interact(rect.expand2(vec2(2.0, 2.0)), id, Sense::click_and_drag());
    if let Some(pt) = resp.interact_pointer_pos() {
        p.master_vol = ((pt.x - travel.0) / (travel.1 - travel.0)).clamp(0.0, 1.0);
    }
    let thumb_x = travel.0 + (travel.1 - travel.0) * p.master_vol;
    g.rect_filled(track, 2.0, th.hair2);
    // The filled part: the accent, lit from the left to the thumb.
    let fill = Rect::from_min_max(track.min, pos2(thumb_x, track.bottom()));
    g.rect_filled(
        fill,
        2.0,
        Color32::from_rgba_unmultiplied(th.accent.r(), th.accent.g(), th.accent.b(), 140),
    );
    g.rect_filled(
        Rect::from_min_max(pos2(thumb_x - fill.width() * 0.35, track.top()), track.max),
        2.0,
        th.accent,
    );
    // The thumb: 16 px, near white, with the design's drop shadow.
    let c = pos2(thumb_x, rect.center().y);
    g.circle_filled(c + vec2(0.0, 1.5), 8.0, Color32::from_black_alpha(60));
    g.circle_filled(c, 8.0, Color32::from_rgb(0xf4, 0xf6, 0xfa));
}

/// Where the seven view toggles start, from the bar's left edge, and how wide they are
/// together (seven 26-point squares, 2 points apart).
const PANES_LEFT: f32 = 12.0;
const PANES_WIDTH: f32 = 194.0;
/// The LCD's width, and how far the transport buttons reach to its left (the Rewind button's
/// left edge is 274 points before the LCD: seven 34-point buttons, 4 apart, 12 from the LCD).
const LCD_WIDTH: f32 = 550.0;
const TRANSPORT_REACH: f32 = 274.0;
/// The least space between the view toggles and the Rewind button.
const PANES_GAP: f32 = 16.0;

/// What the buttons right of the LCD need: the metronome's right edge is 145 points after it,
/// and the four editor icons start 121 points before the bar's right edge.
const RIGHT_REACH: f32 = 145.0;
const RIGHT_ICONS: f32 = 121.0;

/// The LCD's centre. Usually a little right of the bar's middle; moved right when the Rewind
/// button would crowd the Editors (scissors) button (issue #118), but never so far that the
/// metronome meets the icons on the right. When the bar is too narrow for both, the room that is
/// missing is shared between the two sides.
fn lcd_center_x(bar: Rect) -> f32 {
    let centred = bar.center().x + 20.0;
    let half = LCD_WIDTH / 2.0;
    let least = bar.left() + PANES_LEFT + PANES_WIDTH + PANES_GAP + TRANSPORT_REACH + half;
    let most = bar.right() - RIGHT_ICONS - PANES_GAP - RIGHT_REACH - half;
    if least <= most {
        centred.clamp(least, most)
    } else {
        (least + most) / 2.0
    }
}

pub fn control_bar(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    master_peaks: Option<(f32, f32)>,
) {
    let bar = ui.max_rect();
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, bar_bg());
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;

    // Left: the seven view toggles (Library, Inspector, Quick Help, Toolbar, Smart Controls,
    // Mixer, Editors), as the board's 26 px squares.
    let editors_on = s.bottom == Bottom::PianoRoll;
    let toggles: [(IconFn, bool); 7] = [
        (icon_library, s.show_library),
        (icon_inspector, s.show_inspector),
        (icon_help, s.show_quick_help),
        (icon_toolbar, s.show_toolbar),
        (icon_smart_controls, s.light_menus),
        (icon_mixer, s.show_mixer && s.bottom == Bottom::Mixer),
        (icon_editors, editors_on),
    ];
    match view_toggles(ui, &g, bar.left() + PANES_LEFT, cy, &toggles) {
        Some(0) => s.show_library = !s.show_library,
        Some(1) => s.show_inspector = !s.show_inspector,
        Some(2) => s.show_quick_help = !s.show_quick_help,
        Some(3) => s.show_toolbar = !s.show_toolbar,
        // Switches the menu bar and its menus between dark and light (white).
        Some(4) => s.light_menus = !s.light_menus,
        Some(5) => {
            s.show_mixer = !(s.show_mixer && s.bottom == Bottom::Mixer);
            s.bottom = Bottom::Mixer;
        }
        Some(6) => {
            s.bottom = if editors_on {
                Bottom::Mixer
            } else {
                Bottom::PianoRoll
            };
        }
        _ => {}
    }

    // Centre: LCD, transport to its left, count-in & co. to its right.
    let lcd_w = LCD_WIDTH;
    let lcd_rect = Rect::from_center_size(pos2(lcd_center_x(bar), cy), vec2(lcd_w, 44.0));
    lcd(ui, &g, p, s, lcd_rect, s.cpu_load, s.hd_load);

    // Transport (handoff §1: 34 × 30, radius 8, 4 px apart). Centres are 38 px apart,
    // ending 12 px before the LCD.
    let tx = |dx: f32| pos2(lcd_rect.left() + dx, cy);
    let (rew_x, ff_x, start_x, play_x, rec_x, cap_x, cyc_x) =
        (-257.0, -219.0, -181.0, -143.0, -105.0, -67.0, -29.0);
    if tbutton(ui, &g, tx(rew_x), "rew", icon_rewind, None, icon()) {
        // Back to the start of this bar, or of the one before when already there.
        let bar = p.beats_to_bar(p.position_beats);
        let back = if bar.fract() < 1e-6 {
            bar - 1.0
        } else {
            bar.floor()
        };
        p.position_beats = p.bar_to_beats(back.max(0.0));
    }
    if tbutton(ui, &g, tx(ff_x), "ffw", icon_forward, None, icon()) {
        p.position_beats = p.next_bar_start(p.position_beats);
    }
    if tbutton(ui, &g, tx(start_x), "start", icon_to_start, None, icon()) {
        p.position_beats = 0.0;
    }
    // Logic keeps the triangle while playing; only the state fills in.
    let play_bg = p.playing.then_some(palette::PLAY);
    if tbutton(
        ui,
        &g,
        tx(play_x),
        "play",
        icon_play,
        play_bg,
        if p.playing { palette::PLAY } else { icon() },
    ) {
        p.playing = !p.playing;
    }
    // Record: the arm-red glyph; recording fills the button with the same red at 16 %.
    let rec_bg = p.recording.then_some(palette::ARM);
    if tbutton(
        ui,
        &g,
        tx(rec_x),
        "rec",
        icon_rec,
        rec_bg,
        if p.recording { palette::ARM } else { rec_red() },
    ) {
        p.recording = !p.recording;
        // Logic rolls the transport when Record is pressed: the recorders only run while the
        // song is playing, so arming without playing recorded nothing.
        if p.recording {
            p.playing = true;
        }
    }
    if tbutton(ui, &g, tx(cap_x), "capture", icon_capture, None, icon()) {
        s.capture_cmd = true;
    }
    let cyc_bg = p.cycle.then_some(cycle_yellow());
    if tbutton(
        ui,
        &g,
        tx(cyc_x),
        "cycle",
        icon_cycle,
        cyc_bg,
        if p.cycle {
            cycle_yellow()
        } else {
            icon()
        },
    ) {
        p.cycle = !p.cycle;
    }

    let rx = |dx: f32| pos2(lcd_rect.right() + dx, cy);
    // Tuner: drawn but not built yet, so it says why instead of doing nothing.
    let tuner_r = Rect::from_center_size(rx(26.0), vec2(34.0, 30.0));
    let tuner = ui.interact(
        tuner_r,
        egui::Id::unique(("control_bar", "tuner")),
        Sense::hover(),
    );
    icon_tuner(&g, tuner_r, icon_dim());
    tuner.on_hover_text(tr("The tuner is not available yet."));
    // Count-in "1234": purple when on.
    let ci = Rect::from_center_size(rx(86.0), vec2(30.0, 26.0));
    g.rect_filled(ci, 7.0, if p.count_in { purple() } else { seg_bg() });
    g.text(
        ci.center(),
        Align2::CENTER_CENTER,
        "1234",
        FontId::proportional(10.0),
        if p.count_in {
            Color32::WHITE
        } else {
            icon()
        },
    );
    if clicked(ui, ci, "countin") {
        p.count_in = !p.count_in;
    }
    let met_bg = p.metronome.then_some(purple());
    if tbutton(
        ui,
        &g,
        rx(128.0),
        "metronome",
        icon_metronome,
        met_bg,
        if p.metronome {
            Color32::WHITE
        } else {
            icon_dim()
        },
    ) {
        p.metronome = !p.metronome;
    }

    // Right: master volume (112 px, handoff §1), then List Editors / Note Pads / Loop Browser
    // / Browsers.
    let (vol_left, vol_w) = volume_span(rx(150.0).x, bar.right());
    if vol_w > 0.0 {
        let vol = Rect::from_min_size(pos2(vol_left, cy - 9.0), vec2(vol_w, 18.0));
        master_volume(
            ui,
            &g,
            p,
            vol,
            master_peaks,
            egui::Id::unique(("control_bar", "master")),
        );
    }
    let right: [IconFn; 4] = [icon_list_editors, icon_note_pad, icon_loops, icon_browsers];
    for (i, draw) in right.iter().enumerate() {
        let c = pos2(bar.right() - 106.0 + i as f32 * 27.5, cy);
        let shown = match i {
            0 => s.show_lists,
            1 => s.show_notes,
            2 => s.browser.open == Some(Tab::Loops),
            _ => s.browser.open == Some(Tab::Files),
        };
        let on = shown.then_some(palette::palette().accent);
        let color = if on.is_some() { icon_on() } else { icon() };
        if tbutton(ui, &g, c, &format!("right{i}"), *draw, on, color) {
            match i {
                0 => s.show_lists = !s.show_lists,
                1 => s.show_notes = !s.show_notes,
                2 => s.browser.toggle(Tab::Loops),
                _ => s.browser.toggle(Tab::Files),
            }
        }
    }
}

/// Master volume slider: 112 points wide (handoff §1) at the bar's right, moved right of the
/// metronome (which ends at `after`) and narrowed so it never reaches the icons at the right
/// edge. Width 0 = no room at all, leave it out.
fn volume_span(after: f32, right: f32) -> (f32, f32) {
    const WIDTH: f32 = 112.0;
    const MIN_WIDTH: f32 = 60.0;
    let icons_left = right - 120.0;
    let left = (right - RIGHT_ICONS - 16.0 - WIDTH).max(after + 14.0);
    let width = WIDTH.min(icons_left - 8.0 - left);
    if width < MIN_WIDTH {
        (left, 0.0)
    } else {
        (left, width)
    }
}

/// The largest font, up to `size`, that fits `text` into `max_w` points: an LCD column has a
/// fixed width, and some languages need more room (German, Finnish).
fn fitting_font(g: &Painter, text: &str, size: f32, max_w: f32) -> FontId {
    let w = g
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), palette::palette().text)
        .size()
        .x;
    FontId::proportional(if w > max_w {
        (size * max_w / w).max(8.0)
    } else {
        size
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_never_covers_the_metronome_or_the_icons() {
        // Wide bar: the usual place and width.
        assert_eq!(volume_span(1200.0, 2000.0), (2000.0 - 328.0, 140.0));
        // Narrow bar: after the metronome, narrowed before the icons.
        let (left, width) = volume_span(1300.0, 1470.0);
        assert!(left >= 1300.0 + 14.0);
        assert!(left + width <= 1470.0 - 120.0 - 8.0 + 1e-3);
        assert!(width >= 60.0 || width == 0.0);
        // No room: left out.
        assert_eq!(volume_span(1400.0, 1470.0).1, 0.0);
    }

    #[test]
    fn slow_drags_add_up_to_whole_steps() {
        let mut left = 0.0;
        let total: i32 = (0..25).map(|_| take_steps(&mut left, 1.0, 10.0)).sum();
        assert_eq!(total, 2);
        assert!((left - 5.0).abs() < 1e-4);

        // Dragging down gives negative steps, and a reversal cancels what was built up.
        let mut left = 0.0;
        assert_eq!(take_steps(&mut left, -25.0, 10.0), -2);
        assert_eq!(take_steps(&mut left, 25.0, 10.0), 2);
        assert!(left.abs() < 1e-4);
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Open the tempo field with `text`, the state a double-click leaves behind, and let it settle
    /// (the focus request and the selection are picked up on the next frame).
    fn open_tempo_field(
        h: &mut crate::ui_test::Harness,
        p: &mut Project,
        s: &mut UiState,
        text: &str,
    ) {
        s.tempo_edit = Some(text.to_string());
        s.tempo_edit_fresh = true;
        h.settle(|ui| control_bar(ui, p, s, None));
    }

    /// The field opens on the old tempo, so it must select all of it: the first keystroke replaces
    /// "120.00" instead of being typed into it.
    #[test]
    fn the_tempo_field_selects_the_old_value_when_it_opens() {
        let edit_id = egui::Id::unique(("control_bar", "tempo_edit"));
        let mut p = Project::demo();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 60.0);
        open_tempo_field(&mut h, &mut p, &mut s, "120.00");
        let selected = egui::TextEdit::load_state(&h.ctx, edit_id)
            .and_then(|state| state.cursor.char_range())
            .map(|range| range.as_sorted_char_range())
            .expect("the open field has a selection");
        assert_eq!(
            (selected.start.0, selected.end.0),
            (0, "120.00".len()),
            "the whole old value is selected"
        );
        // One keystroke replaces all of it.
        h.frame(vec![egui::Event::Text("1".to_string())], |ui| {
            control_bar(ui, &mut p, &mut s, None)
        });
        assert_eq!(s.tempo_edit.as_deref(), Some("1"));
    }

    /// Escape puts the old tempo back; Enter applies what was typed.
    #[test]
    fn escape_keeps_the_old_tempo_and_enter_applies_the_typed_one() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(1400.0, 60.0);
        let before = p.tempo_at(p.position_beats);

        open_tempo_field(&mut h, &mut p, &mut s, "77.00");
        h.frame(vec![key(egui::Key::Escape)], |ui| {
            control_bar(ui, &mut p, &mut s, None)
        });
        assert!(s.tempo_edit.is_none(), "the field closes");
        assert!(
            (p.tempo_at(p.position_beats) - before).abs() < 1e-6,
            "the tempo is untouched"
        );

        open_tempo_field(&mut h, &mut p, &mut s, "132.00");
        h.frame(vec![key(egui::Key::Enter)], |ui| {
            control_bar(ui, &mut p, &mut s, None)
        });
        assert!(s.tempo_edit.is_none(), "the field closes");
        assert!(
            (p.tempo_at(p.position_beats) - 132.0).abs() < 1e-4,
            "the typed tempo is applied"
        );
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn bar(w: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 44.0))
    }

    /// The space between the Editors button and Rewind, and between the metronome and the
    /// right-hand icons, with the LCD placed by [`lcd_center_x`].
    fn gaps(w: f32) -> (f32, f32) {
        let c = lcd_center_x(bar(w));
        let rewind_left = c - LCD_WIDTH / 2.0 - TRANSPORT_REACH;
        let metronome_right = c + LCD_WIDTH / 2.0 + RIGHT_REACH;
        (
            rewind_left - (PANES_LEFT + PANES_WIDTH),
            (w - RIGHT_ICONS) - metronome_right,
        )
    }

    #[test]
    fn a_wide_bar_keeps_the_lcd_centred_and_both_gaps_open() {
        for w in [1700.0, 1920.0, 2560.0] {
            let (left, right) = gaps(w);
            assert!(
                left >= PANES_GAP && right >= PANES_GAP,
                "{w}: {left} {right}"
            );
            assert_eq!(lcd_center_x(bar(w)), w / 2.0 + 20.0);
        }
    }

    #[test]
    fn a_bar_that_fits_both_sides_keeps_the_editors_button_clear_of_rewind() {
        for w in (1340..1700).step_by(20) {
            let (left, right) = gaps(w as f32);
            assert!(
                left >= PANES_GAP - 0.01,
                "{w}: Rewind is {left} from the Editors button"
            );
            assert!(
                right >= PANES_GAP - 0.01,
                "{w}: the metronome is {right} from the icons"
            );
        }
    }

    #[test]
    fn a_narrow_bar_is_better_than_before_and_shares_the_squeeze() {
        for w in (1000..1340).step_by(40) {
            let w = w as f32;
            let before =
                (w / 2.0 + 20.0) - LCD_WIDTH / 2.0 - TRANSPORT_REACH - (PANES_LEFT + PANES_WIDTH);
            let (left, right) = gaps(w);
            assert!(left > before, "{w}: {left} is not better than {before}");
            assert!((left - right).abs() < 0.01, "{w}: {left} vs {right}");
        }
    }
}
