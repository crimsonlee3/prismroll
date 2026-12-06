//! CPU per callback for the live-track / background-track measurements (perf step 1).
//!
//! Headless: renders an arrangement offline through [`EngineCore::process`], exactly the way the
//! audio callback does, and reports the CPU time each callback took as a share of the real-time
//! budget. Thread CPU time is used, not wall time, so a compile on another core of this machine
//! cannot show up as DSP cost (the compiler-agnostic `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`;
//! on a system without it the wall clock is used instead — see `cpu_time_ns`).
//!
//! Same program measures both sides of the change in one run:
//!
//!   `cargo run --release -p prowave-engine --example live_track_bench`
//!   `cargo run --release -p prowave-engine --example live_track_bench -- --frames 512`
//!
//! * **before** — every track's hosted plug-ins run at `PLUGIN_BLOCK` (1024 frames): the old
//!   path. A hosted chain's work lands in one callback out of every 1024/frames, so the average
//!   load looks fine while the worst callback is many times the budget (dropouts).
//! * **after** — the track under the playhead runs its hosted plug-ins at the device callback
//!   size (the live-track buffer); every other track keeps `PLUGIN_BLOCK`.
//!
//! Scenarios:
//!   `stock_heavy`       one track, a five-slot stock vocal chain (2× 12-band EQ, 2× 4x
//!                       oversampled compressor, Space Designer reverb)
//!   `stock_heavy_21`    the same plus 20 light tracks (a sine voice each)
//!   `hosted_heavy`      one track, a synthetic hosted plug-in costing 8 ms of CPU per
//!                       1024-frame block (~38% of a core; 300% of one 128-frame callback
//!                       when it lands)
//!   `hosted_heavy_21`   the same plus 20 light tracks
//!   `hosted_cheap_21`   a cheap synthetic hosted plug-in (20 us per call + 0.06 us per sample,
//!                       about 0.6 ms per 1024-frame block) plus 20 light tracks: what small
//!                       blocks cost when the per-call overhead is a larger share
//!   `stock_light_21`    no hosted plug-ins at all: the scheduling must not change anything
use prowave_engine::{
    eq, BlockEffect, Chain, Command, EngineCore, Fx, FxKind, NoteEvent, Shared, Song, SynthPatch,
    TempoMap, TrackMix, Wave, LIVE_TRACK_WORDS, MAX_FX_PARAMS,
};
use std::sync::Arc;

const SR: u32 = 48_000;
const SECONDS: usize = 10;
const LIGHT_TRACKS: usize = 20;
/// The light tracks: a plain sine, a voice each.
const LIGHT_PITCH: u8 = 48;

/// `CLOCK_THREAD_CPUTIME_ID` and `clock_gettime` are portable through libc on the platforms this
/// bench runs on; elsewhere fall back to the wall clock (noisier, still correct).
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

/// A hosted plug-in of known weight: `per_sample_us` of work per sample plus `overhead_us` per
/// call (the per-block cost a real plug-in pays in parameter flushes, buffer conversion and its
/// own setup). Stands in for a third-party chain. The work is done in a loop over cached memory
/// so the optimiser cannot delete it; time is read from the thread CPU clock, so the burn is an
/// exact CPU cost and preemption during the burn does not change it.
struct Hosted {
    per_sample_us: f64,
    overhead_us: f64,
    scratch: [f32; 1024],
}

impl Hosted {
    /// Spends `us` of thread CPU time in a loop that also touches `self.scratch`.
    fn burn(&mut self, us: f64) {
        if us <= 0.0 {
            return;
        }
        let start = cpu_time_ns();
        let target = (us * 1000.0) as u64;
        let mut iters = 0u64;
        while cpu_time_ns().wrapping_sub(start) < target {
            for s in self.scratch.iter_mut() {
                *s = s.mul_add(1.000_000_1, 0.5);
            }
            iters = iters.wrapping_add(1);
            if iters == u64::MAX / 2 {
                break;
            }
        }
    }
}

impl BlockEffect for Hosted {
    fn set_param(&mut self, _index: usize, _norm: f32) {}
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        self.burn(self.overhead_us + self.per_sample_us * in_l.len() as f64);
        // Copy the sound through (the burn already touched the plug-in's own memory).
        let n = out_l.len().min(out_r.len()).min(in_l.len());
        out_l[..n].copy_from_slice(&in_l[..n]);
        out_r[..n].copy_from_slice(&in_r[..n]);
    }
    fn reset(&mut self) {}
}

fn heavy_chain() -> Box<Chain> {
    let sr = SR as f32;
    let mut fx = Vec::new();
    for _ in 0..2 {
        fx.push(Fx::new(FxKind::ChannelEq, eq::defaults(), false, sr));
    }
    let mut comp = FxKind::Compressor.defaults();
    comp[5] = 2.0; // Oversampling: 4x
    for _ in 0..2 {
        fx.push(Fx::new(FxKind::Compressor, comp, false, sr));
    }
    fx.push(Fx::new(
        FxKind::Reverb,
        FxKind::Reverb.defaults(),
        false,
        sr,
    ));
    Box::new(Chain::new(fx))
}

fn hosted_chain(per_sample_us: f64, overhead_us: f64) -> Box<Chain> {
    let mut fx = Fx::new(FxKind::Plugin, [0.0; MAX_FX_PARAMS], false, SR as f32);
    fx.set_plugin(Box::new(Hosted {
        per_sample_us,
        overhead_us,
        scratch: [0.0; 1024],
    }));
    Box::new(Chain::new(vec![fx]))
}

fn live_mask(track: usize) -> [u64; LIVE_TRACK_WORDS] {
    let mut mask = [0u64; LIVE_TRACK_WORDS];
    mask[track / 64] |= 1u64 << (track % 64);
    mask
}

/// A project of `tracks` instrument tracks with a note on each; track 0 gets `chain`.
fn rig(tracks: usize, chain: Box<Chain>) -> (EngineCore, rtrb::Producer<Command>) {
    let (tx, rx) = rtrb::RingBuffer::new(4096);
    let (gtx, _grx) = rtrb::RingBuffer::new(64);
    let core = EngineCore::new(SR, rx, gtx, Arc::new(Shared::new()));
    let mut notes = Vec::new();
    // The bench interleaves several runs on one engine (before/after, rep by rep), so the note
    // timeline covers all of them.
    let note_seconds = SECONDS * 8;
    for t in 0..tracks {
        for i in 0..(note_seconds * 4) {
            notes.push(NoteEvent {
                start_beat: i as f64 * 0.5,
                end_beat: i as f64 * 0.5 + 1.5,
                pitch: LIGHT_PITCH + (t * 5 + i) as u8 % 24,
                vel: 90,
                track: t as u16,
            });
        }
    }
    let song = Song::new(notes, vec![TrackMix::default(); tracks]);
    let mut tx = tx;
    for c in [
        Command::SetSong(Box::new(song)),
        Command::SetTempoMap(Box::new(TempoMap::constant(120.0, (4, 4)))),
        Command::SetInserts { track: 0, chain },
        Command::Play,
    ] {
        assert!(tx.push(c).is_ok());
    }
    let patch = SynthPatch {
        wave_a: Wave::Sine,
        level_b: 0.0,
        cutoff: 20_000.0,
        ..SynthPatch::default()
    };
    for t in 0..tracks {
        assert!(tx
            .push(Command::SetTrackPatch {
                track: t as u16,
                patch
            })
            .is_ok());
    }
    (core, tx)
}

/// Renders the scenario and returns each callback's thread CPU time in µs. The first 32
/// callbacks are dropped (graph setup, command drain, caches).
fn render(
    core: &mut EngineCore,
    tx: &mut rtrb::Producer<Command>,
    frames: usize,
    mask: [u64; LIVE_TRACK_WORDS],
) -> Vec<f64> {
    core.set_device_info(frames as u32, 0);
    assert!(tx.push(Command::SetLiveTracks { mask }).is_ok());
    let mut buf = vec![0f32; frames * 2];
    let callbacks = SECONDS * SR as usize / frames;
    // Paced like a device (one callback per buffer period) so helpers get real time to work.
    let paced = PACED.load(std::sync::atomic::Ordering::Relaxed);
    let period = std::time::Duration::from_secs_f64(frames as f64 / SR as f64);
    let t0 = std::time::Instant::now();
    let mut times = Vec::with_capacity(callbacks);
    for i in 0..callbacks {
        // The mask (and any earlier command) is applied at the start of this callback; the
        // first callbacks also warm the caches, so the first 8 are dropped.
        if paced {
            let due = t0 + period * i as u32;
            if let Some(d) = due.checked_duration_since(std::time::Instant::now()) {
                std::thread::sleep(d);
            }
        }
        let start = cpu_time_ns();
        core.process(&mut buf);
        let end = cpu_time_ns();
        if i >= 8 {
            times.push((end.wrapping_sub(start)) as f64 / 1000.0);
        }
    }
    times
}

fn report(name: &str, times: &[f64], frames: usize) {
    let budget = frames as f64 / SR as f64 * 1e6;
    let mut sorted = times.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let pick = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "{:<24} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>7.1}% {:>7.1}%",
        name,
        mean,
        pick(0.5),
        pick(0.95),
        pick(0.99),
        sorted[sorted.len() - 1],
        mean / budget * 100.0,
        pick(0.99) / budget * 100.0,
    );
}

static PACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn main() {
    let mut frames = 128usize;
    let mut reps = 3usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()).unwrap_or(128),
            "--reps" => reps = args.next().and_then(|v| v.parse().ok()).unwrap_or(3).max(1),
            // Background tracks' hosted plug-ins render ahead on helpers, as in the app.
            "--ahead" => prowave_engine::anticipate::start(2),
            "--paced" => PACED.store(true, std::sync::atomic::Ordering::Relaxed),
            _ => {}
        }
    }
    let budget = frames as f64 / SR as f64 * 1e6;
    println!(
        "{SECONDS} s per run, {frames}-frame callbacks at {SR} Hz (budget {budget:.1} us/callback); \
         thread CPU time, first 32 callbacks dropped"
    );
    println!(
        "{:<24} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "scenario", "mean us", "median us", "p95 us", "p99 us", "max us", "mean %", "p99 %"
    );
    // (name, track count, chain). "before" is the old path (no live tracks); "after" makes
    // track 0 live — the only difference between the two runs.
    let scenarios: [(&str, usize, fn() -> Box<Chain>); 6] = [
        ("stock_heavy", 1, heavy_chain),
        ("stock_heavy_21", 1 + LIGHT_TRACKS, heavy_chain),
        (
            "hosted_heavy",
            1,
            // 8 ms per 1024-frame block: 20 us per call + 7.8 us per sample.
            || hosted_chain(7.8, 20.0),
        ),
        ("hosted_heavy_21", 1 + LIGHT_TRACKS, || {
            hosted_chain(7.8, 20.0)
        }),
        (
            "hosted_cheap_21",
            1 + LIGHT_TRACKS,
            // 20 us per call + 0.06 us per sample: about 0.6 ms per block.
            || hosted_chain(0.06, 20.0),
        ),
        ("stock_light_21", 1 + LIGHT_TRACKS, || {
            Box::new(Chain::new(Vec::new()))
        }),
    ];
    for (scenario, tracks, make_chain) in scenarios {
        // Both sides run on the SAME engine, one after the other, with only the live mask
        // toggled: identical buffers, identical allocation layout, so the difference is the
        // scheduling change and not where the allocator put the reverb.
        let (mut core, mut tx) = rig(tracks, make_chain());
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for rep in 0..reps {
            // Alternate which side runs first, so a drift in the machine's clock/heat across a
            // minute of rendering evens out instead of loading one column.
            if rep % 2 == 0 {
                before.extend(render(&mut core, &mut tx, frames, [0; LIVE_TRACK_WORDS]));
                after.extend(render(&mut core, &mut tx, frames, live_mask(0)));
            } else {
                after.extend(render(&mut core, &mut tx, frames, live_mask(0)));
                before.extend(render(&mut core, &mut tx, frames, [0; LIVE_TRACK_WORDS]));
            }
        }
        report(&format!("{scenario} before"), &before, frames);
        report(&format!("{scenario} after"), &after, frames);
    }
}
