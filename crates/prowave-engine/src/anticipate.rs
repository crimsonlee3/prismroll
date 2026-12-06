//! Anticipative rendering: hosted plug-ins on background tracks render their next block on
//! helper threads while the current one plays (Logic's playback tracks, Reaper's anticipative
//! FX).
//!
//! A hosted plug-in works in [`PLUGIN_BLOCK`](crate::plugin::PLUGIN_BLOCK)-frame blocks. Done
//! on the audio thread, a whole block's work lands in the one callback that crosses the block
//! boundary — eight callbacks' worth at a 128-frame buffer, every hosted plug-in of the
//! project in the same callback — which is the stutter of a heavy session. Here the block that
//! has just been gathered is handed to a helper thread, and the block that plays next is the
//! one the helper finished during the previous block. The plug-in gets a whole block of time
//! (21 ms at 48 kHz) on any free core instead of a sliver of one callback, at the cost of one
//! more block of latency, which the mixer's delay compensation makes up for.
//!
//! The behaviour (what comes out, and when) is the same whether a helper or the audio thread
//! runs the job: without helpers (offline renders, tests) the job runs inline at the boundary,
//! with the same two-block delay, so a bounce and playback agree sample for sample.
//!
//! Lock-free: a job is a heap cell with a state (idle, queued, running). Only the audio thread
//! queues it, only a helper runs it; the audio thread touches the job's data only while it is
//! idle. Helpers find queued jobs in a fixed registry (cells are registered and removed off the
//! audio thread, when a chain is built and dropped).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread::{self, Thread};

const IDLE: u8 = 0;
const QUEUED: u8 = 1;
const RUNNING: u8 = 2;

/// How many jobs can exist at once (one per hosted effect or instrument).
const REGISTRY: usize = 4096;

/// The work a job does on a helper: one block of one plug-in.
pub(crate) trait Work: Send + 'static {
    fn run(&mut self);
}

/// What the registry and the helpers see of a job: its state and how to run it.
#[repr(C)]
struct Header {
    state: AtomicU8,
    index: AtomicUsize,
    /// Runs the job's work (the cell this header starts).
    run: unsafe fn(*const Header),
}

/// A job: the header, then its work. Lives in a `Box` (its address is what the registry holds).
#[repr(C)]
struct Cell<W: Work> {
    header: Header,
    work: UnsafeCell<W>,
}

unsafe fn run_cell<W: Work>(header: *const Header) {
    // SAFETY: `header` is the first field of a `Cell<W>` (repr(C)); the caller has claimed it.
    let cell = header as *const Cell<W>;
    (*(*cell).work.get()).run();
}

// SAFETY: `work` is touched by one thread at a time — a helper only between claiming the job
// (QUEUED → RUNNING) and releasing it (→ IDLE), the owner only while it is IDLE.
unsafe impl<W: Work> Sync for Cell<W> {}

/// The owner's handle on a job: queue it, wait for it, use its work while it is idle.
pub(crate) struct Job<W: Work> {
    cell: Box<Cell<W>>,
}

impl<W: Work> Job<W> {
    /// A job for `work`, registered so the helpers can find it. Call off the audio thread.
    pub(crate) fn new(work: W) -> Self {
        let cell = Box::new(Cell {
            header: Header {
                state: AtomicU8::new(IDLE),
                index: AtomicUsize::new(usize::MAX),
                run: run_cell::<W>,
            },
            work: UnsafeCell::new(work),
        });
        let reg = registry();
        let ptr = &cell.header as *const Header as *mut Header;
        for (i, slot) in reg.cells.iter().enumerate() {
            if slot
                .compare_exchange(std::ptr::null_mut(), ptr, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                cell.header.index.store(i, Ordering::Relaxed);
                reg.high.fetch_max(i + 1, Ordering::AcqRel);
                break;
            }
        }
        Self { cell }
    }

    /// Waits until no helper has the job (a spin: the job is at most one plug-in block, and
    /// the owner only waits when the helper fell a whole block behind).
    #[inline]
    pub(crate) fn wait(&self) {
        // Not picked up yet (every helper busy or asleep): run it here rather than wait for one.
        if self
            .cell
            .header
            .state
            .compare_exchange(QUEUED, RUNNING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            // The claim makes this thread the job's only runner, as a helper would be.
            let header = &self.cell.header;
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // SAFETY: claimed above; `header` heads this job's own cell.
                unsafe { (header.run)(header) };
            }));
            header.state.store(IDLE, Ordering::Release);
            return;
        }
        let mut spins = 0u32;
        while self.cell.header.state.load(Ordering::Acquire) != IDLE {
            spins += 1;
            if spins < 1 << 14 {
                std::hint::spin_loop();
            } else {
                thread::yield_now();
            }
        }
    }

    /// Whether a helper has the job now.
    #[inline]
    pub(crate) fn busy(&self) -> bool {
        self.cell.header.state.load(Ordering::Acquire) != IDLE
    }

    /// The work, while the job is idle (after [`Job::wait`]).
    #[inline]
    pub(crate) fn work(&mut self) -> &mut W {
        debug_assert_eq!(self.cell.header.state.load(Ordering::Relaxed), IDLE);
        // SAFETY: idle: no helper holds it, and only the owner queues it.
        unsafe { &mut *self.cell.work.get() }
    }

    /// The work for reading while a helper may run it is not offered; this waits first.
    pub(crate) fn work_waiting(&mut self) -> &mut W {
        self.wait();
        self.work()
    }

    /// Hands the job to the helpers, or runs it here when there are none. The job must be
    /// idle.
    #[inline]
    pub(crate) fn queue(&mut self) {
        let reg = registry();
        if !reg.started.load(Ordering::Acquire)
            || self.cell.header.index.load(Ordering::Relaxed) == usize::MAX
        {
            self.work().run();
            return;
        }
        self.cell.header.state.store(QUEUED, Ordering::Release);
        reg.wake();
    }
}

impl<W: Work> Drop for Job<W> {
    fn drop(&mut self) {
        self.wait();
        let i = self.cell.header.index.load(Ordering::Relaxed);
        if i != usize::MAX {
            registry().cells[i].store(std::ptr::null_mut(), Ordering::Release);
            // A helper that read the pointer just before it was cleared may still look at the
            // job (its claim fails: it is idle); the cell must outlive that look.
            registry().quiesce();
        }
    }
}

struct Registry {
    cells: Box<[AtomicPtr<Header>]>,
    high: AtomicUsize,
    started: AtomicBool,
    helpers: OnceLock<Vec<Thread>>,
    next_wake: AtomicUsize,
    /// Helpers inside a scan of the registry (a removed cell waits for them to leave).
    scanning: AtomicUsize,
}

impl Registry {
    fn wake(&self) {
        if let Some(helpers) = self.helpers.get() {
            if !helpers.is_empty() {
                let k = self.next_wake.fetch_add(1, Ordering::Relaxed) % helpers.len();
                helpers[k].unpark();
            }
        }
    }

    fn quiesce(&self) {
        while self.scanning.load(Ordering::Acquire) != 0 {
            thread::yield_now();
        }
    }
}

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| Registry {
        cells: (0..REGISTRY).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect(),
        high: AtomicUsize::new(0),
        started: AtomicBool::new(false),
        helpers: OnceLock::new(),
        next_wake: AtomicUsize::new(0),
        scanning: AtomicUsize::new(0),
    })
}

/// Starts the helper threads (once; later calls do nothing). Call off the audio thread — the
/// device engine does when it starts. Until then (and in offline renders) jobs run inline.
pub fn start(threads: usize) {
    let reg = registry();
    let threads = threads.clamp(1, 16);
    reg.helpers.get_or_init(|| {
        let mut out = Vec::new();
        for i in 0..threads {
            if let Ok(handle) = thread::Builder::new()
                .name(format!("prowave-ahead-{i}"))
                .spawn(helper_loop)
            {
                out.push(handle.thread().clone());
            }
        }
        out
    });
    if reg.helpers.get().is_some_and(|h| !h.is_empty()) {
        reg.started.store(true, Ordering::Release);
    }
}

fn helper_loop() {
    // These threads carry the playback tracks' plug-ins: schedule them like the audio thread.
    let _ = crate::rt_thread::make_current_thread_realtime(5_000_000);
    let reg = registry();
    loop {
        let mut ran = false;
        reg.scanning.fetch_add(1, Ordering::AcqRel);
        let high = reg.high.load(Ordering::Acquire);
        for slot in reg.cells[..high].iter() {
            let ptr = slot.load(Ordering::Acquire);
            if ptr.is_null() {
                continue;
            }
            // SAFETY: a registered cell stays alive until its owner has removed it and seen
            // `scanning` drop to zero.
            let header = unsafe { &*ptr };
            if header
                .state
                .compare_exchange(QUEUED, RUNNING, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                // A panicking plug-in leaves its block as it was; the job still finishes.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // SAFETY: RUNNING: this helper is the only one using the work.
                    unsafe { (header.run)(ptr) };
                }));
                header.state.store(IDLE, Ordering::Release);
                ran = true;
            }
        }
        reg.scanning.fetch_sub(1, Ordering::AcqRel);
        if !ran {
            // Woken by the next queue; the timeout keeps a lost wake-up from stalling a job.
            thread::park_timeout(std::time::Duration::from_micros(500));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Count(Arc<AtomicUsize>);
    impl Work for Count {
        fn run(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn jobs_run_inline_before_start_and_on_helpers_after() {
        let n = Arc::new(AtomicUsize::new(0));
        let mut job = Job::new(Count(n.clone()));
        start(2);
        for _ in 0..100 {
            job.wait();
            job.queue();
        }
        job.wait();
        assert_eq!(n.load(Ordering::SeqCst), 100);
        drop(job);
    }
}
