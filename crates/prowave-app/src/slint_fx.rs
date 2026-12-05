//! Team D: the plug-in faces drawn in Slint instead of the generic parameter window.
//!
//! The Channel EQ is the first one. Its curve comes from the engine's own
//! [`prowave_engine::eq_response_db`] and its nodes are the band parameters at
//! [`prowave_engine::eq::index`], so the face shows the filter that is actually running: the
//! same numbers the engine reads, no second model.

use crate::model::Insert;
use prowave_engine::eq::field;

/// The EQ's bands (twelve, as the engine's).
pub const BANDS: usize = prowave_engine::eq::BANDS;

/// The graph's drawing space. The Slint `Path` uses this as its viewbox and scales to the
/// window, so the curve is the same at any size.
pub const GRAPH_W: f32 = 1000.0;
pub const GRAPH_H: f32 = 300.0;

fn band_index(band: usize, f: usize) -> usize {
    prowave_engine::eq::index(band, f)
}

/// Whether this insert draws the Channel EQ face.
pub fn is_channel_eq(fx: &Insert) -> bool {
    fx.kind == prowave_engine::FxKind::ChannelEq
}

/// A frequency's place on the log axis: 20 Hz → 0, 20 kHz → 1.
pub fn freq_x(hz: f32) -> f32 {
    let hz = hz.clamp(20.0, 20_000.0);
    (hz.log10() - 20f32.log10()) / (20_000f32.log10() - 20f32.log10())
}

/// The frequency at a place on the log axis.
pub fn x_freq(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    20.0 * 10f32.powf(x * (20_000f32.log10() - 20f32.log10()))
}

/// A knob's needle as Slint `Path` commands in a 100×100 viewbox: a line from the centre out
/// to the angle `norm` (0 → -135°, 1 → +135°, 0 at the top).
pub fn needle(norm: f32) -> String {
    let angle = (-135.0 + 270.0 * norm.clamp(0.0, 1.0)).to_radians();
    let x = 50.0 + 37.0 * angle.sin();
    let y = 50.0 - 37.0 * angle.cos();
    format!("M 50 50 L {x:.1} {y:.1}")
}

/// The graph's vertical grid: (x, label) at 50 Hz … 10 kHz.
pub fn grid() -> (Vec<f32>, Vec<String>) {
    let freqs = [50.0f32, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0];
    let names = ["50", "100", "200", "500", "1k", "2k", "5k", "10k"];
    (
        freqs.iter().map(|f| freq_x(*f)).collect(),
        names.iter().map(|n| n.to_string()).collect(),
    )
}

/// The curve as Slint `Path` commands in the [`GRAPH_W`]×[`GRAPH_H`] viewbox: `range` dB above
/// and below the middle line.
pub fn curve(params: &[f32; prowave_engine::MAX_FX_PARAMS], range: f32, sr: f32) -> String {
    curve_in(params, range, sr, GRAPH_H)
}

/// [`curve`] in a viewbox `height` tall (the face's `graph-vh`, so the curve fills the graph).
pub fn curve_in(params: &[f32; prowave_engine::MAX_FX_PARAMS], range: f32, sr: f32, height: f32) -> String {
    let n = 160;
    let freqs: Vec<f32> = (0..n)
        .map(|k| x_freq(k as f32 / (n - 1) as f32))
        .collect();
    let db = prowave_engine::eq_response_db(*params, &freqs, sr);
    let mut out = String::with_capacity(n * 16);
    for (k, level) in db.iter().enumerate() {
        let x = GRAPH_W * (k as f32 / (n - 1) as f32);
        let y = height * (range - level.clamp(-range, range)) / (2.0 * range);
        out.push_str(if k == 0 { "M " } else { " L " });
        out.push_str(&format!("{x:.1} {y:.1}"));
    }
    out
}

/// The enabled bands' node positions: (x, y) in 0..1 with y from the bottom, and which are on.
pub fn nodes(
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    range: f32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut x = Vec::with_capacity(BANDS);
    let mut y = Vec::with_capacity(BANDS);
    let mut on = Vec::with_capacity(BANDS);
    for b in 0..BANDS {
        let gain = params[band_index(b, field::GAIN)];
        x.push(freq_x(params[band_index(b, field::FREQ)]));
        y.push(0.5 + gain.clamp(-range, range) / (2.0 * range));
        on.push(if band_active(params, b) { 1.0 } else { 0.0 });
    }
    (x, y, on)
}

/// The bands' numbers, as the node labels.
pub fn labels() -> Vec<String> {
    (1..=BANDS).map(|n| n.to_string()).collect()
}

/// The type name as the round-3 board writes it.
pub fn type_name(kind: f32) -> &'static str {
    match kind.round() as i32 {
        1 => "LOW SHELF",
        2 => "HIGH SHELF",
        3 => "LOW CUT",
        4 => "HIGH CUT",
        5 => "NOTCH",
        6 => "BAND PASS",
        7 => "TILT",
        8 => "ALL PASS",
        _ => "BELL",
    }
}

/// `2.40 kHz` / `120 Hz`.
pub fn freq_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// `+4.0 dB`.
pub fn gain_text(db: f32) -> String {
    format!("{db:+.1} dB")
}

/// `1.10`.
pub fn q_text(q: f32) -> String {
    format!("{q:.2}")
}

/// The read-out strip under the title: `BAND 4 · BELL · 2.40 kHz · +4.0 dB · Q 1.10`.
pub fn band_info(params: &[f32; prowave_engine::MAX_FX_PARAMS], band: usize) -> String {
    let base = band.min(BANDS - 1) * field::COUNT;
    let on = params[base + field::ON] > 0.5;
    let kind = params[base + field::TYPE];
    let freq = params[base + field::FREQ];
    let gain = params[base + field::GAIN];
    let q = params[base + field::Q];
    let state = if on { "" } else { " · OFF" };
    let used = (0..BANDS)
        .filter(|b| params[b * field::COUNT + field::ON] > 0.5)
        .count();
    format!(
        "BAND {} · {} · {} · {} · Q {}{} · {} / {} bands",
        band + 1,
        type_name(kind),
        freq_text(freq),
        gain_text(gain),
        q_text(q),
        state,
        used,
        BANDS
    )
}

/// The normalized position of a band field along its range, for the face's sliders.
pub fn field_norm(field_index: usize, value: f32) -> f32 {
    match field_index {
        field::FREQ => freq_x(value),
        field::GAIN => ((value + 30.0) / 60.0).clamp(0.0, 1.0),
        field::Q => ((value.log10() - 0.1f32.log10()) / (40f32.log10() - 0.1f32.log10()))
            .clamp(0.0, 1.0),
        _ => 0.5,
    }
}

/// The value of a band field at a normalized position (the inverse of [`field_norm`]).
pub fn field_value(field_index: usize, norm: f32) -> f32 {
    let n = norm.clamp(0.0, 1.0);
    match field_index {
        field::FREQ => x_freq(n),
        field::GAIN => -30.0 + 60.0 * n,
        field::Q => 0.1 * 10f32.powf(n * (40f32.log10() - 0.1f32.log10())),
        _ => 0.0,
    }
}


/// Whether band `b` is drawn as a node: it is on and does something. A bell or shelf at 0 dB is
/// a free band (the Channel EQ's default has every band on and flat), so it stays hidden until
/// the user clicks the curve to place it — the Pro-Q way the round-3 board draws.
pub fn band_active(params: &[f32; prowave_engine::MAX_FX_PARAMS], b: usize) -> bool {
    let on = params[band_index(b, field::ON)] > 0.5;
    let kind = params[band_index(b, field::TYPE)].round() as i32;
    let gain = params[band_index(b, field::GAIN)];
    let dynamic = params[band_index(b, field::DYN_RANGE)].abs() > 0.01;
    on && (matches!(kind, 3 | 4 | 5 | 6 | 8) || gain.abs() > 0.05 || dynamic)
}

/// Whether a shape uses the Slope field (cuts and shelves).
pub fn uses_slope(kind: f32) -> bool {
    matches!(kind.round() as i32, 1..=4)
}

/// The shape name as the band panel writes it.
pub fn shape_label(kind: f32) -> &'static str {
    match kind.round() as i32 {
        1 => "Low Shelf",
        2 => "High Shelf",
        3 => "Low Cut",
        4 => "High Cut",
        5 => "Notch",
        6 => "Band Pass",
        7 => "Tilt",
        8 => "All Pass",
        _ => "Bell",
    }
}

/// The selected band's own response as Path commands (the dashed curve under the sum).
pub fn band_curve(params: &[f32; prowave_engine::MAX_FX_PARAMS], band: usize, range: f32, sr: f32, height: f32) -> String {
    let mut solo = *params;
    for b in 0..BANDS {
        if b != band {
            solo[band_index(b, field::ON)] = 0.0;
        }
    }
    // Trims, auto gain and phase do not belong to the band's shape.
    solo[prowave_engine::eq::INPUT] = 0.0;
    solo[prowave_engine::eq::OUTPUT] = 0.0;
    solo[prowave_engine::eq::AUTO_GAIN] = 0.0;
    curve_in(&solo, range, sr, height)
}

/// How many bands are drawn, as the bottom bar writes it.
pub fn used_text(params: &[f32; prowave_engine::MAX_FX_PARAMS]) -> String {
    let used = (0..BANDS).filter(|&b| band_active(params, b)).count();
    format!("{used} / {BANDS} bands")
}
