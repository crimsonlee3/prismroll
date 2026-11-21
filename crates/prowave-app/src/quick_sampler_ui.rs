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
const WIN_BG: Color32 = Color32::from_rgb(0x24, 0x25, 0x27);
const WAVE_BG: Color32 = Color32::from_rgb(0x1a, 0x1b, 0x1d);
const WAVE: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x5a);
const MARK: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x2e);
const LOOP: Color32 = Color32::from_rgb(0x4a, 0x9e, 0xe0);
const DIM: Color32 = Color32::from_gray(0x9a);
const TXT: Color32 = Color32::from_gray(0xe8);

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
        .default_width(680.0)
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

            ui.add_space(8.0);

            // ---- controls
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("quick_mode")
                    .selected_text(q.mode.label())
                    .show_ui(ui, |ui| {
                        for mode in crate::model::QuickMode::ALL {
                            ui.selectable_value(&mut q.mode, mode, mode.label());
                        }
                    });
                ui.checkbox(&mut q.pitch_track, "Pitch tracking");
                ui.label(egui::RichText::new("Tune").size(10.0).color(DIM));
                ui.add(
                    egui::DragValue::new(&mut q.tune_cents)
                        .speed(1.0)
                        .range(-2400.0..=2400.0)
                        .suffix(" ct"),
                );
                ui.label(egui::RichText::new("Gain").size(10.0).color(DIM));
                ui.add(
                    egui::DragValue::new(&mut q.gain_db)
                        .speed(0.1)
                        .range(-60.0..=24.0)
                        .suffix(" dB"),
                );
            });
            ui.add_space(4.0);
            // The envelope, Logic-style left to right: A D S R.
            egui::Grid::new("quick_sampler_env")
                .num_columns(4)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    for name in ["Attack", "Decay", "Sustain", "Release"] {
                        ui.label(egui::RichText::new(name).size(10.0).color(DIM));
                    }
                    ui.end_row();
                    ui.add(
                        egui::DragValue::new(&mut q.attack)
                            .speed(0.001)
                            .range(0.0005..=8.0)
                            .suffix(" s"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut q.decay)
                            .speed(0.01)
                            .range(0.0005..=8.0)
                            .suffix(" s"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut q.sustain)
                            .speed(0.01)
                            .range(0.0..=1.0),
                    );
                    ui.add(
                        egui::DragValue::new(&mut q.release)
                            .speed(0.01)
                            .range(0.001..=8.0)
                            .suffix(" s"),
                    );
                    ui.end_row();
                });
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
