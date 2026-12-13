//! Off-screen photographs of the FET 76's Kardeaa faceplate, without Logic: registers the
//! component in-process, renders a sine through it (so the meters hold a live gain-reduction
//! reading), creates the Cocoa view through the exact path a host uses
//! (NSClassFromString("ProWaveAnalogAUView") + the AUCocoaUIBase factory method
//! `uiViewForAudioUnit:withSize:`), draws the view into an NSBitmapImageRep-backed
//! NSGraphicsContext via `displayRectIgnoringOpacity:inContext:` — the same CoreGraphics path
//! the on-screen view's `drawRect:` runs — and saves three PNGs to /tmp:
//!
//! - `/tmp/au-face-default.png`: the face at the engine defaults,
//! - `/tmp/au-face-params.png`: input/ratio/attack/release changed through the AU API
//!   (knobs glided to their printed positions by the view's tick),
//! - `/tmp/au-face-drag.png`: the INPUT knob mid-drag (gliding between two values).
//!
//! Run: cargo run -p prowave-au --offline --example face_shot

use prowave_au::{
    prowave_au_factory, ui, AudioBuffer, AudioBufferList, AudioComponentDescription,
    AudioComponentPlugInInterface, AudioStreamBasicDescription, AudioTimeStamp,
    AURenderCallbackStruct,
};
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicU64, Ordering};

type OSStatus = i32;
type Id = *mut c_void;
type Sel = *mut c_void;

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const TYPE_EFFECT: u32 = fourcc(b"aufx");
const MANUFACTURER: u32 = fourcc(b"PWAV");
const SUB_FET76: u32 = fourcc(b"pwF1");
const COMPONENT_FLAG_SANDBOX_SAFE: u32 = 2;

const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;

const PROP_STREAM_FORMAT: u32 = 8;
const PROP_MAXIMUM_FRAMES_PER_SLICE: u32 = 14;
const PROP_SET_RENDER_CALLBACK: u32 = 23;

const FORMAT_LPCM: u32 = fourcc(b"lpcm");
const FORMAT_FLAGS: u32 = 1 | 8 | 32;
const SAMPLE_RATE: f64 = 48_000.0;
const SINE_HZ: f64 = 1000.0;
const SINE_AMP: f32 = 0.501_187_2; // -6 dBFS
const FRAMES: u32 = 4800;

// FET 76 engine parameters (the AU parameter ids are the engine indices).
const P_INPUT: u32 = 0;
const P_RATIO: u32 = 4;
const P_ATTACK: u32 = 2;
const P_RELEASE: u32 = 3;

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
    fn AudioUnitSetProperty(
        instance: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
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
    fn CFStringCreateWithCString(alloc: *const c_void, c_str: *const c_char, encoding: u32) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

#[link(name = "objc", kind = "dylib")]
extern "C" {
    fn objc_msgSend();
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGContextRelease(c: *mut c_void);
}

const CF_ENCODING_UTF8: u32 = 0x0800_0100;

#[repr(C)]
#[derive(Clone, Copy)]
struct NSPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NSSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NSRect {
    origin: NSPoint,
    size: NSSize,
}

unsafe fn msg_id(obj: Id, sel: Sel) -> Id {
    let f: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_id_id(obj: Id, sel: Sel, a: Id) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, Id) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, a) }
}

unsafe fn msg_id_id_size(obj: Id, sel: Sel, a: Id, s: NSSize) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, Id, NSSize) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, a, s) }
}

unsafe fn msg_void_size(obj: Id, sel: Sel, s: NSSize) {
    let f: unsafe extern "C" fn(Id, Sel, NSSize) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, s) }
}

unsafe fn msg_void_rect_ctx(obj: Id, sel: Sel, r: *const NSRect, ctx: Id) {
    let f: unsafe extern "C" fn(Id, Sel, *const NSRect, Id) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, r, ctx) }
}

unsafe fn msg_void_id(obj: Id, sel: Sel, a: Id) {
    let f: unsafe extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, a) }
}

unsafe fn msg_void(obj: Id, sel: Sel) {
    let f: unsafe extern "C" fn(Id, Sel) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_i64(obj: Id, sel: Sel) -> i64 {
    let f: unsafe extern "C" fn(Id, Sel) -> i64 = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_bitmap_init(
    obj: Id,
    sel: Sel,
    planes: *mut *mut u8,
    w: i64,
    h: i64,
    bps: i64,
    spp: i64,
    alpha: bool,
    planar: bool,
    color_space: Id,
    bpr: i64,
    bpp: i64,
) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, *mut *mut u8, i64, i64, i64, i64, bool, bool, Id, i64, i64) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, planes, w, h, bps, spp, alpha, planar, color_space, bpr, bpp) }
}

fn sel(name: &str) -> Sel {
    let c = CString::new(name).unwrap();
    unsafe { sel_registerName(c.as_ptr()) }
}

/// A two-buffer list with the exact C `AudioBufferList` layout.
#[repr(C)]
struct TwoBufferList {
    count: u32,
    buffers: [AudioBuffer; 2],
}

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
        // SAFETY: the buffer holds at least `n` floats.
        let samples = unsafe { std::slice::from_raw_parts_mut(buffer.m_data.cast::<f32>(), n) };
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = (start + i as u64) as f64;
            let phase = 2.0 * std::f64::consts::PI * SINE_HZ * t / SAMPLE_RATE;
            *sample = SINE_AMP * phase.sin() as f32;
        }
    }
    0
}

/// Draws the view into a fresh NSBitmapImageRep-backed NSGraphicsContext and writes a PNG:
/// the same path an on-screen drawRect: takes (the view renders through its own drawRect:
/// into the context AppKit sets current).
unsafe fn shot(view: Id, w: i64, h: i64, path: &str) -> bool {
    unsafe {
        let rep_cls = objc_getClass(c"NSBitmapImageRep".as_ptr());
        let nsc_cls = objc_getClass(c"NSGraphicsContext".as_ptr());
        let color_name = CString::new("NSCalibratedRGBColorSpace").unwrap();
        let cf_color = CFStringCreateWithCString(std::ptr::null(), color_name.as_ptr(), CF_ENCODING_UTF8);
        let rep = msg_bitmap_init(
            msg_id(rep_cls, sel("alloc")),
            sel("initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:"),
            std::ptr::null_mut(),
            w,
            h,
            8,
            4,
            true,
            false,
            cf_color as Id,
            0,
            0,
        );
        if !cf_color.is_null() {
            CFRelease(cf_color);
        }
        if rep.is_null() {
            eprintln!("  FAIL: NSBitmapImageRep creation");
            return false;
        }
        let ctx = msg_id_id(nsc_cls, sel("graphicsContextWithBitmapImageRep:"), rep);
        if ctx.is_null() {
            eprintln!("  FAIL: NSGraphicsContext creation");
            return false;
        }
        msg_void(nsc_cls, sel("saveGraphicsState"));
        msg_void_id(nsc_cls, sel("setCurrentContext:"), ctx);
        let rect = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize { width: w as f64, height: h as f64 },
        };
        // Run the view's own drawRect: against this context (its CGContext). The display
        // machinery variant (displayRectIgnoringOpacity:inContext:) needs the view to be in
        // a window hierarchy to map coordinates, so the windowless example calls drawRect:
        // directly — the exact IMP and CG path the on-screen display would invoke.
        msg_void_rect_ctx(view, sel("drawRect:"), &rect, ctx);
        msg_void(nsc_cls, sel("restoreGraphicsState"));
        let data = msg_id(rep, sel("bitmapData")) as *mut u8;
        let row_bytes = msg_i64(rep, sel("bytesPerRow"));
        if data.is_null() || row_bytes <= 0 {
            eprintln!("  FAIL: bitmap data");
            return false;
        }
        // The rep is premultiplied RGBA; the face fills the whole canvas opaquely, so the
        // alpha is 1 everywhere and the bytes are straight RGBA.
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let src = data.add((y * row_bytes) as usize);
            let dst = (y * w * 4) as usize;
            std::ptr::copy_nonoverlapping(src, rgba.as_mut_ptr().add(dst), (w * 4) as usize);
        }
        match image::save_buffer(path, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
            Ok(()) => {
                println!("  wrote {path} ({w}x{h})");
                true
            }
            Err(e) => {
                eprintln!("  FAIL: PNG write: {e}");
                false
            }
        }
    }
}

fn main() {
    unsafe {
        // 1. Register the FET 76 component and open/initialize an instance (same path as
        //    register_test, so the view reads a live unit with a live meter).
        let desc = AudioComponentDescription {
            component_type: TYPE_EFFECT,
            component_sub_type: SUB_FET76,
            component_manufacturer: MANUFACTURER,
            component_flags: COMPONENT_FLAG_SANDBOX_SAFE,
            component_flags_mask: COMPONENT_FLAG_SANDBOX_SAFE,
        };
        let c_name = CString::new("Pro Wave FET 76").unwrap();
        let name = CFStringCreateWithCString(std::ptr::null(), c_name.as_ptr(), CF_ENCODING_UTF8);
        let component = AudioComponentRegister(&desc, name, 0x1_0000, prowave_au_factory);
        CFRelease(name);
        assert!(!component.is_null(), "AudioComponentRegister");
        let mut instance: *mut c_void = std::ptr::null_mut();
        let status = AudioComponentInstanceNew(component, &mut instance);
        assert_eq!(status, 0, "AudioComponentInstanceNew");
        println!("AU instance {instance:p}");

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
        for scope in [SCOPE_INPUT, SCOPE_OUTPUT] {
            let s = AudioUnitSetProperty(
                instance,
                PROP_STREAM_FORMAT,
                scope,
                0,
                std::ptr::from_ref(&format).cast(),
                std::mem::size_of::<AudioStreamBasicDescription>() as u32,
            );
            assert_eq!(s, 0, "StreamFormat");
        }
        let max_frames: u32 = FRAMES;
        AudioUnitSetProperty(instance, PROP_MAXIMUM_FRAMES_PER_SLICE, SCOPE_GLOBAL, 0, (&max_frames as *const u32).cast(), 4);
        let callback = AURenderCallbackStruct {
            input_proc: Some(input_cb),
            input_proc_ref_con: std::ptr::null_mut(),
        };
        AudioUnitSetProperty(
            instance,
            PROP_SET_RENDER_CALLBACK,
            SCOPE_INPUT,
            0,
            std::ptr::from_ref(&callback).cast(),
            std::mem::size_of::<AURenderCallbackStruct>() as u32,
        );
        assert_eq!(AudioUnitInitialize(instance), 0, "AudioUnitInitialize");

        // Render a sine so the reduction meter and output level carry a real reading.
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
        assert_eq!(
            AudioUnitRender(instance, &mut flags, &time, 0, FRAMES, (&mut list as *mut TwoBufferList).cast()),
            0,
            "AudioUnitRender"
        );
        let mean_sq = out_l.iter().chain(out_r.iter()).map(|s| (*s as f64).powi(2)).sum::<f64>() / (2.0 * FRAMES as f64);
        println!("rendered sine through the FET: output RMS {:.2} dBFS", 10.0 * mean_sq.log10());

        // 2. Create the view the way a host does: NSClassFromString on the published class
        //    name, then the AUCocoaUIBase factory method.
        ui::ensure_view_class();
        let cls = objc_getClass(c"ProWaveAnalogAUView".as_ptr());
        assert!(!cls.is_null(), "ProWaveAnalogAUView class");
        let view = msg_id(msg_id(cls, sel("alloc")), sel("init"));
        assert!(!view.is_null(), "view alloc/init");
        // The AUCocoaUIBase protocol method: uiViewForAudioUnit:withSize: returns the NSView.
        let view = msg_id_id_size(
            view,
            sel("uiViewForAudioUnit:withSize:"),
            instance,
            NSSize { width: 1387.0, height: 324.0 },
        );
        assert!(!view.is_null(), "uiViewForAudioUnit:withSize:");
        // Render the shots at 2x the plate for sharp PNGs; the view adapts to any size.
        msg_void_size(view, sel("setFrameSize:"), NSSize { width: 1387.0, height: 324.0 });
        let state = ui::view_state(view);
        assert!(!state.is_null(), "view state");
        let state_ref = &*state;
        println!("{}", state_ref.summary());
        for probe in ["03_plate", "03_print", "03_glass", "strip_knob_silver_1176", "needle_black"] {
            println!("  asset {probe}: {:?}", ui::decode_probe(probe));
        }

        // 3. Defaults (the meter shows the live gain reduction from the render above).
        for _ in 0..3 {
            ui::view_tick(view, 1.0 / 60.0);
        }
        let mut all_ok = shot(view, 1387, 324, "/tmp/au-face-default.png");

        // 4. Host-style parameter changes: INPUT to face 42, RATIO 20:1, ATTACK fastest,
        //    RELEASE slowest; the view's ticks glide the knobs to their printed positions.
        let infos = prowave_engine::FxKind::Fet76.params();
        let set = |id: u32, natural: f32| {
            let norm = infos[id as usize].to_norm(natural);
            AudioUnitSetParameter(instance, id, SCOPE_GLOBAL, 0, norm, 0)
        };
        assert_eq!(set(P_INPUT, -30.0 + 42.0 / 48.0 * 60.0), 0, "set input");
        assert_eq!(set(P_RATIO, 3.0), 0, "set ratio"); // 3 = 20:1 in the face table
        assert_eq!(set(P_ATTACK, 0.0), 0, "set attack"); // face 1
        assert_eq!(set(P_RELEASE, 6.0), 0, "set release"); // face 7
        for _ in 0..240 {
            ui::view_tick(view, 1.0 / 60.0);
        }
        all_ok &= shot(view, 1387, 324, "/tmp/au-face-params.png");

        // 5. A mid-drag INPUT knob: one drag update (dy = -40 plate px) then a few ticks,
        //    so the knob is caught gliding between its old and new printed positions.
        ui::view_drag(view, 0, -40.0, false);
        for _ in 0..2 {
            ui::view_tick(view, 1.0 / 60.0);
        }
        all_ok &= shot(view, 1387, 324, "/tmp/au-face-drag.png");

        // 5b. A raw-CG cross-check: draw the same view state into a plain CGBitmapContext
        //     (no AppKit) to isolate the CGImage byte-order from the AppKit context path.
        {
            let space = CGColorSpaceCreateDeviceRGB();
            let mut raw = vec![0u8; 1387 * 324 * 4];
            let cg = CGBitmapContextCreate(raw.as_mut_ptr().cast(), 1387, 324, 8, 1387 * 4, space, 1 | (1 << 13));
            ui::view_draw(view, cg, 1387.0, 324.0);
            CGContextRelease(cg);
            image::save_buffer("/tmp/au-face-rawcg.png", &raw, 1387, 324, image::ExtendedColorType::Rgba8).ok();
            println!("  raw-CG cross-check written");
        }

        // 6. Tear down.
        AudioUnitUninitialize(instance);
        AudioComponentInstanceDispose(instance);
        println!("{}", if all_ok { "FACE SHOTS OK" } else { "FACE SHOTS FAILED" });
        std::process::exit(i32::from(!all_ok));
    }
}
