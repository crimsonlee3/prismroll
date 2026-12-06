//! Real-time scheduling for the strip helpers.
//!
//! The audio thread is real-time (Core Audio makes it so); the helpers that run strips beside
//! it were ordinary threads, so macOS was free to park them on an efficiency core or behind
//! other work (the user's own observation: "AI going on in the background" made playback
//! worse). The audio thread then waited on a helper that had not been scheduled. Logic's
//! workers are time-constrained threads on the performance cores; this gives ours the same
//! Mach time-constraint policy (a period of about one device buffer, half of it computation),
//! which is what puts a thread in the real-time band on Apple silicon.

/// Asks for real-time scheduling for the calling thread; best effort (a refusal is logged by
/// the caller and the thread keeps running at its normal priority).
#[cfg(target_os = "macos")]
pub fn make_current_thread_realtime(period_ns: u64) -> bool {
    #[repr(C)]
    struct TimeConstraint {
        period: u32,
        computation: u32,
        constraint: u32,
        preemptible: i32,
    }
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    extern "C" {
        fn mach_thread_self() -> u32;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn thread_policy_set(thread: u32, flavor: u32, policy: *const i32, count: u32) -> i32;
        fn pthread_set_qos_class_self_np(qos: u32, relative_priority: i32) -> i32;
    }
    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    const THREAD_TIME_CONSTRAINT_POLICY_COUNT: u32 = 4;
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    unsafe {
        // The performance cores first (the QoS hint), then the real-time band.
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
        let mut tb = Timebase { numer: 0, denom: 0 };
        if mach_timebase_info(&mut tb) != 0 || tb.numer == 0 {
            return false;
        }
        let to_abs = |ns: u64| (ns * tb.denom as u64 / tb.numer as u64).min(u32::MAX as u64) as u32;
        let policy = TimeConstraint {
            period: to_abs(period_ns),
            computation: to_abs(period_ns / 2),
            constraint: to_abs(period_ns),
            preemptible: 1,
        };
        thread_policy_set(
            mach_thread_self(),
            THREAD_TIME_CONSTRAINT_POLICY,
            &policy as *const TimeConstraint as *const i32,
            THREAD_TIME_CONSTRAINT_POLICY_COUNT,
        ) == 0
    }
}

/// Elsewhere the helpers keep their normal priority (Windows and Linux schedule them on the
/// performance cores already; Linux real-time needs rtkit, which cpal asks for on its own
/// thread).
#[cfg(not(target_os = "macos"))]
pub fn make_current_thread_realtime(_period_ns: u64) -> bool {
    false
}
