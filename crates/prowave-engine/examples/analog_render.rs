//! Renders one analog unit over a raw stereo f32 file, for the capture-fit loop
//! (docs/kardeaa's DeepSeek brief A.7: run each config's output, fit the constants).
//!
//! `cargo run --release -p prowave-engine --example analog_render -- <unit> <in.f32> <out.f32>
//!  [<param-index>=<value> ...]`
//!
//! - `unit`: `fet` | `opto` | `bus` | `dbx` (FET 76, Opto 2A, Bus VCA, Classic VCA).
//! - `in.f32`/`out.f32`: raw little-endian f32, stereo interleaved (L R L R ...), any length.
//! - `param=value` overrides the unit's default parameters (natural units, as `FxKind::params`
//!   lists them). Without overrides the unit runs at its defaults.
//! - It also writes `<out>.gr.f32`, one f32 per sample: the unit's gain reduction in dB
//!   (positive), so attack and release can be measured sample-exactly.
//! - `<out>.gr` prints one line of the mean CPU share of a mono instance (real time per audio
//!   second) to stderr, measured over the render.

use prowave_engine::{Fx, FxKind, MAX_FX_PARAMS};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (unit, input, output) = (&args[0], &args[1], &args[2]);
    let kind = match unit.as_str() {
        "fet" => FxKind::Fet76,
        "opto" => FxKind::Opto2a,
        "bus" => FxKind::BusVca,
        "dbx" => FxKind::ClassicVca,
        "console" => FxKind::ConsoleEq,
        "pult" => FxKind::PultEq,
        other => {
            eprintln!("unit {other}: one of fet | opto | bus | dbx | console | pult");
            std::process::exit(2);
        }
    };
    let sr = 48_000.0f32;
    let mut params = kind.defaults();
    for arg in &args[3..] {
        if let Some((k, v)) = arg.split_once('=') {
            if let (Ok(k), Ok(v)) = (k.parse::<usize>(), v.parse::<f32>()) {
                if k < MAX_FX_PARAMS {
                    params[k] = v;
                }
            }
        }
    }
    let bytes = match std::fs::read(input) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("read {input}: {e}");
            std::process::exit(1);
        }
    };
    let n = bytes.len() / 4;
    let samples: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    if n % 2 != 0 {
        eprintln!("{input}: odd sample count, expected interleaved stereo");
        std::process::exit(1);
    }
    let mut fx = Fx::new(kind, params, false, sr);
    let latency = fx.latency_samples();
    eprintln!("latency samples: {latency}");
    let mut out = Vec::with_capacity(n);
    let mut gr = Vec::with_capacity(n / 2);
    let started = Instant::now();
    for pair in samples.chunks_exact(2) {
        let (l, r) = fx.process(pair[0], pair[1]);
        out.push(l);
        out.push(r);
        gr.push(fx.reduction_db());
    }
    let elapsed = started.elapsed().as_secs_f64();
    let audio_secs = (n / 2) as f64 / f64::from(sr as u32);
    eprintln!("cpu share of one mono instance: {:.4}", elapsed / audio_secs.max(1e-9));
    // The unit's own latency leaves with the export, as Logic's offline bounce compensates:
    // dropping it aligns the output sample-for-sample with the input.
    out.drain(..(latency * 2).min(out.len()));
    gr.drain(..latency.min(gr.len()));
    let bytes: Vec<u8> = out.iter().flat_map(|v| v.to_le_bytes()).collect();
    if let Err(e) = std::fs::write(output, bytes) {
        eprintln!("write {output}: {e}");
        std::process::exit(1);
    }
    let gr_bytes: Vec<u8> = gr.iter().flat_map(|v| v.to_le_bytes()).collect();
    if let Err(e) = std::fs::write(format!("{output}.gr.f32"), gr_bytes) {
        eprintln!("write {output}.gr.f32: {e}");
    }
}
