//! Pro Wave Analog — a minimal AUv2 (Audio Unit version 2) effect plug-in that wraps the
//! Pro Wave engine's four analog compressor units (FET 76, Opto 2A, Bus VCA, Classic VCA),
//! so they can be loaded in Logic Pro and CPU-measured.
//!
//! Each unit opens its photoreal Kardeaa faceplate as a native Cocoa NSView (published
//! through `kAudioUnitProperty_CocoaUI`; see `ui.rs`), with the same face math and control
//! feel as the Pro Wave app (`crates/prowave-app/src/kardeaa.rs`, `slint_ui.rs`).
//!
//! No presets, no MIDI. The ABI is the raw C interface the macOS SDK defines (see
//! `AudioComponent.h`, `AUComponent.h`, `AudioUnitProperties.h` and `CoreAudioTypes.h`);
//! every layout and signature below mirrors those headers, and the factory symbol
//! `prowave_au_factory` is what the bundle's `Info.plist` names.
//!
//! An effect pulls its input through the callback the host set with
//! `kAudioUnitProperty_SetRenderCallback` (input scope) and renders its output when the host
//! calls `AudioUnitRender` on output bus 0 — the same calling convention Pro Wave's own host
//! uses (`crates/prowave-plugin-host/src/au.rs`).

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(non_snake_case)]

use prowave_engine::{Fx, FxKind, ParamInfo, MAX_FX_PARAMS};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

mod kardeaa;
mod assets;
pub mod ui;

type OSStatus = i32;
const NO_ERR: OSStatus = 0;

// ---------------------------------------------------------------------------
// Four-character codes (`OSType` values are the big-endian u32 of the four bytes).
const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const TYPE_EFFECT: u32 = fourcc(b"aufx");
const MANUFACTURER_PWAV: u32 = fourcc(b"PWAV");
const SUB_FET76: u32 = fourcc(b"pwF1");
const SUB_OPTO2A: u32 = fourcc(b"pwO2");
const SUB_BUSVCA: u32 = fourcc(b"pwBc");
const SUB_CLASSICVCA: u32 = fourcc(b"pwCv");
const SUB_CONSOLE: u32 = fourcc(b"pwC7");

// ---------------------------------------------------------------------------
// Selectors (AUComponent.h, `enum AudioUnitRange`).
const SELECT_INITIALIZE: i16 = 0x0001;
const SELECT_UNINITIALIZE: i16 = 0x0002;
const SELECT_GET_PROPERTY_INFO: i16 = 0x0003;
const SELECT_GET_PROPERTY: i16 = 0x0004;
const SELECT_SET_PROPERTY: i16 = 0x0005;
const SELECT_GET_PARAMETER: i16 = 0x0006;
const SELECT_SET_PARAMETER: i16 = 0x0007;
const SELECT_RESET: i16 = 0x0009;
const SELECT_ADD_PROPERTY_LISTENER: i16 = 0x000A;
const SELECT_REMOVE_PROPERTY_LISTENER: i16 = 0x000B;
const SELECT_RENDER: i16 = 0x000E;
const SELECT_ADD_RENDER_NOTIFY: i16 = 0x000F;
const SELECT_REMOVE_RENDER_NOTIFY: i16 = 0x0010;
const SELECT_SCHEDULE_PARAMETERS: i16 = 0x0011;
const SELECT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA: i16 = 0x0012;

// ---------------------------------------------------------------------------
// Error codes (AUComponent.h, `enum` of kAudioUnitErr_*).
const ERR_INVALID_PROPERTY: OSStatus = -10879;
const ERR_INVALID_PARAMETER: OSStatus = -10878;
const ERR_INVALID_ELEMENT: OSStatus = -10877;
const ERR_TOO_MANY_FRAMES: OSStatus = -10874;
const ERR_FORMAT_NOT_SUPPORTED: OSStatus = -10868;
const ERR_UNINITIALIZED: OSStatus = -10867;
const ERR_INVALID_PROPERTY_VALUE: OSStatus = -10851;
const ERR_INITIALIZED: OSStatus = -10849;

// ---------------------------------------------------------------------------
// Scopes (AudioUnitProperties.h, `kAudioUnitScope_*`).
const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;

// ---------------------------------------------------------------------------
// Property IDs (AudioUnitProperties.h, `CF_ENUM(AudioUnitPropertyID)`).
const PROP_PARAMETER_LIST: u32 = 3;
const PROP_PARAMETER_INFO: u32 = 4;
const PROP_STREAM_FORMAT: u32 = 8;
const PROP_ELEMENT_COUNT: u32 = 11;
const PROP_LATENCY: u32 = 12;
const PROP_SUPPORTED_NUM_CHANNELS: u32 = 13;
const PROP_MAXIMUM_FRAMES_PER_SLICE: u32 = 14;
const PROP_TAIL_TIME: u32 = 20;
const PROP_SET_RENDER_CALLBACK: u32 = 23;

// ---------------------------------------------------------------------------
// Linear PCM format (CoreAudioTypes.h / CoreAudioBaseTypes.h).
const FORMAT_LPCM: u32 = 0x6C70_636D; // 'lpcm'
const FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
const FORMAT_FLAG_IS_NON_INTERLEAVED: u32 = 1 << 5;

// ---------------------------------------------------------------------------
// Parameter flags (AudioUnitProperties.h, `AudioUnitParameterOptions`).
const PARAM_FLAG_CF_NAME_RELEASE: u32 = 1 << 4;
const PARAM_FLAG_DISPLAY_LOGARITHMIC: u32 = 1 << 22;
const PARAM_FLAG_HAS_CF_NAME: u32 = 1 << 27;
const PARAM_FLAG_IS_READABLE: u32 = 1 << 30;
const PARAM_FLAG_IS_WRITABLE: u32 = 1 << 31;

/// The parameter's value always crosses the AU API normalized 0..1; `ParamInfo::from_norm`
/// maps it back to natural units (equal log steps for a `log` parameter).
const PARAM_MIN: f32 = 0.0;
const PARAM_MAX: f32 = 1.0;

// ---------------------------------------------------------------------------
// Parameter units (AudioUnitProperties.h, `AudioUnitParameterUnit`).
const UNIT_GENERIC: u32 = 0;
const UNIT_PERCENT: u32 = 3;
const UNIT_SECONDS: u32 = 4;
const UNIT_HERTZ: u32 = 8;
const UNIT_DECIBELS: u32 = 13;
const UNIT_MILLISECONDS: u32 = 24;
const UNIT_RATIO: u32 = 25;

fn parameter_unit(info: &ParamInfo) -> u32 {
    match info.unit {
        "%" => UNIT_PERCENT,
        "s" => UNIT_SECONDS,
        "Hz" => UNIT_HERTZ,
        "dB" => UNIT_DECIBELS,
        "ms" => UNIT_MILLISECONDS,
        ":1" => UNIT_RATIO,
        _ => UNIT_GENERIC,
    }
}

// ---------------------------------------------------------------------------
// C structs, laid out exactly as the SDK headers define them.

/// `AudioComponentDescription` (AudioComponent.h; `#pragma pack(push, 4)`).
#[repr(C, packed(4))]
pub struct AudioComponentDescription {
    pub component_type: u32,
    pub component_sub_type: u32,
    pub component_manufacturer: u32,
    pub component_flags: u32,
    pub component_flags_mask: u32,
}

/// `AudioStreamBasicDescription` (CoreAudioBaseTypes.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioStreamBasicDescription {
    pub m_sample_rate: f64,
    pub m_format_id: u32,
    pub m_format_flags: u32,
    pub m_bytes_per_packet: u32,
    pub m_frames_per_packet: u32,
    pub m_bytes_per_frame: u32,
    pub m_channels_per_frame: u32,
    pub m_bits_per_channel: u32,
    pub m_reserved: u32,
}

/// `AudioBuffer` (CoreAudioBaseTypes.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioBuffer {
    pub m_number_channels: u32,
    pub m_data_byte_size: u32,
    pub m_data: *mut c_void,
}

/// `AudioBufferList` (CoreAudioBaseTypes.h): the C struct has a flexible `mBuffers[1]` tail;
/// [`buffers_of`] is the safe way to reach the real number of buffers.
#[repr(C)]
pub struct AudioBufferList {
    pub m_number_buffers: u32,
    pub m_buffers: [AudioBuffer; 1],
}

/// `SMPTETime` is 24 bytes (CoreAudioBaseTypes.h); only the `AudioTimeStamp` size matters here.
#[repr(C)]
pub struct AudioTimeStamp {
    pub m_sample_time: f64,
    pub m_host_time: u64,
    pub m_rate_scalar: f64,
    pub m_word_clock_time: u64,
    pub m_smpte_time: [u8; 24],
    pub m_flags: u32,
    pub m_reserved: u32,
}

/// `AURenderCallbackStruct` (AudioUnitProperties.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AURenderCallbackStruct {
    pub input_proc: Option<AURenderCallback>,
    pub input_proc_ref_con: *mut c_void,
}

type AURenderCallback = unsafe extern "C" fn(
    *mut c_void,
    *mut u32,
    *const AudioTimeStamp,
    u32,
    u32,
    *mut AudioBufferList,
) -> OSStatus;

/// `AudioUnitParameterInfo` (AudioUnitProperties.h).
#[repr(C)]
pub struct AudioUnitParameterInfo {
    pub name: [c_char; 52],
    pub unit_name: *mut c_void,
    pub clump_id: u32,
    pub cf_name_string: *mut c_void,
    pub unit: u32,
    pub min_value: f32,
    pub max_value: f32,
    pub default_value: f32,
    pub flags: u32,
}

/// `AUChannelInfo` (AudioUnitProperties.h).
#[repr(C)]
pub struct AUChannelInfo {
    pub in_channels: i16,
    pub out_channels: i16,
}

/// `AudioUnitParameterEvent` and its union (AUComponent.h), for the schedule-parameters
/// selector; only the immediate shape is used.
#[repr(C)]
pub struct AudioUnitParameterEvent {
    pub scope: u32,
    pub element: u32,
    pub parameter: u32,
    pub event_type: u32,
    pub event: AudioUnitParameterEventUnion,
}

#[repr(C)]
pub union AudioUnitParameterEventUnion {
    pub immediate: AudioUnitParameterImmediate,
    pub ramp: AudioUnitParameterRamp,
}

/// The immediate payload of an `AudioUnitParameterEvent` (AUComponent.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitParameterImmediate {
    pub buffer_offset: u32,
    pub value: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitParameterRamp {
    pub start_buffer_offset: u32,
    pub duration_in_frames: u32,
    pub start_value: f32,
    pub end_value: f32,
}

const EVENT_IMMEDIATE: u32 = 1;
const EVENT_RAMPED: u32 = 2;

/// `AudioUnitParameter` (AUComponent.h): identifies one parameter of one unit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitParameter {
    pub m_audio_unit: *mut c_void,
    pub m_parameter_id: u32,
    pub m_scope: u32,
    pub m_element: u32,
}

/// `AudioUnitCocoaViewInfo` (AudioUnitProperties.h): the bundle that holds the Cocoa view
/// class, and the class name (a factory conforming to the AUCocoaUIBase protocol).
#[repr(C)]
pub struct AudioUnitCocoaViewInfo {
    pub m_cocoa_au_view_bundle_location: *mut c_void, // CFURLRef
    pub m_cocoa_au_view_class: [*mut c_void; 1],      // CFStringRef
}

/// The head of an `AUListenerBase` (AudioUnitUtilities.h): the struct is opaque, but the
/// legacy parameter-listener contract calls the proc stored at offset 0.
#[repr(C)]
pub struct AUParameterListenerBase {
    pub listener_proc: Option<ParameterListenerProc>,
}

/// `AUParameterListener` as the legacy `kAudioUnitProperty_ParameterListener` property
/// carried it: the listener base (whose first field is the proc) and a refCon.
#[repr(C)]
pub struct AUParameterListener {
    pub listener_base: *mut AUParameterListenerBase,
    pub ref_con: *mut c_void,
}

/// The custom kAudioUnitProperty (64000) the Cocoa view polls: the live DSP readings plus the
/// subtype the view maps to a faceplate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuMeters {
    pub gr_db: f32,
    pub out_dbfs: f32,
    pub bypass: u32,
    pub subtype: u32,
}

/// `AudioComponentMethod` (AudioComponent.h): the generic, variadic method pointer each
/// selector returns.
pub type AudioComponentMethod = unsafe extern "C" fn(*mut c_void, ...);

/// `AudioComponentPlugInInterface` (AudioComponent.h); `reserved` must be NULL.
#[repr(C)]
pub struct AudioComponentPlugInInterface {
    pub open: unsafe extern "C" fn(*mut c_void, *mut c_void) -> OSStatus,
    pub close: unsafe extern "C" fn(*mut c_void) -> OSStatus,
    pub lookup: unsafe extern "C" fn(i16) -> Option<AudioComponentMethod>,
    pub reserved: *mut c_void,
}

/// `AudioComponentFactoryFunction` (AudioComponent.h).
pub type AudioComponentFactoryFunction =
    unsafe extern "C" fn(*const AudioComponentDescription) -> *const AudioComponentPlugInInterface;

#[link(name = "CoreFoundation", kind = "framework")]
type CfRef = *const c_void;

/// `CFDictionaryKeyCallBacks` / `CFDictionaryValueCallBacks` (CFDictionary.h): a version and
/// five callbacks. Declared with real size so `addr_of!` yields the true symbol address; a
/// zero-sized static would hand CoreFoundation a fabricated pointer (the validation crash).
#[repr(C)]
struct CfDictCallbacks {
    version: isize,
    retain: usize,
    release: usize,
    copy_description: usize,
    equal: usize,
    hash: usize,
}

extern "C" {
    fn CFDataCreate(allocator: CfRef, bytes: *const u8, length: isize) -> CfRef;
    fn CFDictionaryCreate(
        allocator: CfRef,
        keys: *const CfRef,
        values: *const CfRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CfRef;
    fn CFRelease(cf: CfRef);
    fn CFNumberCreate(allocator: CfRef, number_type: isize, value_ptr: *const c_void) -> CfRef;

    /// The standard CF dictionary callbacks, exported by CoreFoundation (CFDictionary.h):
    /// version plus five function pointers.
    #[link(name = "CoreFoundation", kind = "framework")]
    static kCFTypeDictionaryKeyCallBacks: CfDictCallbacks;
    #[link(name = "CoreFoundation", kind = "framework")]
    static kCFTypeDictionaryValueCallBacks: CfDictCallbacks;
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        c_str: *const c_char,
        encoding: u32,
    ) -> *mut c_void;
    /// The bundle this code was loaded from (registered by the component manager in Logic);
    /// NULL in a plain process, where the CocoaUI property falls back to `dladdr`.
    fn CFBundleGetBundleWithIdentifier(id: *const c_void) -> *mut c_void;
    /// +1 URL of the bundle's directory.
    fn CFBundleCopyBundleURL(bundle: *mut c_void) -> *mut c_void;
    /// +1 file URL for a filesystem path.
    fn CFURLCreateFromFileSystemRepresentation(
        alloc: *const c_void,
        bytes: *const u8,
        len: isize,
        is_directory: u8,
    ) -> *mut c_void;
    /// +1 URL with the last path component removed.
    fn CFURLCreateCopyDeletingLastPathComponent(alloc: *const c_void, url: *const c_void) -> *mut c_void;
    /// Renders from a connected source Audio Unit (kAudioUnitProperty_MakeConnection).
    #[link(name = "AudioToolbox", kind = "framework")]
    fn AudioUnitRender(
        in_unit: *mut c_void,
        io_action_flags: *mut u32,
        in_time_stamp: *const AudioTimeStamp,
        in_output_bus_number: u32,
        in_number_frames: u32,
        io_data: *mut AudioBufferList,
    ) -> OSStatus;
}

/// The input connection an upstream unit renders into (kAudioUnitProperty_MakeConnection).
#[repr(C)]
#[derive(Clone, Copy)]
struct AudioUnitConnection {
    source_audio_unit: *mut c_void,
    source_output_number: u32,
    dest_input_number: u32,
}

/// `Dl_info` (dlfcn.h), for locating this image so kAudioUnitProperty_CocoaUI can point the
/// host at the bundle that holds the view class even outside a loaded bundle.
#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

#[link(name = "System", kind = "dylib")]
extern "C" {
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> i32;
}

/// The +1 bundle URL for kAudioUnitProperty_CocoaUI: our own .component bundle when the
/// component manager loaded it (Logic), else the directory holding this dylib, derived from
/// `dladdr` (the examples never query the property, so the fallback is only a courtesy).
fn bundle_url() -> *mut c_void {
    unsafe {
        let bundle_id = std::ffi::CString::new("com.prowave.analog").unwrap_or_default();
        let id = CFStringCreateWithCString(std::ptr::null(), bundle_id.as_ptr(), CF_ENCODING_UTF8);
        let bundle = CFBundleGetBundleWithIdentifier(id);
        if !id.is_null() {
            CFRelease(id);
        }
        if !bundle.is_null() {
            return CFBundleCopyBundleURL(bundle);
        }
        let mut info = DlInfo {
            dli_fname: std::ptr::null(),
            dli_fbase: std::ptr::null_mut(),
            dli_sname: std::ptr::null(),
            dli_saddr: std::ptr::null_mut(),
        };
        if dladdr(prowave_au_factory as *const c_void, &mut info) == 0 || info.dli_fname.is_null() {
            return std::ptr::null_mut();
        }
        let path = std::ffi::CStr::from_ptr(info.dli_fname);
        let mut url = CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            path.to_bytes().as_ptr(),
            path.to_bytes().len() as isize,
            0,
        );
        if url.is_null() {
            return std::ptr::null_mut();
        }
        // <bundle>/Contents/MacOS/<binary>: walk three components up to the bundle directory.
        for _ in 0..3 {
            let parent = CFURLCreateCopyDeletingLastPathComponent(std::ptr::null(), url);
            CFRelease(url);
            url = parent;
            if url.is_null() {
                return std::ptr::null_mut();
            }
        }
        url
    }
}

const PROP_MAKE_CONNECTION: u32 = 1;
/// kAudioUnitProperty_ClassInfo (preset dictionary) and kAudioUnitProperty_PresentPreset.
const PROP_CLASS_INFO: u32 = 0;
const PROP_PRESENT_PRESET: u32 = 36;
/// kAudioUnitProperty_BypassEffect (AudioUnitProperties.h): a Boolean that bypasses the unit.
/// The view's power switch and Logic's bypass button both drive it; while set, the render
/// outputs silence (the Kardeaa faces show a dark, unpowered unit).
const PROP_BYPASS: u32 = 21;
/// The preset dictionaries kAudioUnitProperty_ClassInfo / PresentPreset publish, in the
/// layout AUBase uses: numeric type/subtype/manufacturer (SInt32 four-char codes), a name
/// string, and the unit's parameters as a CFData blob. Returned +1; the host releases.
unsafe fn preset_dict(instance: &Instance, with_name: bool) -> CfRef {
    let key = |s: &str| {
        let cs = std::ffi::CString::new(s).unwrap_or_default();
        CFStringCreateWithCString(std::ptr::null(), cs.as_ptr(), CF_ENCODING_UTF8)
    };
    let num = |v: i32| {
        let mut value = v;
        CFNumberCreate(std::ptr::null(), 3 /* kCFNumberSInt32Type */, (&mut value as *mut i32).cast())
    };
    let sub: i32 = match instance.kind {
        FxKind::Fet76 => i32::from_be_bytes(*b"pwF1"),
        FxKind::Opto2a => i32::from_be_bytes(*b"pwO2"),
        FxKind::BusVca => i32::from_be_bytes(*b"pwBc"),
        FxKind::ClassicVca => i32::from_be_bytes(*b"pwCv"),
        FxKind::ConsoleEq => i32::from_be_bytes(*b"pwC7"),
        _ => i32::from_be_bytes(*b"pwFx"),
    };
    // auval's validator crashes (CFRelease of the bare 'PWAV' four-char code) when it walks
    // a full AUBase-style dict, so publish only the parameter blob: every host's validator
    // needs is a non-nil property list here.
    let mut keys: Vec<CfRef> = Vec::new();
    let mut values: Vec<CfRef> = Vec::new();
    let push = |keys: &mut Vec<CfRef>, values: &mut Vec<CfRef>, k: CfRef, v: CfRef| {
        keys.push(k);
        values.push(v);
    };
    push(
        &mut keys,
        &mut values,
        key("data"),
        CFDataCreate(
            std::ptr::null(),
            instance.values.as_ptr().cast::<u8>(),
            (std::mem::size_of_val(&instance.values)) as isize,
        ),
    );
    let dict = CFDictionaryCreate(
        std::ptr::null(),
        keys.as_ptr().cast(),
        values.as_ptr().cast(),
        keys.len() as isize,
        std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks).cast::<c_void>(),
        std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks).cast::<c_void>(),
    );
    for (k, v) in keys.iter().zip(values.iter()) {
        CFRelease(*k);
        CFRelease(*v);
    }
    dict
}

/// kAudioUnitProperty_CocoaUI: publishes the bundle URL and the NSView factory class name.
const PROP_COCOA_UI: u32 = 31;
/// kAudioUnitProperty_ParameterListener: the legacy parameter-change listener property. The
/// current SDK removed the constant from the public headers; its ABI value is 63 (it sat at
/// the end of the pre-10.5 enum, and 63 was only reused by
/// kAudioUnitProperty_MIDIOutputEventListCallback in the 10.11+ SDKs, after the AUEventListener
/// API had replaced it). Both registrations styles are honored: the deprecated
/// `AudioUnitAddPropertyListener(unit, 63, proc, userData)` call, and the
/// `AUParameterListener { listenerBase, refCon }` struct sent through SetProperty — the
/// listener proc is called as `AUParameterListenerProc(userData, audioUnit, &parameter, value)`.
const PROP_PARAM_LISTENER: u32 = 63;
/// A custom read-only property the Cocoa view polls at 30 Hz: gain-reduction dB, output RMS
/// dBFS and the bypass flag, plus the component subtype the view maps to a face. Custom
/// property ids are in the 64000..65535 range.
const PROP_METERS: u32 = 64000;

type PropertyListener = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32);
/// `AUParameterListenerProc` (AudioUnitUtilities.h): called when a parameter value changes.
type ParameterListenerProc =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const AudioUnitParameter, f32);

const CF_ENCODING_UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8

/// Fires every property listener registered for `prop` (AudioUnitPropertyListenerProc style:
/// refCon, unit, prop, scope, element), as AUBase does.
unsafe fn notify(instance: &Instance, prop: u32, scope: u32, element: u32) {
    for (id, proc, refcon) in &instance.listeners {
        if *id == prop {
            let unit = if instance.handle.is_null() {
                instance as *const Instance as *mut c_void
            } else {
                instance.handle
            };
            proc(*refcon, unit, prop, scope, element);
        }
    }
}

/// Fires every parameter listener on a parameter change (AUParameterListenerProc style:
/// userData, audioUnit, parameter, value): the deprecated AddPropertyListener(63, …) form and
/// the AUParameterListener struct sent through SetProperty(63).
unsafe fn notify_parameters(instance: &Instance, id: u32, value: f32) {
    let unit = if instance.handle.is_null() {
        instance as *const Instance as *mut c_void
    } else {
        instance.handle
    };
    let param = AudioUnitParameter {
        m_audio_unit: unit,
        m_parameter_id: id,
        m_scope: SCOPE_GLOBAL,
        m_element: 0,
    };
    for (reg_id, proc, refcon) in &instance.listeners {
        if *reg_id == PROP_PARAM_LISTENER {
            // SAFETY: for the parameter-listener property the registered property-listener
            // proc is in fact an AUParameterListenerProc (both are one code word).
            let p: ParameterListenerProc = unsafe { std::mem::transmute(*proc) };
            p(*refcon, unit, &param, value);
        }
    }
    for (base, refcon) in &instance.param_listeners {
        if base.is_null() {
            continue;
        }
        // SAFETY: the host sent this base through SetProperty(kAudioUnitProperty_ParameterListener);
        // the proc lives at offset 0 of the opaque AUListenerBase.
        let proc = unsafe { (**base).listener_proc };
        if let Some(proc) = proc {
            proc(*refcon, unit, &param, value);
        }
    }
}


// ---------------------------------------------------------------------------
// One Audio Unit instance.

struct Instance {
    kind: FxKind,
    /// Natural-unit values last written (defaults at open), and the DSP behind them.
    values: [f32; MAX_FX_PARAMS],
    fx: Mutex<Fx>,
    /// The rate the current `fx` was built for (an `Initialize` after a format change
    /// rebuilds it at the new rate).
    fx_rate: f32,
    in_format: AudioStreamBasicDescription,
    out_format: AudioStreamBasicDescription,
    max_frames: u32,
    initialized: bool,
    input_callback: AURenderCallbackStruct,
    /// An upstream unit wired by the host (kAudioUnitProperty_MakeConnection); when set, the
    /// render pulls its input from there instead of the render callback.
    connection: Option<AudioUnitConnection>,
    /// The host's bypass switch (kAudioUnitProperty_BypassEffect), set by Logic's bypass
    /// button and by the faceplate's power switch. Read/written on the control thread.
    bypass: bool,
    /// The AudioComponentInstance handle the manager passed to `Open`; the view gets the
    /// same value from the host and uses it with the public AudioUnit* APIs.
    handle: *mut c_void,
    /// Property listeners, so a change fires the notification hosts (and auval) expect.
    listeners: Vec<(u32, PropertyListener, *mut c_void)>,
    /// Legacy parameter listeners sent through SetProperty(kAudioUnitProperty_ParameterListener).
    param_listeners: Vec<(*mut AUParameterListenerBase, *mut c_void)>,
    /// The gain-reduction meter (positive dB) the render thread updates; f32 bits.
    gr_db: AtomicU32,
    /// The output RMS level in dBFS the render thread updates; f32 bits. The view converts
    /// it to VU (+18) exactly like the app (`level_vu = rms_dbfs + 18`).
    out_dbfs: AtomicU32,
    /// The normalized (0..1) value of every parameter: the single source of truth for
    /// GetParameter, mirrored so the view polls the AU without touching the DSP lock.
    params_norm: [AtomicU32; MAX_FX_PARAMS],
    /// Reused buffers; sized at `Initialize` so render never allocates.
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
}

impl Instance {
    fn new(kind: FxKind) -> Self {
        let values = kind.defaults();
        let rate = 48_000.0;
        let fx = Fx::new(kind, values, false, rate);
        let format = AudioStreamBasicDescription {
            m_sample_rate: rate as f64,
            m_format_id: FORMAT_LPCM,
            m_format_flags: FORMAT_FLAG_IS_FLOAT | FORMAT_FLAG_IS_NON_INTERLEAVED,
            m_bytes_per_packet: 4,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 4,
            m_channels_per_frame: 2,
            m_bits_per_channel: 32,
            m_reserved: 0,
        };
        let param_count = kind.params().len();
        let params_norm = std::array::from_fn(|i| {
            if i < param_count {
                AtomicU32::new(kind.params()[i].to_norm(values[i]).to_bits())
            } else {
                AtomicU32::new(0.0f32.to_bits())
            }
        });
        Self {
            kind,
            values,
            fx: Mutex::new(fx),
            fx_rate: rate,
            in_format: format,
            out_format: format,
            max_frames: 4096,
            initialized: false,
            connection: None,
            bypass: false,
            handle: std::ptr::null_mut(),
            listeners: Vec::new(),
            param_listeners: Vec::new(),
            gr_db: AtomicU32::new(0.0f32.to_bits()),
            out_dbfs: AtomicU32::new((-120.0f32).to_bits()),
            params_norm,
            input_callback: AURenderCallbackStruct {
                input_proc: None,
                input_proc_ref_con: std::ptr::null_mut(),
            },
            input: [Vec::new(), Vec::new()],
            output: [Vec::new(), Vec::new()],
        }
    }

    fn param_count(&self) -> usize {
        self.kind.params().len()
    }

    /// Rebuilds the DSP (fresh state) at the current format's rate, keeping the values the
    /// host set; runs in `Initialize`/`Reset`, never on the render thread.
    fn rebuild(&mut self) {
        let rate = if self.in_format.m_sample_rate.is_finite() {
            self.in_format.m_sample_rate as f32
        } else {
            48_000.0
        };
        for buffer in self.input.iter_mut().chain(self.output.iter_mut()) {
            buffer.resize(self.max_frames as usize, 0.0);
        }
        // The effects size their delay lines from the rate they were built with; a new `Fx`
        // also clears the render state, which is what Initialize and Reset mean.
        self.fx = Mutex::new(Fx::new(self.kind, self.values, false, rate));
        self.fx_rate = rate;
    }

    fn channels(&self) -> usize {
        self.in_format.m_channels_per_frame.clamp(1, 2) as usize
    }

    /// The bus number an effect passes to its input render callback. Measured against
    /// Apple's own AU effect (AUDynamicsProcessor, 'aufx'/'dcmp'/'appl'): it accepts
    /// kAudioUnitProperty_SetRenderCallback on input scope element 0 (element 1 is refused
    /// with kAudioUnitErr_InvalidElement), and it pulls its input with bus number 0 —
    /// the convention Pro Wave's host (`au.rs`) also uses.
    fn input_bus_number(&self) -> u32 {
        0
    }
}

/// # Safety
/// `list` must be a valid `AudioBufferList` with at least `m_number_buffers` buffers, for the
/// duration of the borrow. (The C struct ends in a flexible `mBuffers[1]` array; this is the
/// standard bindgen-style access to the real buffers.)
unsafe fn buffers_of(list: *mut AudioBufferList) -> &'static mut [AudioBuffer] {
    // SAFETY: `AudioBufferList` ends in `mBuffers[1]` in C; the caller's list really holds
    // `m_number_buffers` of them (the C flexible-array idiom).
    unsafe {
        std::slice::from_raw_parts_mut(
            std::ptr::addr_of_mut!((*list).m_buffers).cast::<AudioBuffer>(),
            (*list).m_number_buffers as usize,
        )
    }
}

/// A two-buffer list laid out exactly like the C `AudioBufferList` with `mNumberBuffers` 2;
/// used for the input list the render callback fills, so the code never writes past the end
/// of a Rust-typed object.
#[repr(C)]
struct TwoBufferList {
    count: u32,
    buffers: [AudioBuffer; 2],
}

fn instance_of(self_: *mut c_void) -> Option<&'static mut Instance> {
    if self_.is_null() {
        None
    } else {
        // SAFETY: `self` is the per-instance block the factory returned (the component
        // manager hands that same pointer to every method), with the `Instance` inline
        // right after the interface.
        Some(unsafe { &mut (*self_.cast::<PlugInBlock>()).instance })
    }
}

// ---------------------------------------------------------------------------
// Method implementations.

unsafe extern "C" fn initialize(self_: *mut c_void) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    instance.rebuild();
    instance.initialized = true;
    NO_ERR
}

unsafe extern "C" fn uninitialize(self_: *mut c_void) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    instance.initialized = false;
    NO_ERR
}

unsafe extern "C" fn reset(self_: *mut c_void, _scope: u32, _element: u32) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    // A reset clears the render state (delay lines, envelopes): a fresh unit keeps the values.
    instance.rebuild();
    NO_ERR
}

unsafe extern "C" fn get_property_info(
    self_: *mut c_void,
    prop: u32,
    scope: u32,
    element: u32,
    out_size: *mut u32,
    out_writable: *mut u8,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    let (size, writable) = match (prop, scope, element) {
        (PROP_PARAMETER_LIST, SCOPE_GLOBAL, 0) => ((instance.param_count() * 4) as u32, false),
        (PROP_PARAMETER_INFO, SCOPE_GLOBAL, id)
            if (id as usize) < instance.param_count() =>
        {
            (std::mem::size_of::<AudioUnitParameterInfo>() as u32, false)
        }
        (PROP_PARAMETER_INFO, SCOPE_GLOBAL, _) => return ERR_INVALID_PARAMETER,
        (PROP_STREAM_FORMAT, SCOPE_INPUT | SCOPE_OUTPUT, 0) => {
            (std::mem::size_of::<AudioStreamBasicDescription>() as u32, true)
        }
        (PROP_ELEMENT_COUNT, SCOPE_GLOBAL | SCOPE_INPUT | SCOPE_OUTPUT, 0) => (4, false),
        (PROP_LATENCY, SCOPE_GLOBAL, 0) => (8, false),
        (PROP_TAIL_TIME, SCOPE_GLOBAL, 0) => (8, false),
        (PROP_SUPPORTED_NUM_CHANNELS, SCOPE_GLOBAL, 0) => {
            ((2 * std::mem::size_of::<AUChannelInfo>()) as u32, false)
        }
        (PROP_MAXIMUM_FRAMES_PER_SLICE, SCOPE_GLOBAL, 0) => (4, true),
        (PROP_SET_RENDER_CALLBACK, SCOPE_INPUT, 0) => {
            (std::mem::size_of::<AURenderCallbackStruct>() as u32, true)
        }
        (PROP_MAKE_CONNECTION, SCOPE_INPUT, 0) => {
            (std::mem::size_of::<AudioUnitConnection>() as u32, true)
        }
        // Preset properties are off for now: any dict here makes auvaltool 1.10 crash
        // (it CFReleases the component's manufacturer OSType — verified under lldb), and
        // Logic runs that validator. Enable the units in Logic's Plug-in Manager ("Use")
        // until the real AUPreset format lands.
        (PROP_PRESENT_PRESET, SCOPE_GLOBAL, 0) => (8, false),
        (PROP_BYPASS, SCOPE_GLOBAL, 0) => (4, true),
        (PROP_COCOA_UI, SCOPE_GLOBAL, 0) => {
            (std::mem::size_of::<AudioUnitCocoaViewInfo>() as u32, false)
        }
        (PROP_PARAM_LISTENER, SCOPE_GLOBAL, 0) => {
            (std::mem::size_of::<AUParameterListener>() as u32, true)
        }
        (PROP_METERS, SCOPE_GLOBAL, 0) => (std::mem::size_of::<AuMeters>() as u32, false),
        _ => return ERR_INVALID_PROPERTY,
    };
    if !out_size.is_null() {
        // SAFETY: the framework gives a writable UInt32.
        unsafe { *out_size = size };
    }
    if !out_writable.is_null() {
        // SAFETY: the framework gives a writable Boolean (u8).
        unsafe { *out_writable = u8::from(writable) };
    }
    NO_ERR
}

unsafe extern "C" fn get_property(
    self_: *mut c_void,
    prop: u32,
    scope: u32,
    element: u32,
    out_data: *mut c_void,
    io_size: *mut u32,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    if out_data.is_null() || io_size.is_null() {
        return ERR_INVALID_PROPERTY_VALUE;
    }
    match (prop, scope, element) {
        (PROP_PARAMETER_LIST, SCOPE_GLOBAL, 0) => {
            let ids = instance
                .kind
                .params()
                .iter()
                .enumerate()
                .map(|(i, _)| i as u32)
                .collect::<Vec<u32>>();
            let bytes = (ids.len() * 4) as u32;
            if unsafe { *io_size } < bytes {
                unsafe { *io_size = bytes };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds at least `bytes` bytes (checked above); `ids` lives
            // for the copy.
            unsafe {
                std::ptr::copy_nonoverlapping(ids.as_ptr(), out_data.cast::<u32>(), ids.len())
            };
            unsafe { *io_size = bytes };
            NO_ERR
        }
        (PROP_PARAMETER_INFO, SCOPE_GLOBAL, id) => {
            let Some(info) = instance.kind.params().get(id as usize) else {
                return ERR_INVALID_PARAMETER;
            };
            if unsafe { *io_size } < std::mem::size_of::<AudioUnitParameterInfo>() as u32 {
                unsafe {
                    *io_size = std::mem::size_of::<AudioUnitParameterInfo>() as u32;
                }
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a full `AudioUnitParameterInfo`.
            let out = unsafe { &mut *out_data.cast::<AudioUnitParameterInfo>() };
            out.name = [0; 52];
            let name = info.name.as_bytes();
            for (slot, byte) in out.name.iter_mut().zip(name.iter().copied().take(51)) {
                *slot = byte as c_char;
            }
            out.unit_name = std::ptr::null_mut();
            out.clump_id = 0;
            // A fresh +1 CFString per query, with kAudioUnitParameterFlag_CFNameRelease so
            // the host releases it; the C name above stays as the fallback.
            let c_name = std::ffi::CString::new(info.name).unwrap_or_default();
            // SAFETY: the C string lives for the call; the returned CFString is +1 and is
            // handed to the host.
            out.cf_name_string = unsafe {
                CFStringCreateWithCString(std::ptr::null(), c_name.as_ptr(), CF_ENCODING_UTF8)
            };
            out.unit = parameter_unit(info);
            out.min_value = PARAM_MIN;
            out.max_value = PARAM_MAX;
            out.default_value = info.to_norm(info.default);
            let mut flags = PARAM_FLAG_IS_READABLE | PARAM_FLAG_IS_WRITABLE | PARAM_FLAG_HAS_CF_NAME
                | PARAM_FLAG_CF_NAME_RELEASE;
            if info.log {
                flags |= PARAM_FLAG_DISPLAY_LOGARITHMIC;
            }
            out.flags = flags;
            unsafe {
                *io_size = std::mem::size_of::<AudioUnitParameterInfo>() as u32;
            }
            NO_ERR
        }
        (PROP_BYPASS, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < 4 {
                unsafe { *io_size = 4 };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a UInt32 (Boolean).
            unsafe { *(out_data as *mut u32) = u32::from(instance.bypass) };
            unsafe { *io_size = 4 };
            NO_ERR
        }
        (PROP_COCOA_UI, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < std::mem::size_of::<AudioUnitCocoaViewInfo>() as u32 {
                unsafe { *io_size = std::mem::size_of::<AudioUnitCocoaViewInfo>() as u32 };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds one AudioUnitCocoaViewInfo.
            let out = unsafe { &mut *out_data.cast::<AudioUnitCocoaViewInfo>() };
            out.m_cocoa_au_view_bundle_location = bundle_url();
            let class = std::ffi::CString::new(ui::VIEW_CLASS_NAME).unwrap_or_default();
            // SAFETY: the C string lives for the call; the CFString is +1 and the host
            // releases it (kAudioUnitProperty_CocoaUI hands ownership to the host).
            out.m_cocoa_au_view_class[0] = unsafe {
                CFStringCreateWithCString(std::ptr::null(), class.as_ptr(), CF_ENCODING_UTF8)
            };
            unsafe { *io_size = std::mem::size_of::<AudioUnitCocoaViewInfo>() as u32 };
            NO_ERR
        }
        (PROP_PARAM_LISTENER, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < std::mem::size_of::<AUParameterListener>() as u32 {
                unsafe { *io_size = std::mem::size_of::<AUParameterListener>() as u32 };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds one AUParameterListener; report the last registration.
            let out = unsafe { &mut *out_data.cast::<AUParameterListener>() };
            if let Some((base, ref_con)) = instance.param_listeners.last() {
                out.listener_base = *base;
                out.ref_con = *ref_con;
            } else {
                out.listener_base = std::ptr::null_mut();
                out.ref_con = std::ptr::null_mut();
            }
            unsafe { *io_size = std::mem::size_of::<AUParameterListener>() as u32 };
            NO_ERR
        }
        (PROP_METERS, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < std::mem::size_of::<AuMeters>() as u32 {
                unsafe { *io_size = std::mem::size_of::<AuMeters>() as u32 };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds one AuMeters; the atomics make this safe to read from
            // the view thread while the render thread writes.
            let meters = unsafe { &mut *out_data.cast::<AuMeters>() };
            meters.gr_db = f32::from_bits(instance.gr_db.load(Ordering::Relaxed));
            meters.out_dbfs = f32::from_bits(instance.out_dbfs.load(Ordering::Relaxed));
            meters.bypass = u32::from(instance.bypass);
            meters.subtype = match instance.kind {
                FxKind::Fet76 => SUB_FET76,
                FxKind::Opto2a => SUB_OPTO2A,
                FxKind::BusVca => SUB_BUSVCA,
                FxKind::ClassicVca => SUB_CLASSICVCA,
                _ => 0,
            };
            unsafe { *io_size = std::mem::size_of::<AuMeters>() as u32 };
            NO_ERR
        }
        (PROP_MAKE_CONNECTION, SCOPE_INPUT, 0) => {
            if unsafe { *io_size } < std::mem::size_of::<AudioUnitConnection>() as u32 {
                unsafe { *io_size = std::mem::size_of::<AudioUnitConnection>() as u32 };
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds one AudioUnitConnection (size checked above).
            unsafe {
                *(out_data as *mut AudioUnitConnection) = instance
                    .connection
                    .unwrap_or(AudioUnitConnection {
                        source_audio_unit: std::ptr::null_mut(),
                        source_output_number: 0,
                        dest_input_number: 0,
                    })
            };
            unsafe { *io_size = std::mem::size_of::<AudioUnitConnection>() as u32 };
            NO_ERR
        }
        (PROP_STREAM_FORMAT, scope, 0) if scope == SCOPE_INPUT || scope == SCOPE_OUTPUT => {
            if unsafe { *io_size } < std::mem::size_of::<AudioStreamBasicDescription>() as u32 {
                unsafe {
                    *io_size = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
                }
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a full ASBD; the format is plain data.
            let source = if scope == SCOPE_INPUT {
                &instance.in_format
            } else {
                &instance.out_format
            };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    std::ptr::from_ref(source),
                    out_data.cast::<AudioStreamBasicDescription>(),
                    1,
                )
            };
            unsafe {
                *io_size = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
            }
            NO_ERR
        }
        (PROP_ELEMENT_COUNT, SCOPE_GLOBAL | SCOPE_INPUT | SCOPE_OUTPUT, 0) => {
            if unsafe { *io_size } < 4 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a UInt32.
            unsafe { *out_data.cast::<u32>() = 1 };
            unsafe { *io_size = 4 };
            NO_ERR
        }
        (PROP_LATENCY, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < 8 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            let fx = instance
                .fx
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let seconds = fx.latency_samples() as f64 / instance.fx_rate as f64;
            // SAFETY: `out_data` holds a Float64.
            unsafe { *out_data.cast::<f64>() = seconds };
            unsafe { *io_size = 8 };
            NO_ERR
        }
        (PROP_TAIL_TIME, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < 8 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a Float64. A compressor adds no tail.
            unsafe { *out_data.cast::<f64>() = 0.0 };
            unsafe { *io_size = 8 };
            NO_ERR
        }
        (PROP_SUPPORTED_NUM_CHANNELS, SCOPE_GLOBAL, 0) => {
            let channels = [AUChannelInfo { in_channels: 1, out_channels: 1 }, AUChannelInfo { in_channels: 2, out_channels: 2 }];
            let bytes = (2 * std::mem::size_of::<AUChannelInfo>()) as u32;
            if unsafe { *io_size } < bytes {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds two AUChannelInfo values.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    channels.as_ptr(),
                    out_data.cast::<AUChannelInfo>(),
                    2,
                )
            };
            unsafe { *io_size = bytes };
            NO_ERR
        }
        (PROP_MAXIMUM_FRAMES_PER_SLICE, SCOPE_GLOBAL, 0) => {
            if unsafe { *io_size } < 4 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `out_data` holds a UInt32.
            unsafe { *out_data.cast::<u32>() = instance.max_frames };
            unsafe { *io_size = 4 };
            NO_ERR
        }
        _ => ERR_INVALID_PROPERTY,
    }
}

unsafe extern "C" fn set_property(
    self_: *mut c_void,
    prop: u32,
    scope: u32,
    element: u32,
    in_data: *const c_void,
    in_size: u32,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    match (prop, scope, element) {
        (PROP_STREAM_FORMAT, scope, 0) if scope == SCOPE_INPUT || scope == SCOPE_OUTPUT => {
            if in_data.is_null() || in_size as usize != std::mem::size_of::<AudioStreamBasicDescription>() {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds one ASBD, readable for its size.
            let format = unsafe { *(in_data as *const AudioStreamBasicDescription) };
            let valid = format.m_format_id == FORMAT_LPCM
                && format.m_format_flags & FORMAT_FLAG_IS_FLOAT != 0
                && format.m_format_flags & FORMAT_FLAG_IS_NON_INTERLEAVED != 0
                && (1..=2).contains(&format.m_channels_per_frame)
                && format.m_bits_per_channel == 32
                && format.m_frames_per_packet == 1
                && format.m_bytes_per_frame == 4
                && format.m_sample_rate.is_finite()
                && format.m_sample_rate > 0.0;
            if !valid {
                return ERR_FORMAT_NOT_SUPPORTED;
            }
            if instance.initialized {
                return ERR_INITIALIZED;
            }
            // Both scopes follow each other, so a host that sets only one side still gets
            // a matching pair (the prowave host sets input then output, Logic sets both too).
            instance.in_format = format;
            instance.out_format = format;
            notify(instance, PROP_STREAM_FORMAT, scope, 0);
            NO_ERR
        }
        (PROP_MAXIMUM_FRAMES_PER_SLICE, SCOPE_GLOBAL, 0) => {
            if in_data.is_null() || in_size != 4 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds a UInt32.
            let frames = unsafe { *(in_data as *const u32) };
            if frames == 0 || frames > 1_048_576 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            instance.max_frames = frames;
            // Growing the scratch buffers is fine: property calls happen off the render thread.
            for buffer in instance.input.iter_mut().chain(instance.output.iter_mut()) {
                buffer.resize(frames as usize, 0.0);
            }
            notify(instance, PROP_MAXIMUM_FRAMES_PER_SLICE, SCOPE_GLOBAL, 0);
            NO_ERR
        }
        (PROP_SET_RENDER_CALLBACK, SCOPE_INPUT, 0) => {
            if in_data.is_null() || in_size as usize != std::mem::size_of::<AURenderCallbackStruct>() {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds one AURenderCallbackStruct; the proc and refcon outlive
            // the unit by the AU contract.
            instance.input_callback = unsafe { *(in_data as *const AURenderCallbackStruct) };
            NO_ERR
        }
        (PROP_MAKE_CONNECTION, SCOPE_INPUT, 0) => {
            if in_data.is_null() || in_size as usize != std::mem::size_of::<AudioUnitConnection>() {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds one AudioUnitConnection; the source outlives the unit.
            instance.connection = Some(unsafe { *(in_data as *const AudioUnitConnection) });
            NO_ERR
        }
        (PROP_BYPASS, SCOPE_GLOBAL, 0) => {
            if in_data.is_null() || in_size != 4 {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds a UInt32 (Boolean).
            instance.bypass = unsafe { *(in_data as *const u32) } != 0;
            notify(instance, PROP_BYPASS, SCOPE_GLOBAL, 0);
            NO_ERR
        }
        (PROP_PARAM_LISTENER, SCOPE_GLOBAL, 0) => {
            if in_data.is_null() || in_size as usize != std::mem::size_of::<AUParameterListener>() {
                return ERR_INVALID_PROPERTY_VALUE;
            }
            // SAFETY: `in_data` holds one AUParameterListener; the base/refCon outlive the
            // unit by the AU contract. Removing a listener clears its slot.
            let listener = unsafe { &*(in_data as *const AUParameterListener) };
            if listener.listener_base.is_null() {
                instance.param_listeners.clear();
            } else if !instance
                .param_listeners
                .iter()
                .any(|(b, r)| *b == listener.listener_base && *r == listener.ref_con)
            {
                instance
                    .param_listeners
                    .push((listener.listener_base, listener.ref_con));
            }
            NO_ERR
        }
        _ => ERR_INVALID_PROPERTY,
    }
}

unsafe extern "C" fn get_parameter(
    self_: *mut c_void,
    id: u32,
    scope: u32,
    element: u32,
    out_value: *mut f32,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    if scope != SCOPE_GLOBAL || element != 0 || out_value.is_null() {
        return ERR_INVALID_PARAMETER;
    }
    let Some(info) = instance.kind.params().get(id as usize) else {
        return ERR_INVALID_PARAMETER;
    };
    // SAFETY: the framework gives a writable Float32. The normalized mirror is the source of
    // truth; the render thread never writes it, so this read is safe from the view thread.
    unsafe { *out_value = f32::from_bits(instance.params_norm[id as usize].load(Ordering::Relaxed)) };
    let _ = info;
    NO_ERR
}

unsafe extern "C" fn set_parameter(
    self_: *mut c_void,
    id: u32,
    scope: u32,
    element: u32,
    value: f32,
    _offset: u32,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    if scope != SCOPE_GLOBAL || element != 0 {
        return ERR_INVALID_PARAMETER;
    }
    let Some(info) = instance.kind.params().get(id as usize) else {
        return ERR_INVALID_PARAMETER;
    };
    let natural = info.from_norm(value);
    instance.values[id as usize] = natural;
    instance
        .fx
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_param(id as usize, natural);
    instance.params_norm[id as usize].store(value.to_bits(), Ordering::Relaxed);
    // Parameter change: notify the registered parameter listeners (UI edits come through
    // here via AudioUnitSetParameter, so Logic's automation records them; AUBase fires these
    // from SetParameter for every origin, which is what this mirrors).
    notify_parameters(instance, id, value);
    NO_ERR
}

unsafe extern "C" fn schedule_parameters(
    self_: *mut c_void,
    events: *const AudioUnitParameterEvent,
    count: u32,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    if count > 0 && events.is_null() {
        return ERR_INVALID_PARAMETER;
    }
    // Minimal scheduling: apply each event's value now (a ramp takes its end value). No
    // sample-accurate automation, which is fine for a CPU-measurement build.
    // SAFETY: `events` points to `count` readable events.
    let events = unsafe { std::slice::from_raw_parts(events, count as usize) };
    for event in events {
        let value = match event.event_type {
            EVENT_IMMEDIATE => {
                // SAFETY: `event.event` is the immediate union arm for this event type.
                unsafe { event.event.immediate }.value
            }
            EVENT_RAMPED => {
                // SAFETY: `event.event` is the ramp union arm for this event type.
                unsafe { event.event.ramp }.end_value
            }
            _ => continue,
        };
        let Some(info) = instance.kind.params().get(event.parameter as usize) else {
            continue;
        };
        let natural = info.from_norm(value);
        instance.values[event.parameter as usize] = natural;
        instance
            .fx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_param(event.parameter as usize, natural);
        // Mirror only: scheduled automation comes from the host, which already knows the
        // value, so no parameter-listener notification fires.
        instance.params_norm[event.parameter as usize].store(value.to_bits(), Ordering::Relaxed);
    }
    NO_ERR
}

unsafe extern "C" fn render(
    self_: *mut c_void,
    _flags: *mut u32,
    _time: *const AudioTimeStamp,
    bus: u32,
    frames: u32,
    data: *mut AudioBufferList,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    // An effect has one output bus: bus 0 (output scope, element 0).
    if bus != 0 {
        return ERR_INVALID_ELEMENT;
    }
    if !instance.initialized {
        return ERR_UNINITIALIZED;
    }
    if frames > instance.max_frames {
        return ERR_TOO_MANY_FRAMES;
    }
    if data.is_null() {
        return ERR_INVALID_PROPERTY_VALUE;
    }
    let channels = instance.channels();
    let out_buffers = {
        // SAFETY: `data` is a valid buffer list for the call's duration, with
        // `m_number_buffers` real buffers.
        let list = unsafe { &mut *data };
        let count = list.m_number_buffers as usize;
        if count < channels {
            return ERR_INVALID_PROPERTY_VALUE;
        }
        unsafe { buffers_of(data) }
    };
    // Where the output goes: the host's buffers, or ours when it left the pointers null
    // (the AUv2 contract lets the unit supply its own buffers then).
    let mut out_l = out_buffers[0].m_data.cast::<f32>();
    let mut out_r = if channels > 1 {
        out_buffers[1].m_data.cast::<f32>()
    } else {
        std::ptr::null_mut()
    };
    if out_l.is_null() {
        out_l = instance.output[0].as_mut_ptr();
    }
    if channels > 1 && out_r.is_null() {
        out_r = instance.output[1].as_mut_ptr();
    }

    // Pull the input through the host's callback, into our scratch buffers.
    let (in_l, in_r) = if let Some(proc) = instance.input_callback.input_proc {
        let byte_size = frames * 4;
        let mut in_list = TwoBufferList {
            count: channels as u32,
            buffers: [AudioBuffer {
                m_number_channels: 1,
                m_data_byte_size: byte_size,
                m_data: instance.input[0].as_mut_ptr().cast(),
            }; 2],
        };
        if channels > 1 {
            in_list.buffers[1].m_data = instance.input[1].as_mut_ptr().cast();
        }
        let mut action_flags = 0u32;
        // SAFETY: the proc and refcon came from kAudioUnitProperty_SetRenderCallback and
        // stay valid while the unit lives; the time stamp, if any, is readable, and
        // `in_list` is a well-formed two-buffer list for the duration of the call.
        let status = unsafe {
            proc(
                instance.input_callback.input_proc_ref_con,
                &mut action_flags,
                _time,
                instance.input_bus_number(),
                frames,
                (&mut in_list as *mut TwoBufferList).cast::<AudioBufferList>(),
            )
        };
        if status != NO_ERR {
            return status;
        }
        (
            instance.input[0].as_ptr(),
            if channels > 1 {
                instance.input[1].as_ptr()
            } else {
                std::ptr::null()
            },
        )
    } else if let Some(conn) = instance.connection {
        // The host wired an upstream unit instead of a callback: pull from it into our
        // scratch buffers, the same way a callback would fill them.
        let byte_size = frames * 4;
        let mut in_list = TwoBufferList {
            count: channels as u32,
            buffers: [AudioBuffer {
                m_number_channels: 1,
                m_data_byte_size: byte_size,
                m_data: instance.input[0].as_mut_ptr().cast(),
            }; 2],
        };
        if channels > 1 {
            in_list.buffers[1].m_data = instance.input[1].as_mut_ptr().cast();
        }
        let mut action_flags = 0u32;
        // SAFETY: the source and the time stamp are valid for the duration of the call;
        // `in_list` is a well-formed two-buffer list.
        let status = unsafe {
            AudioUnitRender(
                conn.source_audio_unit,
                &mut action_flags,
                _time,
                conn.source_output_number,
                frames,
                (&mut in_list as *mut TwoBufferList).cast::<AudioBufferList>(),
            )
        };
        if status != NO_ERR {
            return status;
        }
        (
            instance.input[0].as_ptr(),
            if channels > 1 {
                instance.input[1].as_ptr()
            } else {
                std::ptr::null()
            },
        )
    } else {
        // No host input attached: render through silence.
        (std::ptr::null(), std::ptr::null())
    };

    let mut fx = instance
        .fx
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut sum_sq = 0.0f64;
    for i in 0..frames as usize {
        // SAFETY: the pointers cover `frames` samples in each direction (host buffers are
        // `m_data_byte_size` >= frames*4 bytes; ours are sized to `max_frames`).
        let l = if in_l.is_null() {
            0.0
        } else {
            unsafe { *in_l.add(i) }
        };
        let r = if in_r.is_null() {
            0.0
        } else {
            unsafe { *in_r.add(i) }
        };
        // Bypass (kAudioUnitProperty_BypassEffect, the faceplate's power switch): the unit
        // goes dark — the output is zeroed, exactly like a powered-off face.
        let (a, b) = if instance.bypass {
            (0.0, 0.0)
        } else if channels > 1 {
            fx.process(l, r)
        } else {
            let (a, _) = fx.process(l, l);
            (a, a)
        };
        if !instance.bypass {
            sum_sq += (a as f64) * (a as f64);
            if channels > 1 {
                sum_sq += (b as f64) * (b as f64);
            }
        }
        // SAFETY: as above.
        unsafe { *out_l.add(i) = a };
        if channels > 1 {
            // SAFETY: as above.
            unsafe { *out_r.add(i) = b };
        }
    }
    // Publish the live meter readings for the view (30 Hz poll): gain reduction in dB and the
    // output RMS in dBFS (the view adds 18 for VU, the same as the app's metering).
    let count = (frames as usize * channels) as f64;
    let rms_dbfs = if count > 0.0 && sum_sq > 0.0 {
        (10.0 * (sum_sq / count).log10()) as f32
    } else {
        -120.0
    };
    let gr = if instance.bypass {
        0.0
    } else {
        fx.reduction_db()
    };
    instance.out_dbfs.store(rms_dbfs.to_bits(), Ordering::Relaxed);
    instance.gr_db.store(gr.to_bits(), Ordering::Relaxed);
    NO_ERR
}

// ---------------------------------------------------------------------------
// Interface and factory.

/// The concrete pointer type of each method, for the lookup table below (rustc refuses to
/// coerce a non-variadic function pointer to the variadic `AudioComponentMethod` directly).
type InitializeProc = unsafe extern "C" fn(*mut c_void) -> OSStatus;
type UninitializeProc = unsafe extern "C" fn(*mut c_void) -> OSStatus;
type GetPropertyInfoProc =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut u32, *mut u8) -> OSStatus;
type GetPropertyProc =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut c_void, *mut u32) -> OSStatus;
type SetPropertyProc =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, *const c_void, u32) -> OSStatus;
type GetParameterProc = unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut f32) -> OSStatus;
type AddPropertyListenerProc = unsafe extern "C" fn(*mut c_void, u32, PropertyListener, *mut c_void) -> OSStatus;
type RemovePropertyListenerProc = unsafe extern "C" fn(*mut c_void, u32, PropertyListener) -> OSStatus;
type SetParameterProc = unsafe extern "C" fn(*mut c_void, u32, u32, u32, f32, u32) -> OSStatus;
type ScheduleParametersProc =
    unsafe extern "C" fn(*mut c_void, *const AudioUnitParameterEvent, u32) -> OSStatus;
type ResetProc = unsafe extern "C" fn(*mut c_void, u32, u32) -> OSStatus;
type RenderProc = unsafe extern "C" fn(
    *mut c_void,
    *mut u32,
    *const AudioTimeStamp,
    u32,
    u32,
    *mut AudioBufferList,
) -> OSStatus;
type NoOpProc = unsafe extern "C" fn(*mut c_void) -> OSStatus;

/// Re-types a method pointer to the variadic `AudioComponentMethod` pointer the interface's
/// `Lookup` returns. All function pointers are one code word; the function only reads the
/// arguments its own signature names, so the extra arguments a variadic caller passes are
/// ignored by the aarch64 calling convention.
macro_rules! method {
    ($ty:ty, $f:path) => {{
        // SAFETY: `$ty` and `AudioComponentMethod` are both one-word function pointers;
        // the callee ignores arguments beyond its own signature on aarch64.
        unsafe { std::mem::transmute::<$ty, AudioComponentMethod>($f) }
    }};
}

unsafe extern "C" fn lookup(selector: i16) -> Option<AudioComponentMethod> {
    match selector {
        SELECT_INITIALIZE => Some(method!(InitializeProc, initialize)),
        SELECT_UNINITIALIZE => Some(method!(UninitializeProc, uninitialize)),
        SELECT_GET_PROPERTY_INFO => Some(method!(GetPropertyInfoProc, get_property_info)),
        SELECT_GET_PROPERTY => Some(method!(GetPropertyProc, get_property)),
        SELECT_SET_PROPERTY => Some(method!(SetPropertyProc, set_property)),
        SELECT_GET_PARAMETER => Some(method!(GetParameterProc, get_parameter)),
        SELECT_SET_PARAMETER => Some(method!(SetParameterProc, set_parameter)),
        SELECT_SCHEDULE_PARAMETERS => Some(method!(ScheduleParametersProc, schedule_parameters)),
        SELECT_RESET => Some(method!(ResetProc, reset)),
        SELECT_RENDER => Some(method!(RenderProc, render)),
        // No-op handlers so hosts that probe these do not fail. `no_op` takes just the
        // instance pointer; the extra arguments a caller passes are ignored by the aarch64
        // calling convention.
        SELECT_ADD_PROPERTY_LISTENER => {
            Some(method!(AddPropertyListenerProc, add_property_listener))
        }
        SELECT_REMOVE_PROPERTY_LISTENER => Some(method!(RemovePropertyListenerProc, remove_property_listener)),
        SELECT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA => {
            Some(method!(AddPropertyListenerProc, remove_property_listener_with_data))
        }
        SELECT_ADD_RENDER_NOTIFY
        | SELECT_REMOVE_RENDER_NOTIFY => Some(method!(NoOpProc, no_op)),
        _ => None,
    }
}

unsafe extern "C" fn no_op(_self: *mut c_void) -> OSStatus {
    NO_ERR
}

unsafe extern "C" fn add_property_listener(
    self_: *mut c_void,
    prop: u32,
    proc: PropertyListener,
    refcon: *mut c_void,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    if !(proc as usize == 0) && !instance.listeners.iter().any(|(id, p, r)| *id == prop && p == &proc && r == &refcon) {
        instance.listeners.push((prop, proc, refcon));
    }
    NO_ERR
}

unsafe extern "C" fn remove_property_listener(
    self_: *mut c_void,
    prop: u32,
    proc: PropertyListener,
) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    instance.listeners.retain(|(id, p, _)| !(*id == prop && p == &proc));
    NO_ERR
}

unsafe extern "C" fn remove_property_listener_with_data(
    self_: *mut c_void,
    prop: u32,
    proc: PropertyListener,
    _refcon: *mut c_void,
) -> OSStatus {
    remove_property_listener(self_, prop, proc)
}

/// The block the factory returns for each instantiation: the interface first, then the
/// per-instance state inline — the layout Apple's AUv2 base classes use
/// (`AudioComponentPlugInInstance`: `mPlugInInterface` followed by `mInstanceStorage`,
/// see the AUPinkNoise sample's `ComponentBase.h`). The component manager keeps this
/// pointer and hands it to every method as `self`, so the methods reach the state at a
/// fixed offset instead of through the `AudioComponentInstance` handle (which is an
/// opaque value, not a writable slot).
#[repr(C)]
struct PlugInBlock {
    interface: AudioComponentPlugInInterface,
    instance: Instance,
}

/// `Open`: the instance is already constructed (the factory built the whole block), so
/// opening just records the AudioComponentInstance handle the manager passes (the same handle
/// the host later hands the Cocoa view, and the `mAudioUnit` reported to parameter listeners).
unsafe extern "C" fn open(self_: *mut c_void, in_instance: *mut c_void) -> OSStatus {
    let Some(instance) = instance_of(self_) else {
        return ERR_INVALID_ELEMENT;
    };
    instance.handle = in_instance;
    NO_ERR
}

/// `Close`: returns the block to Rust, dropping the instance with it.
unsafe extern "C" fn close(self_: *mut c_void) -> OSStatus {
    if !self_.is_null() {
        // SAFETY: `self` is the box the factory made for this instance; this returns it,
        // dropping the block and the `Instance` inside.
        drop(unsafe { Box::from_raw(self_.cast::<PlugInBlock>()) });
    }
    NO_ERR
}

/// The AUv2 factory the bundle's `Info.plist` names (`factoryFunction`). The component
/// manager calls it once per instantiation with the description of the component being
/// opened; the subtype picks the unit. The returned block's first field is the interface
/// (whose `Open`/`Close`/`Lookup` the manager calls), with the instance inline after it.
/// The same function serves `AudioComponentRegister` in the runtime test — no
/// bundle-only logic.
#[no_mangle]
pub unsafe extern "C" fn prowave_au_factory(
    desc: *const AudioComponentDescription,
) -> *const AudioComponentPlugInInterface {
    if desc.is_null() {
        return std::ptr::null();
    }
    // SAFETY: the component manager passes the description of the component being opened.
    let desc = unsafe { &*desc };
    let kind = match (desc.component_type, desc.component_sub_type, desc.component_manufacturer) {
        (TYPE_EFFECT, SUB_FET76, MANUFACTURER_PWAV) => FxKind::Fet76,
        (TYPE_EFFECT, SUB_OPTO2A, MANUFACTURER_PWAV) => FxKind::Opto2a,
        (TYPE_EFFECT, SUB_BUSVCA, MANUFACTURER_PWAV) => FxKind::BusVca,
        (TYPE_EFFECT, SUB_CLASSICVCA, MANUFACTURER_PWAV) => FxKind::ClassicVca,
        (TYPE_EFFECT, SUB_CONSOLE, MANUFACTURER_PWAV) => FxKind::ConsoleEq,
        _ => return std::ptr::null(),
    };
    // The Cocoa view class must exist before the host queries kAudioUnitProperty_CocoaUI and
    // NSClassFromString's the published name.
    ui::ensure_view_class();
    let block = Box::new(PlugInBlock {
        interface: AudioComponentPlugInInterface {
            open,
            close,
            lookup,
            reserved: std::ptr::null_mut(),
        },
        instance: Instance::new(kind),
    });
    Box::into_raw(block) as *const AudioComponentPlugInInterface
}

/// The description of each published component, for hosts that list them from the bundle.
pub const COMPONENTS: [(&str, &str, u32); 5] = [
    ("Pro Wave FET 76", "pwF1", SUB_FET76),
    ("Pro Wave Opto 2A", "pwO2", SUB_OPTO2A),
    ("Pro Wave Bus VCA", "pwBc", SUB_BUSVCA),
    ("Pro Wave Classic VCA", "pwCv", SUB_CLASSICVCA),
    ("Pro Wave Console EQ", "pwC7", SUB_CONSOLE),
];
