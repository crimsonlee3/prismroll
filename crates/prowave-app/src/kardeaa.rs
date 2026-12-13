//! The Kardeaa analog faces (Traven's Gemini faceplates, tools/faceplate-kit): which face an
//! engine unit opens, the face's controls and meters, and the bridge between a face control
//! and the engine parameter it drives. Controls the engine does not have yet (meter selectors,
//! power, auto gain, Vintage/Standard/Modern…) keep their state in the open window only.
use prowave_engine::FxKind;
use serde_json::Value;
use std::collections::HashMap;

#[path = "kardeaa_assets.rs"]
mod assets;

/// The face a stock unit opens by default (Traven: the importer's bus comps get the K-G).
pub fn default_face(kind: FxKind) -> Option<&'static str> {
    match kind {
        FxKind::Opto2a => Some("01"),
        FxKind::Fet76 => Some("03"),
        FxKind::BusVca => Some("02"),
        FxKind::ClassicVca => Some("05"),
        FxKind::PultEq => Some("08"),
        FxKind::ConsoleEq => Some("15"),
        _ => None,
    }
}

/// The other faces the same engine unit can wear until they are engine units of their own.
pub fn alternates(kind: FxKind) -> &'static [&'static str] {
    match kind {
        FxKind::Fet76 => &["03", "14"],
        FxKind::BusVca => &["02", "07", "10"],
        FxKind::ClassicVca => &["05", "06"],
        FxKind::ConsoleEq => &["17", "18", "19"],
        _ => &[],
    }
}

/// The Kardeaa units the insert menu lists by name: (engine unit, face number, "KA-76LN …").
/// Only faces with an engine unit under them; the rest arrive with their engines.
pub fn picker_faces() -> Vec<(FxKind, u8, String)> {
    let mut out = Vec::new();
    for kind in [FxKind::Opto2a, FxKind::Fet76, FxKind::BusVca, FxKind::ClassicVca, FxKind::PultEq] {
        let mut ids: Vec<&str> = default_face(kind).into_iter().collect();
        ids.extend(alternates(kind).iter().copied().filter(|f| Some(*f) != default_face(kind)));
        for id in ids {
            let title = unit(id)
                .and_then(|u| u["title"].as_str().map(str::to_string))
                .unwrap_or_else(|| format!("Kardeaa {id}"));
            let name = title.strip_prefix("Kardeaa ").unwrap_or(&title).to_string();
            out.push((kind, id.parse().unwrap_or(0), name));
        }
    }
    out
}

pub fn image(name: &str) -> Option<slint::Image> {
    let bytes = assets::IMAGES.iter().find(|(n, _)| *n == name)?.1;
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), w, h);
    Some(slint::Image::from_rgba8(buf))
}

pub fn unit(id: &str) -> Option<Value> {
    serde_json::from_str(assets::UNITS.iter().find(|(n, _)| *n == id)?.1).ok()
}

/// One face control as the window drives it.
#[derive(Clone)]
pub struct Ctl {
    pub id: String,
    pub kind: String, // knob, step, toggle, button, led
    pub x: f32,
    pub y: f32,
    pub d: f32,
    pub sprite: String,
    pub on: String,
    pub off: String,
    pub sweep: (f32, f32),
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub positions: Vec<f32>,
    pub group: Option<String>,
    pub v: f32,
}

pub fn controls(u: &Value) -> Vec<Ctl> {
    let f = |c: &Value, k: &str, d: f32| c.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    u["controls"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let sw = c.get("sweep").and_then(Value::as_array);
                    let def = match c.get("def") {
                        Some(Value::Bool(b)) => f32::from(u8::from(*b)),
                        Some(v) => v.as_f64().unwrap_or(0.0) as f32,
                        None => 0.0,
                    };
                    Ctl {
                        id: s(c, "id"),
                        kind: s(c, "type"),
                        x: f(c, "x", 0.0),
                        y: f(c, "y", 0.0),
                        d: f(c, "d", 60.0),
                        sprite: s(c, "sprite"),
                        on: s(c, "on"),
                        off: s(c, "off"),
                        sweep: sw.map_or((-150.0, 150.0), |a| {
                            (a[0].as_f64().unwrap_or(-150.0) as f32, a[1].as_f64().unwrap_or(150.0) as f32)
                        }),
                        min: f(c, "min", 0.0),
                        max: f(c, "max", 1.0),
                        def,
                        positions: c
                            .get("positions")
                            .and_then(Value::as_array)
                            .map(|p| p.iter().map(|q| q["a"].as_f64().unwrap_or(0.0) as f32).collect())
                            .unwrap_or_default(),
                        group: c.get("group").and_then(Value::as_str).map(str::to_string),
                        v: f(c, "v", 0.0),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The face's view of the engine: control id -> (engine parameter, face value -> engine value,
/// engine value -> face value). Ids not listed are face-only for now.
type Fwd = fn(f32) -> f32;
pub struct Link {
    pub param: usize,
    pub to_engine: Fwd,
    pub to_face: Fwd,
}

fn idx_of(table: &[f32], v: f32) -> f32 {
    table
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()))
        .map_or(0.0, |(i, _)| i as f32)
}

pub fn link(face: &str, id: &str) -> Option<Link> {
    use prowave_engine::analog::idx;
    let l = |param, to_engine: Fwd, to_face: Fwd| Some(Link { param, to_engine, to_face });
    match (face, id) {
        // KA-2A+ -> Opto 2A
        ("01", "pr") => l(idx::opto::PEAK_REDUCTION, |v| v, |v| v),
        ("01", "gain") => l(idx::opto::GAIN, |v| v, |v| v),
        ("01", "limit") => l(idx::opto::MODE, |v| v, |v| v),
        // KA-76LN / KA-76+ -> FET 76 (face 0..48 printed, engine dB)
        ("03" | "14", "input") => l(idx::fet::INPUT, |v| -30.0 + v / 48.0 * 60.0, |e| (e + 30.0) / 60.0 * 48.0),
        ("03" | "14", "output") => l(idx::fet::OUTPUT, |v| -20.0 + v / 48.0 * 70.0, |e| (e + 20.0) / 70.0 * 48.0),
        ("03" | "14", "attack") => l(idx::fet::ATTACK, |v| v - 1.0, |e| e + 1.0),
        ("03" | "14", "release") => l(idx::fet::RELEASE, |v| v - 1.0, |e| e + 1.0),
        ("03" | "14", "ratio") => l(idx::fet::RATIO, |v| idx_of(&[4.0, 8.0, 12.0, 20.0], v), |e| [4.0, 8.0, 12.0, 20.0, 20.0][(e as usize).min(4)]),
        // K-G Comp / KA-Bus Comp / KA-4000+ -> Bus VCA
        ("02" | "07" | "10", "thr") => l(idx::bus::THRESHOLD, |v| v, |v| v),
        ("02" | "07" | "10", "mk") => l(idx::bus::MAKEUP, |v| v.min(15.0), |v| v),
        ("02" | "07" | "10", "att") => l(idx::bus::ATTACK, |v| v.min(5.0), |v| v),
        ("02", "rel") => l(idx::bus::RELEASE, |v| [0.0, 0.0, 1.0, 2.0, 3.0, 4.0][(v as usize).min(5)], |e| [0.0, 2.0, 3.0, 4.0, 5.0][(e as usize).min(4)]),
        ("07", "rel") => l(idx::bus::RELEASE, |v| v, |v| v),
        ("02", "ratio") => l(idx::bus::RATIO, |v| [0.0, 0.0, 0.0, 1.0, 1.0, 2.0][(v as usize).min(5)], |e| [0.0, 3.0, 5.0][(e as usize).min(2)]),
        ("07", "ratio") => l(idx::bus::RATIO, |v| [0.0, 0.0, 0.0, 1.0, 2.0][(v as usize).min(4)], |e| [1.0, 3.0, 4.0][(e as usize).min(2)]),
        ("02" | "07", "hpf") => l(idx::bus::SC_HPF, |v| f32::from(u8::from(v > 0.5)), |e| if e > 0.5 { 3.0 } else { 0.0 }),
        // KA-160 / KA-260 (left side) -> Classic VCA
        ("05", "thr") | ("06", "thrL") => l(idx::dbx::THRESHOLD, |v| -40.0 + v * 60.0, |e| (e + 40.0) / 60.0),
        ("05", "comp") | ("06", "compL") => l(idx::dbx::COMPRESSION, |v| 1.0 + v.powf(2.2) * 19.0, |e| ((e - 1.0) / 19.0).max(0.0).powf(1.0 / 2.2)),
        ("05", "gain") | ("06", "outL") => l(idx::dbx::OUTPUT, |v| v, |v| v),
        // KA-EQP-1AM -> Tube EQ
        ("08", "in_") => l(prowave_engine::pult_eq::idx::INPUT, |v| v, |v| v.clamp(-5.0, 5.0)),
        ("08", "out") => l(prowave_engine::pult_eq::idx::OUTPUT, |v| v, |v| v.clamp(-5.0, 5.0)),
        ("08", "lf") => l(prowave_engine::pult_eq::idx::LOW_FREQ, |v| v, |v| v),
        ("08", "lfb") => l(prowave_engine::pult_eq::idx::LOW_BOOST, |v| v, |v| v),
        ("08", "lfa") => l(prowave_engine::pult_eq::idx::LOW_ATTEN, |v| v, |v| v),
        ("08", "hfb") => l(prowave_engine::pult_eq::idx::HIGH_BOOST, |v| v, |v| v),
        ("08", "hf") => l(prowave_engine::pult_eq::idx::HIGH_FREQ, |v| [0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0][(v as usize).min(6)], |e| [0.0, 2.0, 3.0, 4.0, 5.0, 6.0][(e as usize).min(5)]),
        ("08", "bw") => l(prowave_engine::pult_eq::idx::BANDWIDTH, |v| v, |v| v),
        ("08", "hfa") => l(prowave_engine::pult_eq::idx::HIGH_ATTEN, |v| v, |v| v),
        ("08", "asel") => l(prowave_engine::pult_eq::idx::ATTEN_FREQ, |v| v, |v| v),
        // OFF / TUBE / SS is the valve stage, not the EQ: it was wired to Mode, so OFF switched
        // the whole EQ out and left only Input and Output working (Traven, 2026-12-12). It now
        // sets Drive: OFF clean, SS a light colour, TUBE the full valve.
        ("08", "tube") => l(prowave_engine::pult_eq::idx::DRIVE, |v| [0.0, 5.0, 2.0][(v.round().max(0.0) as usize).min(2)], |e| if e < 1.0 { 0.0 } else if e >= 3.5 { 1.0 } else { 2.0 }),
        // KA-1073 -> Console EQ. The stepped controls pass their index through; the LOW band's
        // face has no OFF position (the hardware prints 35/60/110/220), so the face skips the
        // engine's index-0 off. The gains pass dB through; INPUT is -20..+80 dB on both sides.
        ("15", "eq") => l(idx::console::EQ_IN, |v| v, |v| v),
        ("15", "phase") => l(idx::console::PHASE, |v| v, |v| v),
        ("15", "gain") => l(idx::console::INPUT, |v| -20.0 + v * 5.0, |e| ((e + 20.0) / 5.0).round().clamp(0.0, 20.0)),
        ("15", "high") => l(idx::console::HIGH_GAIN, |v| v, |v| v),
        ("15", "midf") => l(idx::console::MID_FREQ, |v| v, |v| v),
        ("15", "midg") => l(idx::console::MID_GAIN, |v| v, |v| v),
        ("15", "lowf") => l(idx::console::LOW_FREQ, |v| v + 1.0, |e| (e - 1.0).max(0.0)),
        ("15", "lowg") => l(idx::console::LOW_GAIN, |v| v, |v| v),
        ("15", "hp") => l(idx::console::HIGH_PASS, |v| v, |v| v),
        ("15", "out") => l(idx::console::OUTPUT, |v| v, |v| v),
        // KA-1081 / KA-1084 / KA-1066 -> the same Console EQ. What the engine does not have
        // (the 1081's HIGH frequency selector, HI-MID and LO-MID bands, BELL/HI-Q, the 1084's
        // LOW PASS and HIGH frequency selector) keeps its state in the open window only. The
        // 1081's HPF/LPF knob drives the high-pass for its HPF positions; its LPF positions
        // (5k/8k/10k/14k) clamp to the last high-pass step until the engine grows a low-pass.
        ("17" | "18" | "19", "eq") => l(idx::console::EQ_IN, |v| v, |v| v),
        ("17" | "18" | "19", "phase") => l(idx::console::PHASE, |v| v, |v| v),
        ("17" | "18" | "19", "gain") => l(idx::console::INPUT, |v| -20.0 + v * 5.0, |e| ((e + 20.0) / 5.0).round().clamp(0.0, 20.0)),
        ("17" | "18" | "19", "out") => l(idx::console::OUTPUT, |v| v, |v| v),
        ("17" | "18" | "19", "lowf") => l(idx::console::LOW_FREQ, |v| v + 1.0, |e| (e - 1.0).max(0.0)),
        ("17" | "18" | "19", "lowg") => l(idx::console::LOW_GAIN, |v| v, |v| v),
        ("18" | "19", "midf") => l(idx::console::MID_FREQ, |v| v, |v| v),
        ("18" | "19", "midg") => l(idx::console::MID_GAIN, |v| v, |v| v),
        ("18" | "19", "hp") => l(idx::console::HIGH_PASS, |v| v, |v| v),
        ("17", "hplp") => l(idx::console::HIGH_PASS, |v| v.min(4.0), |e| e.min(4.0)),
        ("17", "highg") => l(idx::console::HIGH_GAIN, |v| v, |v| v),
        ("19", "highshelf") => l(idx::console::HIGH_GAIN, |v| v, |v| v),
        _ => None,
    }
}

/// The control whose off state bypasses the insert (an IN / POWER / COMPRESSOR switch).
pub fn bypass_switch(face: &str) -> Option<&'static str> {
    match face {
        "01" | "05" | "06" | "07" | "10" | "15" | "17" | "18" | "19" => Some("power"),
        "02" => Some("in"),
        "08" => Some("inSw"),
        _ => None,
    }
}

/// The angle a control shows for a face value.
pub fn angle(c: &Ctl, v: f32) -> f32 {
    if c.kind == "step" {
        return c.positions.get(v.max(0.0) as usize).copied().unwrap_or(0.0);
    }
    let t = ((v - c.min) / (c.max - c.min).max(1e-6)).clamp(0.0, 1.0);
    c.sweep.0 + (c.sweep.1 - c.sweep.0) * t
}

/// The frame of a 120-frame strip (3 degrees apart from -180) and the rotation past it.
pub fn frame(angle: f32) -> (i32, i32, f32) {
    let n = (angle + 180.0).rem_euclid(360.0);
    let i = ((n / 3.0).round() as i32) % 120;
    let mut rest = n - i as f32 * 3.0;
    if rest > 3.0 {
        rest -= 360.0;
    }
    ((i % 16) * 320, (i / 16) * 320, rest)
}

/// Needle angle for a meter: `gr` in dB of reduction, `level` in VU for level sources.
pub fn needle_angle(m: &Value, source: &str, gr: f32, level_vu: f32) -> f32 {
    let sw = m["sweep"].as_array();
    let (a0, a1) = sw.map_or((-45.0, 45.0), |a| (a[0].as_f64().unwrap_or(-45.0) as f32, a[1].as_f64().unwrap_or(45.0) as f32));
    if m["scale"].as_str() == Some("vu") {
        let vu = match source {
            "gr" => -gr,
            "off" => -40.0,
            _ => level_vu,
        };
        let f = (10f32.powf(vu / 20.0) / 10f32.powf(3.0 / 20.0)).clamp(-0.03, 1.08);
        return a0 + (a1 - a0) * f;
    }
    let top = m["marks"].as_array().and_then(|a| a.last()).and_then(Value::as_f64).unwrap_or(20.0) as f32;
    let f = (gr / top).clamp(-0.02, 1.03);
    if m["zeroLeft"].as_bool() == Some(true) {
        a0 + (a1 - a0) * f
    } else {
        a1 - (a1 - a0) * f
    }
}

/// The open state of a face window's controls (face values, groups).
#[derive(Default)]
pub struct FaceState {
    pub values: HashMap<String, f32>,
    pub drag_start: f32,
    pub moved: bool,
    pub auto_gain: f32,
    /// The animated angle each knob/notched control shows (approaches the value's angle).
    pub shown: HashMap<String, f32>,
    /// The spring velocity of each notched control (the knobs glide, the notches spring).
    pub vel: HashMap<String, f32>,
    /// A notched control's lean toward the next notch while dragged, in degrees.
    pub tension: HashMap<String, f32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_embedded_face_parses_and_its_images_exist() {
        for (id, _) in assets::UNITS {
            let u = unit(id).expect("unit json");
            for c in controls(&u) {
                for name in [&c.sprite, &c.on, &c.off] {
                    if !name.is_empty() {
                        assert!(assets::IMAGES.iter().any(|(n, _)| n == name), "{id}: {name}");
                    }
                }
            }
        }
    }
    #[test]
    fn every_eqp_knob_reaches_a_tube_eq_parameter_and_none_is_mode() {
        use prowave_engine::pult_eq::idx;
        let mut seen = Vec::new();
        for id in ["lfb", "lfa", "hfb", "hfa", "bw", "lf", "hf", "asel", "tube", "in_", "out"] {
            let l = link("08", id).expect(id);
            assert_ne!(l.param, idx::MODE, "{id} must not switch the EQ off");
            seen.push(l.param);
        }
        for p in [idx::LOW_BOOST, idx::LOW_ATTEN, idx::HIGH_BOOST, idx::HIGH_ATTEN, idx::DRIVE] {
            assert!(seen.contains(&p));
        }
        // The valve switch round-trips through Drive.
        let t = link("08", "tube").unwrap();
        for v in [0.0, 1.0, 2.0] {
            assert_eq!((t.to_face)((t.to_engine)(v)), v);
        }
    }
    #[test]
    fn a_knob_strip_frame_lands_on_its_angle() {
        assert_eq!(frame(-180.0), (0, 0, 0.0));
        let (x, y, r) = frame(0.0);
        assert_eq!((x, y), ((60 % 16) * 320, (60 / 16) * 320));
        assert!(r.abs() < 1e-3);
    }
}
