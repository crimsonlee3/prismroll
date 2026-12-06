//! Hosted effect plug-ins in the engine's Audio FX slot ([`BlockEffect`]).
//!
//! Logic Pro equivalent: a third-party plug-in in an Audio FX slot. The engine knows nothing
//! about plug-in formats: the app loads a LADSPA library (`prowave-ladspa`) and hands the engine
//! an object that implements [`BlockEffect`]. It is made, and dropped, off the audio thread (an
//! effect inside a [`crate::Chain`] leaves through the garbage queue with the chain), so a
//! plug-in's `instantiate` and `cleanup` never run on the audio thread. Only
//! [`BlockEffect::process`] and [`BlockEffect::set_param`] do.
//!
//! Plug-ins work on blocks, the engine on frames. [`PluginSlot`] gathers a block of frames,
//! runs the plug-in once, and plays the result one block later. That is one block of latency,
//! which the mixer's delay compensation makes up for.
//!
//! The block is [`PLUGIN_BLOCK`] for a background track and the device callback size for the
//! **live track** (the one the user is playing through: armed, selected, monitored, or with a
//! plug-in editor open). The live track is then only one callback late (2.7 ms at 128 frames)
//! and its plug-in work is spread over every callback instead of bursting once per 1024;
//! everything else keeps the low per-block overhead of [`PLUGIN_BLOCK`]. This is Logic's
//! Process Buffer Range trade made per track: the live track at the I/O buffer, the rest at the
//! larger block. [`PluginSlot::set_block`] switches a loaded slot without allocating: the
//! buffers are sized for [`PLUGIN_BLOCK`] when the chain is built, off the audio thread.

use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// The largest block a hosted effect processes at a time, and the block a background track's
/// effects run at (1024: 21.3 ms at 48 kHz of latency, compensated by the mixer's PDC).
/// 1024, not 128: some plug-ins only take their GPU path when the block they are actually
/// asked for is large (noshigeSound's own changelog: GPU processing "no longer stays on the
/// CPU path when the hardware buffer size is not 1024 samples"), and every plug-in pays less
/// per-block overhead. The cost is this many samples of latency, which the mixer's delay
/// compensation makes up for; the trade is the same one Logic's Process Buffer Range offers.
pub const PLUGIN_BLOCK: usize = 1024;

/// The delay a hosted slot fed `block`-frame blocks puts on the sound: two blocks for a
/// background track's full block (rendered ahead on a helper, see [`crate::anticipate`]), one
/// for the live track's smaller block (processed in place). The mixer's delay compensation and
/// the app's plan both use this.
pub fn slot_delay(block: usize) -> usize {
    let block = block.clamp(1, PLUGIN_BLOCK);
    if block >= PLUGIN_BLOCK {
        2 * block
    } else {
        block
    }
}

/// The host's transport, handed to a plug-in with every block: tempo, playhead in quarter
/// notes (0 at bar 1 beat 1), the start of the playhead's bar, the time signature and whether
/// the transport is rolling. The mixer fills it once per callback from the same `TempoMap`
/// the transport advances by, and every hosted plug-in reads it before its next block, so a
/// tempo-following plug-in (Cymatics Halftime, a delay in sync) runs in time with the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transport {
    pub tempo: f64,
    pub ppq: f64,
    pub bar_start: f64,
    pub signature_num: u8,
    pub signature_den: u8,
    pub playing: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            tempo: 120.0,
            ppq: 0.0,
            bar_start: 0.0,
            signature_num: 4,
            signature_den: 4,
            playing: false,
        }
    }
}

impl Transport {
    /// The same transport with impossible numbers brought into range, so a plug-in never gets
    /// a NaN tempo or a zero denominator.
    pub fn sane(self) -> Self {
        let den = match self.signature_den {
            1 | 2 | 4 | 8 | 16 | 32 => self.signature_den,
            _ => 4,
        };
        Self {
            tempo: if self.tempo.is_finite() {
                self.tempo.clamp(20.0, 999.0)
            } else {
                120.0
            },
            ppq: if self.ppq.is_finite() {
                self.ppq.max(0.0)
            } else {
                0.0
            },
            bar_start: if self.bar_start.is_finite() {
                self.bar_start.max(0.0).min(self.ppq.max(0.0))
            } else {
                0.0
            },
            signature_num: self.signature_num.clamp(1, 32),
            signature_den: den,
            playing: self.playing,
        }
    }
}

/// The snapshot every hosted slot reads: set by the mixer once per callback, on the audio
/// thread, and read by each slot just before it runs its plug-in's block. Atomics, no lock, no
/// allocation — the plug-in side (`BlockEffect::set_transport`) only stores it.
struct TransportCell {
    /// Tempo, ppq and bar start as `f64` bits.
    tempo: AtomicU64,
    ppq: AtomicU64,
    bar_start: AtomicU64,
    /// Numerator in the high 16 bits, denominator in the low 16.
    signature: AtomicU32,
    playing: AtomicU32,
}

impl TransportCell {
    /// 120 bpm in `f64` bits: the cell's value until the first callback sets one.
    const TEMPO_120: u64 = 0x405E_0000_0000_0000;

    fn set(&self, transport: Transport) {
        let t = transport.sane();
        self.tempo.store(t.tempo.to_bits(), Ordering::Relaxed);
        self.ppq.store(t.ppq.to_bits(), Ordering::Relaxed);
        self.bar_start.store(t.bar_start.to_bits(), Ordering::Relaxed);
        self.signature.store(
            (u32::from(t.signature_num) << 16) | u32::from(t.signature_den),
            Ordering::Relaxed,
        );
        self.playing
            .store(u32::from(t.playing), Ordering::Relaxed);
    }

    fn get(&self) -> Transport {
        let signature = self.signature.load(Ordering::Relaxed);
        Transport {
            tempo: f64::from_bits(self.tempo.load(Ordering::Relaxed)),
            ppq: f64::from_bits(self.ppq.load(Ordering::Relaxed)),
            bar_start: f64::from_bits(self.bar_start.load(Ordering::Relaxed)),
            signature_num: (signature >> 16) as u8,
            signature_den: (signature & 0xFFFF) as u8,
            playing: self.playing.load(Ordering::Relaxed) != 0,
        }
    }
}

static TRANSPORT: TransportCell = TransportCell {
    tempo: AtomicU64::new(TransportCell::TEMPO_120),
    ppq: AtomicU64::new(0),
    bar_start: AtomicU64::new(0),
    signature: AtomicU32::new((4 << 16) | 4),
    playing: AtomicU32::new(0),
};

/// Sets the transport the next blocks run with. Called by the mixer once per callback on the
/// audio thread (it only stores atomics).
pub fn set_transport(transport: Transport) {
    TRANSPORT.set(transport);
}

/// The transport as last set.
pub fn transport() -> Transport {
    TRANSPORT.get()
}

/// An effect plug-in, as the engine sees it. Stereo in, stereo out.
pub trait BlockEffect: Send {
    /// Sets parameter `index` (the plug-in's control inputs, in port order) to `norm`, a
    /// position from 0 to 1 along its range. An index the plug-in does not have is ignored.
    /// Called on the audio thread: it must not allocate or block.
    fn set_param(&mut self, index: usize, norm: f32);

    /// Processes `in_l.len()` frames (always [`PLUGIN_BLOCK`]; the four slices have equal
    /// length). Called on the audio thread.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);

    /// The transport the block after this one runs with. Called on the audio thread just
    /// before `process`; the default ignores it (an effect that does not follow tempo).
    fn set_transport(&mut self, _transport: Transport) {}

    /// The delay the plug-in itself reports, in samples, on top of [`PLUGIN_BLOCK`].
    fn latency_samples(&self) -> usize {
        0
    }

    /// Clears the plug-in's memory (tails, delay lines).
    fn reset(&mut self);

    /// Whether the effect's settings (the slot's parameter values) drive the plug-in. A plug-in
    /// that keeps its own settings and is moved only by automation says no.
    fn takes_settings(&self) -> bool {
        true
    }

    /// Another handle on the same plug-in, for a chain that is rebuilt while the plug-in plays
    /// (a plug-in that lives in its own process can be shared this way). Called off the audio
    /// thread; only one handle is ever played at a time. `None` (the default) means an
    /// instance cannot be shared: the copy of the slot passes the sound through.
    fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
        None
    }
}

/// Our DAW: an instrument plug-in, as the engine sees it. MIDI in, stereo out, [`PLUGIN_BLOCK`]
/// frames at a time. Made and dropped off the audio thread like a [`BlockEffect`].
pub trait BlockInstrument: Send {
    /// Renders `out_l.len()` frames (always [`PLUGIN_BLOCK`]) with the block's MIDI `events`
    /// (frame within the block, status and two data bytes). Called on the audio thread.
    fn process(&mut self, events: &[(u32, [u8; 3])], out_l: &mut [f32], out_r: &mut [f32]);

    /// Clears the plug-in's memory (sounding notes, tails).
    fn reset(&mut self);
}

/// The plug-in and its job buffers: what a helper runs for one block (see [`crate::anticipate`]).
pub(crate) struct EffectWork {
    plugin: Option<Box<dyn BlockEffect>>,
    in_l: Box<[f32; PLUGIN_BLOCK]>,
    in_r: Box<[f32; PLUGIN_BLOCK]>,
    out_l: Box<[f32; PLUGIN_BLOCK]>,
    out_r: Box<[f32; PLUGIN_BLOCK]>,
    block: usize,
    transport: Transport,
}

impl crate::anticipate::Work for EffectWork {
    fn run(&mut self) {
        let b = self.block;
        match self.plugin.as_mut() {
            Some(p) => {
                // The transport goes with the block: a tempo-following plug-in must see the
                // song where the block starts, not where the chain was built.
                p.set_transport(self.transport);
                p.process(&self.in_l[..b], &self.in_r[..b], &mut self.out_l[..b], &mut self.out_r[..b]);
            }
            None => {
                self.out_l[..b].copy_from_slice(&self.in_l[..b]);
                self.out_r[..b].copy_from_slice(&self.in_r[..b]);
            }
        }
    }
}

/// Parameter changes that arrive while a helper has the plug-in; applied before its next block.
const MAX_PENDING: usize = 128;

/// The audio thread's side of a hosted effect: the plug-in (inside its job), and the block it is
/// fed with.
///
/// At [`PLUGIN_BLOCK`] (a background track) the slot is **anticipative**: the block just
/// gathered goes to a helper thread and the block played next is the one the helper finished
/// meanwhile, so the plug-in is two blocks late and its work never lands in one callback. At a
/// smaller block (the live track) it processes in place, one block late, as before.
pub(crate) struct PluginSlot {
    job: crate::anticipate::Job<EffectWork>,
    /// The buffers are always [`PLUGIN_BLOCK`] long so a block-size switch cannot allocate;
    /// `block` is how much of them one call to the plug-in uses.
    gather_l: [f32; PLUGIN_BLOCK],
    gather_r: [f32; PLUGIN_BLOCK],
    play_l: [f32; PLUGIN_BLOCK],
    play_r: [f32; PLUGIN_BLOCK],
    pos: usize,
    block: usize,
    /// A block is with a helper (anticipative mode) and its output is due at the next boundary.
    in_flight: bool,
    pending: [(u32, f32); MAX_PENDING],
    n_pending: usize,
    /// Facts about the plug-in kept outside the job, so the audio thread can read them while a
    /// helper runs it.
    loaded: bool,
    reported: usize,
    takes_settings: bool,
    /// Another handle on the plug-in, made when it was installed, for copies of the slot.
    cloner: Option<Box<dyn BlockEffect>>,
}

/// The block a slot takes: `block` frames, kept inside 1..=[`PLUGIN_BLOCK`].
#[inline]
fn clamp_block(block: usize) -> usize {
    block.clamp(1, PLUGIN_BLOCK)
}

impl PluginSlot {
    /// A slot with no plug-in: it passes the sound through with the slot's latency, so a
    /// plug-in that could not be loaded does not change the song's timing.
    pub(crate) fn empty() -> Self {
        Self::with_block(PLUGIN_BLOCK)
    }

    /// An empty slot that processes `block` frames at a time (clamped to 1..=[`PLUGIN_BLOCK`]).
    pub(crate) fn with_block(block: usize) -> Self {
        let block = clamp_block(block);
        Self {
            job: crate::anticipate::Job::new(EffectWork {
                plugin: None,
                in_l: Box::new([0.0; PLUGIN_BLOCK]),
                in_r: Box::new([0.0; PLUGIN_BLOCK]),
                out_l: Box::new([0.0; PLUGIN_BLOCK]),
                out_r: Box::new([0.0; PLUGIN_BLOCK]),
                block,
                transport: Transport::default(),
            }),
            gather_l: [0.0; PLUGIN_BLOCK],
            gather_r: [0.0; PLUGIN_BLOCK],
            play_l: [0.0; PLUGIN_BLOCK],
            play_r: [0.0; PLUGIN_BLOCK],
            pos: 0,
            block,
            in_flight: false,
            pending: [(0, 0.0); MAX_PENDING],
            n_pending: 0,
            loaded: false,
            reported: 0,
            takes_settings: true,
            cloner: None,
        }
    }

    /// The block this slot processes: how many frames it is fed per call.
    pub(crate) fn block(&self) -> usize {
        self.block
    }

    /// Whether the slot renders ahead on a helper (a background track's full block).
    pub(crate) fn anticipative(&self) -> bool {
        self.block >= PLUGIN_BLOCK
    }

    /// The slot's own delay: two blocks when it renders ahead, one when it works in place.
    pub(crate) fn delay(&self) -> usize {
        slot_delay(self.block)
    }

    /// Changes the block. The in-flight block is dropped (the buffers are cleared), so the
    /// output may jump by up to one block at the change; that is what the live-track switch
    /// does when the user arms or selects another track. Allocation free: the buffers were
    /// sized at chain build.
    pub(crate) fn set_block(&mut self, block: usize) {
        let block = clamp_block(block);
        if block != self.block {
            self.block = block;
            self.clear();
        }
    }

    pub(crate) fn set_plugin(&mut self, plugin: Box<dyn BlockEffect>) {
        self.loaded = true;
        self.reported = plugin.latency_samples();
        self.takes_settings = plugin.takes_settings();
        self.cloner = plugin.boxed_clone();
        self.job.work_waiting().plugin = Some(plugin);
        self.clear();
    }

    pub(crate) fn has_plugin(&self) -> bool {
        self.loaded
    }

    /// The plug-in's own latency, in samples (not counting the block).
    pub(crate) fn reported_latency(&self) -> usize {
        self.reported
    }

    /// The slot's settings, one per parameter, for a plug-in that is driven by them.
    pub(crate) fn apply_settings(&mut self, settings: &[f32]) {
        if !self.takes_settings {
            return;
        }
        if let Some(p) = self.job.work_waiting().plugin.as_mut() {
            for (i, v) in settings.iter().enumerate() {
                p.set_param(i, v.clamp(0.0, 1.0));
            }
        }
    }

    pub(crate) fn set_param(&mut self, index: usize, norm: f32) {
        let norm = norm.clamp(0.0, 1.0);
        if !self.job.busy() {
            if let Some(p) = self.job.work().plugin.as_mut() {
                p.set_param(index, norm);
            }
        } else if self.n_pending < MAX_PENDING {
            // A helper has the plug-in: the change goes in before its next block.
            self.pending[self.n_pending] = (index as u32, norm);
            self.n_pending += 1;
        }
    }

    /// One frame in, one frame out ([`PluginSlot::delay`] frames late).
    #[inline]
    pub(crate) fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let out = (self.play_l[self.pos], self.play_r[self.pos]);
        self.gather_l[self.pos] = l;
        self.gather_r[self.pos] = r;
        self.pos += 1;
        if self.pos == self.block {
            self.pos = 0;
            self.boundary();
        }
        out
    }

    /// The end of a gathered block.
    fn boundary(&mut self) {
        let b = self.block;
        let anticipative = self.anticipative();
        self.job.wait();
        let pending = self.n_pending;
        self.n_pending = 0;
        let w = self.job.work();
        if let Some(p) = w.plugin.as_mut() {
            for &(index, norm) in &self.pending[..pending] {
                p.set_param(index as usize, norm);
            }
        }
        if anticipative {
            // The block the helper finished plays next; the one just gathered goes to it.
            if self.in_flight {
                self.play_l[..b].copy_from_slice(&w.out_l[..b]);
                self.play_r[..b].copy_from_slice(&w.out_r[..b]);
            } else {
                self.play_l[..b].fill(0.0);
                self.play_r[..b].fill(0.0);
            }
            w.in_l[..b].copy_from_slice(&self.gather_l[..b]);
            w.in_r[..b].copy_from_slice(&self.gather_r[..b]);
            w.block = b;
            w.transport = crate::plugin::transport();
            self.in_flight = true;
            self.job.queue();
        } else {
            w.in_l[..b].copy_from_slice(&self.gather_l[..b]);
            w.in_r[..b].copy_from_slice(&self.gather_r[..b]);
            w.block = b;
            w.transport = crate::plugin::transport();
            crate::anticipate::Work::run(w);
            self.play_l[..b].copy_from_slice(&w.out_l[..b]);
            self.play_r[..b].copy_from_slice(&w.out_r[..b]);
        }
    }

    fn clear(&mut self) {
        self.job.wait();
        self.gather_l.fill(0.0);
        self.gather_r.fill(0.0);
        self.play_l.fill(0.0);
        self.play_r.fill(0.0);
        let w = self.job.work();
        w.out_l.fill(0.0);
        w.out_r.fill(0.0);
        self.pos = 0;
        self.in_flight = false;
        self.n_pending = 0;
    }

    pub(crate) fn reset(&mut self) {
        self.clear();
        if let Some(p) = self.job.work().plugin.as_mut() {
            p.reset();
        }
    }
}

impl Clone for PluginSlot {
    /// A copy shares the plug-in when it can ([`BlockEffect::boxed_clone`]); otherwise it has
    /// none and passes the sound through.
    fn clone(&self) -> Self {
        let mut copy = Self::with_block(self.block);
        if let Some(p) = self.cloner.as_ref().and_then(|c| c.boxed_clone()) {
            copy.set_plugin(p);
        }
        copy
    }
}

impl fmt::Debug for PluginSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginSlot")
            .field("loaded", &self.loaded)
            .field("pos", &self.pos)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Doubles the sound and reports a latency; remembers parameter 0.
    struct Doubler {
        param: f32,
    }

    impl BlockEffect for Doubler {
        fn set_param(&mut self, index: usize, norm: f32) {
            if index == 0 {
                self.param = norm;
            }
        }
        fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            for i in 0..in_l.len() {
                out_l[i] = in_l[i] * 2.0;
                out_r[i] = in_r[i] * 2.0 * self.param;
            }
        }
        fn latency_samples(&self) -> usize {
            7
        }
        fn reset(&mut self) {}
    }

    #[test]
    fn an_empty_slot_passes_the_sound_two_blocks_late() {
        // A background slot renders ahead: the block gathered now plays two blocks later.
        let mut slot = PluginSlot::empty();
        let mut heard = Vec::new();
        for i in 0..PLUGIN_BLOCK * 3 {
            heard.push(slot.tick(i as f32, -(i as f32)).0);
        }
        assert!(heard[..2 * PLUGIN_BLOCK].iter().all(|x| *x == 0.0));
        for i in 0..PLUGIN_BLOCK {
            assert_eq!(heard[2 * PLUGIN_BLOCK + i], i as f32);
        }
        assert_eq!(slot.delay(), 2 * PLUGIN_BLOCK);
        assert!(!slot.has_plugin());
    }

    #[test]
    fn a_plugin_processes_whole_blocks_and_hears_its_parameters() {
        let mut slot = PluginSlot::empty();
        slot.set_plugin(Box::new(Doubler { param: 0.0 }));
        slot.set_param(0, 0.5);
        assert_eq!(slot.reported_latency(), 7);
        let mut last = (0.0, 0.0);
        for _ in 0..PLUGIN_BLOCK * 3 {
            last = slot.tick(0.25, 0.25);
        }
        assert_eq!(last, (0.5, 0.25));
        // A position outside 0..1 is put into range (taken at the next block when a helper
        // has the plug-in, so give it three).
        slot.set_param(0, 7.0);
        for _ in 0..PLUGIN_BLOCK * 4 {
            last = slot.tick(0.25, 0.25);
        }
        assert_eq!(last, (0.5, 0.5));
    }

    #[test]
    fn a_copy_of_a_slot_has_no_plugin() {
        let mut slot = PluginSlot::empty();
        slot.set_plugin(Box::new(Doubler { param: 1.0 }));
        assert!(!slot.clone().has_plugin());
    }

    #[test]
    fn the_slot_does_not_allocate_while_it_runs() {
        let mut slot = PluginSlot::empty();
        slot.set_plugin(Box::new(Doubler { param: 1.0 }));
        assert_no_alloc::assert_no_alloc(|| {
            for i in 0..PLUGIN_BLOCK * 4 {
                slot.set_param(0, 0.5);
                slot.tick(i as f32 * 0.001, 0.0);
            }
            slot.reset();
        });
    }

    #[test]
    fn a_smaller_block_is_a_shorter_latency_and_the_plugin_sees_that_block() {
        struct Seen(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl BlockEffect for Seen {
            fn set_param(&mut self, _index: usize, _norm: f32) {}
            fn process(
                &mut self,
                in_l: &[f32],
                in_r: &[f32],
                out_l: &mut [f32],
                out_r: &mut [f32],
            ) {
                self.0
                    .fetch_add(in_l.len(), std::sync::atomic::Ordering::Relaxed);
                for i in 0..in_l.len() {
                    out_l[i] = in_l[i];
                    out_r[i] = in_r[i];
                }
            }
            fn reset(&mut self) {}
        }
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut slot = PluginSlot::with_block(64);
        assert_eq!(slot.block(), 64);
        slot.set_plugin(Box::new(Seen(seen.clone())));
        let mut heard = Vec::new();
        for i in 0..128 {
            heard.push(slot.tick(i as f32, 0.0).0);
        }
        // One block late, not PLUGIN_BLOCK late.
        assert!(heard[..64].iter().all(|x| *x == 0.0));
        for i in 0..64 {
            assert_eq!(heard[64 + i], i as f32);
        }
        // Two 64-frame calls in 128 frames: the plug-in is fed exactly the slot's block.
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 128);
    }

    #[test]
    fn changing_the_block_keeps_the_buffers_and_does_not_allocate_while_it_runs() {
        let mut slot = PluginSlot::empty();
        slot.set_plugin(Box::new(Doubler { param: 1.0 }));
        // A block that is not a divisor of PLUGIN_BLOCK and one outside the range are both
        // accepted; the clamp keeps the buffers safe.
        assert_no_alloc::assert_no_alloc(|| {
            slot.set_block(333);
            for i in 0..700 {
                slot.tick(i as f32 * 0.001, 0.0);
            }
            slot.set_block(PLUGIN_BLOCK * 4);
            for i in 0..PLUGIN_BLOCK {
                slot.tick(i as f32 * 0.001, 0.0);
            }
            slot.set_block(1);
            for i in 0..10 {
                slot.tick(i as f32 * 0.001, 0.0);
            }
            slot.reset();
        });
        assert_eq!(slot.block(), 1);
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A plug-in that remembers the last transport it was given, and fills the output with it.
    struct Remembers(Arc<Mutex<Option<Transport>>>);

    impl BlockEffect for Remembers {
        fn set_param(&mut self, _index: usize, _norm: f32) {}

        fn set_transport(&mut self, transport: Transport) {
            if let Ok(mut slot) = self.0.lock() {
                *slot = Some(transport);
            }
        }

        fn process(&mut self, _in_l: &[f32], _in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            out_l.fill(0.0);
            out_r.fill(0.0);
        }

        fn reset(&mut self) {}
    }

    #[test]
    fn a_slot_gives_its_plugin_the_transport_of_each_block() {
        let seen = Arc::new(Mutex::new(None));
        let mut slot = PluginSlot::with_block(4);
        slot.set_plugin(Box::new(Remembers(Arc::clone(&seen))));
        let transport = Transport {
            tempo: 93.5,
            ppq: 20.25,
            bar_start: 16.0,
            signature_num: 7,
            signature_den: 8,
            playing: true,
        };
        set_transport(transport);
        for _ in 0..8 {
            let _ = slot.tick(0.1, -0.1);
        }
        let recorded = *seen.lock().expect("the test's own mutex");
        assert_eq!(recorded, Some(transport), "the plug-in saw the song's transport");
    }

    #[test]
    fn the_transport_is_kept_sane() {
        let fixed = Transport {
            tempo: f64::NAN,
            ppq: -4.0,
            bar_start: 9.0,
            signature_num: 0,
            signature_den: 3,
            playing: false,
        }
        .sane();
        assert_eq!(fixed.tempo, 120.0);
        assert_eq!(fixed.ppq, 0.0);
        assert_eq!(fixed.bar_start, 0.0);
        assert_eq!((fixed.signature_num, fixed.signature_den), (1, 4));
    }
}
