//! Measures the audio-side analyzer cost on this machine:
//!
//! `cargo run -p prowave-engine --release --offline --example analyzer_bench`
//!
//! `AnalyzerTap::push` is one per sample; the 512-point FFT runs once per `sample_rate / 50`
//! samples (960 at 48 kHz), so the figure that matters for a DSP budget is the amortized cost
//! per 128-frame block.
use prowave_engine::analyzer::{AnalyzerTap, FFT_SIZE};
use std::time::Instant;

fn main() {
    const RATE: f32 = 48_000.0;
    const SAMPLES: usize = 4_800_000; // 100 s of audio
    let (mut tap, _gui) = AnalyzerTap::new(RATE);
    let hop = (RATE / 50.0).round() as usize;
    let analyses = SAMPLES / hop;

    // Warm-up, so page faults and lazy CPU state do not land in the measurement.
    for _ in 0..(hop * 20) {
        tap.push((0.1, 0.1), (0.1, 0.1), 3.0);
    }

    let start = Instant::now();
    for _ in 0..SAMPLES {
        tap.push((0.1, 0.1), (0.1, 0.1), 3.0);
    }
    let elapsed = start.elapsed();

    let per_analysis = elapsed.as_secs_f64() * 1e6 / analyses as f64;
    let per_block = elapsed.as_secs_f64() * 1e6 / (SAMPLES as f64 / 128.0);
    let per_sample = elapsed.as_secs_f64() * 1e9 / SAMPLES as f64;

    println!("analyzer bench: {SAMPLES} frames at {RATE} Hz ({analyses} analyses)");
    println!(
        "  FFT window: {FFT_SIZE}, hop: {hop}, publish rate: {:.1} Hz",
        RATE / hop as f32
    );
    println!("  total:             {:.1} ms", elapsed.as_secs_f64() * 1e3);
    println!("  per sample:        {per_sample:.2} ns");
    println!("  per analysis:      {per_analysis:.2} us");
    println!("  per 128-frame block: {per_block:.3} us (amortized, one enabled tap)");
}
