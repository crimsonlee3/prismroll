//! Renders the FET 76 faceplate offscreen and writes /tmp/face-view.png.
//!
//! The probe walks the exact host path: AudioComponentRegister → InstanceNew (Open) →
//! Initialize with a stream format → a few render blocks (DSP untouched) → the
//! kAudioUnitProperty_CocoaUI (31) property → NSClassFromString → alloc/init → the
//! factory's interfaceVersion + uiViewForAudioUnit:withSize: → draw the returned NSView's
//! face into a CGBitmapContext → /tmp/face-view.png. It also stages a drag on the INPUT
//! knob through view_drag and prints the value the engine received, proving the control
//! path. Run with:
//!
//!     cargo run -p prowave-au --offline --example view_probe

use prowave_au::ui::{self, VIEW_CLASS_NAME};
use prowave_au::{AudioComponentDescription, AudioStreamBasicDescription, AudioUnitCocoaViewInfo};
use std::ffi::{c_char, c_void, CString};

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentRegister(
        in_desc: *const AudioComponentDescription,
        in_name: *const c_void,
        in_version: u32,
        in_factory: prowave_au::AudioComponentFactoryFunction,
    ) -> *mut c_void;
    fn AudioComponentFindNext(in_comp: *mut c_void, in_desc: *const AudioComponentDescription) -> *mut c_void;
    fn AudioComponentInstanceNew(in_comp: *mut c_void, out_instance: *mut *mut c_void) -> i32;
    fn AudioUnitSetProperty(unit: *mut c_void, prop: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    fn AudioUnitGetProperty(unit: *mut c_void, prop: u32, scope: u32, element: u32, data: *mut c_void, io_size: *mut u32) -> i32;
    fn AudioUnitGetParameter(unit: *mut c_void, id: u32, scope: u32, element: u32, value: *mut f32) -> i32;
    fn AudioUnitInitialize(unit: *mut c_void) -> i32;
    fn AudioUnitRender(
        unit: *mut c_void,
        io_action_flags: *mut u32,
        in_time_stamp: *const prowave_au::AudioTimeStamp,
        in_output_bus: u32,
        in_frames: u32,
        io_data: *mut c_void,
    ) -> i32;
}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_msgSend();
    fn sel_registerName(name: *const c_char) -> *mut c_void;
}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    fn NSClassFromString(a_class_name: *const c_void) -> *mut c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(s: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFStringCreateWithCString(alloc: *const c_void, c_str: *const c_char, encoding: u32) -> *mut c_void;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
}

type Id = *mut c_void;
type Sel = *mut c_void;

unsafe fn msg_id(obj: Id, sel: Sel) -> Id {
    let f: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}
unsafe fn msg_id_id_size(obj: Id, sel: Sel, au: Id, w: f64, h: f64) -> Id {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        width: f64,
        height: f64,
    }
    let f: unsafe extern "C" fn(Id, Sel, Id, Size) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, au, Size { width: w, height: h }) }
}
unsafe fn msg_u64(obj: Id, sel: Sel) -> u64 {
    let f: unsafe extern "C" fn(Id, Sel) -> u64 = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}
unsafe fn msg_void(obj: Id, sel: Sel) {
    let f: unsafe extern "C" fn(Id, Sel) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

fn sel(name: &str) -> Sel {
    unsafe { sel_registerName(CString::new(name).unwrap().as_ptr()) }
}

/// A two-buffer list laid out like the C `AudioBufferList` (the crate's public struct ends
/// in a flexible `[1]` tail, so the probe builds its own 2-buffer version).
#[repr(C)]
struct TwoBufferList {
    count: u32,
    buffers: [prowave_au::AudioBuffer; 2],
}

const BITMAP_INFO: u32 = 1 | (4 << 12); // kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big

fn main() {
    let ok = unsafe { probe() };
    std::process::exit(i32::from(!ok));
}

unsafe fn probe() -> bool {
    const FORMAT_LPCM: u32 = 0x6C70_636D;
    const FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
    const FORMAT_FLAG_IS_NON_INTERLEAVED: u32 = 1 << 5;
    const PROP_STREAM_FORMAT: u32 = 8;
    const PROP_COCOA_UI: u32 = 31;
    const SCOPE_INPUT: u32 = 1;
    const SCOPE_OUTPUT: u32 = 2;
    const PLATE_W: usize = 1387; // the 03 plate's pixel size
    const PLATE_H: usize = 324;

    unsafe {
        // 1. Register and open the FET 76 (pwF1).
        let desc = AudioComponentDescription {
            component_type: u32::from_be_bytes(*b"aufx"),
            component_sub_type: u32::from_be_bytes(*b"pwF1"),
            component_manufacturer: u32::from_be_bytes(*b"PWAV"),
            // kAudioComponentFlag_SandboxSafe in both fields, like register_test: the
            // component manager refuses to instantiate otherwise under this seatbelt.
            component_flags: 2,
            component_flags_mask: 2,
        };
        let name = CFStringCreateWithCString(
            std::ptr::null(),
            CString::new("Pro Wave FET 76").unwrap().as_ptr(),
            0x0800_0100,
        );
        if AudioComponentRegister(&desc, name, 65536, prowave_au::prowave_au_factory).is_null() {
            eprintln!("AudioComponentRegister failed");
            return false;
        }
        let comp = AudioComponentFindNext(std::ptr::null_mut(), &desc);
        if comp.is_null() {
            eprintln!("AudioComponentFindNext found nothing");
            return false;
        }
        let mut au: Id = std::ptr::null_mut();
        if AudioComponentInstanceNew(comp, &mut au) != 0 || au.is_null() {
            eprintln!("AudioComponentInstanceNew failed");
            return false;
        }
        eprintln!("opened au handle {au:p}");

        // 2. Stream format + initialize, then render a few silent blocks (no input callback:
        // the render pulls silence; the DSP still runs and the meter atomics get written).
        let format = AudioStreamBasicDescription {
            m_sample_rate: 48_000.0,
            m_format_id: FORMAT_LPCM,
            m_format_flags: FORMAT_FLAG_IS_FLOAT | FORMAT_FLAG_IS_NON_INTERLEAVED,
            m_bytes_per_packet: 4,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 4,
            m_channels_per_frame: 2,
            m_bits_per_channel: 32,
            m_reserved: 0,
        };
        if AudioUnitSetProperty(au, PROP_STREAM_FORMAT, SCOPE_INPUT, 0, (&format as *const AudioStreamBasicDescription).cast(), std::mem::size_of::<AudioStreamBasicDescription>() as u32) != 0
            || AudioUnitSetProperty(au, PROP_STREAM_FORMAT, SCOPE_OUTPUT, 0, (&format as *const AudioStreamBasicDescription).cast(), std::mem::size_of::<AudioStreamBasicDescription>() as u32) != 0
            || AudioUnitInitialize(au) != 0
        {
            eprintln!("format/initialize failed");
            return false;
        }
        let mut out_l = vec![0.0f32; 512];
        let mut out_r = vec![0.0f32; 512];
        let mut abl = TwoBufferList {
            count: 2,
            buffers: [
                prowave_au::AudioBuffer {
                    m_number_channels: 1,
                    m_data_byte_size: (512 * 4) as u32,
                    m_data: out_l.as_mut_ptr().cast(),
                },
                prowave_au::AudioBuffer {
                    m_number_channels: 1,
                    m_data_byte_size: (512 * 4) as u32,
                    m_data: out_r.as_mut_ptr().cast(),
                },
            ],
        };
        let mut flags = 0u32;
        let ts = prowave_au::AudioTimeStamp {
            m_sample_time: 0.0,
            m_host_time: 0,
            m_rate_scalar: 1.0,
            m_word_clock_time: 0,
            m_smpte_time: [0; 24],
            m_flags: 0,
            m_reserved: 0,
        };
        for _ in 0..4 {
            if AudioUnitRender(au, &mut flags, &ts, 0, 512, (&mut abl as *mut TwoBufferList).cast()) != 0 {
                eprintln!("render failed");
                return false;
            }
        }
        eprintln!("rendered 4 x 512 frames of silence");

        // 3. The CocoaUI property, exactly as a host reads it.
        let mut info = AudioUnitCocoaViewInfo {
            m_cocoa_au_view_bundle_location: std::ptr::null_mut(),
            m_cocoa_au_view_class: [std::ptr::null_mut()],
        };
        let mut size = std::mem::size_of::<AudioUnitCocoaViewInfo>() as u32;
        if AudioUnitGetProperty(au, PROP_COCOA_UI, 0, 0, (&mut info as *mut AudioUnitCocoaViewInfo).cast(), &mut size) != 0
            || info.m_cocoa_au_view_class[0].is_null()
        {
            eprintln!("kAudioUnitProperty_CocoaUI failed");
            return false;
        }
        let mut name = [0i8; 128];
        CFStringGetCString(info.m_cocoa_au_view_class[0], name.as_mut_ptr(), 128, 0x0800_0100);
        let name_str = std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
        eprintln!("CocoaUI property: size {size}, class \"{name_str}\", bundle {:p}", info.m_cocoa_au_view_bundle_location);
        if name_str != VIEW_CLASS_NAME {
            eprintln!("class name mismatch: {name_str} != {VIEW_CLASS_NAME}");
            return false;
        }

        // 4. The factory: NSClassFromString -> alloc/init -> interfaceVersion -> the view.
        let cls = NSClassFromString(info.m_cocoa_au_view_class[0]);
        if cls.is_null() {
            eprintln!("NSClassFromString found nothing");
            return false;
        }
        let factory = msg_id(cls, sel("alloc"));
        let factory = msg_id(factory, sel("init"));
        if factory.is_null() {
            eprintln!("factory alloc/init failed");
            return false;
        }
        let version = msg_u64(factory, sel("interfaceVersion"));
        eprintln!("factory {factory:p} interfaceVersion {version}");
        let view = msg_id_id_size(factory, sel("uiViewForAudioUnit:withSize:"), au, 1000.0, 600.0);
        if view.is_null() {
            eprintln!("factory returned no view");
            return false;
        }
        if ui::view_state(view).is_null() {
            eprintln!("view has no state");
            return false;
        }
        eprintln!("view {view:p} (requested 1000x600)");
        let mut norm_before = -1.0f32;
        AudioUnitGetParameter(au, 0, 0, 0, &mut norm_before);

        // 5. Tick twice (host sync + needle angles), then render the face offscreen.
        ui::view_tick(view, 1.0 / 30.0);
        ui::view_tick(view, 1.0 / 30.0);
        let mut buf = vec![0u8; PLATE_W * PLATE_H * 4];
        let space = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(buf.as_mut_ptr().cast(), PLATE_W, PLATE_H, 8, PLATE_W * 4, space, BITMAP_INFO);
        CGColorSpaceRelease(space);
        if ctx.is_null() {
            eprintln!("bitmap context failed");
            return false;
        }
        ui::view_draw(view, ctx, PLATE_W as f64, PLATE_H as f64);
        std::fs::write("/tmp/face-raw.bin", &buf).ok();
        // The context is premultiplied RGBA; PNG wants straight alpha.
        for px in buf.chunks_exact_mut(4) {
            let a = px[3] as f32;
            if a > 0.0 {
                px[0] = (px[0] as f32 * 255.0 / a).min(255.0) as u8;
                px[1] = (px[1] as f32 * 255.0 / a).min(255.0) as u8;
                px[2] = (px[2] as f32 * 255.0 / a).min(255.0) as u8;
            }
        }
        if let Err(e) = image::save_buffer("/tmp/face-view.png", &buf, PLATE_W as u32, PLATE_H as u32, image::ExtendedColorType::Rgba8) {
            eprintln!("png save failed: {e}");
            return false;
        }
        eprintln!("wrote /tmp/face-view.png ({PLATE_W}x{PLATE_H})");

        // 6. The control path: drag the INPUT knob (control 0) up by 20 plate px and check
        // the engine's normalized parameter follows.
        ui::view_drag(view, 0, 20.0, false);
        ui::view_tick(view, 1.0 / 30.0);
        let mut norm_after = -1.0f32;
        AudioUnitGetParameter(au, 0, 0, 0, &mut norm_after);
        eprintln!("INPUT knob dragged up 20 plate px: engine normalized {norm_before:.4} -> {norm_after:.4}");
        if norm_after <= norm_before {
            eprintln!("drag did not raise the INPUT parameter");
            return false;
        }

        // 7. Release the view (the factory object) and leave the AU for the process to drop.
        msg_void(view, sel("release"));
        eprintln!("done");
        true
    }
}
