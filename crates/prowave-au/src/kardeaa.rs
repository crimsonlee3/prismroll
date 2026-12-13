//! The Kardeaa face math for the four analog units the AU ships, ported verbatim from the
//! app's `crates/prowave-app/src/kardeaa.rs` (which the faces' behavior is defined by):
//! which face a unit opens, the face's controls and meters, and the bridge between a face
//! control and the engine parameter it drives. Controls the engine does not have (meter
//! selectors, power, auto-gain) keep their state in the view only, exactly as the app does.

use crate::assets;

use prowave_engine::FxKind;
use serde_json::Value;

/// The face a stock unit opens by default (same table as the app).
pub fn default_face(kind: FxKind) -> Option<&'static str> {
    match kind {
        FxKind::Opto2a => Some("01"),
        FxKind::Fet76 => Some("03"),
        FxKind::BusVca => Some("02"),
        FxKind::ClassicVca => Some("05"),
        FxKind::ConsoleEq => Some("15"),
        _ => None,
    }
}

pub fn image_bytes(name: &str) -> Option<&'static [u8]> {
    assets::IMAGES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

pub fn unit(id: &str) -> Option<Value> {
    serde_json::from_str(assets::UNITS.iter().find(|(n, _)| *n == id)?.1).ok()
}

/// One face control as the view drives it (the fields the renderer and the interaction use).
#[derive(Clone, Debug)]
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
/// engine value -> face value). Ids not listed are face-only. The AU's parameter ids are the
/// engine parameter indices, so `param` is the AU parameter id directly.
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
        // KA-76LN -> FET 76 (face 0..48 printed, engine dB)
        ("03", "input") => l(idx::fet::INPUT, |v| -30.0 + v / 48.0 * 60.0, |e| (e + 30.0) / 60.0 * 48.0),
        ("03", "output") => l(idx::fet::OUTPUT, |v| -20.0 + v / 48.0 * 70.0, |e| (e + 20.0) / 70.0 * 48.0),
        ("03", "attack") => l(idx::fet::ATTACK, |v| v - 1.0, |e| e + 1.0),
        ("03", "release") => l(idx::fet::RELEASE, |v| v - 1.0, |e| e + 1.0),
        ("03", "ratio") => l(idx::fet::RATIO, |v| idx_of(&[4.0, 8.0, 12.0, 20.0], v), |e| [4.0, 8.0, 12.0, 20.0, 20.0][(e as usize).min(4)]),
        // K-G Comp -> Bus VCA
        ("02", "thr") => l(idx::bus::THRESHOLD, |v| v, |v| v),
        ("02", "mk") => l(idx::bus::MAKEUP, |v| v.min(15.0), |v| v),
        ("02", "att") => l(idx::bus::ATTACK, |v| v.min(5.0), |v| v),
        ("02", "rel") => l(idx::bus::RELEASE, |v| [0.0, 0.0, 1.0, 2.0, 3.0, 4.0][(v as usize).min(5)], |e| [0.0, 2.0, 3.0, 4.0, 5.0][(e as usize).min(4)]),
        ("02", "ratio") => l(idx::bus::RATIO, |v| [0.0, 0.0, 0.0, 1.0, 1.0, 2.0][(v as usize).min(5)], |e| [0.0, 3.0, 5.0][(e as usize).min(2)]),
        ("02", "hpf") => l(idx::bus::SC_HPF, |v| f32::from(u8::from(v > 0.5)), |e| if e > 0.5 { 3.0 } else { 0.0 }),
        // KA-160 -> Classic VCA
        ("05", "thr") => l(idx::dbx::THRESHOLD, |v| -40.0 + v * 60.0, |e| (e + 40.0) / 60.0),
        ("05", "comp") => l(idx::dbx::COMPRESSION, |v| 1.0 + v.powf(2.2) * 19.0, |e| ((e - 1.0) / 19.0).max(0.0).powf(1.0 / 2.2)),
        ("05", "gain") => l(idx::dbx::OUTPUT, |v| v, |v| v),
        _ => None,
    }
}

/// The control whose off state bypasses the insert (an IN / POWER switch).
pub fn bypass_switch(face: &str) -> Option<&'static str> {
    match face {
        "01" | "05" => Some("power"),
        "02" => Some("in"),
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
                        // Knobs/steps draw filmstrip frames: the embedded asset carries the
                        // `strip_` prefix (the view looks it up that way).
                        let key = if c.kind == "knob" || c.kind == "step" {
                            format!("strip_{name}")
                        } else {
                            name.clone()
                        };
                        assert!(assets::IMAGES.iter().any(|(n, _)| *n == key.as_str()), "{id}: {name}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_knob_strip_frame_lands_on_its_angle() {
        assert_eq!(frame(-180.0), (0, 0, 0.0));
        let (x, y, r) = frame(0.0);
        assert_eq!((x, y), ((60 % 16) * 320, (60 / 16) * 320));
        assert!(r.abs() < 1e-3);
    }

    #[test]
    fn each_face_control_with_a_link_names_a_valid_parameter() {
        for (id, _) in assets::UNITS {
            let u = unit(id).unwrap();
            for c in controls(&u) {
                if let Some(l) = link(id, &c.id) {
                    let count = match *id {
                        "01" => prowave_engine::analog::idx::opto::COUNT,
                        "02" => prowave_engine::analog::idx::bus::COUNT,
                        "03" => prowave_engine::analog::idx::fet::COUNT,
                        "05" => prowave_engine::analog::idx::dbx::COUNT,
                        _ => 0,
                    };
                    assert!(l.param < count, "{}/{} -> {}", id, c.id, l.param);
                }
            }
        }
    }
}
