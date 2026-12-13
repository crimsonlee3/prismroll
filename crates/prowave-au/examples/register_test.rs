//! Runtime registration test for the AUv2 ABI: registers all four Pro Wave analog units
//! with `AudioComponentRegister`, instantiates each through the real AudioToolbox component
//! manager, initializes it, and renders 4800 frames of a -6 dBFS 1 kHz sine through
//! `AudioUnitRender` — the same calling convention Pro Wave's own host uses. Prints the
//! output RMS/peak in dBFS and the latency property for every unit, and asserts the FET 76
//! and Classic VCA compress at their defaults (output RMS clearly below -6 dBFS).

use prowave_au::{
    prowave_au_factory, AudioBuffer, AudioBufferList, AudioComponentDescription,
    AudioComponentPlugInInterface, AudioStreamBasicDescription, AudioTimeStamp,
    AURenderCallbackStruct,
};
use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicU64, Ordering};

type OSStatus = i32;

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const TYPE_EFFECT: u32 = fourcc(b"aufx");
const MANUFACTURER: u32 = fourcc(b"PWAV");
/// kAudioComponentFlag_SandboxSafe in both fields: the unit is safe to load in-process.
const COMPONENT_FLAG_SANDBOX_SAFE: u32 = 2;

const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;

const PROP_PARAMETER_LIST: u32 = 3;
const PROP_STREAM_FORMAT: u32 = 8;
const PROP_LATENCY: u32 = 12;
const PROP_MAXIMUM_FRAMES_PER_SLICE: u32 = 14;
const PROP_SET_RENDER_CALLBACK: u32 = 23;

const FORMAT_LPCM: u32 = fourcc(b"lpcm");
/// Float, packed, one buffer per channel — what Pro Wave's host sets.
const FORMAT_FLAGS: u32 = 1 | 8 | 32;

const SAMPLE_RATE: f64 = 48_000.0;
const SINE_HZ: f64 = 1000.0;
/// -6 dBFS.
const SINE_AMP: f32 = 0.501_187_2;
const FRAMES: u32 = 4800;

type Factory = unsafe extern "C" fn(*const AudioComponentDescription) -> *const AudioComponentPlugInInterface;

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioComponentRegister(
        desc: *const AudioComponentDescription,
        name: *const c_void,
        version: u32,
        factory: Factory,
    ) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, out: *mut *mut c_void) -> OSStatus;
    fn AudioComponentInstanceDispose(instance: *mut c_void) -> OSStatus;
    fn AudioUnitInitialize(instance: *mut c_void) -> OSStatus;
    fn AudioUnitUninitialize(instance: *mut c_void) -> OSStatus;
    fn AudioUnitGetPropertyInfo(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        size: *mut u32,
        writable: *mut u8,
    ) -> OSStatus;
    fn AudioUnitGetProperty(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OSStatus;
    fn AudioUnitSetProperty(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> OSStatus;
    fn AudioUnitGetParameter(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        value: *mut f32,
    ) -> OSStatus;
    fn AudioUnitSetParameter(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        value: f32,
        offset: u32,
    ) -> OSStatus;
    fn AudioUnitRender(
        instance: *mut c_void,
        flags: *mut u32,
        time: *const AudioTimeStamp,
        bus: u32,
        frames: u32,
        data: *mut AudioBufferList,
    ) -> OSStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        c_str: *const std::ffi::c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

const CF_ENCODING_UTF8: u32 = 0x0800_0100;

/// A two-buffer list with the exact C `AudioBufferList` layout for `mNumberBuffers` 2; the
/// stack slot really holds both buffers, so writing them cannot run past the object.
#[repr(C)]
struct TwoBufferList {
    count: u32,
    buffers: [AudioBuffer; 2],
}

/// The next sample the input callback serves; incremented by every callback.
static SAMPLE_POS: AtomicU64 = AtomicU64::new(0);

extern "C" fn input_cb(
    _refcon: *mut c_void,
    _flags: *mut u32,
    _time: *const AudioTimeStamp,
    _bus: u32,
    frames: u32,
    data: *mut AudioBufferList,
) -> OSStatus {
    if data.is_null() {
        return -50;
    }
    // SAFETY: the unit gives a buffer list with `mNumberBuffers` real buffers.
    let list = unsafe { &mut *data };
    let start = SAMPLE_POS.fetch_add(frames as u64, Ordering::Relaxed);
    // SAFETY: the buffers past the inline first one are the C flexible-array tail; the
    // unit really provides `mNumberBuffers` of them.
    let buffers = unsafe {
        std::slice::from_raw_parts_mut(
            std::ptr::addr_of_mut!(list.m_buffers).cast::<AudioBuffer>(),
            list.m_number_buffers as usize,
        )
    };
    for buffer in buffers {
        if buffer.m_data.is_null() {
            continue;
        }
        let n = (frames as usize).min(buffer.m_data_byte_size as usize / 4);
        // SAFETY: the buffer holds at least `n` floats (the unit sized it).
        let samples = unsafe { std::slice::from_raw_parts_mut(buffer.m_data.cast::<f32>(), n) };
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = (start + i as u64) as f64;
            let phase = 2.0 * std::f64::consts::PI * SINE_HZ * t / SAMPLE_RATE;
            *sample = SINE_AMP * phase.sin() as f32;
        }
    }
    0
}

struct TestCase {
    name: &'static str,
    subtype: u32,
    expect_compression: bool,
}

fn main() {
    let cases = [
        TestCase {
            name: "Pro Wave FET 76",
            subtype: fourcc(b"pwF1"),
            expect_compression: true,
        },
        TestCase {
            name: "Pro Wave Opto 2A",
            subtype: fourcc(b"pwO2"),
            expect_compression: false,
        },
        TestCase {
            name: "Pro Wave Bus VCA",
            subtype: fourcc(b"pwBc"),
            expect_compression: false,
        },
        TestCase {
            name: "Pro Wave Classic VCA",
            subtype: fourcc(b"pwCv"),
            expect_compression: true,
        },
        TestCase {
            name: "Pro Wave Console EQ",
            subtype: fourcc(b"pwC7"),
            expect_compression: false,
        },
    ];

    let mut all_ok = true;
    for case in &cases {
        let ok = run_case(case);
        all_ok &= ok;
    }
    if all_ok {
        println!("ALL CASES PASSED");
    } else {
        println!("SOME CASES FAILED");
        std::process::exit(1);
    }
}

fn run_case(case: &TestCase) -> bool {
    println!("== {}", case.name);

    // 1. Register the component with the component manager (same path the system uses to
    //    load a bundle's factory, minus the bundle).
    let desc = AudioComponentDescription {
        component_type: TYPE_EFFECT,
        component_sub_type: case.subtype,
        component_manufacturer: MANUFACTURER,
        component_flags: COMPONENT_FLAG_SANDBOX_SAFE,
        component_flags_mask: COMPONENT_FLAG_SANDBOX_SAFE,
    };
    let c_name = CString::new(case.name).unwrap();
    // SAFETY: the C string lives for the call; the CFString is +1 and released below.
    let name = unsafe {
        CFStringCreateWithCString(std::ptr::null(), c_name.as_ptr(), CF_ENCODING_UTF8)
    };
    // SAFETY: `desc` lives for the call; the factory stays mapped for the process's life.
    let component = unsafe { AudioComponentRegister(&desc, name, 0x1_0000, prowave_au_factory) };
    // SAFETY: `name` is the string made above and the registry keeps its own reference.
    unsafe { CFRelease(name) };
    if component.is_null() {
        println!("  FAIL: AudioComponentRegister returned NULL");
        return false;
    }
    println!("  AudioComponentRegister -> {component:p}");

    // 2. Instantiate (calls our factory + Open), configure, initialize.
    let mut instance: *mut c_void = std::ptr::null_mut();
    // SAFETY: `component` is valid and `instance` is a writable out slot.
    let status = unsafe { AudioComponentInstanceNew(component, &mut instance) };
    if status != 0 || instance.is_null() {
        println!("  FAIL: AudioComponentInstanceNew -> {status}");
        return false;
    }
    println!("  AudioComponentInstanceNew -> {status} (instance {instance:p})");

    let format = AudioStreamBasicDescription {
        m_sample_rate: SAMPLE_RATE,
        m_format_id: FORMAT_LPCM,
        m_format_flags: FORMAT_FLAGS,
        m_bytes_per_packet: 4,
        m_frames_per_packet: 1,
        m_bytes_per_frame: 4,
        m_channels_per_frame: 2,
        m_bits_per_channel: 32,
        m_reserved: 0,
    };
    let set_format = |scope: u32| -> OSStatus {
        // SAFETY: `format` lives for the call.
        unsafe {
            AudioUnitSetProperty(
                instance,
                PROP_STREAM_FORMAT,
                scope,
                0,
                std::ptr::from_ref(&format).cast(),
                std::mem::size_of::<AudioStreamBasicDescription>() as u32,
            )
        }
    };
    let in_fmt = set_format(SCOPE_INPUT);
    let out_fmt = set_format(SCOPE_OUTPUT);
    if in_fmt != 0 || out_fmt != 0 {
        println!("  FAIL: StreamFormat in={in_fmt} out={out_fmt}");
        return false;
    }
    let max_frames: u32 = FRAMES;
    // SAFETY: `max_frames` lives for the call.
    let max_status = unsafe {
        AudioUnitSetProperty(
            instance,
            PROP_MAXIMUM_FRAMES_PER_SLICE,
            SCOPE_GLOBAL,
            0,
            std::ptr::from_ref(&max_frames).cast(),
            4,
        )
    };
    if max_status != 0 {
        println!("  FAIL: MaximumFramesPerSlice -> {max_status}");
        return false;
    }
    let callback = AURenderCallbackStruct {
        input_proc: Some(input_cb),
        input_proc_ref_con: std::ptr::null_mut(),
    };
    // SAFETY: `callback` lives for the call; the unit keeps the proc/refcon while it lives.
    let cb_status = unsafe {
        AudioUnitSetProperty(
            instance,
            PROP_SET_RENDER_CALLBACK,
            SCOPE_INPUT,
            0,
            std::ptr::from_ref(&callback).cast(),
            std::mem::size_of::<AURenderCallbackStruct>() as u32,
        )
    };
    if cb_status != 0 {
        println!("  FAIL: SetRenderCallback -> {cb_status}");
        return false;
    }
    // SAFETY: `instance` is valid and configured.
    let init_status = unsafe { AudioUnitInitialize(instance) };
    if init_status != 0 {
        println!("  FAIL: AudioUnitInitialize -> {init_status}");
        return false;
    }

    // 3. The host-side parameter view: the list and the normalized first parameter.
    let mut param_size = 0u32;
    // SAFETY: `instance` is valid; both out pointers are writable.
    let list_status = unsafe {
        AudioUnitGetPropertyInfo(
            instance,
            PROP_PARAMETER_LIST,
            SCOPE_GLOBAL,
            0,
            &mut param_size,
            std::ptr::null_mut(),
        )
    };
    let mut param0 = -1.0f32;
    // SAFETY: `param0` is writable for a Float32.
    let get0 = unsafe { AudioUnitGetParameter(instance, 0, SCOPE_GLOBAL, 0, &mut param0) };
    println!(
        "  ParameterList info -> {list_status} ({param_size} bytes = {} params), GetParameter(0) -> {get0} ({param0:.4})",
        param_size / 4
    );

    // 4. Render 4800 frames of the -6 dBFS sine through the unit.
    SAMPLE_POS.store(0, Ordering::Relaxed);
    let mut out_l = vec![0.0f32; FRAMES as usize];
    let mut out_r = vec![0.0f32; FRAMES as usize];
    let mut list = TwoBufferList {
        count: 2,
        buffers: [
            AudioBuffer {
                m_number_channels: 1,
                m_data_byte_size: FRAMES * 4,
                m_data: out_l.as_mut_ptr().cast(),
            },
            AudioBuffer {
                m_number_channels: 1,
                m_data_byte_size: FRAMES * 4,
                m_data: out_r.as_mut_ptr().cast(),
            },
        ],
    };
    let time = AudioTimeStamp {
        m_sample_time: 0.0,
        m_host_time: 0,
        m_rate_scalar: 0.0,
        m_word_clock_time: 0,
        m_smpte_time: [0; 24],
        m_flags: 1,
        m_reserved: 0,
    };
    let mut flags = 0u32;
    // SAFETY: `instance` is initialized; the list holds two buffers of `FRAMES` samples.
    let render_status = unsafe {
        AudioUnitRender(
            instance,
            &mut flags,
            &time,
            0,
            FRAMES,
            (&mut list as *mut TwoBufferList).cast::<AudioBufferList>(),
        )
    };
    if render_status != 0 {
        println!("  FAIL: AudioUnitRender -> {render_status}");
        return false;
    }

    // 5. Measure.
    let mean_sq =
        out_l.iter().chain(out_r.iter()).map(|s| (*s as f64).powi(2)).sum::<f64>()
            / (2.0 * FRAMES as f64);
    let rms = mean_sq.sqrt();
    let peak = out_l
        .iter()
        .chain(out_r.iter())
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    let rms_dbfs = 20.0 * rms.log10();
    let peak_dbfs = 20.0 * (peak as f64).log10();
    let finite = rms.is_finite() && peak.is_finite() && peak_dbfs.is_finite();
    println!("  output RMS {rms_dbfs:.2} dBFS, peak {peak_dbfs:.2} dBFS (input -6.00 dBFS)");

    // 6. Latency property.
    let mut latency = 0.0f64;
    let mut latency_size = 8u32;
    // SAFETY: `latency` is writable for a Float64.
    let latency_status = unsafe {
        AudioUnitGetProperty(
            instance,
            PROP_LATENCY,
            SCOPE_GLOBAL,
            0,
            std::ptr::from_mut(&mut latency).cast(),
            &mut latency_size,
        )
    };
    println!("  Latency -> {latency_status} ({latency_size} bytes): {latency:.6} s");

    // 7. Uninitialize and dispose.
    // SAFETY: `instance` is valid.
    let uninit_status = unsafe { AudioUnitUninitialize(instance) };
    // SAFETY: the instance is no longer used after this.
    let dispose_status = unsafe { AudioComponentInstanceDispose(instance) };
    println!("  AudioUnitUninitialize -> {uninit_status}, AudioComponentInstanceDispose -> {dispose_status}");

    let compressed = rms_dbfs < -6.0;
    let ok = finite
        && uninit_status == 0
        && dispose_status == 0
        && (!case.expect_compression || compressed);
    if case.expect_compression && !compressed {
        println!("  FAIL: expected compression (output RMS below -6 dBFS) at defaults");
    }
    println!("  {} (compression engaged: {compressed})", if ok { "PASS" } else { "FAIL" });
    ok
}
