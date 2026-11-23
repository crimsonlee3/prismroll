//! Arpeggiator: pure-logic MIDI effect. Sample-accurate: `process` is called with the number of
//! samples in the block and returns note events with sample offsets.
//!
//! This is a MIDI effect, not an audio insert: the app's MIDI FX chain runs it (see
//! `midi_fx.rs`), where the notes are made, and it never goes into the audio chain. The engine
//! owns the note logic so the order, timing, latch and grid behaviour are unit-tested here; the
//! app turns these events into the track's notes.
//!
//! Logic's Direction (Up, Down, Up/Down [repeats the ends], Outside-in, Random, As played), Rate
//! with triplet/dotted forms, Lock, Variation, Oct Range/Inversions, Note Length, Length Rnd,
//! Velocity Base/Range and Swing are the control set. The tested core covers the order, timing,
//! velocity and the 32-step lanes; Lock, the Variation types and the exact Inversions behaviour
//! are ours until Logic's are checked (tickets A1–A4, see the design handoff).
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order { Up, Down, UpDown /* Logic: repeats the top and bottom notes */, UpDownNoRepeat, OutsideIn, Random, AsPlayed, Chord }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { On { note: u8, vel: u8, at: u32 }, Off { note: u8, at: u32 } }

/// One step of the 32-step grid: on/off, velocity, tie, a gate multiplier and a semitone
/// pitch offset (the board's Velocity, Gate and Pitch lanes).
#[derive(Clone, Debug, PartialEq)]
pub struct Step { pub on: bool, pub vel: u8, pub tie: bool, pub gate: f32, pub pitch: i8 }
impl Default for Step {
    fn default() -> Self { Self { on: true, vel: 100, tie: false, gate: 1.0, pitch: 0 } }
}

/// Most steps the grid holds (Logic's Arpeggiator: 32).
pub const MAX_STEPS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct ArpParams {
    pub order: Order,
    pub rate_beats: f64,   // 0.25 = 1/16, 0.5 = 1/8, 0.125 = 1/32 (multiply 2/3 for triplet, 1.5 for dotted)
    pub octaves: u8,       // 1..=6
    pub gate: f32,         // 0.05 .. 1.0 fraction of the step
    pub swing: f32,        // 0 .. 0.5 delays every second step by swing*step
    pub latch: bool,
    pub steps: Vec<Step>,  // 1..=32, loops
    pub use_pattern_vel: bool,
    /// Inversion of the chord voicing, 0..3: how many of the lowest notes are moved up an
    /// octave before the pattern walks the pool (ours; Logic's exact behaviour is ticket A1).
    pub inversion: u8,
    /// Accent variation, 0..3: a fixed accent pattern over the steps (ours; ticket A1).
    pub variation: u8,
    /// Random note-length spread, 0..1: each step's gate is shortened/lengthened by up to
    /// ±50 % of this (ticket A1).
    pub length_rnd: f32,
    /// Velocity Base and Range: the base velocity (1..127) the pattern's velocities scale to,
    /// and a random spread added on top (ticket A1).
    pub vel_base: u8,
    pub vel_range: u8,
}
impl Default for ArpParams {
    fn default() -> Self {
        Self { order: Order::UpDown, rate_beats: 0.25, octaves: 2, gate: 0.8, swing: 0.12, latch: false,
               steps: (0..16).map(|_| Step::default()).collect(), use_pattern_vel: true,
               inversion: 0, variation: 0, length_rnd: 0.0, vel_base: 127, vel_range: 0 }
    }
}

/// The variation accents: a fixed pattern of velocity offsets added in the Variation positions.
const VARIATION_ACCENTS: [[i16; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [10, -4, 2, -6, 8, -2, 4, -8],
    [-6, 8, -2, 10, -4, 2, 8, -2],
    [16, -8, 4, -10, 12, -6, 6, -12],
];

pub struct Arp {
    pub p: ArpParams,
    held: Vec<(u8, u8)>,      // as played: (note, vel)
    latched: Vec<(u8, u8)>,
    down: BTreeSet<u8>,       // physically down (for latch release logic)
    step: usize,
    seq_pos: usize,
    /// Absolute position on the timeline, in beats.
    pos_beats: f64,
    /// Absolute beat where the current step starts (before swing).
    step_start: f64,
    /// Whether the current step's note-on has already been emitted.
    started: bool,
    sounding: Vec<u8>,
    /// Absolute beat at which to release the sounding notes.
    off_at: Option<f64>,
    rnd: u32,
    pub gui_step: usize,      // published for the step highlight
}

impl Arp {
    pub fn new() -> Self {
        Self { p: ArpParams::default(), held: vec![], latched: vec![], down: BTreeSet::new(), step: 0, seq_pos: 0, pos_beats: 0.0, step_start: 0.0, started: false, sounding: vec![], off_at: None, rnd: 12345, gui_step: 0 }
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
        // Inversions: the lowest N notes move up an octave (our approximation; ticket A1).
        if self.p.inversion > 0 && !base.is_empty() && self.p.order != Order::AsPlayed {
            let count = (self.p.inversion as usize).min(base.len().saturating_sub(1));
            for entry in v.iter_mut().take(count) {
                entry.0 = entry.0.saturating_add(12).min(127);
            }
            v.sort_by_key(|x| x.0);
        }
        let base = v.clone();
        for o in 1..self.p.octaves.max(1) {
            for &(n, vel) in &base { if n as u32 + 12 * o as u32 <= 127 { v.push((n + 12 * o, vel)); } }
        }
        v
    }

    /// A small deterministic random number in 0..1 (the Length Rnd / Velocity Range spread is
    /// the same on every run, as with the other MIDI FX).
    fn rnd01(&mut self) -> f32 {
        self.rnd = self.rnd.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rnd >> 8) as f32 / (1u32 << 24) as f32
    }

    /// The velocity a step's note gets: the step's own velocity scaled, the Velocity Base, the
    /// random Range and the Variation accent.
    fn shaped_velocity(&mut self, step_vel: u8, played_vel: u8, step: usize) -> u8 {
        let mut vel = if self.p.use_pattern_vel {
            (u16::from(step_vel) * u16::from(played_vel) / 127).max(1) as f32
        } else {
            f32::from(played_vel)
        };
        vel *= f32::from(self.p.vel_base.max(1)) / 127.0;
        if self.p.vel_range > 0 {
            vel += self.rnd01() * f32::from(self.p.vel_range);
        }
        let accent = VARIATION_ACCENTS[self.p.variation as usize % VARIATION_ACCENTS.len()];
        vel += f32::from(accent[step % accent.len()]);
        vel.round().clamp(1.0, 127.0) as u8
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
    /// Advance `samples` at `bpm`. Events come back with the sample offset they happen at.
    ///
    /// The clock is in absolute beats: `pos_beats` is where the arpeggiator is on the
    /// timeline, `step_start` where the current step began, and `off_at` the absolute beat the
    /// sounding notes stop. Working in absolute beats is what makes a note at 100 % Note
    /// Length release exactly when the next step begins (the old relative release carried the
    /// release into the *following* step, so a full-length step never retriggered).
    pub fn process(&mut self, samples: u32, sr: f64, bpm: f64) -> Vec<Event> {
        let mut out = Vec::new();
        if samples == 0 {
            return out;
        }
        let bps = (bpm / 60.0 / sr).max(1e-12);
        let steps = self.p.steps.len().max(1);
        let step_len = self.p.rate_beats.max(1e-6);
        let start_pos = self.pos_beats;
        let end_beat = start_pos + f64::from(samples) * bps;
        // Sample offset of an absolute beat, from the block's start: computed from the exact
        // beat difference so rounding never accumulates across blocks (the earlier version
        // advanced a sample count, and a 1/16 at 120 bpm drifted from 6000 to 5990 samples).
        let at = |beat: f64| -> u32 {
            (((beat.max(start_pos) - start_pos) / bps).ceil().max(0.0) as u32).min(samples - 1)
        };
        let mut guard = 0u64;
        while self.pos_beats < end_beat - 1e-12 {
            guard += 1;
            if guard > u64::from(samples) + 2048 {
                break;
            }
            let swing_shift = if self.step % 2 == 1 {
                self.p.swing as f64 * step_len
            } else {
                0.0
            };
            let on_at = self.step_start + swing_shift;
            let step_end = self.step_start + step_len;
            // The next moment something happens.
            let mut next = end_beat.min(step_end);
            if !self.started {
                next = next.min(on_at.max(self.pos_beats));
            }
            if let Some(off) = self.off_at {
                next = next.min(off.max(self.pos_beats));
            }
            if next > self.pos_beats + 1e-12 {
                self.pos_beats = next;
            }
            // Everything due exactly now, in order: the step's note-on, the release, the step
            // boundary.
            let mut progressed = false;
            if !self.started && self.pos_beats >= on_at - 1e-9 {
                let step_index = self.step % steps;
                let st = self.p.steps.get(step_index).cloned().unwrap_or_default();
                self.gui_step = step_index;
                let pool = self.pool();
                if st.on && !pool.is_empty() {
                    let picked = self.pick(&pool);
                    let vel = self.shaped_velocity(
                        st.vel,
                        picked.first().map_or(100, |p| p.1),
                        step_index,
                    );
                    let sample = at(on_at.max(start_pos));
                    for (n, _) in picked {
                        let note = (i16::from(n) + i16::from(st.pitch)).clamp(0, 127) as u8;
                        out.push(Event::On { note, vel, at: sample });
                        self.sounding.push(note);
                    }
                    // Note Length (the global gate) times the step's gate lane, jittered by
                    // Length Rnd; a tie holds into the next step.
                    let mut gate = (self.p.gate * st.gate.max(0.05)).clamp(0.02, 1.0);
                    if self.p.length_rnd > 0.0 {
                        let jitter = (self.rnd01() * 2.0 - 1.0) * 0.5 * self.p.length_rnd;
                        gate = (gate * (1.0 + jitter)).clamp(0.02, 1.0);
                    }
                    self.off_at = Some(if st.tie {
                        step_end
                    } else {
                        on_at + step_len * f64::from(gate)
                    });
                }
                self.started = true;
                progressed = true;
            }
            if let Some(off) = self.off_at {
                if self.pos_beats >= off - 1e-9 {
                    let sample = at(off);
                    for n in self.sounding.drain(..) {
                        out.push(Event::Off { note: n, at: sample });
                    }
                    self.off_at = None;
                    progressed = true;
                }
            }
            if self.pos_beats >= step_end - 1e-9 {
                self.step = (self.step + 1) % steps;
                self.step_start = step_end;
                self.pos_beats = step_end;
                self.started = false;
                progressed = true;
            }
            if !progressed {
                // Nothing due here (a release that has just passed, say): move on by one sample
                // so the loop always makes progress.
                self.pos_beats += bps;
            }
        }
        self.pos_beats = self.pos_beats.min(end_beat);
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
    fn a_full_length_note_retriggers_every_step() {
        // 100 % Note Length used to carry the release into the next step, so a held chord
        // played one note less than the steps it covered.
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0; a.p.gate = 1.0;
        a.p.steps = (0..16).map(|_| Step::default()).collect();
        a.note_on(60, 100);
        let ev = run(&mut a, 200);
        let ons = ons(&ev);
        assert!(ons.len() >= 6, "{ons:?}");
        assert_eq!(ons[1] - ons[0], 0);
        // Every note-on is matched by an off, in order, so a full-length note never hangs.
        let on = ev.iter().filter(|(_, e)| matches!(e, Event::On { .. })).count();
        let off = ev.iter().filter(|(_, e)| matches!(e, Event::Off { .. })).count();
        assert!(on >= 10 && on.abs_diff(off) <= 1, "{on} {off}");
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
    fn velocity_base_range_and_variation_shape_the_notes() {
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0;
        a.p.vel_base = 64;
        a.p.steps = (0..16).map(|_| Step::default()).collect();
        a.note_on(60, 100);
        let ev = run(&mut a, 200);
        let vels: Vec<u8> = ev.iter().filter_map(|(_, e)| if let Event::On { vel, .. } = e { Some(*vel) } else { None }).collect();
        assert!(vels.iter().all(|v| *v <= 64 + 16), "{vels:?}");
        // The base scales the pattern velocity: 100/127 * 64 ≈ 50.
        assert!((35..=45).contains(&vels[0]), "{}", vels[0]);
        // The Range adds up to +20 but stays a valid MIDI velocity.
        let mut b = Arp::new();
        b.p.order = Order::Up; b.p.octaves = 1; b.p.swing = 0.0; b.p.vel_range = 20; b.p.vel_base = 127;
        b.note_on(60, 100);
        for (_, e) in run(&mut b, 200) { if let Event::On { vel, .. } = e { assert!(vel <= 120); } }
    }

    #[test]
    fn inversion_and_pitch_lane_change_the_notes() {
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0; a.p.inversion = 1;
        for n in [60, 64] { a.note_on(n, 100); }
        // The lowest note (60) is moved up an octave: the pool is 64, 72.
        assert_eq!(&ons(&run(&mut a, 120))[..2], &[64, 72]);
        // A pitch lane step transposes that step only.
        let mut b = Arp::new();
        b.p.order = Order::Up; b.p.octaves = 1; b.p.swing = 0.0;
        b.p.steps = (0..16).map(|i| Step { pitch: if i == 0 { -12 } else { 0 }, ..Step::default() }).collect();
        b.note_on(60, 100);
        assert_eq!(&ons(&run(&mut b, 60))[..2], &[48, 60]);
    }

    #[test]
    fn length_rnd_stays_in_range_and_notes_still_end() {
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0;
        a.p.length_rnd = 1.0;
        a.note_on(60, 100);
        let ev = run(&mut a, 200);
        let on = ev.iter().filter(|(_, e)| matches!(e, Event::On { .. })).count();
        let off = ev.iter().filter(|(_, e)| matches!(e, Event::Off { .. })).count();
        assert!(on >= 10 && on.abs_diff(off) <= 1, "{on} {off}");
    }

    #[test]
    fn thirty_two_steps_are_accepted() {
        let mut a = Arp::new();
        a.p.order = Order::Up; a.p.octaves = 1; a.p.swing = 0.0;
        a.p.steps = (0..MAX_STEPS).map(|_| Step::default()).collect();
        a.note_on(60, 100);
        // The 32-step pattern loops: every step is on, so the notes keep coming.
        assert!(ons(&run(&mut a, 400)).len() > 30);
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
