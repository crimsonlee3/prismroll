//! Quick Sampler: the window for a single-sample instrument (Logic's Quick Sampler).
//!
//! The engine's `Zone` carries all of it — the part of the sample that plays, a loop inside it,
//! tuning, pitch tracking, gain and an amplitude envelope — so this window is the editor for
//! `model::QuickSampler`, and the sampler reloads whenever it changes (see `engine_sync`).
//!
//! The waveform comes from the file's own overview, computed once per file on this thread and
//! kept for the session; a big sample is read once, never per frame.

use crate::model::{Project, QuickSampler, SamplerUse};
use crate::sampler_load::SamplerSource;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BINS: usize = 900;
const WIN_BG: Color32 = Color32::from_rgb(0x1e, 0x20, 0x23);
const CARD: Color32 = Color32::from_rgb(0x28, 0x2b, 0x2f);
const CARD_EDGE: Color32 = Color32::from_rgb(0x34, 0x38, 0x3d);
const ACCENT: Color32 = Color32::from_rgb(0x7e, 0xf0, 0xc0);
const ACCENT_DIM: Color32 = Color32::from_rgb(0x3f, 0x7f, 0x6b);
const WAVE_BG: Color32 = Color32::from_rgb(0x1a, 0x1b, 0x1d);
const WAVE: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x5a);
const MARK: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x2e);
const LOOP: Color32 = Color32::from_rgb(0x4a, 0x9e, 0xe0);
const DIM: Color32 = Color32::from_gray(0x9a);
const TXT: Color32 = Color32::from_gray(0xe8);

/// A FabFilter-style knob: an arc that fills as the value rises, a pointer, and the value under
/// it. Dragging up/down turns it; double-click resets to `default`.
fn knob(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    unit: &str,
    size: f32,
) -> bool {
    let (lo, hi) = (*range.start(), *range.end());
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size + 26.0), Sense::click_and_drag());
    let dial = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + size / 2.0),
        vec2(size, size),
    );
    let c = dial.center();
    let r = size / 2.0 - 4.0;
    if resp.dragged() {
        let step = (hi - lo) / 180.0;
        *value = (*value - resp.drag_delta().y * step).clamp(lo, hi);
    }
    if resp.double_clicked() {
        *value = default;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let f = if hi > lo {
        (*value - lo) / (hi - lo)
    } else {
        0.0
    };
    let p = ui.painter();
    // Well and its track.
    p.circle_filled(c, r + 3.0, Color32::from_rgb(0x16, 0x18, 0x1a));
    p.circle_filled(c, r, Color32::from_rgb(0x2f, 0x33, 0x38));
    // Arc from -225° to 45°, as on a hardware dial.
    let a0 = -std::f32::consts::PI * 1.25;
    let a1 = std::f32::consts::PI * 0.25;
    let steps = 40;
    let arc = |from: f32, to: f32, color: Color32, width: f32| {
        let pts: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                c + vec2(a.cos(), a.sin()) * (r + 1.0)
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(width, color)));
    };
    arc(a0, a1, Color32::from_gray(0x40), 2.5);
    arc(a0, a0 + (a1 - a0) * f.clamp(0.0, 1.0), ACCENT, 2.5);
    let pa = a0 + (a1 - a0) * f.clamp(0.0, 1.0);
    p.line_segment(
        [
            c + vec2(pa.cos(), pa.sin()) * (r * 0.35),
            c + vec2(pa.cos(), pa.sin()) * (r - 1.0),
        ],
        Stroke::new(2.0, TXT),
    );
    p.text(
        pos2(rect.center().x, dial.bottom() + 2.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(10.0),
        DIM,
    );
    p.text(
        pos2(rect.center().x, dial.bottom() + 13.0),
        Align2::CENTER_TOP,
        format!(
            "{}{}",
            if hi - lo > 20.0 {
                format!("{value:.0}")
            } else {
                format!("{value:.2}")
            },
            unit
        ),
        FontId::proportional(10.5),
        TXT,
    );
    resp.changed() || resp.drag_stopped() || resp.double_clicked()
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Vec<(f32, f32)>>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<PathBuf, Vec<(f32, f32)>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The file's waveform for drawing, computed once.
fn peaks(path: &Path) -> Vec<(f32, f32)> {
    if let Ok(map) = cache().lock() {
        if let Some(found) = map.get(path) {
            return found.clone();
        }
    }
    let computed = prowave_engine::AudioFile::open(path)
        .and_then(|file| file.peaks(BINS))
        .unwrap_or_default();
    if let Ok(mut map) = cache().lock() {
        map.insert(path.to_path_buf(), computed.clone());
    }
    computed
}

/// What the window is editing: a track, or nothing when it is closed.
pub struct QuickSamplerWindow {
    pub track: usize,
}

/// Draws the window while it is open. Returns nothing: edits go into the project.
pub fn show(ctx: &egui::Context, p: &mut Project, window: &mut Option<QuickSamplerWindow>) {
    let Some(state) = window.as_mut() else {
        return;
    };
    let ti = state.track;
    let Some(track) = p.tracks.get(ti) else {
        *window = None;
        return;
    };
    let Some(SamplerUse { source, quick, .. }) = track.sampler.clone() else {
        *window = None;
        return;
    };
    let SamplerSource::Audio { path, root, .. } = source else {
        // SFZ/EXS instruments have their own mapping; this window is for one sample.
        *window = None;
        return;
    };

    let mut open = true;
    let mut q = quick;
    let mut done = false;
    // A Quick Sampler picked from the instrument menu has no sample yet; the window asks for one.
    let has_sample = !path.as_os_str().is_empty() && path.is_file();
    let mut new_path: Option<PathBuf> = None;
    egui::Window::new(format!("{} · Quick Sampler", track.name))
        .id(egui::Id::unique("quick_sampler_window"))
        .open(&mut open)
        .resizable(false)
        // Open in the middle of the screen, clear of the panels, like a plug-in window.
        .default_pos({
            let r = ctx.input(|i| i.content_rect());
            pos2(
                r.center().x - 350.0,
                (r.center().y - 220.0).max(r.top() + 40.0),
            )
        })
        .default_width(700.0)
        .frame(
            egui::Frame::NONE
                .fill(WIN_BG)
                .stroke(Stroke::new(1.0, Color32::from_gray(0x14)))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.set_width(680.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Sample"),
                    )
                    .size(13.5)
                    .color(TXT),
                );
                ui.label(
                    egui::RichText::new(format!("root {}", crate::inspector::note_name(root)))
                        .size(10.0)
                        .color(DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Done").clicked() {
                        done = true;
                    }
                });
            });
            if !has_sample {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(
                        "No sample yet — drop an audio file on the track, or load one here.",
                    )
                    .size(11.0)
                    .color(DIM),
                );
                ui.add_space(6.0);
                if ui.button("Load sample…").clicked() {
                    if let Some(picked) = rfd::FileDialog::new()
                        .add_filter(
                            "Audio",
                            &["wav", "aif", "aiff", "mp3", "flac", "m4a", "caf"],
                        )
                        .pick_file()
                    {
                        new_path = Some(picked);
                    }
                }
                ui.add_space(10.0);
            }
            ui.add_space(8.0);

            // ---- waveform with the played part and the loop
            if has_sample {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
                ui.painter().rect_filled(rect, 4.0, WAVE_BG);
                let peaks = peaks(&path);
                if peaks.is_empty() {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "reading the sample…",
                        FontId::proportional(12.0),
                        DIM,
                    );
                } else {
                    let mid = rect.center().y;
                    let half = rect.height() / 2.0 - 4.0;
                    let w = rect.width();
                    let bars = peaks.len().min(w as usize);
                    for i in 0..bars {
                        let (lo, hi) = peaks[i * peaks.len() / bars];
                        let x = rect.left() + i as f32 * (w / bars as f32);
                        let x_in = (x - rect.left()) / w;
                        let inside = x_in >= q.start && x_in <= q.end;
                        let col = if inside {
                            WAVE
                        } else {
                            Color32::from_gray(0x50)
                        };
                        ui.painter().line_segment(
                            [
                                pos2(x, mid - hi.min(1.0) * half),
                                pos2(x, mid - lo.max(-1.0) * half),
                            ],
                            Stroke::new(1.0, col),
                        );
                    }
                    // Looped region, then the start/end handles on top.
                    if matches!(
                        q.mode,
                        crate::model::QuickMode::Loop | crate::model::QuickMode::Sustain
                    ) {
                        let a = rect.left() + q.loop_start * w;
                        let b = rect.left() + q.loop_end * w;
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(a, rect.top()), pos2(b, rect.bottom())),
                            0.0,
                            Color32::from_rgba_unmultiplied(0x4a, 0x9e, 0xe0, 40),
                        );
                        for x in [a, b] {
                            ui.painter().line_segment(
                                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                                Stroke::new(1.5, LOOP),
                            );
                        }
                    }
                    for (value, name) in [(q.start, "start"), (q.end, "end")] {
                        let x = rect.left() + value * w;
                        ui.painter().line_segment(
                            [pos2(x, rect.top()), pos2(x, rect.bottom())],
                            Stroke::new(2.0, MARK),
                        );
                        ui.painter().text(
                            pos2(x + 3.0, rect.top() + 2.0),
                            Align2::LEFT_TOP,
                            name,
                            FontId::proportional(9.0),
                            MARK,
                        );
                    }
                    // Dragging near a handle moves it.
                    let resp =
                        ui.interact(rect, egui::Id::unique("quick_sampler_wave"), Sense::drag());
                    if resp.dragged() {
                        if let Some(pt) = resp.interact_pointer_pos() {
                            let f = ((pt.x - rect.left()) / w).clamp(0.0, 1.0);
                            // The nearest of the four marks follows the pointer.
                            let marks = [q.start, q.end, q.loop_start, q.loop_end];
                            let nearest = marks
                                .iter()
                                .enumerate()
                                .min_by(|a, b| {
                                    (a.1 - f)
                                        .abs()
                                        .partial_cmp(&(b.1 - f).abs())
                                        .unwrap_or(std::cmp::Ordering::Equal)
                                })
                                .map(|(i, _)| i)
                                .unwrap_or(0);
                            match nearest {
                                0 => q.start = f.min(q.end - 0.001),
                                1 => q.end = f.max(q.start + 0.001),
                                2 => q.loop_start = f.min(q.loop_end - 0.001),
                                _ => q.loop_end = f.max(q.loop_start + 0.001),
                            }
                        }
                    }
                }
            }

            ui.add_space(10.0);

            // ---- play mode, as segmented pills
            ui.horizontal(|ui| {
                for mode in crate::model::QuickMode::ALL {
                    let on = q.mode == mode;
                    let text = egui::RichText::new(mode.label()).size(11.0).color(if on {
                        Color32::from_gray(0x12)
                    } else {
                        TXT
                    });
                    let button = egui::Button::new(text)
                        .fill(if on { ACCENT } else { CARD })
                        .stroke(Stroke::new(1.0, if on { ACCENT } else { CARD_EDGE }))
                        .corner_radius(egui::CornerRadius::same(6))
                        .min_size(vec2(74.0, 24.0));
                    if ui.add(button).clicked() {
                        q.mode = mode;
                    }
                }
                ui.add_space(10.0);
                ui.checkbox(&mut q.pitch_track, "Pitch tracking")
                    .on_hover_text(
                        "Off: one pitch on every key (drums). On: keys change the pitch.",
                    );
            });
            ui.add_space(8.0);

            // ---- knobs, FabFilter-style: sample edges and tuning on the left, envelope right
            egui::Frame::NONE
                .fill(CARD)
                .stroke(Stroke::new(1.0, CARD_EDGE))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("SAMPLE")
                                    .size(8.5)
                                    .color(ACCENT_DIM)
                                    .strong(),
                            );
                            ui.horizontal(|ui| {
                                knob(ui, "Start", &mut q.start, 0.0..=0.999, 0.0, "", 62.0);
                                knob(ui, "End", &mut q.end, 0.001..=1.0, 1.0, "", 62.0);
                                knob(
                                    ui,
                                    "Tune",
                                    &mut q.tune_cents,
                                    -2400.0..=2400.0,
                                    0.0,
                                    " ct",
                                    62.0,
                                );
                                knob(ui, "Gain", &mut q.gain_db, -60.0..=24.0, 0.0, " dB", 62.0);
                            });
                        });
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(16.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("ENVELOPE")
                                    .size(8.5)
                                    .color(ACCENT_DIM)
                                    .strong(),
                            );
                            ui.horizontal(|ui| {
                                knob(ui, "Attack", &mut q.attack, 0.0005..=8.0, 0.001, " s", 62.0);
                                knob(ui, "Decay", &mut q.decay, 0.0005..=8.0, 0.2, " s", 62.0);
                                knob(ui, "Sustain", &mut q.sustain, 0.0..=1.0, 1.0, "", 62.0);
                                knob(ui, "Release", &mut q.release, 0.001..=8.0, 0.02, " s", 62.0);
                            });
                        });
                    });
                });
            ui.add_space(6.0);
            if matches!(
                q.mode,
                crate::model::QuickMode::Loop | crate::model::QuickMode::Sustain
            ) {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Loop").size(10.0).color(DIM));
                    knob(ui, "From", &mut q.loop_start, 0.0..=0.999, 0.0, "", 44.0);
                    knob(ui, "To", &mut q.loop_end, 0.001..=1.0, 1.0, "", 44.0);
                });
            }
            // The start/end knobs and the waveform handles are two views of the same values.
            if q.end < q.start + 0.001 {
                q.end = q.start + 0.001;
            }
        });

    if let Some(track) = p.tracks.get_mut(ti) {
        if let Some(sampler) = track.sampler.as_mut() {
            sampler.quick = q;
            if let Some(path) = new_path {
                sampler.source = SamplerSource::Audio {
                    path,
                    root,
                    looped: matches!(
                        q.mode,
                        crate::model::QuickMode::Loop | crate::model::QuickMode::Sustain
                    ),
                };
            }
        }
    }
    if done || !open {
        *window = None;
    }
}

/// Opens the window for `track`, if it plays a single sample.
pub fn open_for(p: &Project, track: usize) -> Option<QuickSamplerWindow> {
    let sampler = p.tracks.get(track)?.sampler.as_ref()?;
    matches!(sampler.source, SamplerSource::Audio { .. }).then_some(QuickSamplerWindow { track })
}

/// A Quick Sampler's settings with every value in range (for a project that had none).
pub fn sanitised(q: QuickSampler) -> QuickSampler {
    QuickSampler {
        start: q.start.clamp(0.0, 0.999),
        end: q.end.clamp(0.001, 1.0),
        loop_start: q.loop_start.clamp(0.0, 0.999),
        loop_end: q.loop_end.clamp(0.001, 1.0),
        attack: q.attack.clamp(0.0005, 8.0),
        decay: q.decay.clamp(0.0005, 8.0),
        sustain: q.sustain.clamp(0.0, 1.0),
        release: q.release.clamp(0.001, 8.0),
        ..q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_range_settings_are_brought_back() {
        let q = QuickSampler {
            start: -1.0,
            end: 4.0,
            sustain: 3.0,
            attack: 0.0,
            ..QuickSampler::default()
        };
        let fixed = sanitised(q);
        assert_eq!(fixed.start, 0.0);
        assert_eq!(fixed.end, 1.0);
        assert_eq!(fixed.sustain, 1.0);
        assert!(fixed.attack > 0.0);
    }

    #[test]
    fn the_window_only_opens_for_a_single_sample_instrument() {
        let mut p = Project::empty();
        let t = p.add_track(crate::model::TrackKind::Instrument);
        assert!(open_for(&p, t).is_none(), "no instrument yet");
        p.tracks[t].sampler = Some(SamplerUse::new(SamplerSource::Audio {
            path: PathBuf::from("/tmp/hit.wav"),
            root: 60,
            looped: false,
        }));
        assert!(open_for(&p, t).is_some());
    }
}
