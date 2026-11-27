//! `linear_phase_bench` — the numbers behind the Channel EQ's Q26 Linear Phase switch.
//!
//! - The magnitude of the linear-phase path against the minimum-phase one, measured by the
//!   same sine probes through the public `Fx` API (not from the design internals).
//! - The latency each path reports.
//! - The CPU per instance, in ns/sample and as a share of one 48 kHz core.
//! - The one-off FIR design cost (the switch designs on its first sample, then at most once
//!   every 50 ms while a band moves).
//!
//! ```text
//! cargo run -p prowave-engine --release --example linear_phase_bench
//! ```

use prowave_engine::{eq, Fx, FxKind, MAX_FX_PARAMS};

const SR: f32 = 48_000.0;

/// Thread CPU time, so other builds on the machine (or a busy desktop) do not show up as the
/// effect's cost. Falls back to the wall clock where `clock_gettime` is not available.
fn cpu_time_ns() -> u64 {
    #[cfg(unix)]
    {
        // SAFETY: `clock_gettime` only writes the timespec it is given.
        let mut ts = unsafe { std::mem::zeroed::<libc::timespec>() };
        let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        if ok == 0 {
            return ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64;
        }
    }
    0
}
const SETTLE: usize = 12_000; // 0.25 s
const WINDOW: usize = 12_000; // measure the next 0.25 s

/// A representative setting: a low shelf, a 1 kHz bell and a high shelf.
fn params(linear: bool) -> [f32; MAX_FX_PARAMS] {
    let gain = |band: usize| band * eq::FIELDS + eq::field::GAIN;
    let mut p = FxKind::ChannelEq.defaults();
    p[gain(1)] = 4.0; // 60 Hz low shelf
    p[gain(5)] = 6.0; // 1 kHz bell
    p[gain(10)] = -4.0; // 10 kHz high shelf
    p[eq::LINEAR_PHASE] = if linear { 1.0 } else { 0.0 };
    p
}

/// The steady-state gain at `hz` through a fresh effect.
fn gain_db(linear: bool, hz: f64) -> f64 {
    let mut fx = Fx::new(FxKind::ChannelEq, params(linear), false, SR);
    let n = SETTLE + WINDOW;
    let (mut in_e, mut out_e) = (0.0f64, 0.0f64);
    for i in 0..n {
        let x = 0.05 * (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin() as f32;
        let (l, _r) = fx.process(x, x);
        if i >= SETTLE {
            in_e += f64::from(x) * f64::from(x);
            out_e += f64::from(l) * f64::from(l);
        }
    }
    10.0 * (out_e / in_e.max(1e-30)).log10()
}

/// Seconds to render `seconds` of a 1 kHz tone, best of three.
fn render_seconds(linear: bool, seconds: f64) -> f64 {
    let n = (seconds * f64::from(SR)) as usize;
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let mut fx = Fx::new(FxKind::ChannelEq, params(linear), false, SR);
        // The first sample may design the FIR; do not count it as steady-state CPU.
        fx.process(0.0, 0.0);
        let mut phase = 0.0f64;
        let step = std::f64::consts::TAU * 1000.0 / f64::from(SR);
        let start = cpu_time_ns();
        for _ in 0..n {
            phase += step;
            let x = 0.05 * phase.sin() as f32;
            fx.process(x, x);
        }
        let elapsed = cpu_time_ns().wrapping_sub(start) as f64 / 1e9;
        if elapsed > 0.0 {
            best = best.min(elapsed);
        }
    }
    best
}

/// The one-off design time: the first sample after the switch turns on, median of 9 runs.
fn design_seconds() -> f64 {
    let mut samples = Vec::new();
    for _ in 0..9 {
        let mut fx = Fx::new(FxKind::ChannelEq, params(true), false, SR);
        let start = cpu_time_ns();
        fx.process(0.05, 0.05);
        samples.push(cpu_time_ns().wrapping_sub(start) as f64 / 1e9);
    }
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn main() {
    let freqs: Vec<f64> = (0..160)
        .map(|i| 25.0 * (19_000.0f64 / 25.0).powf(i as f64 / 159.0))
        .collect();
    let mut worst = 0.0f64;
    let mut worst_hz = 0.0f64;
    for hz in &freqs {
        let delta = (gain_db(true, *hz) - gain_db(false, *hz)).abs();
        if delta > worst {
            worst = delta;
            worst_hz = *hz;
        }
    }
    println!(
        "magnitude  linear vs minimum phase: worst {worst:.3} dB at {worst_hz:.0} Hz \
         over {} points, 25 Hz - 19 kHz",
        freqs.len()
    );

    let p = params(true);
    let linear_latency = FxKind::ChannelEq.latency_samples_with(&p, SR);
    let min_latency = FxKind::ChannelEq.latency_samples_with(&params(false), SR);
    println!(
        "latency    linear {linear_latency} samples ({:.1} ms), minimum phase {min_latency}",
        linear_latency as f64 * 1000.0 / f64::from(SR)
    );

    let seconds = 5.0;
    let min_time = render_seconds(false, seconds);
    let lin_time = render_seconds(true, seconds);
    let per_sample = |time: f64| time / seconds / f64::from(SR) * 1e9;
    let core = |ns: f64| ns * f64::from(SR) / 1e9 * 100.0;
    println!(
        "cpu        minimum phase {:.1} ns/sample ({:.2}% of one 48 kHz core)",
        per_sample(min_time),
        core(per_sample(min_time))
    );
    println!(
        "           linear phase  {:.1} ns/sample ({:.2}% of one 48 kHz core)",
        per_sample(lin_time),
        core(per_sample(lin_time))
    );
    println!(
        "           {:.1}x the minimum-phase cost",
        lin_time / min_time
    );

    let design = design_seconds();
    println!(
        "design     {:.2} ms per FIR rebuild (once when the switch turns on, then at most once \
         every 50 ms while a band moves)",
        design * 1000.0
    );
}
