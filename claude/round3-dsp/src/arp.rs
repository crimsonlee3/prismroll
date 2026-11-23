//! Arpeggiator: pure-logic MIDI effect. Sample-accurate: `process` is called with the number of
//! samples in the block and returns note events with sample offsets.
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order { Up, Down, UpDown /* Logic: repeats the top and bottom notes */, UpDownNoRepeat, OutsideIn, Random, AsPlayed, Chord }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { On { note: u8, vel: u8, at: u32 }, Off { note: u8, at: u32 } }

#[derive(Clone, Debug)]
pub struct Step { pub on: bool, pub vel: u8, pub tie: bool }

#[derive(Clone, Debug)]
pub struct ArpParams {
    pub order: Order,
    pub rate_beats: f64,   // 0.25 = 1/16, 0.5 = 1/8, 0.125 = 1/32 (multiply 2/3 for triplet, 1.5 for dotted)
    pub octaves: u8,       // 1..=6
    pub gate: f32,         // 0.05 .. 1.0 fraction of the step
    pub swing: f32,        // 0 .. 0.5 delays every second step by swing*step
    pub latch: bool,
    pub steps: Vec<Step>,  // 1..=32, loops
    pub use_pattern_vel: bool,
}
impl Default for ArpParams {
    fn default() -> Self {
        Self { order: Order::UpDown, rate_beats: 0.25, octaves: 2, gate: 0.8, swing: 0.12, latch: false,
               steps: (0..16).map(|_| Step { on: true, vel: 100, tie: false }).collect(), use_pattern_vel: true }
    }
}

pub struct Arp {
    pub p: ArpParams,
    held: Vec<(u8, u8)>,      // as played: (note, vel)
    latched: Vec<(u8, u8)>,
    down: BTreeSet<u8>,       // physically down (for latch release logic)
    step: usize,
    seq_pos: usize,
    dir_up: bool,
    pos_beats: f64,           // position inside the current step, in beats
    sounding: Vec<u8>,
    off_at: Option<f64>,      // beats within current step at which to release
    rnd: u32,
    pub gui_step: usize,      // published for the step highlight
}

impl Arp {
    pub fn new() -> Self {
        Self { p: ArpParams::default(), held: vec![], latched: vec![], down: BTreeSet::new(), step: 0, seq_pos: 0, dir_up: true, pos_beats: 0.0, sounding: vec![], off_at: None, rnd: 12345, gui_step: 0 }
    }
    pub fn note_on(&mut self, n: u8, v: u8) {
        if self.p.latch && self.down.is_empty() { self.latched.clear(); }
        self.down.insert(n);
        self.held.retain(|x| x.0 != n);
        self.held.push((n, v));
        if self.p.latch { self.latched = self.held.clone(); }
    }
    pub fn note_off(&mut self, n: u8) {
        self.down.remove(&n);
        if !self.p.latch { self.held.retain(|x| x.0 != n); }
    }
    pub fn panic(&mut self) -> Vec<Event> {
        let ev = self.sounding.drain(..).map(|note| Event::Off { note, at: 0 }).collect();
        self.held.clear(); self.latched.clear(); self.down.clear();
        ev
    }
    fn pool(&self) -> Vec<(u8, u8)> {
        let src = if self.p.latch { &self.latched } else { &self.held };
        let mut v = src.clone();
        if self.p.order != Order::AsPlayed { v.sort_by_key(|x| x.0); }
        let base = v.clone();
        for o in 1..self.p.octaves.max(1) {
            for &(n, vel) in &base { if n as u32 + 12 * o as u32 <= 127 { v.push((n + 12 * o, vel)); } }
        }
        v
    }
    fn pick(&mut self, pool: &[(u8, u8)]) -> Vec<(u8, u8)> {
        let n = pool.len();
        if n == 0 { return vec![]; }
        match self.p.order {
            Order::Chord => pool.to_vec(),
            Order::Up | Order::AsPlayed => { let r = pool[self.seq_pos % n]; self.seq_pos = (self.seq_pos + 1) % n; vec![r] }
            Order::Down => { let r = pool[n - 1 - self.seq_pos % n]; self.seq_pos = (self.seq_pos + 1) % n; vec![r] }
            Order::UpDown => {
                // Logic's Up/Down repeats the highest and lowest notes: 1 2 3 3 2 1
                let cycle = 2 * n;
                let k = self.seq_pos % cycle;
                let idx = if k < n { k } else { cycle - 1 - k };
                self.seq_pos = (self.seq_pos + 1) % cycle;
                vec![pool[idx]]
            }
            Order::UpDownNoRepeat => {
                if n == 1 { return vec![pool[0]]; }
                let cycle = 2 * (n - 1);
                let k = self.seq_pos % cycle;
                let idx = if k < n { k } else { cycle - k };
                self.seq_pos = (self.seq_pos + 1) % cycle;
                vec![pool[idx]]
            }
            Order::OutsideIn => {
                // lowest, highest, 2nd lowest, 2nd highest ... (alternates inward)
                let k = self.seq_pos % n;
                let idx = if k % 2 == 0 { k / 2 } else { n - 1 - k / 2 };
                self.seq_pos = (self.seq_pos + 1) % n;
                vec![pool[idx]]
            }
            Order::Random => { self.rnd = self.rnd.wrapping_mul(1664525).wrapping_add(1013904223); vec![pool[(self.rnd >> 8) as usize % n]] }
        }
    }
    /// Advance `samples` at `bpm`. `block_start_beats` is only used to keep the grid in sync after a seek.
    pub fn process(&mut self, samples: u32, sr: f64, bpm: f64) -> Vec<Event> {
        let mut out = vec![];
        let beats_per_sample = bpm / 60.0 / sr;
        let mut s = 0u32;
        while s < samples {
            let swing_shift = if self.step % 2 == 1 { self.p.swing as f64 * self.p.rate_beats } else { 0.0 };
            // events inside this step, in beats from step start
            let start = swing_shift;
            let len = self.p.rate_beats;
            let nxt_start = len + if (self.step + 1) % 2 == 1 { self.p.swing as f64 * len } else { 0.0 };
            let step_end = nxt_start; // the next step begins here (relative to this step's nominal start)
            let pb = self.pos_beats;
            let to_beat = move |b: f64| ((b - pb) / beats_per_sample).ceil().max(0.0) as u32;
            // 1) note on at `start`
            if self.pos_beats <= start && start < self.pos_beats + (samples - s) as f64 * beats_per_sample && self.off_at.is_none() && self.sounding.is_empty() {
                let at = s + to_beat(start);
                let st = self.p.steps.get(self.step % self.p.steps.len().max(1)).cloned().unwrap_or(Step { on: true, vel: 100, tie: false });
                self.gui_step = self.step % self.p.steps.len().max(1);
                let pool = self.pool();
                if st.on && !pool.is_empty() {
                    let picked = self.pick(&pool);
                    for (n, v) in picked {
                        let vel = if self.p.use_pattern_vel { ((st.vel as u32 * v as u32) / 127).max(1) as u8 } else { v };
                        out.push(Event::On { note: n, vel, at: at.min(samples - 1) });
                        self.sounding.push(n);
                    }
                    self.off_at = Some(if st.tie { step_end } else { start + len * self.p.gate as f64 });
                } else { self.seq_pos = self.seq_pos; }
            }
            // 2) note off
            if let Some(o) = self.off_at {
                if o >= self.pos_beats && o < self.pos_beats + (samples - s) as f64 * beats_per_sample {
                    let at = s + to_beat(o);
                    for n in self.sounding.drain(..) { out.push(Event::Off { note: n, at: at.min(samples - 1) }); }
                    self.off_at = None;
                }
            }
            // 3) advance to the end of the step or the end of the block
            let remain_beats = step_end - self.pos_beats;
            let block_beats = (samples - s) as f64 * beats_per_sample;
            if remain_beats <= block_beats {
                s += (remain_beats / beats_per_sample).ceil() as u32;
                // release a tied note only when the next step is not on
                self.pos_beats = 0.0;
                self.step = (self.step + 1) % self.p.steps.len().max(1);
                if self.off_at.is_some() { /* tie: note continues into the next step; its off is scheduled there */ }
            } else { self.pos_beats += block_beats; s = samples; }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(a: &mut Arp, blocks: usize) -> Vec<(usize, Event)> {
        let mut all = vec![];
        for b in 0..blocks { for e in a.process(512, 48000.0, 120.0) { all.push((b, e)); } }
        all
    }
    fn ons(ev: &[(usize, Event)]) -> Vec<u8> { ev.iter().filter_map(|(_, e)| if let Event::On { note, .. } = e { Some(*note) } else { None }).collect() }
    #[test]
    fn up_order_over_two_octaves() {
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 2; a.p.swing = 0.0;
        for n in [60, 64, 67] { a.note_on(n, 100); }
        let ev = run(&mut a, 120);
        assert_eq!(&ons(&ev)[..6], &[60, 64, 67, 72, 76, 79]);
    }
    #[test]
    fn up_down_no_repeat_variant() {
        let mut a = Arp::new();
        a.p.order = Order::UpDownNoRepeat; a.p.octaves = 1; a.p.swing = 0.0;
        for n in [60, 64, 67] { a.note_on(n, 100); }
        let ev = run(&mut a, 200);
        assert_eq!(&ons(&ev)[..8], &[60, 64, 67, 64, 60, 64, 67, 64]);
    }
    #[test]
    fn logic_up_down_repeats_the_ends() {
        let mut a = Arp::new();
        a.p.order = Order::UpDown; a.p.octaves = 1; a.p.swing = 0.0;
        for n in [60, 64, 67] { a.note_on(n, 100); }
        assert_eq!(&ons(&run(&mut a, 200))[..8], &[60, 64, 67, 67, 64, 60, 60, 64]);
    }
    #[test]
    fn outside_in_alternates_inward() {
        let mut a = Arp::new();
        a.p.order = Order::OutsideIn; a.p.octaves = 1; a.p.swing = 0.0;
        for n in [60, 62, 64, 65, 67] { a.note_on(n, 100); }
        assert_eq!(&ons(&run(&mut a, 200))[..5], &[60, 67, 62, 65, 64]);
    }
    #[test]
    fn rate_is_sample_accurate() {
        // 1/16 at 120 bpm = 0.125 s = 6000 samples
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.swing = 0.0; a.p.octaves = 1;
        a.note_on(60, 100);
        let mut t = 0u64; let mut times = vec![];
        for _ in 0..200 { for e in a.process(512, 48000.0, 120.0) { if let Event::On { at, .. } = e { times.push(t + at as u64); } } t += 512; }
        for w in times.windows(2) { assert!((w[1] as i64 - w[0] as i64 - 6000).abs() <= 1, "{:?}", w); }
    }
    #[test]
    fn every_on_has_an_off_and_off_stops_all() {
        let mut a = Arp::new(); a.p.swing = 0.0;
        for n in [60, 64] { a.note_on(n, 100); }
        let ev = run(&mut a, 200);
        let on = ev.iter().filter(|(_, e)| matches!(e, Event::On { .. })).count();
        let off = ev.iter().filter(|(_, e)| matches!(e, Event::Off { .. })).count();
        assert!(on >= 10 && (on == off || on == off + 1), "{on} {off}");
    }
    #[test]
    fn latch_keeps_notes_after_release() {
        let mut a = Arp::new(); a.p.latch = true; a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0;
        a.note_on(60, 100); a.note_on(64, 100); a.note_off(60); a.note_off(64);
        assert_eq!(&ons(&run(&mut a, 60))[..2], &[60, 64]);
    }
    #[test]
    fn swing_delays_odd_steps() {
        let mut a = Arp::new(); a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.5;
        a.note_on(60, 100);
        let mut t = 0u64; let mut times = vec![];
        for _ in 0..100 { for e in a.process(512, 48000.0, 120.0) { if let Event::On { at, .. } = e { times.push(t + at as u64); } } t += 512; }
        assert!(times[1] - times[0] > 6000 + 2000, "{:?}", &times[..3]);
    }
}
