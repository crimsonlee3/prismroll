//! Our DAW: where a slow main-loop step spent its time, for the timing log (`OurDAW-timing.on`). Marks are cheap
//! (one `Instant::now`); the report lists the parts over 1 ms and any slow plugin calls noted with `slow`.
use std::cell::RefCell;
use std::time::Instant;

thread_local! {
    static MARKS: RefCell<(Option<Instant>, Vec<(&'static str, f64)>, Vec<String>)> = const { RefCell::new((None, Vec::new(), Vec::new())) };
}

pub fn start() {
    MARKS.with(|m| {
        let mut m = m.borrow_mut();
        m.0 = Some(Instant::now());
        m.1.clear();
        m.2.clear();
    });
}

pub fn mark(label: &'static str) {
    MARKS.with(|m| {
        let mut m = m.borrow_mut();
        let now = Instant::now();
        if let Some(t) = m.0 {
            let ms = now.duration_since(t).as_secs_f64() * 1000.0;
            m.1.push((label, ms));
        }
        m.0 = Some(now);
    });
}

/// A call that took long (a plugin's housekeeping), named.
pub fn slow(what: std::fmt::Arguments, since: Instant) {
    let ms = since.elapsed().as_secs_f64() * 1000.0;
    if ms >= 2.0 {
        MARKS.with(|m| m.borrow_mut().2.push(format!("{what} {ms:.1}")));
    }
}

/// " | part 12.3, ..." for the parts over 1 ms (empty unless `detail`).
pub fn report(detail: bool) -> String {
    MARKS.with(|m| {
        let m = m.borrow();
        if !detail {
            return String::new();
        }
        let mut s = String::new();
        for (l, ms) in m.1.iter().filter(|(_, ms)| *ms >= 1.0) {
            s.push_str(&format!(" | {l} {ms:.1}"));
        }
        for x in &m.2 {
            s.push_str(&format!(" | {x}"));
        }
        s
    })
}
