//! Audio Unit hosting (macOS): the AudioToolbox C interface for effect units (`aufx`, `aumf`)
//! and, for our DAW, instrument units (`aumu`), which take MIDI through `MusicDeviceMIDIEvent`.
//!
//! The system keeps the list of Audio Units, so scanning runs no plug-in code. An effect unit
//! pulls its input through a callback and is asked for its output with `AudioUnitRender`.

use crate::{Backend, Error, Format, MidiEvent, ParamInfo, PluginInfo};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering};

type OsStatus = i32;
type Component = *mut c_void;
type Unit = *mut c_void;
type CfRef = *const c_void;
/// The C entry point an AUv2 `.component` exports by name (`Info.plist` → `factoryFunction`).
type AudioComponentFactory = unsafe extern "C" fn(*const Description) -> *mut c_void;

const TYPE_EFFECT: u32 = fourcc(b"aufx");
const TYPE_MUSIC_EFFECT: u32 = fourcc(b"aumf");
const TYPE_MUSIC_DEVICE: u32 = fourcc(b"aumu");
/// `invalidComponentID`: the component is listed, but the system refuses to instantiate it in
/// this process (a sandboxed AU whose system host is not available).
const INVALID_COMPONENT_ID: OsStatus = -3000;
const FORMAT_LPCM: u32 = fourcc(b"lpcm");
/// Float, packed, one buffer for each channel.
const FORMAT_FLAGS: u32 = 1 | 8 | 32;

const SCOPE_GLOBAL: u32 = 0;
/// `kAudioUnitProperty_MaximumFramesPerSlice`: how many frames the unit must be able to render.
const PROP_MAXIMUM_FRAMES_PER_SLICE: u32 = 14;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;

const PROP_CLASS_INFO: u32 = 0;
const PROP_PARAMETER_LIST: u32 = 3;
const PROP_PARAMETER_INFO: u32 = 4;
const PROP_STREAM_FORMAT: u32 = 8;
const PROP_LATENCY: u32 = 12;
/// `kAudioUnitProperty_HostCallbacks`: the unit asks us for the beat, the tempo, the signature
/// and whether the transport rolls, from inside its render function.
const PROP_HOST_CALLBACKS: u32 = 27;
const PROP_MAX_FRAMES: u32 = 14;
const PROP_RENDER_CALLBACK: u32 = 23;
const PROP_COCOA_UI: u32 = 31;

const PARAM_CF_NAME_RELEASE: u32 = 1 << 4;
const PARAM_HAS_CF_NAME: u32 = 1 << 27;
const PARAM_IS_WRITABLE: u32 = 1 << 31;

const TIME_SAMPLE_VALID: u32 = 1;
const CF_UTF8: u32 = 0x0800_0100;
const PLIST_BINARY: isize = 200;
/// The largest state read back from a project (64 MiB).
const MAX_STATE: usize = 64 * 1024 * 1024;

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Description {
    kind: u32,
    sub_kind: u32,
    manufacturer: u32,
    flags: u32,
    flags_mask: u32,
}

#[repr(C)]
#[derive(Default)]
struct StreamFormat {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    channels: u32,
    byte_size: u32,
    data: *mut c_void,
}

/// An `AudioBufferList` of two buffers (stereo, not interleaved).
#[repr(C)]
struct BufferList {
    count: u32,
    buffers: [Buffer; 2],
}

/// `AudioTimeStamp`: only the sample time is used; the rest is zero.
#[repr(C)]
struct TimeStamp {
    sample_time: f64,
    host_time: u64,
    rate_scalar: f64,
    word_clock_time: u64,
    smpte: [u8; 24],
    flags: u32,
    reserved: u32,
}

#[repr(C)]
struct RenderCallback {
    proc_: unsafe extern "C" fn(
        *mut c_void,
        *mut u32,
        *const TimeStamp,
        u32,
        u32,
        *mut BufferList,
    ) -> OsStatus,
    refcon: *mut c_void,
}

#[repr(C)]
struct RawParam {
    name: [u8; 52],
    unit_name: CfRef,
    clump: u32,
    cf_name: CfRef,
    unit: u32,
    min: f32,
    max: f32,
    default: f32,
    flags: u32,
}

// AUGenericView, the system's view for a unit that has none of its own.
#[link(name = "CoreAudioKit", kind = "framework")]
extern "C" {}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioComponentFindNext(after: Component, desc: *const Description) -> Component;
    fn MusicDeviceMIDIEvent(
        unit: Unit,
        status: u32,
        data1: u32,
        data2: u32,
        offset: u32,
    ) -> OsStatus;
    fn AudioComponentGetDescription(component: Component, out: *mut Description) -> OsStatus;
    fn AudioComponentCopyName(component: Component, out: *mut CfRef) -> OsStatus;
    fn AudioComponentRegister(
        desc: *const Description,
        name: CfRef,
        version: u32,
        factory: AudioComponentFactory,
    ) -> Component;
    fn AudioComponentInstanceNew(component: Component, out: *mut Unit) -> OsStatus;
    fn AudioComponentInstanceDispose(unit: Unit) -> OsStatus;
    fn AudioUnitInitialize(unit: Unit) -> OsStatus;
    fn AudioUnitUninitialize(unit: Unit) -> OsStatus;
    fn AudioUnitReset(unit: Unit, scope: u32, element: u32) -> OsStatus;
    fn AudioUnitGetPropertyInfo(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        size: *mut u32,
        writable: *mut u8,
    ) -> OsStatus;
    fn AudioUnitGetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OsStatus;
    fn AudioUnitSetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> OsStatus;
    fn AudioUnitGetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: *mut f32,
    ) -> OsStatus;
    fn AudioUnitSetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: f32,
        offset: u32,
    ) -> OsStatus;
    fn AudioUnitRender(
        unit: Unit,
        flags: *mut u32,
        time: *const TimeStamp,
        bus: u32,
        frames: u32,
        data: *mut BufferList,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CfRef);
    fn CFStringGetCString(string: CfRef, buffer: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFDataCreate(allocator: CfRef, bytes: *const u8, length: isize) -> CfRef;
    fn CFDataGetLength(data: CfRef) -> isize;
    fn CFDataGetBytePtr(data: CfRef) -> *const u8;
    fn CFPropertyListCreateData(
        allocator: CfRef,
        plist: CfRef,
        format: isize,
        options: usize,
        error: *mut CfRef,
    ) -> CfRef;
    fn CFPropertyListCreateWithData(
        allocator: CfRef,
        data: CfRef,
        options: usize,
        format: *mut isize,
        error: *mut CfRef,
    ) -> CfRef;
    fn CFStringCreateWithCString(allocator: CfRef, c_str: *const i8, encoding: u32) -> CfRef;
    fn CFGetTypeID(object: CfRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFDictionaryGetValue(dict: CfRef, key: CfRef) -> CfRef;
    fn CFArrayGetCount(array: CfRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfRef, index: isize) -> CfRef;
}

/// A CFString for `text` (null when the text has a NUL in it).
///
/// # Safety
/// The caller releases the returned object.
unsafe fn cf_key(text: &str) -> CfRef {
    let Ok(c) = std::ffi::CString::new(text) else {
        return std::ptr::null();
    };
    // SAFETY: the C string lives for the call; the returned CFString is owned by the caller.
    unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), CF_UTF8) }
}

/// The Audio Unit identities in `bundle`'s `Contents/Info.plist`, as the app writes them
/// (`type:subtype:manufacturer`). Empty when the plist cannot be read or holds no components.
fn component_ids(bundle: &std::path::Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(bundle.join("Contents").join("Info.plist")) else {
        return Vec::new();
    };
    // SAFETY: `bytes` is readable for its length; the data and the property list made from it are
    // released here, and every CFString key made for a lookup is released with it.
    unsafe {
        let data = CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize);
        if data.is_null() {
            return Vec::new();
        }
        let plist = CFPropertyListCreateWithData(
            std::ptr::null(),
            data,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        CFRelease(data);
        if plist.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if CFGetTypeID(plist) == CFDictionaryGetTypeID() {
            let key = cf_key("AudioComponents");
            let array = CFDictionaryGetValue(plist, key);
            CFRelease(key);
            if !array.is_null() && CFGetTypeID(array) == CFArrayGetTypeID() {
                for index in 0..CFArrayGetCount(array) {
                    let dict = CFArrayGetValueAtIndex(array, index);
                    if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
                        continue;
                    }
                    let field = |name: &str| -> String {
                        let key = cf_key(name);
                        let value = CFDictionaryGetValue(dict, key);
                        CFRelease(key);
                        if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() {
                            String::new()
                        } else {
                            cf_text(value)
                        }
                    };
                    let (kind, sub, maker) = (field("type"), field("subtype"), field("manufacturer"));
                    if kind.len() == 4 && sub.len() == 4 && maker.len() == 4 {
                        out.push(format!("{kind}:{sub}:{maker}"));
                    }
                }
            }
        }
        CFRelease(plist);
        out
    }
}

/// One Audio Unit a `.component` bundle declares in its `Info.plist`: what it is, the name the
/// system registry shows, and the C factory it exports.
struct BundleComponent {
    kind: String,
    sub: String,
    maker: String,
    name: String,
    factory: String,
    executable: String,
}

/// Every Audio Unit `bundle`'s `Contents/Info.plist` declares, with the bundle's executable
/// name. Empty when the plist cannot be read or declares no components.
fn bundle_components(bundle: &std::path::Path) -> Vec<BundleComponent> {
    let Ok(bytes) = std::fs::read(bundle.join("Contents").join("Info.plist")) else {
        return Vec::new();
    };
    // SAFETY: `bytes` is readable for its length; the data and the property list made from it
    // are released here, and every CFString key made for a lookup is released with it.
    unsafe {
        let data = CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize);
        if data.is_null() {
            return Vec::new();
        }
        let plist = CFPropertyListCreateWithData(
            std::ptr::null(),
            data,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        CFRelease(data);
        if plist.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let text = |dict: CfRef, name: &str| -> String {
            let key = cf_key(name);
            let value = CFDictionaryGetValue(dict, key);
            CFRelease(key);
            if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() {
                String::new()
            } else {
                cf_text(value)
            }
        };
        if CFGetTypeID(plist) == CFDictionaryGetTypeID() {
            let executable = text(plist, "CFBundleExecutable");
            let key = cf_key("AudioComponents");
            let array = CFDictionaryGetValue(plist, key);
            CFRelease(key);
            if !array.is_null() && CFGetTypeID(array) == CFArrayGetTypeID() && !executable.is_empty()
            {
                for index in 0..CFArrayGetCount(array) {
                    let dict = CFArrayGetValueAtIndex(array, index);
                    if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
                        continue;
                    }
                    let component = BundleComponent {
                        kind: text(dict, "type"),
                        sub: text(dict, "subtype"),
                        maker: text(dict, "manufacturer"),
                        name: text(dict, "name"),
                        factory: text(dict, "factoryFunction"),
                        executable: executable.clone(),
                    };
                    if component.kind.len() == 4
                        && component.sub.len() == 4
                        && component.maker.len() == 4
                        && !component.factory.is_empty()
                    {
                        out.push(component);
                    }
                }
            }
        }
        CFRelease(plist);
        out
    }
}

/// Registers the Audio Unit a `.component` bundle declares, so **this process** can find it.
///
/// An installed unit is found by the system's registry, but `AudioComponentRegister` only
/// reaches the process that calls it, and a bundle built for the tests (or one being developed)
/// is not installed at all. The plug-in's own sandboxed process registers from the same
/// `PluginInfo` for the same reason: without this it answers `no Audio Unit
/// <type:subtype:manufacturer>`, because the fixture is invisible in the child.
///
/// Returns whether the bundle was registered (or already was). Anything else — not a bundle,
/// no matching component, no executable, a symbol that will not load — is `false`, and the
/// caller carries on to the ordinary system lookup.
pub(crate) fn register_bundle(info: &PluginInfo) -> bool {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static REGISTERED: OnceLock<Mutex<HashSet<std::path::PathBuf>>> = OnceLock::new();
    let path = &info.path;
    if path.extension().is_none_or(|ext| ext != "component") || !path.is_dir() {
        return false;
    }
    let Some(wanted) = parse_id(&info.id) else {
        return false;
    };
    let mut registered = REGISTERED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if registered.contains(path) {
        return true;
    }
    // The plist's four-character codes as the u32 the registry uses (`aufx` reads big-endian).
    let code = |text: &str| -> Option<u32> {
        let bytes: [u8; 4] = text.as_bytes().try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    let Some(component) = bundle_components(path).into_iter().find(|c| {
        code(&c.kind) == Some(wanted.kind)
            && code(&c.sub) == Some(wanted.sub_kind)
            && code(&c.maker) == Some(wanted.manufacturer)
    }) else {
        return false;
    };
    let executable = path.join("Contents").join("MacOS").join(&component.executable);
    // SAFETY: loading a bundle runs its initialisers; that is what an Audio Unit is, and the
    // caller asked for it by naming the bundle.
    let library = unsafe { libloading::Library::new(&executable) };
    let Ok(library) = library else {
        return false;
    };
    // SAFETY: the symbol is the factory the bundle's Info.plist names; its type is the one
    // AUv2 defines for it.
    let Ok(factory) =
        (unsafe { library.get::<AudioComponentFactory>(component.factory.as_bytes()) })
    else {
        return false;
    };
    let desc = Description {
        kind: wanted.kind,
        sub_kind: wanted.sub_kind,
        manufacturer: wanted.manufacturer,
        // `kAudioComponentFlag_SandboxSafe` in both the flags and the mask: the registry then
        // lists it for an ordinary search, and the host's description (flags 0/mask 0) finds it.
        flags: 2,
        flags_mask: 2,
    };
    // SAFETY: building a CFString from a Rust `&str`; it is released just below.
    let name = unsafe { cf_key(&component.name) };
    // SAFETY: `desc` and `name` live for the call; the factory stays mapped because the library
    // is leaked below (the registry keeps the raw pointer).
    unsafe { AudioComponentRegister(&desc, name, 1, *factory) };
    if !name.is_null() {
        // SAFETY: `name` is the CFString made above and nothing else holds it.
        unsafe { CFRelease(name) };
    }
    // The registry holds the factory pointer, so the code has to stay mapped for the life of
    // the process. Registration happens once per path, so this is one mapping, not a leak per
    // load.
    std::mem::forget(library);
    registered.insert(path.clone());
    true
}

/// The installed Audio Units that can only run as Intel, by identity: every `.component` in the
/// user's and the system's folders is read **in process** (its `Contents/Info.plist` for the
/// identities, then its executable's Mach-O header), and the bundles are not asked to run.
pub fn intel_only_audio_units() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut dirs = vec![PathBuf::from("/Library/Audio/Plug-Ins/Components")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(
            PathBuf::from(home)
                .join("Library")
                .join("Audio")
                .join("Plug-Ins")
                .join("Components"),
        );
    }
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(|entry| entry.ok()) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "component") || !path.is_dir() {
                continue;
            }
            let ids = component_ids(&path);
            if ids.is_empty() {
                continue;
            }
            let intel = crate::arch::intel_only(&path);
            for id in ids {
                out.push((id, intel));
            }
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// The text of a CFString (empty for null or text that does not fit).
///
/// # Safety
/// `string` is null or a valid CFString.
unsafe fn cf_text(string: CfRef) -> String {
    if string.is_null() {
        return String::new();
    }
    let mut buffer = [0u8; 512];
    // SAFETY: `buffer` is writable for the size given; the call NUL-terminates on success.
    if unsafe { CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as isize, CF_UTF8) }
        == 0
    {
        return String::new();
    }
    crate::buffer_text(&buffer)
}

fn code_text(code: u32) -> String {
    code.to_be_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The three codes of an id written by [`scan`] (`type:subtype:manufacturer`, in hexadecimal).
fn parse_id(id: &str) -> Option<Description> {
    let mut codes = id.split(':').map(|c| u32::from_str_radix(c, 16).ok());
    let desc = Description {
        kind: codes.next()??,
        sub_kind: codes.next()??,
        manufacturer: codes.next()??,
        flags: 0,
        flags_mask: 0,
    };
    codes.next().is_none().then_some(desc)
}

pub(crate) fn scan() -> Vec<PluginInfo> {
    let mut out = Vec::new();
    for kind in [TYPE_EFFECT, TYPE_MUSIC_EFFECT, TYPE_MUSIC_DEVICE] {
        let wanted = Description {
            kind,
            ..Description::default()
        };
        let mut component: Component = std::ptr::null_mut();
        // The system's list is finite; the cap only guards against a broken one.
        for _ in 0..10_000 {
            // SAFETY: `component` is null or the previous result; `wanted` lives for the call.
            component = unsafe { AudioComponentFindNext(component, &wanted) };
            if component.is_null() {
                break;
            }
            let mut desc = Description::default();
            let mut name: CfRef = std::ptr::null();
            // SAFETY: `component` is a valid component; both out pointers are writable. The
            // copied name is released below.
            let full = unsafe {
                if AudioComponentGetDescription(component, &mut desc) != 0 {
                    continue;
                }
                AudioComponentCopyName(component, &mut name);
                let text = cf_text(name);
                if !name.is_null() {
                    CFRelease(name);
                }
                text
            };
            // The system writes "Vendor: Name".
            let (vendor, name) = match full.split_once(": ") {
                Some((vendor, name)) => (vendor.to_string(), name.to_string()),
                None => (String::new(), full),
            };
            if name.is_empty() {
                continue;
            }
            out.push(PluginInfo {
                format: Format::AudioUnit,
                id: format!(
                    "{}:{}:{}",
                    code_text(desc.kind),
                    code_text(desc.sub_kind),
                    code_text(desc.manufacturer)
                ),
                name,
                vendor,
                path: PathBuf::new(),
                instrument: desc.kind == TYPE_MUSIC_DEVICE,
            });
        }
    }
    out
}

struct Param {
    id: u32,
    min: f32,
    max: f32,
}

/// The transport the unit's host callbacks read. The audio thread writes it before every
/// block; the unit may call the callbacks (on that same thread) any number of times inside its
/// render. Plain atomics, so a callback never waits.
#[derive(Default)]
struct TransportCell {
    tempo: AtomicU64,
    ppq: AtomicU64,
    bar_start: AtomicU64,
    /// Numerator in the high 16 bits, denominator in the low 16.
    signature: AtomicU32,
    playing: AtomicU32,
}

impl TransportCell {
    fn set(&self, transport: crate::Transport) {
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

    fn transport(&self) -> crate::Transport {
        let signature = self.signature.load(Ordering::Relaxed);
        crate::Transport {
            tempo: f64::from_bits(self.tempo.load(Ordering::Relaxed)),
            ppq: f64::from_bits(self.ppq.load(Ordering::Relaxed)),
            bar_start: f64::from_bits(self.bar_start.load(Ordering::Relaxed)),
            signature_num: (signature >> 16) as u8,
            signature_den: (signature & 0xFFFF) as u8,
            playing: self.playing.load(Ordering::Relaxed) != 0,
        }
    }
}

/// `HostCallbackInfo`: what the host hands to `kAudioUnitProperty_HostCallbacks`.
#[repr(C)]
struct HostCallbackInfo {
    host_user_data: *mut c_void,
    beat_and_tempo: Option<
        unsafe extern "C" fn(*mut c_void, *mut f64, *mut f64) -> OsStatus,
    >,
    musical_time_location: Option<
        unsafe extern "C" fn(*mut c_void, *mut u32, *mut f32, *mut u32, *mut f64) -> OsStatus,
    >,
    transport_state: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut u8,
            *mut u8,
            *mut f64,
            *mut u8,
            *mut f64,
            *mut f64,
        ) -> OsStatus,
    >,
    transport_state2: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut u8,
            *mut u8,
            *mut u8,
            *mut u8,
            *mut f64,
            *mut u8,
            *mut f64,
            *mut f64,
        ) -> OsStatus,
    >,
}

/// `HostCallback_GetBeatAndTempo`.
unsafe extern "C" fn beat_and_tempo(
    data: *mut c_void,
    beat: *mut f64,
    tempo: *mut f64,
) -> OsStatus {
    if data.is_null() {
        return -50;
    }
    // SAFETY: `data` is the `TransportCell` the backend set as `hostUserData`, alive as long as
    // the unit.
    let t = unsafe { &*data.cast::<TransportCell>() }.transport();
    if !beat.is_null() {
        // SAFETY: the unit gave a writable `Float64`, as the API says.
        unsafe { *beat = t.ppq };
    }
    if !tempo.is_null() {
        // SAFETY: as above.
        unsafe { *tempo = t.tempo };
    }
    0
}

/// `HostCallback_GetMusicalTimeLocation`.
unsafe extern "C" fn musical_time_location(
    data: *mut c_void,
    delta_to_next_beat: *mut u32,
    numerator: *mut f32,
    denominator: *mut u32,
    measure_downbeat: *mut f64,
) -> OsStatus {
    if data.is_null() {
        return -50;
    }
    // SAFETY: as in `beat_and_tempo`.
    let t = unsafe { &*data.cast::<TransportCell>() }.transport();
    if !numerator.is_null() {
        // SAFETY: the unit gave a writable `Float32`.
        unsafe { *numerator = f32::from(t.signature_num) };
    }
    if !denominator.is_null() {
        // SAFETY: the unit gave a writable `UInt32`.
        unsafe { *denominator = u32::from(t.signature_den) };
    }
    if !measure_downbeat.is_null() {
        // SAFETY: the unit gave a writable `Float64`.
        unsafe { *measure_downbeat = t.bar_start };
    }
    if !delta_to_next_beat.is_null() {
        // The samples to the next whole beat: the unit has the tempo and the beat; none of the
        // hosts this was written for depends on this number, so it is left at 0 rather than
        // guessed without the sample rate.
        // SAFETY: the unit gave a writable `UInt32`.
        unsafe { *delta_to_next_beat = 0 };
    }
    0
}

/// `HostCallback_GetTransportState`: playing, whether it just changed, the sample position in
/// the timeline, and cycling (the engine's cycle is not passed here; a unit that asks gets
/// none).
unsafe extern "C" fn transport_state(
    data: *mut c_void,
    playing: *mut u8,
    changed: *mut u8,
    sample_in_timeline: *mut f64,
    cycling: *mut u8,
    cycle_start: *mut f64,
    cycle_end: *mut f64,
) -> OsStatus {
    if data.is_null() {
        return -50;
    }
    // SAFETY: as in `beat_and_tempo`.
    let t = unsafe { &*data.cast::<TransportCell>() }.transport();
    if !playing.is_null() {
        // SAFETY: the unit gave a writable `Boolean` (an unsigned byte on macOS).
        unsafe { *playing = u8::from(t.playing) };
    }
    if !changed.is_null() {
        // SAFETY: as above.
        unsafe { *changed = 0 };
    }
    if !cycling.is_null() {
        // SAFETY: as above.
        unsafe { *cycling = 0 };
    }
    for ptr in [sample_in_timeline, cycle_start, cycle_end] {
        if !ptr.is_null() {
            // SAFETY: each is a writable `Float64` the unit asked about.
            unsafe { *ptr = 0.0 };
        }
    }
    0
}

/// What the audio thread uses in `process`; boxed so the unit's callback can point to it.
struct Audio {
    block: usize,
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
    sample_time: f64,
}

pub(crate) struct AuBackend {
    unit: Unit,
    params: Vec<Param>,
    names: Vec<ParamInfo>,
    rate: f64,
    audio: Box<UnsafeCell<Audio>>,
    /// The unit's own view once made (null before), and its size when last looked at.
    view: AtomicPtr<c_void>,
    view_size: AtomicU64,
    /// The transport the unit's host callbacks read, updated before every block.
    transport: std::sync::Arc<TransportCell>,
    /// An instrument (`aumu`): no input, notes through `MusicDeviceMIDIEvent`.
    instrument: bool,
    /// The unit took one channel, not two (Waves lists its plug-ins as "(m)" mono and "(s)"
    /// stereo; a mono unit refused a stereo format). Its single output feeds both sides.
    mono: bool,
}

/// The unit asks for its input: the block `process` put in `Audio::input`.
unsafe extern "C" fn pull_input(
    refcon: *mut c_void,
    _flags: *mut u32,
    _time: *const TimeStamp,
    _bus: u32,
    frames: u32,
    data: *mut BufferList,
) -> OsStatus {
    if refcon.is_null() || data.is_null() {
        return -50;
    }
    // SAFETY: `refcon` is the backend's `Audio`, which outlives the unit; the unit calls this
    // inside `AudioUnitRender`, on the thread that is in `process`.
    let audio = unsafe { &mut *refcon.cast::<UnsafeCell<Audio>>().cast::<Audio>() };
    // SAFETY: the unit gives a buffer list with `count` buffers (two were asked for).
    let list = unsafe { &mut *data };
    let frames = (frames as usize).min(audio.block);
    for (channel, buffer) in list
        .buffers
        .iter_mut()
        .enumerate()
        .take(list.count as usize)
    {
        let source = &mut audio.input[channel.min(1)];
        if buffer.data.is_null() {
            buffer.data = source.as_mut_ptr().cast();
        } else {
            let n = frames.min(buffer.byte_size as usize / 4);
            // SAFETY: the unit's buffer holds `byte_size` bytes; `n` samples fit both sides.
            unsafe {
                std::ptr::copy_nonoverlapping(source.as_ptr(), buffer.data.cast::<f32>(), n);
            }
        }
    }
    0
}

pub(crate) fn load(id: &str, rate: f64, block: usize) -> Result<AuBackend, Error> {
    let desc =
        parse_id(id).ok_or_else(|| Error::NotAPlugin(format!("a bad Audio Unit id {id}")))?;
    // SAFETY: `desc` lives for the call; a null start searches from the beginning.
    let component = unsafe { AudioComponentFindNext(std::ptr::null_mut(), &desc) };
    if component.is_null() {
        return Err(Error::NotAPlugin(format!("no Audio Unit {id}")));
    }
    let mut unit: Unit = std::ptr::null_mut();
    // SAFETY: `component` is valid and `unit` writable.
    let made = unsafe { AudioComponentInstanceNew(component, &mut unit) };
    if made != 0 || unit.is_null() {
        return Err(if made == INVALID_COMPONENT_ID {
            // The component is listed but the system will not make it in this process. On
            // macOS that is what a process signed **without** the Audio-Unit-host entitlement
            // gets for every third-party AU (Apple's own AUs load regardless); `App` is signed
            // with it (`dist/macos/prowave.entitlements`), so a `cargo run`/`cargo test` binary
            // is the usual place to see this.
            Error::Refused(
                "start the Audio Unit: this process is not allowed to host Audio Units \
                 (the app's signature needs dist/macos/prowave.entitlements)",
            )
        } else {
            Error::Refused("make the Audio Unit")
        });
    }
    let audio = Box::new(UnsafeCell::new(Audio {
        block,
        input: [vec![0.0; block], vec![0.0; block]],
        output: [vec![0.0; block], vec![0.0; block]],
        sample_time: 0.0,
    }));
    let fail = |step| {
        // SAFETY: a unit that failed to start is disposed of; nothing else holds it.
        unsafe { AudioComponentInstanceDispose(unit) };
        Error::Refused(step)
    };
    let set = |id: u32, scope: u32, data: *const c_void, size: usize| {
        // SAFETY: `data` points to `size` readable bytes of the property's type.
        unsafe { AudioUnitSetProperty(unit, id, scope, 0, data, size as u32) == 0 }
    };
    // An instrument has no input to format or feed (some have a side input, left alone).
    let instrument = desc.kind == TYPE_MUSIC_DEVICE;
    // Two channels first; a unit that refuses stereo is asked for one (Waves' "(m)" variants,
    // mono-only effects). Its output is then fed to both sides, and a mono strip is what the
    // host is playing anyway.
    let stream_format = |channels: u32| StreamFormat {
        sample_rate: rate,
        format_id: FORMAT_LPCM,
        format_flags: FORMAT_FLAGS,
        bytes_per_packet: 4,
        frames_per_packet: 1,
        bytes_per_frame: 4,
        channels,
        bits_per_channel: 32,
        reserved: 0,
    };
    let mut mono = false;
    let mut took = false;
    for channels in [2u32, 1u32] {
        let format = stream_format(channels);
        let format_ptr = std::ptr::from_ref(&format).cast::<c_void>();
        let format_size = std::mem::size_of::<StreamFormat>();
        let input_ok = instrument || set(PROP_STREAM_FORMAT, SCOPE_INPUT, format_ptr, format_size);
        if input_ok && set(PROP_STREAM_FORMAT, SCOPE_OUTPUT, format_ptr, format_size) {
            mono = channels == 1;
            took = true;
            break;
        }
    }
    if !took {
        fail("");
        return Err(Error::NotAnEffect);
    }
    let frames = block as u32;
    set(
        PROP_MAX_FRAMES,
        SCOPE_GLOBAL,
        std::ptr::from_ref(&frames).cast(),
        4,
    );
    let callback = RenderCallback {
        proc_: pull_input,
        refcon: std::ptr::from_ref::<UnsafeCell<Audio>>(&audio)
            .cast_mut()
            .cast(),
    };
    if !instrument
        && !set(
            PROP_RENDER_CALLBACK,
            SCOPE_INPUT,
            std::ptr::from_ref(&callback).cast(),
            std::mem::size_of::<RenderCallback>(),
        )
    {
        return Err(fail("take an input"));
    }
    // Audio Units default MaximumFramesPerSlice to a small number. A unit that is asked for
    // more returns kAudioUnitErr_TooManyFramesToProcess (the "block size" error third-party
    // plug-ins report) and some of them then spin, which shows up as a pegged CPU meter.
    // 4096, not merely `block`: an Audio Unit that renders on the GPU sizes its work buffers
    // from this number and refuses the GPU path (showing its own "block size" complaint while
    // falling back to the CPU) when it is too small. It only bounds an allocation, so a
    // generous value costs nothing and asks for nothing more than we might ever send.
    let max_frames: u32 = (block as u32).max(4096);
    if !set(
        PROP_MAXIMUM_FRAMES_PER_SLICE,
        SCOPE_GLOBAL,
        std::ptr::from_ref(&max_frames).cast(),
        std::mem::size_of::<u32>(),
    ) {
        return Err(fail("block size"));
    }
    // SAFETY: `unit` is a valid, configured unit.
    if unsafe { AudioUnitInitialize(unit) } != 0 {
        return Err(fail("start"));
    }

    // The transport the unit may ask for from inside its render function: the VST3-style
    // process context's counterpart for Audio Units, and what makes a tempo-following unit
    // (Cymatics Halftime, delays in sync) do its job. The cell lives as long as the backend.
    let transport = std::sync::Arc::new(TransportCell::default());
    {
        let info = HostCallbackInfo {
            host_user_data: std::sync::Arc::as_ptr(&transport).cast_mut().cast(),
            beat_and_tempo: Some(beat_and_tempo),
            musical_time_location: Some(musical_time_location),
            transport_state: Some(transport_state),
            transport_state2: None,
        };
        if !set(
            PROP_HOST_CALLBACKS,
            SCOPE_GLOBAL,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of::<HostCallbackInfo>(),
        ) {
            // A unit that does not take the property simply has no transport; that is not a
            // reason to refuse the plug-in.
        }
    }

    let mut params = Vec::new();
    let mut names = Vec::new();
    let mut size = 0u32;
    // SAFETY: `unit` is valid; `size` is writable and the writable flag may be null.
    let listed = unsafe {
        AudioUnitGetPropertyInfo(
            unit,
            PROP_PARAMETER_LIST,
            SCOPE_GLOBAL,
            0,
            &mut size,
            std::ptr::null_mut(),
        )
    } == 0;
    if listed && size >= 4 {
        let mut ids = vec![0u32; (size as usize / 4).min(crate::MAX_PARAMS)];
        let mut bytes = (ids.len() * 4) as u32;
        // SAFETY: `ids` is writable for `bytes` bytes.
        let ok = unsafe {
            AudioUnitGetProperty(
                unit,
                PROP_PARAMETER_LIST,
                SCOPE_GLOBAL,
                0,
                ids.as_mut_ptr().cast(),
                &mut bytes,
            )
        } == 0;
        ids.truncate(if ok { bytes as usize / 4 } else { 0 });
        for id in ids {
            // SAFETY: `RawParam` is plain data; all-zero is a valid value.
            let mut raw: RawParam = unsafe { std::mem::zeroed() };
            let mut raw_size = std::mem::size_of::<RawParam>() as u32;
            // SAFETY: `raw` is writable for `raw_size` bytes; the element is the parameter id.
            let ok = unsafe {
                AudioUnitGetProperty(
                    unit,
                    PROP_PARAMETER_INFO,
                    SCOPE_GLOBAL,
                    id,
                    std::ptr::from_mut(&mut raw).cast(),
                    &mut raw_size,
                )
            } == 0;
            if !ok {
                continue;
            }
            let name = if raw.flags & PARAM_HAS_CF_NAME != 0 && !raw.cf_name.is_null() {
                // SAFETY: the flag says `cf_name` is a CFString; it is released when the unit
                // says the caller owns it.
                unsafe {
                    let text = cf_text(raw.cf_name);
                    if raw.flags & PARAM_CF_NAME_RELEASE != 0 {
                        CFRelease(raw.cf_name);
                    }
                    text
                }
            } else {
                crate::buffer_text(&raw.name)
            };
            let usable = raw.flags & PARAM_IS_WRITABLE != 0
                && raw.min.is_finite()
                && raw.max.is_finite()
                && raw.max > raw.min;
            if !usable {
                continue;
            }
            let default = ((raw.default - raw.min) / (raw.max - raw.min)).clamp(0.0, 1.0);
            names.push(ParamInfo {
                name,
                default: if default.is_finite() { default } else { 0.0 },
            });
            params.push(Param {
                id,
                min: raw.min,
                max: raw.max,
            });
        }
    }
    Ok(AuBackend {
        unit,
        params,
        names,
        rate,
        audio,
        transport,
        view: AtomicPtr::new(std::ptr::null_mut()),
        view_size: AtomicU64::new(0),
        instrument,
        mono,
    })
}

impl Backend for AuBackend {
    fn params(&self) -> Vec<ParamInfo> {
        self.names.clone()
    }

    fn set_transport(&self, transport: crate::Transport) {
        self.transport.set(transport);
    }

    fn param_id(&self, index: usize) -> Option<u32> {
        self.params.get(index).map(|param| param.id)
    }

    fn main_param(&self, index: usize) -> f32 {
        let Some(param) = self.params.get(index) else {
            return 0.0;
        };
        let mut value = 0.0f32;
        // SAFETY: `unit` is valid until `drop`; reading a parameter is allowed on any thread.
        if unsafe { AudioUnitGetParameter(self.unit, param.id, SCOPE_GLOBAL, 0, &mut value) } != 0
            || !value.is_finite()
        {
            return 0.0;
        }
        ((value - param.min) / (param.max - param.min)).clamp(0.0, 1.0)
    }

    fn main_text(&self, index: usize, norm: f32) -> String {
        match self.params.get(index) {
            Some(param) => format!("{:.2}", param.min + (param.max - param.min) * norm),
            None => String::new(),
        }
    }

    fn main_latency(&self) -> usize {
        let mut seconds = 0.0f64;
        let mut size = 8u32;
        // SAFETY: `seconds` is writable for the eight bytes of the latency property.
        let ok = unsafe {
            AudioUnitGetProperty(
                self.unit,
                PROP_LATENCY,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_mut(&mut seconds).cast(),
                &mut size,
            )
        } == 0;
        if ok && seconds.is_finite() && seconds > 0.0 {
            (seconds * self.rate).round().min(1e7) as usize
        } else {
            0
        }
    }

    fn main_save(&self) -> Option<Vec<u8>> {
        let mut plist: CfRef = std::ptr::null();
        let mut size = std::mem::size_of::<CfRef>() as u32;
        // SAFETY: the class info property is one CFPropertyList the caller owns; `plist` is
        // writable for a pointer. Every object made here is released.
        unsafe {
            if AudioUnitGetProperty(
                self.unit,
                PROP_CLASS_INFO,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_mut(&mut plist).cast(),
                &mut size,
            ) != 0
                || plist.is_null()
            {
                return None;
            }
            let data = CFPropertyListCreateData(
                std::ptr::null(),
                plist,
                PLIST_BINARY,
                0,
                std::ptr::null_mut(),
            );
            CFRelease(plist);
            if data.is_null() {
                return None;
            }
            let length = CFDataGetLength(data).max(0) as usize;
            let bytes = std::slice::from_raw_parts(CFDataGetBytePtr(data), length).to_vec();
            CFRelease(data);
            Some(bytes)
        }
    }

    fn main_load(&self, state: &[u8]) -> bool {
        if state.is_empty() || state.len() > MAX_STATE {
            return false;
        }
        // SAFETY: `state` is readable for its length; the data and the property list made from
        // it are released here, and the unit keeps its own reference to what it needs.
        unsafe {
            let data = CFDataCreate(std::ptr::null(), state.as_ptr(), state.len() as isize);
            if data.is_null() {
                return false;
            }
            let plist = CFPropertyListCreateWithData(
                std::ptr::null(),
                data,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            CFRelease(data);
            if plist.is_null() {
                return false;
            }
            let ok = AudioUnitSetProperty(
                self.unit,
                PROP_CLASS_INFO,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_ref(&plist).cast(),
                std::mem::size_of::<CfRef>() as u32,
            ) == 0;
            CFRelease(plist);
            ok
        }
    }

    fn process(
        &self,
        left: &mut [f32],
        right: &mut [f32],
        changes: &[(u32, f32)],
        events: &[MidiEvent],
    ) {
        if self.instrument {
            for e in events {
                // SAFETY: `unit` is valid until `drop`; MIDI to a music device is real-time safe
                // by the Audio Unit contract and lands at `frame` in the next render.
                unsafe {
                    MusicDeviceMIDIEvent(
                        self.unit,
                        u32::from(e.data[0]),
                        u32::from(e.data[1]),
                        u32::from(e.data[2]),
                        e.frame,
                    )
                };
            }
        }
        for (index, norm) in changes {
            if let Some(param) = self.params.get(*index as usize) {
                let value = param.min + (param.max - param.min) * norm;
                // SAFETY: `unit` is valid until `drop`; setting a parameter is real-time safe
                // by the Audio Unit contract.
                unsafe { AudioUnitSetParameter(self.unit, param.id, SCOPE_GLOBAL, 0, value, 0) };
            }
        }
        // SAFETY: only the audio thread calls `process`, one call at a time (see `Shared`).
        // The input callback reaches the same `Audio` from inside `AudioUnitRender` below, so
        // no reference to it is held across that call.
        let audio = self.audio.get();
        let frames = unsafe {
            let audio = &mut *audio;
            let frames = left.len().min(right.len()).min(audio.block);
            if self.mono {
                for i in 0..frames {
                    audio.input[0][i] = 0.5 * (left[i] + right[i]);
                }
            } else {
                audio.input[0][..frames].copy_from_slice(&left[..frames]);
                audio.input[1][..frames].copy_from_slice(&right[..frames]);
            }
            frames
        };
        if frames == 0 {
            return;
        }
        // SAFETY: as above; the pointers stay valid because the vectors are never resized.
        let (out_l, out_r, sample_time) = unsafe {
            let audio = &mut *audio;
            (
                audio.output[0].as_mut_ptr(),
                audio.output[1].as_mut_ptr(),
                audio.sample_time,
            )
        };
        let buffer = |data: *mut f32| Buffer {
            channels: 1,
            byte_size: (frames * 4) as u32,
            data: data.cast(),
        };
        let mut list = if self.mono {
            BufferList {
                count: 1,
                buffers: [buffer(out_l), buffer(std::ptr::null_mut())],
            }
        } else {
            BufferList {
                count: 2,
                buffers: [buffer(out_l), buffer(out_r)],
            }
        };
        let time = TimeStamp {
            sample_time,
            host_time: 0,
            rate_scalar: 0.0,
            word_clock_time: 0,
            smpte: [0; 24],
            flags: TIME_SAMPLE_VALID,
            reserved: 0,
        };
        let mut flags = 0u32;
        // SAFETY: `unit` is initialised; `list` has two buffers of `frames` samples; the call
        // is real-time safe by the Audio Unit contract.
        let status =
            unsafe { AudioUnitRender(self.unit, &mut flags, &time, 0, frames as u32, &mut list) };
        // SAFETY: back from the render call, this is the only reference to `Audio`.
        unsafe { (*audio).sample_time += frames as f64 };
        if status != 0 {
            return;
        }
        // The unit may have pointed the list at its own buffers. A mono unit's one output
        // feeds both sides.
        for (channel, out) in [left, right].into_iter().enumerate() {
            let source = if self.mono { 0 } else { channel };
            let data = list.buffers[source].data.cast::<f32>();
            if !data.is_null() && list.buffers[source].byte_size as usize >= frames * 4 {
                // SAFETY: the buffer holds at least `frames` samples (checked above).
                out[..frames].copy_from_slice(unsafe { std::slice::from_raw_parts(data, frames) });
            }
        }
    }

    fn main_has_editor(&self) -> bool {
        // A unit without a view of its own gets the system's generic one.
        true
    }

    fn main_editor_open(&self, parent: *mut c_void) -> Option<(u32, u32)> {
        use crate::mac::{class, frame, msg, Id, Rect, Size};
        // SAFETY: AppKit and AudioToolbox calls on the main thread, each with its own argument
        // types. The Cocoa UI property is a bundle URL followed by class names, all owned by
        // the caller; the first class makes the view.
        unsafe {
            let mut view: Id = self.view.load(Ordering::Relaxed);
            if view.is_null() {
                let mut size = 0u32;
                let listed = AudioUnitGetPropertyInfo(
                    self.unit,
                    PROP_COCOA_UI,
                    SCOPE_GLOBAL,
                    0,
                    &mut size,
                    std::ptr::null_mut(),
                ) == 0;
                let pointers = size as usize / std::mem::size_of::<CfRef>();
                if listed && (2..=64).contains(&pointers) {
                    let mut info: Vec<CfRef> = vec![std::ptr::null(); pointers];
                    if AudioUnitGetProperty(
                        self.unit,
                        PROP_COCOA_UI,
                        SCOPE_GLOBAL,
                        0,
                        info.as_mut_ptr().cast(),
                        &mut size,
                    ) == 0
                    {
                        let bundle = msg!(Id, class("NSBundle"), "bundleWithURL:",
                            Id: info[0].cast_mut());
                        if !bundle.is_null() {
                            let made = msg!(Id, bundle, "classNamed:", Id: info[1].cast_mut());
                            if !made.is_null() {
                                let factory = msg!(Id, msg!(Id, made, "alloc"), "init");
                                view = msg!(Id, factory, "uiViewForAudioUnit:withSize:",
                                    *mut c_void: self.unit, Size: Size { w: 0.0, h: 0.0 });
                            }
                        }
                        for object in info.into_iter().filter(|o| !o.is_null()) {
                            CFRelease(object);
                        }
                    }
                }
                if view.is_null() {
                    let generic = class("AUGenericView");
                    if generic.is_null() {
                        return None;
                    }
                    view = msg!(Id, msg!(Id, generic, "alloc"), "initWithAudioUnit:",
                        *mut c_void: self.unit);
                }
                if view.is_null() {
                    return None;
                }
                let at = frame(view);
                msg!((), view, "setFrame:",
                    Rect: Rect { x: 0.0, y: 0.0, w: at.w, h: at.h });
                msg!((), parent.cast::<c_void>(), "addSubview:", Id: view);
                self.view.store(view, Ordering::Relaxed);
            }
            let at = frame(view);
            let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
            self.view_size.store(
                (u64::from(width) << 32) | u64::from(height),
                Ordering::Relaxed,
            );
            Some((width, height))
        }
    }

    fn main_editor_close(&self) {
        let view = self.view.swap(std::ptr::null_mut(), Ordering::Relaxed);
        if !view.is_null() {
            // SAFETY: `view` is the live NSView made in `main_editor_open`.
            unsafe { crate::mac::msg!((), view, "removeFromSuperview") };
        }
    }

    /// An Audio Unit's view sizes itself; the window follows when its size has changed.
    fn main_editor_resized(&self) -> Option<(u32, u32)> {
        let view = self.view.load(Ordering::Relaxed);
        if view.is_null() {
            return None;
        }
        // SAFETY: `view` is the live NSView made in `main_editor_open`.
        let at = unsafe { crate::mac::frame(view) };
        let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
        let size = (u64::from(width) << 32) | u64::from(height);
        (self.view_size.swap(size, Ordering::Relaxed) != size).then_some((width, height))
    }

    fn reset(&self) {
        // SAFETY: `unit` is valid until `drop`.
        unsafe { AudioUnitReset(self.unit, SCOPE_GLOBAL, 0) };
    }
}

impl Drop for AuBackend {
    fn drop(&mut self) {
        self.main_editor_close();
        // The unit is disposed on the main thread. The last handle can go on an audio or
        // render-ahead thread (a chain rebuilt, a project closed); disposing a JUCE plug-in
        // there left its timer thread posting to a message queue that no longer existed
        // (Knight Space, bx_crispytuner crash reports, 7 Dec 2026).
        extern "C" {
            fn pthread_main_np() -> i32;
            static _dispatch_main_q: u8;
            fn dispatch_async_f(
                queue: *const u8,
                context: *mut std::ffi::c_void,
                work: extern "C" fn(*mut std::ffi::c_void),
            );
        }
        extern "C" fn dispose_on_main(unit: *mut std::ffi::c_void) {
            // SAFETY: the unit was handed over by `drop` below and nothing else holds it.
            unsafe {
                AudioUnitUninitialize(unit as _);
                AudioComponentInstanceDispose(unit as _);
            }
        }
        // SAFETY: the last handle is gone, so no thread is rendering; the unit is ours, and
        // after this call only the main-thread job touches it.
        unsafe {
            if pthread_main_np() == 1 {
                AudioUnitUninitialize(self.unit);
                AudioComponentInstanceDispose(self.unit);
            } else {
                dispatch_async_f(
                    std::ptr::addr_of!(_dispatch_main_q),
                    self.unit as *mut std::ffi::c_void,
                    dispose_on_main,
                );
            }
        }
    }
}

#[cfg(test)]
mod arch_tests {
    use super::*;

    /// The Audio Unit arch table is read in process and complete: every identity looks like the
    /// catalog's. The cost is printed because it is the number the decision hangs on: `plutil`
    /// over the same folders took 4.86 s (one process per component, 4.82 ms each).
    #[test]
    fn the_audio_unit_arch_table_is_read_in_process() {
        let start = std::time::Instant::now();
        let table = intel_only_audio_units();
        let elapsed = start.elapsed();
        let intel = table.iter().filter(|(_, intel)| *intel).count();
        for (id, intel) in &table {
            if *intel {
                eprintln!("Intel-only AU: {id}");
            }
        }
        eprintln!(
            "AU arch table: {} identities in {:.0} ms ({} Intel-only)",
            table.len(),
            elapsed.as_secs_f64() * 1000.0,
            intel
        );
        for (id, _) in &table {
            assert_eq!(
                id.split(':').count(),
                3,
                "an Audio Unit identity is type:subtype:manufacturer, got {id:?}"
            );
            assert!(
                id.split(':').all(|part| part.len() == 4),
                "every part is a four-character code, got {id:?}"
            );
        }
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    /// What the unit's host callbacks read: the cell keeps the transport the audio thread
    /// stored, and gives back exactly the values (a signature's two halves separated by 16
    /// bits of packing).
    #[test]
    fn the_transport_cell_returns_what_was_stored() {
        let cell = TransportCell::default();
        cell.set(crate::Transport {
            tempo: 91.25,
            ppq: 33.5,
            bar_start: 32.0,
            signature_num: 6,
            signature_den: 8,
            playing: true,
        });
        let read = cell.transport();
        assert_eq!(read.tempo, 91.25);
        assert_eq!(read.ppq, 33.5);
        assert_eq!(read.bar_start, 32.0);
        assert_eq!((read.signature_num, read.signature_den), (6, 8));
        assert!(read.playing);
        // And a bad signature or tempo falls back rather than reaching the unit.
        cell.set(crate::Transport {
            tempo: f64::INFINITY,
            signature_num: 0,
            signature_den: 7,
            ..crate::Transport::default()
        });
        let read = cell.transport();
        assert_eq!(read.tempo, 120.0);
        assert_eq!((read.signature_num, read.signature_den), (1, 4));
    }

    /// `HostCallback_GetBeatAndTempo` writes the beat and the tempo when the unit asks.
    #[test]
    fn the_beat_and_tempo_callback_answers() {
        let cell = TransportCell::default();
        cell.set(crate::Transport {
            tempo: 110.0,
            ppq: 7.25,
            ..crate::Transport::default()
        });
        let (mut beat, mut tempo) = (0.0f64, 0.0f64);
        // SAFETY: the pointer is the cell this test keeps alive; the outputs are writable.
        let status = unsafe {
            beat_and_tempo(
                (&*std::sync::Arc::new(cell) as *const TransportCell).cast_mut().cast(),
                &mut beat,
                &mut tempo,
            )
        };
        assert_eq!(status, 0);
        assert_eq!(beat, 7.25);
        assert_eq!(tempo, 110.0);
    }
}
