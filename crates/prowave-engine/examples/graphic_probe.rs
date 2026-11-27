//! `graphic_probe` — the Graphic 560 port's measuring stick.
//!
//! Renders the same multi-sine as `audio/stock/render_graphic_settings.py` through the engine's
//! [`FxKind::GraphicEq`] and reports the gain at every analysis bin, for the flat control and
//! for one band at a time at +12 and -12 dB. The Python script renders the installed NullLab
//! plug-in at the same settings; comparing the two JSON files gives the port's deviation.
//!
//! Every component of the multi-sine is exactly on a bin of the 2 s rectangular analysis
//! window (0.5 Hz bins), so the gain is read with a Goertzel sum and no window leakage.
//!
//! ```text
//! cargo run -p prowave-engine --release --example graphic_probe -- --out /tmp/graphic-ours.json
//! ```

use prowave_engine::{Fx, FxKind, MAX_FX_PARAMS};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const SR: f64 = 48_000.0;
const SETTLE: usize = 48_000; // 1 s
const WINDOW: usize = 96_000; // 2 s, so every bin is 0.5 Hz
const AMPLITUDE: f64 = 0.006;
const BAND_HZ: [f64; 10] = [
    31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

fn grid() -> Vec<f64> {
    let mut bins: BTreeSet<u64> = BTreeSet::new();
    for (band, hz) in BAND_HZ.iter().enumerate() {
        let _ = band;
        bins.insert((hz * 2.0).round() as u64);
    }
    for n in 0..=240 {
        let hz = 20.0 * 2f64.powf(f64::from(n) / 24.0);
        if (20.0..=20_000.0).contains(&hz) {
            bins.insert((hz * 2.0).round() as u64);
        }
    }
    bins.into_iter().map(|b| b as f64 / 2.0).collect()
}

fn multisine(freqs: &[f64], seconds: f64) -> Vec<f32> {
    let n = (seconds * SR).round() as usize;
    let mut x = vec![0.0f64; n];
    for (i, sample) in x.iter_mut().enumerate() {
        let t = i as f64 / SR;
        for hz in freqs {
            *sample += AMPLITUDE * (std::f64::consts::TAU * hz * t).sin();
        }
    }
    x.into_iter().map(|v| v as f32).collect()
}

/// The amplitude of the `hz` component in `samples[from .. from + n]`, Goertzel.
fn amplitude(samples: &[f32], from: usize, n: usize, hz: f64) -> f64 {
    let coeff = 2.0 * (std::f64::consts::TAU * hz / SR).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &x in &samples[from..from + n] {
        let s = f64::from(x) + coeff * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    let power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
    2.0 * power.max(0.0).sqrt() / n as f64
}

fn gains(signal: &[f32], rendered: &[f32], freqs: &[f64]) -> Vec<f64> {
    freqs
        .iter()
        .map(|hz| {
            let a_in = amplitude(signal, SETTLE, WINDOW, *hz);
            let a_out = amplitude(rendered, SETTLE, WINDOW, *hz);
            20.0 * (a_out / a_in.max(1e-30)).log10()
        })
        .collect()
}

fn params(band: Option<(usize, f32)>) -> [f32; MAX_FX_PARAMS] {
    let mut p = FxKind::GraphicEq.defaults();
    if let Some((index, db)) = band {
        p[index] = db;
    }
    p
}

fn render(signal: &[f32], p: [f32; MAX_FX_PARAMS]) -> Vec<f32> {
    let mut fx = Fx::new(FxKind::GraphicEq, p, false, SR as f32);
    let mut out = Vec::with_capacity(signal.len());
    for &x in signal {
        out.push(fx.process(x, x).0);
    }
    out
}

fn slug(index: usize, hz: f64, up: bool) -> String {
    let hz = format!("{hz}").replace('.', "_");
    format!("band{}_{hz}hz_{}", index + 1, if up { "up" } else { "down" })
}

fn main() {
    let mut out_path = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--out" {
            out_path = args.next();
        }
    }

    let freqs = grid();
    let signal = multisine(&freqs, (SETTLE + WINDOW) as f64 / SR);
    let mut settings = serde_json::Map::new();

    let flat = render(&signal, params(None));
    let flat_gains = gains(&signal, &flat, &freqs);
    let flat_max = flat_gains.iter().fold(0.0f64, |m, g| m.max(g.abs()));
    settings.insert(
        "flat".into(),
        json!({
            "band": Value::Null,
            "db": 0.0,
            "max_abs_db": (flat_max * 1e6).round() / 1e6,
            "gains_db": flat_gains,
        }),
    );

    for (index, hz) in BAND_HZ.iter().enumerate() {
        for up in [true, false] {
            let db = if up { 12.0 } else { -12.0 };
            let rendered = render(&signal, params(Some((index, db))));
            let g = gains(&signal, &rendered, &freqs);
            let at_centre = g[grid_index(&freqs, *hz)];
            let max = g.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            settings.insert(
                slug(index, *hz, up),
                json!({
                    "band": index + 1,
                    "band_hz": hz,
                    "db": db,
                    "gain_at_band_centre": (at_centre * 1e4).round() / 1e4,
                    "max_abs_db": (max * 1e4).round() / 1e4,
                    "gains_db": g,
                }),
            );
        }
    }

    let report = json!({
        "unit": "graphic_eq",
        "model": "prowave FxKind::GraphicEq",
        "sample_rate": SR,
        "freqs_hz": freqs,
        "settings": settings,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    match out_path {
        Some(path) => std::fs::write(path, text).unwrap(),
        None => println!("{text}"),
    }
}

fn grid_index(freqs: &[f64], hz: f64) -> usize {
    freqs
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1 - hz)
                .abs()
                .total_cmp(&(b.1 - hz).abs())
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}
