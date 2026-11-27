//! `analog_ab` — the measuring stick for the analog-modelled stock units.
//!
//! Traven is delivering new DSP for the analog units ("same faceplates, new sound"). This tool
//! renders a fixed set of signals through each unit and reports the numbers that
//! `claude/ANALOG-LOGIC-CONVERSION.md` (§0.4) already commits us to, so the new sound arrives
//! as a diff with numbers instead of an argument:
//!
//! 1. **Null depth** between two renders of the same signal: the reference `--against` the
//!    current model, in dB relative to the reference. A clean model must null to ≤ −60 dB.
//! 2. **Gain reduction** per step of a stepped-level signal (−40 → 0 dBFS in 1 dB steps) and of
//!    a 1 kHz burst train, in dB: a saturating model must stay within 0.5 dB of the reference.
//! 3. **Harmonic profile** of a 1 kHz sine at three drives: harmonics 1–5 relative to the
//!    fundamental, in dB: within 3 dB up to the 5th.
//! 4. **Bypass**: the same render with the unit bypassed must be *byte-identical* to the input.
//!    The harness checks that for every unit before it measures anything, so it cannot be
//!    measuring the wrong branch.
//!
//! The units and their configurations (two ratios and two attacks for each compressor that has
//! them, a boost and a cut for each EQ) are listed in [`UNITS`]. Where a unit has no attack
//! control — the Opto 2A's cell, the Classic VCA's fixed 0.3 ms — the config name says so.
//!
//! # How to use it
//!
//! ```text
//! # the checked-in numbers (what the current models sound like)
//! cargo run -p prowave-engine --offline --example analog_ab -- --write-baseline
//!
//! # before the new DSP lands: keep a render to null against later
//! cargo run -p prowave-engine --offline --example analog_ab -- --dump /tmp/analog-before.json
//!
//! # when it lands: current vs reference, nulls, deltas, and the contract's verdicts
//! cargo run -p prowave-engine --offline --example analog_ab -- --against /tmp/analog-before.json
//!
//! # one unit and one signal, as the lead asked
//! cargo run -p prowave-engine --offline --example analog_ab -- --unit fet76 --signal step \
//!     --against /tmp/analog-before.json
//! ```
//!
//! A render dump carries the null probe's audio (a 0.5 s 1 kHz sine at −12 dBFS per config) and
//! every measurement; the checked-in baseline carries only the measurements, so it stays a
//! diffable file. The null probe is fixed and short on purpose: the contract's null test is on
//! the Logic stems, which this tool cannot have, and a fixed probe is what makes two runs
//! comparable.

use prowave_engine::analog::idx;
use prowave_engine::pult_eq::idx as pult_idx;
use prowave_engine::{Fx, FxKind, MAX_FX_PARAMS};
use serde_json::{json, Map, Value};

/// The rate everything is rendered at.
const SR: f64 = 48_000.0;
/// The sine the harmonic profile and the null probe use.
const PROBE_HZ: f64 = 1_000.0;
/// One step of the stepped-level signal, in seconds.
const STEP_SECS: f64 = 0.25;
/// The stepped-level signal spans this range, in 1 dB steps (inclusive).
const STEP_FROM_DB: i32 = -40;
const STEP_TO_DB: i32 = 0;
/// The burst train: 1 kHz at this level, 0.1 s on and 0.1 s off.
const BURST_DB: f64 = -3.0;
const BURST_ON: f64 = 0.1;
const BURST_OFF: f64 = 0.1;
const BURST_COUNT: usize = 20;
/// The three drives of the harmonic test, in dBFS.
const DRIVES_DB: [f64; 3] = [-30.0, -12.0, 0.0];
/// A render is analysed after this much has played, so a compressor has settled.
const SETTLE_SECS: f64 = 0.3;
/// The null probe: this many seconds of the 1 kHz sine at this level.
const PROBE_SECS: f64 = 0.5;
const PROBE_DB: f64 = -12.0;

/// One way a unit is set up: named, with the parameters it changes from the defaults.
struct Config {
    name: &'static str,
    params: &'static [(usize, f32)],
}

/// A unit under test and the configurations that matter for it.
struct Unit {
    /// The name on the command line and in the JSON.
    id: &'static str,
    /// What the app calls it.
    label: &'static str,
    kind: FxKind,
    configs: &'static [Config],
    /// Frequencies the unit's response is measured at: its own bands, so a boost or a cut
    /// shows where it is meant to. Empty for the compressors.
    bands: &'static [f64],
}

/// FET 76: two ratios × two attacks (the release stays at its middle position).
const FET76: &[Config] = &[
    // The FET's threshold is fixed at 0 dBFS: INPUT is what drives it, and OUTPUT takes the
    // make-up back out so the numbers are the compressor's, not the trim's.
    Config {
        name: "ratio4_attack_0.44ms",
        params: &[
            (idx::fet::INPUT, 20.0),
            (idx::fet::OUTPUT, -20.0),
            (idx::fet::RATIO, 0.0),
            (idx::fet::ATTACK, 1.0),
        ],
    },
    Config {
        name: "ratio4_attack_0.04ms",
        params: &[
            (idx::fet::INPUT, 20.0),
            (idx::fet::OUTPUT, -20.0),
            (idx::fet::RATIO, 0.0),
            (idx::fet::ATTACK, 5.0),
        ],
    },
    Config {
        name: "ratio20_attack_0.44ms",
        params: &[
            (idx::fet::INPUT, 20.0),
            (idx::fet::OUTPUT, -20.0),
            (idx::fet::RATIO, 3.0),
            (idx::fet::ATTACK, 1.0),
        ],
    },
    Config {
        name: "ratio20_attack_0.04ms",
        params: &[
            (idx::fet::INPUT, 20.0),
            (idx::fet::OUTPUT, -20.0),
            (idx::fet::RATIO, 3.0),
            (idx::fet::ATTACK, 5.0),
        ],
    },
];

/// Opto 2A: two ratios (the COMP/LIMIT switch). Its attack is the cell's own 10 ms, so there is
/// no second attack to set.
const OPTO2A: &[Config] = &[
    // GAIN at 0 dB: the make-up is the trim's job, and a curve with it in says nothing about
    // the cell's gain reduction.
    Config {
        name: "compress",
        params: &[(idx::opto::MODE, 0.0), (idx::opto::GAIN, 0.0)],
    },
    Config {
        name: "limit",
        params: &[(idx::opto::MODE, 1.0), (idx::opto::GAIN, 0.0)],
    },
];

/// Bus VCA: two ratios × two attacks.
const BUS_VCA: &[Config] = &[
    // Threshold −20 dBFS: the stepped signal runs above it from −20 dB up, so the curve has
    // real gain reduction in it.
    Config {
        name: "ratio2_attack_0.1ms",
        params: &[
            (idx::bus::THRESHOLD, -20.0),
            (idx::bus::RATIO, 0.0),
            (idx::bus::ATTACK, 0.0),
        ],
    },
    Config {
        name: "ratio2_attack_10ms",
        params: &[
            (idx::bus::THRESHOLD, -20.0),
            (idx::bus::RATIO, 0.0),
            (idx::bus::ATTACK, 4.0),
        ],
    },
    Config {
        name: "ratio10_attack_0.1ms",
        params: &[
            (idx::bus::THRESHOLD, -20.0),
            (idx::bus::RATIO, 2.0),
            (idx::bus::ATTACK, 0.0),
        ],
    },
    Config {
        name: "ratio10_attack_10ms",
        params: &[
            (idx::bus::THRESHOLD, -20.0),
            (idx::bus::RATIO, 2.0),
            (idx::bus::ATTACK, 4.0),
        ],
    },
];

/// Classic VCA: two compression ratios. The 160's attack is fixed (0.3 ms) and its release is
/// programme-dependent, so the two configs differ in ratio only.
const CLASSIC_VCA: &[Config] = &[
    Config {
        name: "ratio2",
        params: &[(idx::dbx::THRESHOLD, -30.0), (idx::dbx::COMPRESSION, 2.0)],
    },
    Config {
        name: "ratio10",
        params: &[(idx::dbx::THRESHOLD, -30.0), (idx::dbx::COMPRESSION, 10.0)],
    },
];

/// Console 73: a boost and a cut on all three bands.
const CONSOLE_73: &[Config] = &[
    Config {
        name: "boost",
        params: &[
            (idx::console::LOW_GAIN, 6.0),
            (idx::console::MID_GAIN, 6.0),
            (idx::console::HIGH_GAIN, 6.0),
        ],
    },
    Config {
        name: "cut",
        params: &[
            (idx::console::LOW_GAIN, -6.0),
            (idx::console::MID_GAIN, -6.0),
            (idx::console::HIGH_GAIN, -6.0),
        ],
    },
    // The preamp driven: at its defaults the unit is transparent, so this is the only
    // configuration where its saturator shows (the delivered plug-in's reference is at the
    // defaults, so there is nothing to diff this against yet -- the numbers are ours).
    Config {
        name: "drive_18db",
        params: &[(idx::console::INPUT, 18.0)],
    },
];

/// Graphic 560: a boost and a cut on four bands.
const GRAPHIC_560: &[Config] = &[
    Config {
        name: "boost",
        params: &[
            (2, 6.0), // 125 Hz
            (4, 6.0), // 500 Hz
            (6, 6.0), // 2 kHz
            (8, 6.0), // 8 kHz
        ],
    },
    Config {
        name: "cut",
        params: &[
            (2, -6.0),
            (4, -6.0),
            (6, -6.0),
            (8, -6.0),
        ],
    },
];

/// Pult / Tube EQ: a low and high boost, then a low and high cut (the classic Pultec trick).
const PULT_EQ: &[Config] = &[
    Config {
        name: "boost",
        params: &[(pult_idx::LOW_BOOST, 7.0), (pult_idx::HIGH_BOOST, 7.0)],
    },
    Config {
        name: "cut",
        params: &[(pult_idx::LOW_ATTEN, 7.0), (pult_idx::HIGH_ATTEN, 7.0)],
    },
];

/// The units, in the order the report prints them.
const UNITS: &[Unit] = &[
    Unit {
        id: "fet76",
        label: "FET 76",
        kind: FxKind::Fet76,
        configs: FET76,
        bands: &[],
    },
    Unit {
        id: "opto2a",
        label: "Opto 2A",
        kind: FxKind::Opto2a,
        configs: OPTO2A,
        bands: &[],
    },
    Unit {
        id: "busvca",
        label: "Bus VCA",
        kind: FxKind::BusVca,
        configs: BUS_VCA,
        bands: &[],
    },
    Unit {
        id: "classicvca",
        label: "Classic VCA",
        kind: FxKind::ClassicVca,
        configs: CLASSIC_VCA,
        bands: &[],
    },
    Unit {
        id: "console73",
        label: "Console 73",
        kind: FxKind::ConsoleEq,
        configs: CONSOLE_73,
        bands: &[60.0, 1_600.0, 12_000.0],
    },
    Unit {
        id: "graphic560",
        label: "Graphic 560",
        kind: FxKind::GraphicEq,
        configs: GRAPHIC_560,
        bands: &[125.0, 500.0, 2_000.0, 8_000.0],
    },
    Unit {
        id: "pulteq",
        label: "Tube EQ",
        kind: FxKind::PultEq,
        configs: PULT_EQ,
        bands: &[30.0, 100.0, 8_000.0, 12_000.0],
    },
];

// ------------------------------------------------------------------ signals

/// A sine of `hz` at `dbfs` (peak amplitude) for `secs`.
fn sine(hz: f64, dbfs: f64, secs: f64) -> Vec<f32> {
    let amp = 10f64.powf(dbfs / 20.0);
    let n = (secs * SR).round().max(0.0) as usize;
    (0..n)
        .map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / SR).sin()) as f32)
        .collect()
}

/// The stepped-level signal: −40 → 0 dBFS in 1 dB steps, each [`STEP_SECS`] of 1 kHz sine.
fn steps_in_db() -> Vec<i32> {
    (STEP_FROM_DB..=STEP_TO_DB).collect()
}

fn step_signal() -> Vec<f32> {
    let mut out = Vec::new();
    for db in steps_in_db() {
        out.extend(sine(PROBE_HZ, f64::from(db), STEP_SECS));
    }
    out
}

/// The burst train: 1 kHz at [`BURST_DB`], [`BURST_ON`] on and [`BURST_OFF`] off.
fn burst_signal() -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..BURST_COUNT {
        out.extend(sine(PROBE_HZ, BURST_DB, BURST_ON));
        out.extend(std::iter::repeat_n(0.0f32, (BURST_OFF * SR) as usize));
    }
    out
}

// ------------------------------------------------------------------ measuring

/// One signal through an effect that is already made, so a sequence of signals shares the
/// state the way the reference renderer's single plug-in instance does.
fn render_with(fx: &mut Fx, signal: &[f32]) -> Vec<f32> {
    signal
        .iter()
        .map(|x| {
            let (l, _) = fx.process(*x, *x);
            l
        })
        .collect()
}

/// A render through one unit (or its bypass), mono.
fn render(kind: FxKind, params: [f32; MAX_FX_PARAMS], bypass: bool, signal: &[f32]) -> Vec<f32> {
    let mut fx = Fx::new(kind, params, bypass, SR as f32);
    signal
        .iter()
        .map(|x| {
            let (l, _r) = fx.process(*x, *x);
            l
        })
        .collect()
}

/// The full parameter set: the unit's defaults with `config`'s values put in.
fn params_for(kind: FxKind, config: &Config) -> [f32; MAX_FX_PARAMS] {
    let mut params = [0.0f32; MAX_FX_PARAMS];
    let defaults = kind.defaults();
    params[..defaults.len()].copy_from_slice(&defaults);
    for (i, v) in config.params {
        if *i < params.len() {
            params[*i] = *v;
        }
    }
    params
}

fn rms(x: &[f32]) -> f64 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len() as f64).sqrt()
}

/// Power-relative level in dB (0 dB = full scale RMS 1.0).
fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// The null depth of `current` against `reference`, in dB relative to the reference (a
/// clean model is very negative; two identical renders are −∞, reported as -999).
fn null_db(current: &[f32], reference: &[f32]) -> f64 {
    let n = current.len().min(reference.len());
    if n == 0 {
        return 0.0;
    }
    let diff: Vec<f32> = (0..n).map(|i| current[i] - reference[i]).collect();
    let reference_rms = rms(&reference[..n]);
    if reference_rms <= 0.0 {
        return if rms(&diff) <= 0.0 { -999.0 } else { 0.0 };
    }
    let d = db(rms(&diff) / reference_rms);
    if d.is_finite() {
        d
    } else {
        -999.0
    }
}

/// The RMS of the last `frac` of a stretch.
fn tail_rms(x: &[f32], frac: f64) -> f64 {
    let n = ((x.len() as f64) * frac.clamp(0.01, 1.0)) as usize;
    rms(&x[x.len().saturating_sub(n)..])
}

/// The amplitude of the 1 kHz fundamental and harmonics 2–5, as dB relative to the
/// fundamental, in a Hann-windowed stretch of the render.
fn harmonics(rendered: &[f32]) -> (f64, Vec<f64>) {
    // Analyse the last second (the compressor and the filters are settled by then).
    let n = ((SR) as usize).min(rendered.len());
    let window = &rendered[rendered.len() - n..];
    let mut amps = Vec::new();
    for k in 1..=5 {
        let w = std::f64::consts::TAU * PROBE_HZ * f64::from(k) / SR;
        let mut re = 0.0;
        let mut im = 0.0;
        let mut wsum = 0.0;
        for (i, x) in window.iter().enumerate() {
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            let phase = w * i as f64;
            re += hann * f64::from(*x) * phase.cos();
            im += hann * f64::from(*x) * phase.sin();
            wsum += hann;
        }
        amps.push(2.0 * (re * re + im * im).sqrt() / wsum.max(1e-12));
    }
    let fundamental = amps[0].max(1e-12);
    let rel: Vec<f64> = amps.iter().map(|a| db(a / fundamental)).collect();
    (db(fundamental), rel)
}

/// The gain per step of the stepped-level signal, in dB: output RMS against the same window of
/// the input signal. Negative is gain reduction; for an EQ it is the response at the probe
/// frequency (a boost shows positive).
fn gain_per_step(signal: &[f32], rendered: &[f32]) -> Vec<f64> {
    let per = (STEP_SECS * SR) as usize;
    let n = (STEP_FROM_DB..=STEP_TO_DB).count();
    (0..n)
        .map(|k| {
            let from = k * per;
            let to = (from + per).min(rendered.len()).min(signal.len());
            if from >= to {
                return 0.0;
            }
            let out = tail_rms(&rendered[from..to], 0.2);
            let inp = tail_rms(&signal[from..to], 0.2);
            db(out) - db(inp)
        })
        .collect()
}

/// The gain reduction during the steady part of each burst, in dB.
fn burst_reduction(signal: &[f32], rendered: &[f32]) -> Vec<f64> {
    let on = (BURST_ON * SR) as usize;
    let period = ((BURST_ON + BURST_OFF) * SR) as usize;
    let mut out = Vec::new();
    for k in 0..BURST_COUNT {
        let from = k * period;
        let to = (from + on).min(rendered.len());
        if from >= to {
            break;
        }
        let level = tail_rms(&rendered[from..to], 0.3);
        let inp = tail_rms(&signal[from..to.min(signal.len())], 0.3);
        out.push(db(level) - db(inp));
    }
    out
}

// ------------------------------------------------------------------ one unit

/// Everything the harness measures for one unit and one configuration.
struct Measured {
    config: &'static str,
    /// Fundamental level of the −12 dBFS probe, in dBFS.
    fundamental_dbfs: f64,
    /// Harmonics 1–5 relative to the fundamental, in dB, for each drive.
    harmonics_db: Vec<Vec<f64>>,
    /// Gain reduction per step of the stepped-level signal, in dB.
    gr_db: Vec<f64>,
    /// Gain reduction per burst, in dB.
    burst_gr_db: Vec<f64>,
    /// The level change at each of the unit's own bands, in dB (empty for a compressor).
    response_db: Vec<f64>,
    /// The null probe's render (the −12 dBFS sine), for a later `--against`.
    probe: Vec<f32>,
}

fn measure(unit: &Unit, config: &Config) -> Measured {
    let params = params_for(unit.kind, config);
    // The bypass check first: the harness must be looking at the right branch before any of
    // its numbers mean anything.
    let probe_in = sine(PROBE_HZ, PROBE_DB, PROBE_SECS);
    let bypassed = render(unit.kind, params, true, &probe_in);
    assert_eq!(
        bypassed, probe_in,
        "{}: a bypassed unit is not the input",
        unit.label
    );

    let mut harmonics_db = Vec::new();
    let mut fundamental_dbfs = 0.0;
    for drive in DRIVES_DB {
        let signal = sine(PROBE_HZ, drive, SETTLE_SECS + 1.0);
        let out = render(unit.kind, params, false, &signal);
        let (fundamental, rel) = harmonics(&out);
        if (drive - PROBE_DB).abs() < 0.001 {
            fundamental_dbfs = fundamental;
        }
        harmonics_db.push(rel);
    }
    let steps = step_signal();
    let rendered_steps = render(unit.kind, params, false, &steps);
    let gr_db = gain_per_step(&steps, &rendered_steps);
    let bursts = burst_signal();
    let burst_gr_db = burst_reduction(&bursts, &render(unit.kind, params, false, &bursts));
    // An EQ's boost or cut, where the unit's bands are: a 1 kHz probe says nothing about a
    // Pultec's 30 Hz shelf.
    let response_db = unit
        .bands
        .iter()
        .map(|hz| {
            let probe = sine(*hz, PROBE_DB, SETTLE_SECS + 0.5);
            let out = render(unit.kind, params, false, &probe);
            db(tail_rms(&out, 0.3)) - db(tail_rms(&probe, 0.3))
        })
        .collect();
    let probe = render(unit.kind, params, false, &probe_in);
    Measured {
        config: config.name,
        fundamental_dbfs,
        harmonics_db,
        gr_db,
        burst_gr_db,
        response_db,
        probe,
    }
}

// ------------------------------------------------------------------ json

fn params_json(params: [f32; MAX_FX_PARAMS], kind: FxKind) -> Value {
    let names = kind.params();
    let mut map = Map::new();
    for (i, info) in names.iter().enumerate() {
        map.insert(info.name.to_string(), json!(params[i]));
    }
    Value::Object(map)
}

/// The measurement half of a config, without the probe audio.
fn metrics_json(m: &Measured, unit: &Unit, config: &Config, with_audio: bool) -> Value {
    let mut obj = Map::new();
    obj.insert("config".into(), json!(m.config));
    obj.insert("params".into(), params_json(params_for(unit.kind, config), unit.kind));
    obj.insert("fundamental_dbfs".into(), json!(round(m.fundamental_dbfs)));
    obj.insert(
        "harmonics_db".into(),
        Value::Array(
            m.harmonics_db
                .iter()
                .zip(DRIVES_DB)
                .map(|(h, drive)| {
                    json!({
                        "drive_dbfs": drive,
                        "h1_to_h5_db": h.iter().map(|v| round(*v)).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ),
    );
    obj.insert(
        "gr_db".into(),
        Value::Array(m.gr_db.iter().map(|v| json!(round(*v))).collect()),
    );
    obj.insert(
        "response_db".into(),
        Value::Array(m.response_db.iter().map(|v| json!(round(*v))).collect()),
    );
    obj.insert(
        "burst_gr_db".into(),
        Value::Array(m.burst_gr_db.iter().map(|v| json!(round(*v))).collect()),
    );
    if with_audio {
        // The null probe as it was rendered: a working file, not the checked-in baseline.
        // Full precision, so two runs of the same model null below the contract's −60 dB and
        // a changed model cannot hide behind quantisation.
        let samples: Vec<f32> = m.probe.clone();
        obj.insert("probe".into(), json!(samples));
    }
    Value::Object(obj)
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn units_json(with_audio: bool, unit_filter: Option<&str>) -> Value {
    let mut units = Map::new();
    for unit in UNITS {
        if let Some(want) = unit_filter {
            if unit.id != want {
                continue;
            }
        }
        let mut configs = Map::new();
        for config in unit.configs {
            let measured = measure(unit, config);
            configs.insert(
                config.name.to_string(),
                metrics_json(&measured, unit, config, with_audio),
            );
        }
        units.insert(
            unit.id.to_string(),
            json!({
                "label": unit.label,
                "configs": Value::Object(configs),
            }),
        );
    }
    json!({
        "format": "prowave-analog-ab/1",
        "sample_rate": SR as u32,
        "signals": {
            "step": {"from_dbfs": STEP_FROM_DB, "to_dbfs": STEP_TO_DB, "step_db": 1, "secs_each": STEP_SECS},
            "burst": {"dbfs": BURST_DB, "on_secs": BURST_ON, "off_secs": BURST_OFF, "count": BURST_COUNT},
            "sine": {"hz": PROBE_HZ, "drives_dbfs": DRIVES_DB},
        },
        "probe": {"hz": PROBE_HZ, "dbfs": PROBE_DB, "secs": PROBE_SECS},
        "units": Value::Object(units),
    })
}

// ------------------------------------------------------------------ comparison

/// Compare `current` (this run) with a reference dump: null depth, GR deltas and harmonic
/// deltas, per unit and config, and the contract's verdicts.
fn compare(reference: &Value, unit_filter: Option<&str>, signal: Option<&str>) -> bool {
    let mut ok = true;
    let current = units_json(true, unit_filter);
    let Some(ref_units) = reference["units"].as_object() else {
        eprintln!("the reference has no \"units\"; is it an analog_ab dump?");
        return false;
    };
    println!(
        "{:<10} {:<22} {:>9} {:>8} {:>7} {:>7} {:>7} {:>8}",
        "unit", "config", "null dB", "dH1", "dGR", "dHmax", "dBand", "verdict"
    );
    for unit in UNITS {
        if let Some(want) = unit_filter {
            if unit.id != want {
                continue;
            }
        }
        let Some(ref_configs) = ref_units.get(unit.id).and_then(|u| u["configs"].as_object()) else {
            eprintln!("the reference has no measurements for {}", unit.id);
            ok = false;
            continue;
        };
        let cur_configs = &current["units"][unit.id]["configs"];
        for config in unit.configs {
            let Some(ref_c) = ref_configs.get(config.name) else {
                eprintln!("the reference has no {}/{}", unit.id, config.name);
                ok = false;
                continue;
            };
            let Some(cur_c) = cur_configs.get(config.name) else {
                continue;
            };
            // The null, when the reference carried its probe audio.
            let null = match (cur_c["probe"].as_array(), ref_c["probe"].as_array()) {
                (Some(cur), Some(reference)) => {
                    let cur: Vec<f32> = cur
                        .iter()
                        .filter_map(|v| v.as_f64())
                        .map(|v| v as f32)
                        .collect();
                    let reference: Vec<f32> = reference
                        .iter()
                        .filter_map(|v| v.as_f64())
                        .map(|v| v as f32)
                        .collect();
                    Some(null_db(&cur, &reference))
                }
                _ => None,
            };
            // Harmonic deltas at the loudest drive the two agree on.
            let mut d_h1 = 0.0f64;
            let mut d_hmax = 0.0f64;
            if let (Some(cur), Some(reference)) =
                (cur_c["harmonics_db"].as_array(), ref_c["harmonics_db"].as_array())
            {
                for (cur_drive, ref_drive) in cur.iter().zip(reference) {
                    let cur_h: Vec<f64> = cur_drive["h1_to_h5_db"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
                        .unwrap_or_default();
                    let ref_h: Vec<f64> = ref_drive["h1_to_h5_db"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
                        .unwrap_or_default();
                    for (i, (a, b)) in cur_h.iter().zip(&ref_h).enumerate() {
                        let d = (a - b).abs();
                        if i == 0 {
                            d_h1 = d_h1.max(d);
                        } else {
                            d_hmax = d_hmax.max(d);
                        }
                    }
                }
            }
            // The band response, where the unit has bands.
            let mut d_resp = 0.0f64;
            if let (Some(cur), Some(reference)) =
                (cur_c["response_db"].as_array(), ref_c["response_db"].as_array())
            {
                for (a, b) in cur.iter().zip(reference) {
                    if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
                        d_resp = d_resp.max((a - b).abs());
                    }
                }
            }
            // The GR delta, when the step signal is in scope.
            let mut d_gr = 0.0f64;
            if signal.is_none() || signal == Some("step") {
                if let (Some(cur), Some(reference)) =
                    (cur_c["gr_db"].as_array(), ref_c["gr_db"].as_array())
                {
                    for (a, b) in cur.iter().zip(reference) {
                        if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
                            d_gr = d_gr.max((a - b).abs());
                        }
                    }
                }
            }
            // The contract: a clean model nulls at −60 dB; a saturating one matches GR within
            // 0.5 dB and harmonics within 3 dB.
            let saturating = !matches!(
                unit.kind,
                FxKind::ConsoleEq | FxKind::GraphicEq | FxKind::PultEq
            );
            let mut pass = d_h1 <= 3.0 && d_hmax <= 3.0;
            if saturating {
                pass = pass && d_gr <= 0.5;
            } else {
                // A clean model: the null is the contract, and its bands stay within 0.5 dB.
                pass = pass && d_resp <= 0.5;
                if let Some(n) = null {
                    pass = pass && n <= -60.0;
                }
            }
            ok = ok && pass;
            println!(
                "{:<10} {:<22} {:>9} {:>8} {:>7} {:>7} {:>7} {:>8}",
                unit.id,
                config.name,
                null.map_or("n/a".to_string(), |n| format!("{n:.1}")),
                format!("{d_h1:.2}"),
                format!("{d_gr:.2}"),
                format!("{d_hmax:.2}"),
                format!("{d_resp:.2}"),
                if pass { "pass" } else { "FAIL" }
            );
        }
    }
    ok
}

// ------------------------------------------------------------------ main

fn usage() {
    eprintln!(
        "usage: analog_ab [--unit <id>] [--signal sine|step|burst]\n\
         \x20                [--write-baseline [path]]\n\
         \x20                [--dump <path.json>]\n\
         \x20                [--against <path.json>]\n\
         \x20                [--ref <unit>]   (against audio/stock/analog-ref)\n\
         \x20                [--raw-in <f32>] [--raw-out <f32>] [--set IDX=VALUE]...\n\
         units: {}",
        UNITS
            .iter()
            .map(|u| u.id)
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut unit: Option<String> = None;
    let mut signal: Option<String> = None;
    let mut write_baseline: Option<String> = None;
    let mut dump: Option<String> = None;
    let mut against: Option<String> = None;
    let mut against_ref: Option<String> = None;
    let mut raw_in: Option<String> = None;
    let mut raw_out: Option<String> = None;
    let mut sets: Vec<(usize, f32)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--unit" if i + 1 < args.len() => {
                unit = Some(args[i + 1].clone());
                i += 2;
            }
            "--signal" if i + 1 < args.len() => {
                signal = Some(args[i + 1].clone());
                i += 2;
            }
            "--against" if i + 1 < args.len() => {
                against = Some(args[i + 1].clone());
                i += 2;
            }
            "--ref" if i + 1 < args.len() => {
                against_ref = Some(args[i + 1].clone());
                i += 2;
            }
            "--raw-in" if i + 1 < args.len() => {
                raw_in = Some(args[i + 1].clone());
                i += 2;
            }
            "--raw-out" if i + 1 < args.len() => {
                raw_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--set" if i + 1 < args.len() => {
                let spec = &args[i + 1];
                let (idx, value) = spec
                    .split_once('=')
                    .unwrap_or_else(|| panic!("--set wants IDX=VALUE, got {spec}"));
                sets.push((
                    idx.parse().unwrap_or_else(|_| panic!("--set index: {idx}")),
                    value.parse().unwrap_or_else(|_| panic!("--set value: {value}")),
                ));
                i += 2;
            }
            "--dump" if i + 1 < args.len() => {
                dump = Some(args[i + 1].clone());
                i += 2;
            }
            "--raw-in" if i + 1 < args.len() => {
                raw_in = Some(args[i + 1].clone());
                i += 2;
            }
            "--raw-out" if i + 1 < args.len() => {
                raw_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--set" if i + 1 < args.len() => {
                let spec = &args[i + 1];
                let (index, value) = spec
                    .split_once('=')
                    .unwrap_or_else(|| panic!("--set wants IDX=VALUE, got {spec:?}"));
                sets.push((
                    index.parse().expect("--set index is not a number"),
                    value.parse().expect("--set value is not a number"),
                ));
                i += 2;
            }
            "--write-baseline" => {
                write_baseline = Some(
                    args.get(i + 1)
                        .filter(|a| !a.starts_with("--"))
                        .cloned()
                        .unwrap_or_else(|| {
                            "docs/logic-import/analog-baseline.json".to_string()
                        }),
                );
                i += if args.get(i + 1).is_some_and(|a| !a.starts_with("--")) {
                    2
                } else {
                    1
                };
            }
            "-h" | "--help" => {
                usage();
                return;
            }
            other => {
                eprintln!("unknown argument {other}");
                usage();
                std::process::exit(2);
            }
        }
    }
    if let Some(want) = &signal {
        if !["sine", "step", "burst"].contains(&want.as_str()) {
            eprintln!("unknown signal {want}");
            usage();
            std::process::exit(2);
        }
    }
    if let Some(want) = &unit {
        if !UNITS.iter().any(|u| u.id == want) {
            eprintln!("unknown unit {want}");
            usage();
            std::process::exit(2);
        }
    }
    let unit_filter = unit.as_deref();

    // Raw sample-for-sample mode: `--raw-in`/`--raw-out` are interleaved f32 stereo files and
    // `--set IDX=VALUE` moves a parameter. `stock/compare_units.py` drives this so his plug-in
    // and our unit hear identical audio.
    if let (Some(input), Some(output)) = (raw_in.as_deref(), raw_out.as_deref()) {
        let Some(id) = unit_filter else {
            eprintln!("--raw-in/--raw-out need --unit");
            std::process::exit(2);
        };
        let kind = UNITS.iter().find(|u| u.id == id).expect("validated unit").kind;
        let mut params = kind.defaults();
        for (index, value) in &sets {
            if *index >= params.len() {
                eprintln!("--set index {index} is outside the parameter block");
                std::process::exit(2);
            }
            params[*index] = *value;
        }
        let bytes = std::fs::read(input).expect("read --raw-in");
        if bytes.len() % 8 != 0 {
            eprintln!("--raw-in must be interleaved f32 stereo (a multiple of 8 bytes)");
            std::process::exit(2);
        }
        let mut out = Vec::with_capacity(bytes.len());
        let mut fx = Fx::new(kind, params, false, SR as f32);
        for frame in bytes.chunks_exact(8) {
            let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
            let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
            let (l, r) = fx.process(l, r);
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(output, out).expect("write --raw-out");
        return;
    }

    let wrote_baseline = write_baseline.is_some();
    let wrote_dump = dump.is_some();
    if let Some(path) = write_baseline {
        let json = units_json(false, unit_filter);
        if let Some(dir) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(&json).expect("the measurements serialise");
        std::fs::write(&path, text).expect("the baseline is written");
        println!("baseline written to {path}");
    }
    if let Some(path) = dump {
        let json = units_json(true, unit_filter);
        let text = serde_json::to_string_pretty(&json).expect("the measurements serialise");
        std::fs::write(&path, text).expect("the dump is written");
        println!("render dump written to {path}");
    }
    // Raw mode: process interleaved f32 stereo through one unit, for the strict
    // sample-for-sample comparison (`audio/stock/compare_units.py`).
    if raw_in.is_some() || raw_out.is_some() {
        let (Some(in_path), Some(out_path)) = (raw_in.as_ref(), raw_out.as_ref()) else {
            eprintln!("raw mode needs both --raw-in and --raw-out");
            std::process::exit(2);
        };
        let Some(id) = unit.as_deref() else {
            eprintln!("raw mode needs --unit");
            std::process::exit(2);
        };
        let Some(u) = UNITS.iter().find(|u| u.id == id) else {
            eprintln!("unknown unit {id}");
            std::process::exit(2);
        };
        let bytes = std::fs::read(in_path).unwrap_or_else(|e| panic!("{in_path}: {e}"));
        if bytes.len() % 8 != 0 {
            eprintln!("{in_path}: not interleaved stereo f32 (length {})", bytes.len());
            std::process::exit(2);
        }
        let mut params = u.kind.defaults();
        for (idx, value) in &sets {
            if let Some(info) = u.kind.params().get(*idx) {
                params[*idx] = value.clamp(info.min, info.max);
            }
        }
        let mut fx = Fx::new(u.kind, u.kind.clamp_params(params), false, SR as f32);
        let mut out = Vec::with_capacity(bytes.len());
        for frame in bytes.as_chunks::<8>().0 {
            let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
            let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
            let (ol, or) = fx.process(l, r);
            out.extend_from_slice(&ol.to_le_bytes());
            out.extend_from_slice(&or.to_le_bytes());
        }
        std::fs::write(out_path, out).unwrap_or_else(|e| panic!("{out_path}: {e}"));
        return;
    }
    if let Some(unit_id) = against_ref {
        let ok = compare_reference(&unit_id);
        if !ok {
            std::process::exit(1);
        }
        return;
    }
    if let Some(path) = against {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("cannot read {path}: {e}");
                std::process::exit(1);
            }
        };
        let reference: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{path} is not analog_ab JSON: {e}");
                std::process::exit(1);
            }
        };
        let ok = compare(&reference, unit_filter, signal.as_deref());
        if !ok {
            println!("\nthe new sound does not meet the contract");
            std::process::exit(1);
        }
        println!("\nthe new sound meets the contract");
        return;
    }
    if wrote_baseline || wrote_dump {
        return;
    }
    // No mode given: print what the harness measures, so it is useful on its own.
    println!(
        "{:<10} {:<22} {:>10} {:>10} {:>8} {:>8} {:>10}",
        "unit", "config", "band1 dB", "GR@0dB", "H3@-12", "H5@-12", "fund dBFS"
    );
    for u in UNITS {
        if let Some(want) = unit_filter {
            if u.id != want {
                continue;
            }
        }
        for config in u.configs {
            let m = measure(u, config);
            let at = |db: i32| {
                let idx = (db - STEP_FROM_DB) as usize;
                m.gr_db.get(idx).copied().unwrap_or(0.0)
            };
            let drive = 1; // the −12 dBFS drive
            let h = &m.harmonics_db[drive];
            let band1 = u
                .bands
                .first()
                .and_then(|hz| {
                    m.response_db
                        .get(u.bands.iter().position(|b| b == hz).unwrap_or(0))
                        .map(|v| format!("{v:+.2}"))
                })
                .unwrap_or_else(|| "—".to_string());
            println!(
                "{:<10} {:<22} {:>10} {:>10} {:>8} {:>8} {:>10}",
                u.id,
                config.name,
                band1,
                format!("{:+.2}", at(0)),
                format!("{:+.2}", h.get(2).copied().unwrap_or(0.0)),
                format!("{:+.2}", h.get(4).copied().unwrap_or(0.0)),
                format!("{:.2}", m.fundamental_dbfs)
            );
        }
    }
}

// ------------------------------------------------------------------ against the delivered plug-ins
//
// `audio/stock/render_ref.py` renders the same four signals through the installed NullLab
// plug-ins and writes `audio/stock/analog-ref/<unit>/measurements.json` plus the output WAVs.
// This mode renders our unit through *those* signals with *those* settings and prints the
// deltas, so a port is judged by his numbers rather than by our own baseline.

/// The reference tree: `POWAVE_ANALOG_REF`, else `../audio/stock/analog-ref` from the repo.
fn ref_root() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("POWAVE_ANALOG_REF") {
        return std::path::PathBuf::from(dir);
    }
    std::path::PathBuf::from("../audio/stock/analog-ref")
}

/// Harmonic amplitudes below this (dB re the fundamental) are the numerical floor, not sound:
/// a clean linear unit's H2/H4 sit at −180…−240 dB, where a 3 dB tolerance compares two
/// rounding errors. Both sides below the floor is "absent"; one side below and one above is a
/// real difference and still fails.
const HARMONIC_FLOOR_DB: f64 = -120.0;

/// The reference signals' levels, as `render_ref.py` uses them.
const REF_LEVELS_DB: [i32; 9] = [-40, -36, -30, -24, -18, -12, -6, -3, 0];
/// One step is this long, and there is a gap this long after it.
const REF_STEP_SECS: f64 = 0.5;
const REF_GAP_SECS: f64 = 0.1;
/// The sines are this long, and the gain reduction is read from the last 200 ms of each step.
const REF_SINE_SECS: f64 = 2.0;

/// The stepped signal exactly as `render_ref.py` makes it: 1 kHz steps with gaps, so one step's
/// release does not pollute the next measurement.
fn ref_step_signal() -> Vec<f32> {
    let mut out = Vec::new();
    for db in REF_LEVELS_DB {
        out.extend(sine(PROBE_HZ, f64::from(db), REF_STEP_SECS));
        out.extend(std::iter::repeat_n(0.0f32, (REF_GAP_SECS * SR) as usize));
    }
    out
}

/// The gain reduction per step of the reference signal: input RMS minus output RMS over each
/// step's last 200 ms, which is what `measure_steps` in `render_ref.py` does.
fn ref_step_gr(signal: &[f32], rendered: &[f32]) -> Vec<f64> {
    let step = (REF_STEP_SECS * SR) as usize;
    let gap = (REF_GAP_SECS * SR) as usize;
    let window = (0.2 * SR) as usize;
    REF_LEVELS_DB
        .iter()
        .enumerate()
        .map(|(k, _)| {
            let begin = k * (step + gap);
            let w0 = begin + step - window;
            let w1 = begin + step;
            if w1 > rendered.len() || w1 > signal.len() {
                return 0.0;
            }
            db(rms(&signal[w0..w1])) - db(rms(&rendered[w0..w1]))
        })
        .collect()
}

/// The amplitude of the DFT at `hz` over a Hann-windowed stretch, and the largest of the seven
/// bins around it (`render_ref.py` takes `max` over ±3 bins to tolerate window leakage).
fn dft_band_max(x: &[f32], hz: f64) -> f64 {
    let n = x.len();
    if n == 0 {
        return 0.0;
    }
    let bin = SR / n as f64;
    let mut best = 0.0f64;
    for k in -3..=3 {
        let f = hz + k as f64 * bin;
        let w = std::f64::consts::TAU * f / SR;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            re += hann * f64::from(*v) * (w * i as f64).cos();
            im += hann * f64::from(*v) * (w * i as f64).sin();
        }
        best = best.max(re.hypot(im));
    }
    best
}

/// The harmonic profile exactly as `harmonic_profile` in `render_ref.py` computes it: harmonics
/// 1–5 relative to the fundamental, each the band maximum, over the whole render.
fn ref_harmonics(x: &[f32]) -> Vec<f64> {
    let amps: Vec<f64> = (1..=5).map(|k| dft_band_max(x, PROBE_HZ * f64::from(k))).collect();
    let fundamental = amps[0].max(1e-12);
    amps.iter().map(|a| db(a / fundamental)).collect()
}

/// The parameter setup that corresponds to the delivered plug-in's defaults, which is what the
/// reference renders were made at (its `measurements.json` records them as normalised values).
/// The attack and release steps are the nearest of our seven to his continuous defaults
/// (0.12 ms and 300 ms).
fn reference_params(unit: &str) -> Option<[f32; MAX_FX_PARAMS]> {
    let (kind, set): (FxKind, &[(usize, f32)]) = match unit {
        "fet_76" => (
            FxKind::Fet76,
            &[
                (idx::fet::INPUT, 0.0),
                (idx::fet::OUTPUT, 0.0),
                (idx::fet::RATIO, 0.0),
                (idx::fet::ATTACK, 3.0),  // 0.13 ms, his default is 0.12
                (idx::fet::RELEASE, 2.0), // 285 ms, his default is 300
            ],
        ),
        // The units not ported yet are measured with their panel defaults.
        "opto_2a" => (
            FxKind::Opto2a,
            &[
                // His defaults: Peak Reduction 0, Gain 0, Compress. At these settings only the
                // tube stage colours the sound, which is what the reference measures.
                (idx::opto::PEAK_REDUCTION, 0.0),
                (idx::opto::GAIN, 0.0),
                (idx::opto::MODE, 0.0),
                (idx::opto::INPUT, 0.0),
            ],
        ),
        "bus_comp" => (
            FxKind::BusVca,
            &[
                // His defaults, decoded: threshold -10 dB, 4:1, attack 10 ms (step 4),
                // release 0.3 s (step 1), auto off, makeup 0, sidechain HPF off, mix 100 %,
                // link 100 %. Our unit has no Mix or Link control: 100 % of each is what the
                // DSP does, so his defaults are what our port does.
                (idx::bus::THRESHOLD, -10.0),
                (idx::bus::RATIO, 1.0),
                (idx::bus::ATTACK, 4.0),
                (idx::bus::RELEASE, 1.0),
                (idx::bus::MAKEUP, 0.0),
                (idx::bus::SC_HPF, 0.0),
            ],
        ),
        "classic_vca" => (
            FxKind::ClassicVca,
            &[
                // His defaults, decoded from the normalised values in measurements.json:
                // threshold -20 dB, compression 75 % (4:1), output 0 dB, attack 1 ms,
                // colour off, fully linked.
                (idx::dbx::THRESHOLD, -20.0),
                (idx::dbx::COMPRESSION, 4.0),
                (idx::dbx::OUTPUT, 0.0),
                (idx::dbx::OVEREASY, 0.0),
                (idx::dbx::STEREO, 1.0),
            ],
        ),
        "console_pre" => (
            FxKind::ConsoleEq,
            &[
                // His defaults: input gain 0, the three bands at 0 dB, 1.6 kHz mid, high-pass
                // off, output trim 0, auto gain off. Our low band is a *stepped* corner
                // (off/35/60/110/220 Hz) where his is fixed at 80 Hz; with the gain at 0 dB it
                // is irrelevant, so the nearest step (60 Hz) is used.
                (idx::console::INPUT, 0.0),
                (idx::console::LOW_FREQ, 2.0),
                (idx::console::LOW_GAIN, 0.0),
                (idx::console::MID_FREQ, 2.0),
                (idx::console::MID_GAIN, 0.0),
                (idx::console::HIGH_GAIN, 0.0),
                (idx::console::HIGH_PASS, 0.0),
                (idx::console::EQ_IN, 1.0),
                (idx::console::PHASE, 0.0),
                (idx::console::OUTPUT, 0.0),
                (idx::console::LOW_SHAPE, 0.0),
            ],
        ),
        "tube_eq" => (FxKind::PultEq, &[]),
        // The delivered Graphic EQ is numerically transparent at its defaults; the non-zero
        // settings (one band at a time) are compared with `stock/compare_graphic.py` and
        // `stock/compare_units.py --set`, not with these four default renders.
        "graphic_eq" => (FxKind::GraphicEq, &[]),
        _ => return None,
    };
    let mut params = kind.defaults();
    for (i, v) in set {
        params[*i] = *v;
    }
    Some(params)
}

/// `--ref <unit>`: our unit against the delivered plug-in's own renders.
fn compare_reference(unit: &str) -> bool {
    let Some(params) = reference_params(unit) else {
        eprintln!("no reference setup for {unit}");
        return false;
    };
    // The reference tree names the units as his plug-in folders do (`fet_76`).
    let our_id = match unit {
        "fet_76" => "fet76",
        "opto_2a" => "opto2a",
        "bus_comp" => "busvca",
        "classic_vca" => "classicvca",
        "console_pre" => "console73",
        "graphic_eq" => "graphic560",
        "tube_eq" => "pulteq",
        other => other,
    };
    let Some(kind) = UNITS.iter().find(|u| u.id == our_id).map(|u| u.kind) else {
        eprintln!("unknown unit {unit}");
        return false;
    };
    let dir = ref_root().join(unit);
    let path = dir.join("measurements.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("cannot read {}", path.display());
        return false;
    };
    let Ok(reference) = serde_json::from_str::<Value>(&text) else {
        eprintln!("{} is not JSON", path.display());
        return false;
    };
    // The same signals in the same order on ONE instance, as `render_ref.py` reuses one
    // plug-in across the four renders: a compressor's state from the step signal is still
    // there when the first sine starts, and that is part of the numbers he measured.
    // `noise_-18` cannot be reproduced (numpy's RNG), so it is skipped.
    let mut fx = Fx::new(kind, params, false, SR as f32);
    let step_in = ref_step_signal();
    let step_out = render_with(&mut fx, &step_in);
    let sine_12_in = sine(PROBE_HZ, -12.0, REF_SINE_SECS);
    let sine_12_out = render_with(&mut fx, &sine_12_in);
    let sine_3_in = sine(PROBE_HZ, -3.0, REF_SINE_SECS);
    let sine_3_out = render_with(&mut fx, &sine_3_in);
    let mut bypass_fx = Fx::new(kind, params, true, SR as f32);
    let bypass = render_with(&mut bypass_fx, &sine_12_in);
    let bypass_exact = bypass == sine_12_in;

    let mut ok = bypass_exact;
    println!("{unit}: our unit against the delivered plug-in's renders ({})", path.display());
    println!(
        "bypass: {}",
        if bypass_exact {
            "byte-identical to the input"
        } else {
            "NOT the input"
        }
    );
    // Gain reduction per step.
    let our_gr = ref_step_gr(&step_in, &step_out);
    println!("\n  step           ref GR   ours   delta");
    for (k, level) in REF_LEVELS_DB.iter().enumerate() {
        let want = reference["signals"]["step"]["steps"]
            .as_array()
            .and_then(|a| a.iter().find(|s| s["in_db"].as_i64() == Some(i64::from(*level))))
            .and_then(|s| s["gr_db"].as_f64())
            .unwrap_or(0.0);
        let got = our_gr[k];
        let d = (got - want).abs();
        if d > 0.5 {
            ok = false;
        }
        println!(
            "  {level:>4} dBFS  {want:>8.2} {got:>7.2} {d:>7.2}{}",
            if d > 0.5 { "  FAIL" } else { "" }
        );
    }
    // Harmonics on the two sines.
    for (name, r_out) in [("sine_-12", &sine_12_out), ("sine_-3", &sine_3_out)] {
        let ours = ref_harmonics(r_out);
        println!("\n  {name}: harmonics rel. fundamental (dB)");
        for (k, harmonic) in ["h1", "h2", "h3", "h4", "h5"].iter().enumerate() {
            let want = reference["signals"][name]["harmonics_db"][harmonic]
                .as_f64()
                .unwrap_or(0.0);
            let got = ours[k];
            let d = (got - want).abs();
            let absent = want < HARMONIC_FLOOR_DB && got < HARMONIC_FLOOR_DB;
            let fail = k > 0 && !absent && d > 3.0;
            if fail {
                ok = false;
            }
            println!(
                "  {harmonic:<3} ref {want:>8.2}  ours {got:>8.2}  delta {d:>6.2}{}",
                if absent {
                    "  (both at the floor)"
                } else if fail {
                    "  FAIL"
                } else {
                    ""
                }
            );
        }
    }
    // Level at the two sines.
    for (name, input, rendered) in [
        ("sine_-12", &sine_12_in, &sine_12_out),
        ("sine_-3", &sine_3_in, &sine_3_out),
        ("step", &step_in, &step_out),
    ] {
        let want_in = reference["signals"][name]["in_rms_db"].as_f64().unwrap_or(0.0);
        let want_out = reference["signals"][name]["out_rms_db"].as_f64().unwrap_or(0.0);
        let (got_in, got_out) = (db(rms(input)), db(rms(rendered)));
        println!(
            "\n  {name:<8} ref in {want_in:>7.2} out {want_out:>7.2} (GR {:>5.2}) | ours in {got_in:>7.2} out {got_out:>7.2} (GR {:>5.2})",
            want_in - want_out,
            got_in - got_out
        );
    }
    println!(
        "\n{unit}: {}",
        if ok {
            "inside the contract (GR 0.5 dB per step, harmonics 3 dB to the 5th)"
        } else {
            "OUTSIDE the contract"
        }
    );
    ok
}
