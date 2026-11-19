//! Our DAW: frame-cost measurements at Retina size (`cargo test -p os-app --release perf_bench -- --ignored --nocapture`).
#![cfg(test)]
use crate::app::{App, default_project};
use os_ui::Canvas;
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }

#[test]
#[ignore]
fn retina_frame_costs() {
    let mut app = App::new(None);
    app.state.project = default_project();
    // A 14-inch MacBook's default resolution, at the Retina backing scale.
    let (w, h, k) = (3024u32, 1964u32, 2.0f32);
    let mut c = Canvas::new(w, h, k).unwrap();
    let t = Instant::now(); app.paint(&mut c, None); eprintln!("first full frame {:.1} ms", ms(t));
    let mut full = 0.0; for _ in 0..10 { let t = Instant::now(); app.paint(&mut c, None); full += ms(t); }
    eprintln!("full frame        {:.1} ms (avg of 10)", full / 10.0);
    let mut tick = 0.0; let mut paint = 0.0; let mut n_dmg = 0; let mut area = 0.0;
    for _ in 0..60 {
        let t = Instant::now(); app.tick(); tick += ms(t);
        let t = Instant::now();
        match app.take_damage() { Some(Some(r)) => { n_dmg += 1; area += r.iter().map(|r| (r.w * r.h) as f64).sum::<f64>(); app.paint_region(&mut c, Some(&r)); } Some(None) => { n_dmg += 1; area += (w * h) as f64 / (k * k) as f64; app.paint(&mut c, None); } None => {} }
        paint += ms(t);
    }
    eprintln!("idle: tick {:.2} ms, paint {:.2} ms per frame; {} of 60 frames damaged, avg area {:.0} pt2", tick / 60.0, paint / 60.0, n_dmg, area / n_dmg.max(1) as f64);
    // Hover sweeping across the window.
    let mut hov = 0.0; let mut hd = 0;
    for i in 0..120 {
        let x = 40.0 + (i as f32) * 12.0; let y = 200.0 + (i % 40) as f32 * 15.0;
        let t = Instant::now();
        app.mouse_move(x, y); app.tick();
        match app.take_damage() { Some(Some(r)) => { hd += 1; app.paint_region(&mut c, Some(&r)); } Some(None) => { hd += 1; app.paint(&mut c, None); } None => {} }
        hov += ms(t);
    }
    eprintln!("hover: {:.2} ms per mouse move ({} of 120 repainted)", hov / 120.0, hd);
    let t = Instant::now(); let mut buf = vec![0u32; (w * h) as usize]; c.copy_region_to_xrgb_at(&mut buf, w as usize, (0, 0, w as usize, h as usize), (0, 0)); eprintln!("full canvas -> window copy {:.1} ms", ms(t));
}
