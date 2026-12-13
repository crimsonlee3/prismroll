//! The Kardeaa faceplate as a native Cocoa NSView, published to the host through
//! `kAudioUnitProperty_CocoaUI` (see `lib.rs`): Logic opens the photoreal face the same way
//! the Pro Wave app shows it.
//!
//! Route taken: **raw Objective-C runtime calls**, not objc2. The crate's whole ABI layer is
//! already hand-declared FFI in this exact style (see `lib.rs`), and the view needs only a
//! handful of methods on one NSView subclass, so `objc_allocateClassPair`/`class_addMethod`/
//! `class_addProtocol` keeps the surface tiny and avoids a macro-heavy dependency; the
//! objc2 0.5 `declare_class!` API is also less obvious to audit against the exact
//! `AUCocoaUIBase` protocol signature. Every ObjC call goes through `objc_msgSend` re-typed
//! to a concrete signature with `std::mem::transmute` (one code word, aarch64), the same
//! convention `lib.rs` uses for the variadic `AudioComponentMethod`.
//!
//! The class `ProWaveAnalogAUView` (an NSView conforming to `AUCocoaUIBase`) is created once
//! per process by [`ensure_view_class`], called from the AU factory. `interfaceVersion`
//! returns 0 and `uiViewForAudioUnit:withSize:` returns `self` with the face state attached —
//! the pattern Apple's CocoaUI samples use. The view:
//! - draws plate, print, controls (120-frame knob filmstrips + rotation, on/off sprites) and
//!   the meters' needles with pure CoreGraphics, using the exact face math ported from
//!   `crates/prowave-app/src/kardeaa.rs`;
//! - reads the DSP's live meters and parameters through the public AudioUnit API (the custom
//!   kAudioUnitProperty 64000 and AudioUnitGetParameter), polling on a 30 Hz CFRunLoopTimer;
//! - applies the app's control feel (30 ms exponential knob glide; the notched-control spring
//!   k=1900, ζ=0.62, 4 sub-steps, ≤2.5° tension lean) in `tick`;
//! - pushes edits with AudioUnitSetParameter / AudioUnitSetProperty (kAudioUnitProperty_
//!   BypassEffect = 21 for the power switch) and announces them to the host with
//!   AUParameterListenerNotify, so Logic's automation records UI moves.
//!
//! The view state lives in a Rust `Box` attached to an ivar; all of it runs on the main
//! thread (Logic's UI thread and the run loop the timer is scheduled on).

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::kardeaa;
use crate::AudioUnitParameter;
use prowave_engine::FxKind;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::{Mutex, OnceLock};

/// The view class the kAudioUnitProperty_CocoaUI property publishes.
pub const VIEW_CLASS_NAME: &str = "ProWaveAnalogAUView";

type Id = *mut c_void;
type Sel = *mut c_void;

/// A raw pointer the view caches are allowed to share across threads (the underlying ObjC
/// class and CGImage objects are process-global and immutable once made).
#[derive(Clone, Copy)]
struct Raw(*mut c_void);
unsafe impl Send for Raw {}
unsafe impl Sync for Raw {}

// ---------------------------------------------------------------------------
// ObjC runtime, CoreFoundation, CoreGraphics and AudioToolbox FFI.

#[link(name = "objc", kind = "dylib")]
extern "C" {
    fn objc_msgSend();
    fn objc_msgSendSuper();
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    fn objc_registerClassPair(cls: Id);
    fn sel_registerName(name: *const c_char) -> Sel;
    fn class_addMethod(cls: Id, name: Sel, imp: *const c_void, types: *const c_char) -> u8;
    fn class_addIvar(cls: Id, name: *const c_char, size: usize, alignment: u8, types: *const c_char) -> u8;
    fn class_addProtocol(cls: Id, protocol: Id) -> u8;
    fn objc_getProtocol(name: *const c_char) -> Id;
    fn class_getInstanceVariable(cls: Id, name: *const c_char) -> *mut c_void;
    fn object_getIvar(obj: Id, ivar: *mut c_void) -> Id;
    fn object_setIvar(obj: Id, ivar: *mut c_void, value: Id);
    fn object_getClass(obj: Id) -> Id;
    fn class_getSuperclass(cls: Id) -> Id;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFStringCreateWithCString(alloc: *const c_void, c_str: *const c_char, encoding: u32) -> Id;
    fn CFRunLoopTimerCreate(
        allocator: *const c_void,
        fire_date: f64,
        interval: f64,
        flags: usize,
        order: isize,
        callout: CFRunLoopTimerCallBack,
        context: *const CFRunLoopTimerContext,
    ) -> Id;
    fn CFRunLoopAddTimer(run_loop: Id, timer: Id, mode: *const c_void);
    fn CFRunLoopGetMain() -> Id;
    fn CFRunLoopTimerInvalidate(timer: Id);
    static kCFRunLoopCommonModes: *const c_void;
}

#[repr(C)]
struct CFRunLoopTimerContext {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
}

type CFRunLoopTimerCallBack = unsafe extern "C" fn(*mut c_void, *mut c_void);

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioUnitGetParameter(unit: Id, id: u32, scope: u32, element: u32, value: *mut f32) -> i32;
    fn AudioUnitSetParameter(unit: Id, id: u32, scope: u32, element: u32, value: f32, offset: u32) -> i32;
    fn AudioUnitGetProperty(unit: Id, id: u32, scope: u32, element: u32, data: *mut c_void, size: *mut u32) -> i32;
    fn AudioUnitSetProperty(unit: Id, id: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    fn AUParameterListenerNotify(sending: *const c_void, object: *const c_void, param: *const AudioUnitParameter) -> i32;
}

#[link(name = "System", kind = "dylib")]
extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
}

const CF_ENCODING_UTF8: u32 = 0x0800_0100;
const PROP_BYPASS: u32 = 21;
const PROP_METERS: u32 = 64000;
const SCOPE_GLOBAL: u32 = 0;
/// NSEventModifierFlagShift.
const MOD_SHIFT: u64 = 1 << 17;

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

#[repr(C)]
struct ObjcSuper {
    receiver: Id,
    super_class: Id,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
struct CGAffineTransform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

type CGContextRef = *mut c_void;
type CGImageRef = *mut c_void;
type CGDataProviderRef = *mut c_void;
type CGColorSpaceRef = *mut c_void;
type CGColorRef = *mut c_void;
type CGPathRef = *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGContextSaveGState(c: CGContextRef);
    fn CGContextRestoreGState(c: CGContextRef);
    fn CGContextTranslateCTM(c: CGContextRef, tx: f64, ty: f64);
    fn CGContextScaleCTM(c: CGContextRef, sx: f64, sy: f64);
    fn CGContextRotateCTM(c: CGContextRef, angle: f64);
    fn CGContextSetFillColorWithColor(c: CGContextRef, color: CGColorRef);
    fn CGContextFillRect(c: CGContextRef, rect: CGRect);
    fn CGContextFillEllipseInRect(c: CGContextRef, rect: CGRect);
    fn CGContextDrawImage(c: CGContextRef, rect: CGRect, image: CGImageRef);
    fn CGContextClip(c: CGContextRef);
    fn CGContextAddPath(c: CGContextRef, path: CGPathRef);
    fn CGContextGetCTM(c: CGContextRef) -> CGAffineTransform;
    fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release_data: *const c_void,
    ) -> CGDataProviderRef;
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
        provider: CGDataProviderRef,
        decode: *const c_void,
        should_interpolate: u8,
        intent: u32,
    ) -> CGImageRef;
    fn CGImageCreateWithImageInRect(image: CGImageRef, rect: CGRect) -> CGImageRef;
    fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    fn CGColorCreateSRGB(red: f64, green: f64, blue: f64, alpha: f64) -> CGColorRef;
    fn CGPathCreateWithRoundedRect(rect: CGRect, corner_width: f64, corner_height: f64, transform: *const c_void) -> CGPathRef;
    fn CGColorRelease(color: CGColorRef);
    fn CGPathRelease(path: CGPathRef);
}

// kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big (4 << 12 = 16384): our buffers
// are RGBA with R first in memory, which is the big-endian byte order. (1 << 13 would be
// kCGBitmapByteOrder32Little and makes CoreGraphics read the bytes reversed — verified
// against a CGBitmapContext: every pixel's first byte came out as 255.)
const BITMAP_INFO: u32 = 1 | (4 << 12);

/// Re-typed `objc_msgSend` calls (one code word; the callee reads only its own arguments).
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

unsafe fn msg_void(obj: Id, sel: Sel) {
    let f: unsafe extern "C" fn(Id, Sel) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_void_id(obj: Id, sel: Sel, a: Id) {
    let f: unsafe extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, a) }
}

unsafe fn msg_void_bool(obj: Id, sel: Sel, b: bool) {
    let f: unsafe extern "C" fn(Id, Sel, bool) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, b) }
}

unsafe fn msg_void_size(obj: Id, sel: Sel, s: NSSize) {
    let f: unsafe extern "C" fn(Id, Sel, NSSize) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, s) }
}

unsafe fn msg_void_rect_ctx(obj: Id, sel: Sel, r: *const NSRect, ctx: Id) {
    let f: unsafe extern "C" fn(Id, Sel, *const NSRect, Id) = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, r, ctx) }
}

unsafe fn msg_f64(obj: Id, sel: Sel) -> f64 {
    let f: unsafe extern "C" fn(Id, Sel) -> f64 = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_i64(obj: Id, sel: Sel) -> i64 {
    let f: unsafe extern "C" fn(Id, Sel) -> i64 = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_u64(obj: Id, sel: Sel) -> u64 {
    let f: unsafe extern "C" fn(Id, Sel) -> u64 = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_point(obj: Id, sel: Sel) -> NSPoint {
    let f: unsafe extern "C" fn(Id, Sel) -> NSPoint = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel) }
}

unsafe fn msg_point_from(obj: Id, sel: Sel, p: NSPoint, from: Id) -> NSPoint {
    let f: unsafe extern "C" fn(Id, Sel, NSPoint, Id) -> NSPoint = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(obj, sel, p, from) }
}

unsafe fn msg_super_id(obj: Id, super_class: Id, sel: Sel) -> Id {
    let f: unsafe extern "C" fn(*const ObjcSuper, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSendSuper as unsafe extern "C" fn()) };
    let s = ObjcSuper { receiver: obj, super_class };
    unsafe { f(&s, sel) }
}

unsafe fn msg_super_id_rect(obj: Id, super_class: Id, sel: Sel, r: *const NSRect) -> Id {
    let f: unsafe extern "C" fn(*const ObjcSuper, Sel, *const NSRect) -> Id =
        unsafe { std::mem::transmute(objc_msgSendSuper as unsafe extern "C" fn()) };
    let s = ObjcSuper { receiver: obj, super_class };
    unsafe { f(&s, sel, r) }
}

unsafe fn msg_super_void(obj: Id, super_class: Id, sel: Sel) {
    let f: unsafe extern "C" fn(*const ObjcSuper, Sel) = unsafe { std::mem::transmute(objc_msgSendSuper as unsafe extern "C" fn()) };
    let s = ObjcSuper { receiver: obj, super_class };
    unsafe { f(&s, sel) }
}

unsafe fn msg_super_void_size(obj: Id, super_class: Id, sel: Sel, sz: NSSize) {
    let f: unsafe extern "C" fn(*const ObjcSuper, Sel, NSSize) = unsafe { std::mem::transmute(objc_msgSendSuper as unsafe extern "C" fn()) };
    let s = ObjcSuper { receiver: obj, super_class };
    unsafe { f(&s, sel, sz) }
}

fn sel(name: &str) -> Sel {
    let c = CString::new(name).expect("selector name");
    unsafe { sel_registerName(c.as_ptr()) }
}

/// The ObjC class `ProWaveAnalogAUView`, created once.
static UI_CLASS: OnceLock<Raw> = OnceLock::new();
/// Its `pw_state` ivar.
static UI_IVAR: OnceLock<Raw> = OnceLock::new();

fn superclass_of(obj: Id) -> Id {
    unsafe { class_getSuperclass(object_getClass(obj)) }
}

/// Creates the view class (idempotent). Called from the AU factory, so the class exists
/// before the host queries kAudioUnitProperty_CocoaUI / NSClassFromString.
pub fn ensure_view_class() {
    let _ = UI_CLASS.get_or_init(|| unsafe { Raw(make_class()) });
}

unsafe fn make_class() -> Id {
    unsafe {
        // A plain process (the examples) may not have loaded AppKit yet; loading it registers
        // NSView & friends. In Logic this is a no-op.
        let appkit = CString::new("/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit").unwrap();
        dlopen(appkit.as_ptr(), 1); // RTLD_LAZY
        let name = CString::new(VIEW_CLASS_NAME).unwrap();
        let superclass = objc_getClass(c"NSView".as_ptr());
        let cls = objc_allocateClassPair(superclass, name.as_ptr(), 0);
        if cls.is_null() {
            // Already registered (e.g. two copies in one process): reuse the existing class.
            return objc_getClass(name.as_ptr());
        }
        let ivar_name = CString::new("pw_state").unwrap();
        class_addIvar(cls, ivar_name.as_ptr(), 8, 3, c"^v".as_ptr());
        UI_IVAR.get_or_init(|| Raw(class_getInstanceVariable(cls, ivar_name.as_ptr())));
        add_method(cls, "initWithFrame:", initWith_frame as *const c_void, "@@:{NSRect={NSPoint=dd}{NSSize=dd}}");
        add_method(cls, "dealloc", dealloc as *const c_void, "v@:");
        add_method(cls, "drawRect:", draw_rect as *const c_void, "v@:{NSRect={NSPoint=dd}{NSSize=dd}}");
        add_method(cls, "setFrameSize:", set_frame_size as *const c_void, "v@:{NSSize=dd}");
        add_method(cls, "interfaceVersion", interface_version as *const c_void, "I@:");
        add_method(cls, "uiViewForAudioUnit:withSize:", ui_view_factory as *const c_void, "@@:@{NSSize=dd}");
        add_method(cls, "mouseDown:", mouse_down as *const c_void, "v@:@");
        add_method(cls, "mouseDragged:", mouse_dragged as *const c_void, "v@:@");
        add_method(cls, "mouseUp:", mouse_up as *const c_void, "v@:@");
        add_method(cls, "scrollWheel:", scroll_wheel as *const c_void, "v@:@");
        add_method(cls, "pwTick:", pw_tick as *const c_void, "v@:@");
        // The host checks conformance before instantiating; the protocol object exists once
        // AudioToolbox's ObjC images are loaded (always true in Logic).
        let protocol = objc_getProtocol(c"AUCocoaUIBase".as_ptr());
        if !protocol.is_null() {
            class_addProtocol(cls, protocol);
        }
        objc_registerClassPair(cls);
        cls
    }
}

unsafe fn add_method(cls: Id, name: &str, imp: *const c_void, types: &str) {
    let sel_name = CString::new(name).unwrap();
    let ty = CString::new(types).unwrap();
    class_addMethod(cls, sel_registerName(sel_name.as_ptr()), imp, ty.as_ptr());
}

unsafe fn state_of(view: Id) -> *mut UiState {
    let Some(ivar) = UI_IVAR.get() else {
        return std::ptr::null_mut();
    };
    object_getIvar(view, ivar.0) as *mut UiState
}

unsafe fn attach_state(view: Id, state: *mut UiState) {
    let Some(ivar) = UI_IVAR.get() else { return };
    object_setIvar(view, ivar.0, state as Id);
}

// ---------------------------------------------------------------------------
// The ObjC methods.

unsafe extern "C" fn initWith_frame(this: Id, _cmd: Sel, rect: *const NSRect) -> Id {
    let result = unsafe { msg_super_id_rect(this, superclass_of(this), sel("initWithFrame:"), rect) };
    if !result.is_null() {
        unsafe { attach_state(result, std::ptr::null_mut()) };
    }
    result
}

unsafe extern "C" fn dealloc(this: Id, _cmd: Sel) {
    let state = unsafe { state_of(this) };
    if !state.is_null() {
        // SAFETY: the state Box was attached by uiViewForAudioUnit:withSize:.
        let state = unsafe { &mut *state };
        if !state.timer.is_null() {
            unsafe {
                CFRunLoopTimerInvalidate(state.timer);
                CFRelease(state.timer);
            }
            state.timer = std::ptr::null_mut();
        }
        drop(unsafe { Box::from_raw(state) });
        unsafe { attach_state(this, std::ptr::null_mut()) };
    }
    unsafe { msg_super_void(this, superclass_of(this), sel("dealloc")) };
}

unsafe extern "C" fn draw_rect(this: Id, _cmd: Sel, _rect: *const NSRect) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: the view owns the state for its lifetime; drawing happens on the main thread.
    let state = unsafe { &*state };
    if state.w <= 0.0 || state.h <= 0.0 {
        return;
    }
    let nsc = unsafe { msg_id(objc_getClass(c"NSGraphicsContext".as_ptr()), sel("currentContext")) };
    if nsc.is_null() {
        return;
    }
    let cg = unsafe { msg_id(nsc, sel("CGContext")) };
    if cg.is_null() {
        return;
    }
    draw(state, cg, state.w, state.h);
}

unsafe extern "C" fn set_frame_size(this: Id, _cmd: Sel, size: NSSize) {
    unsafe { msg_super_void_size(this, superclass_of(this), sel("setFrameSize:"), size) };
    let state = unsafe { state_of(this) };
    if !state.is_null() {
        // SAFETY: as in draw_rect.
        let state = unsafe { &mut *state };
        state.w = size.width;
        state.h = size.height;
    }
}

/// AUCocoaUIBase: the current interface version is 0.
unsafe extern "C" fn interface_version(_this: Id, _cmd: Sel) -> u32 {
    0
}

/// AUCocoaUIBase: the view factory — attach the face state for `audioUnit` and return self.
unsafe extern "C" fn ui_view_factory(this: Id, _cmd: Sel, audio_unit: Id, size: NSSize) -> Id {
    let existing = unsafe { state_of(this) };
    if !existing.is_null() {
        // A second call gets a fresh state for the new unit (the protocol wants unique views).
        drop(unsafe { Box::from_raw(existing) });
        unsafe { attach_state(this, std::ptr::null_mut()) };
    }
    let state = Box::new(UiState::new(audio_unit));
    let timer = start_timer(this);
    let raw = Box::into_raw(state);
    // SAFETY: the box was just made; the ivar takes ownership and dealloc drops it.
    unsafe { (&mut *raw).timer = timer };
    unsafe { attach_state(this, raw) };
    if size.width > 0.0 && size.height > 0.0 {
        unsafe { msg_void_size(this, sel("setFrameSize:"), size) };
    }
    this
}

unsafe extern "C" fn mouse_down(this: Id, _cmd: Sel, event: Id) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: main-thread event handling.
    let state = unsafe { &mut *state };
    let click = unsafe { msg_i64(event, sel("clickCount")) };
    let window_pt = unsafe { msg_point(event, sel("locationInWindow")) };
    let local = unsafe { msg_point_from(this, sel("convertPoint:fromView:"), window_pt, std::ptr::null_mut()) };
    let (px, py) = to_plate(state, local);
    let Some(idx) = hit(&state.ctls, px, py) else { return };
    let c = &state.ctls[idx];
    let v = value(state, c);
    if click >= 2 && (c.kind == "knob" || c.kind == "step") {
        // Double-click: reset to the face default. `moved` stays true so the release after
        // the double-click does not also cycle a notched control.
        state.values.insert(c.id.clone(), c.def);
        push_key(state, &key_of(c), c.def);
        state.drag = Some(Drag { idx, key: key_of(c), start: c.def, moved: true, press: (px, py) });
        unsafe { msg_void_bool(this, sel("setNeedsDisplay:"), true) };
        return;
    }
    state.drag = Some(Drag { idx, key: key_of(c), start: v, moved: false, press: (px, py) });
}

unsafe extern "C" fn mouse_dragged(this: Id, _cmd: Sel, event: Id) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: main-thread event handling.
    let state = unsafe { &mut *state };
    let window_pt = unsafe { msg_point(event, sel("locationInWindow")) };
    let local = unsafe { msg_point_from(this, sel("convertPoint:fromView:"), window_pt, std::ptr::null_mut()) };
    let (px, py) = to_plate(state, local);
    let shift = unsafe { msg_u64(event, sel("modifierFlags")) } & MOD_SHIFT != 0;
    let Some(drag) = state.drag.as_mut() else { return };
    let dx = px - drag.press.0;
    let dy = drag.press.1 - py; // positive when the pointer moves up
    if dx * dx + dy * dy > 9.0 {
        drag.moved = true;
    }
    if !drag.moved {
        return;
    }
    let idx = drag.idx;
    let start = drag.start;
    let Some(c) = state.ctls.get(idx).cloned() else { return };
    if c.kind != "knob" && c.kind != "step" {
        return;
    }
    // Rotary drag: the knob tracks the pointer around its own centre, so it turns on its
    // axis like the hardware. The reference is the angle the pointer had at the press, and
    // one full turn of the printed sweep is one full value range (1:1 gear; Shift = 5x fine).
    let angle = |x: f32, y: f32| {
        let rad = (x - c.x).atan2(c.y - y);
        rad.to_degrees()
    };
    let sweep_deg = (c.sweep.1 - c.sweep.0).abs().max(1.0);
    let mut delta = angle(px, py) - angle(drag.press.0, drag.press.1);
    // Wrap into (-180, 180] so grabbing near the seam does not jump the whole range.
    if delta > 180.0 {
        delta -= 360.0;
    } else if delta <= -180.0 {
        delta += 360.0;
    }
    let k = if shift { 0.2 } else { 1.0 };
    let v = if c.kind == "step" {
        let raw = start + (delta / sweep_deg * c.positions.len().max(1) as f32) * k;
        let n = raw.round();
        let v = n.clamp(0.0, (c.positions.len().max(1) - 1) as f32);
        state.tension.insert(c.id.clone(), ((raw - n) * 5.0).clamp(-2.5, 2.5));
        v
    } else {
        (start + delta / sweep_deg * (c.max - c.min) * k).clamp(c.min, c.max)
    };
    state.values.insert(c.id.clone(), v);
    push_key(state, &key_of(&c), v);
    unsafe { msg_void_bool(this, sel("setNeedsDisplay:"), true) };
}

unsafe extern "C" fn mouse_up(this: Id, _cmd: Sel, _event: Id) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: main-thread event handling.
    let state = unsafe { &mut *state };
    let Some(drag) = state.drag.take() else { return };
    let Some(c) = state.ctls.get(drag.idx).cloned() else { return };
    state.tension.insert(c.id.clone(), 0.0);
    if drag.moved {
        return;
    }
    // A click without a drag: a step cycles to the next position, a group button selects its
    // position, anything else flips.
    let key = c.group.clone().unwrap_or_else(|| c.id.clone());
    let v = match c.kind.as_str() {
        "step" => ((value(state, &c) as usize + 1) % c.positions.len().max(1)) as f32,
        "knob" => return,
        _ if c.group.is_some() => c.v,
        _ => {
            if value(state, &c) > 0.5 {
                0.0
            } else {
                1.0
            }
        }
    };
    state.values.insert(key.clone(), v);
    push_key(state, &key, v);
    unsafe { msg_void_bool(this, sel("setNeedsDisplay:"), true) };
}

unsafe extern "C" fn scroll_wheel(this: Id, _cmd: Sel, event: Id) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: main-thread event handling.
    let state = unsafe { &mut *state };
    let delta = unsafe { msg_f64(event, sel("deltaY")) };
    if delta == 0.0 {
        return;
    }
    let shift = unsafe { msg_u64(event, sel("modifierFlags")) } & MOD_SHIFT != 0;
    let window_pt = unsafe { msg_point(event, sel("locationInWindow")) };
    let local = unsafe { msg_point_from(this, sel("convertPoint:fromView:"), window_pt, std::ptr::null_mut()) };
    let (px, py) = to_plate(state, local);
    let Some(idx) = hit(&state.ctls, px, py) else { return };
    let c = state.ctls[idx].clone();
    let sign = delta.signum() as f32;
    let v = match c.kind.as_str() {
        // A wheel notch: a step moves one position, a knob (max-min)/100 * 1.5 (Shift x0.2).
        "step" => value(state, &c) + sign,
        "knob" => {
            let k = if shift { 0.2 } else { 1.0 };
            value(state, &c) + sign * (c.max - c.min) / 100.0 * 1.5 * k
        }
        _ => return,
    };
    let v = if c.kind == "step" {
        v.clamp(0.0, (c.positions.len().max(1) - 1) as f32)
    } else {
        v.clamp(c.min, c.max)
    };
    state.values.insert(c.id.clone(), v);
    push_key(state, &key_of(&c), v);
    unsafe { msg_void_bool(this, sel("setNeedsDisplay:"), true) };
}

/// The 30 Hz timer tick: advance the knob glide / notched spring, sync host parameter
/// changes and meters, and repaint when anything moved.
unsafe extern "C" fn pw_tick(this: Id, _cmd: Sel, _timer: Id) {
    let state = unsafe { state_of(this) };
    if state.is_null() {
        return;
    }
    // SAFETY: main-thread timer.
    let changed = tick(unsafe { &mut *state }, 1.0 / 30.0);
    if changed {
        unsafe { msg_void_bool(this, sel("setNeedsDisplay:"), true) };
    }
}

// ---------------------------------------------------------------------------
// The 30 Hz CFRunLoopTimer (does not retain the view, so there is no retain cycle).

fn start_timer(view: Id) -> Id {
    unsafe {
        let info = Box::into_raw(Box::new(view));
        let ctx = CFRunLoopTimerContext {
            version: 0,
            info: info as *mut c_void,
            retain: std::ptr::null(),
            release: std::ptr::null(),
            copy_description: std::ptr::null(),
        };
        let timer = CFRunLoopTimerCreate(std::ptr::null(), 0.1, 1.0 / 30.0, 0, 0, timer_fire, &ctx);
        drop(Box::from_raw(info)); // the timer copied the context
        if !timer.is_null() {
            CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
        }
        timer
    }
}

unsafe extern "C" fn timer_fire(_timer: *mut c_void, info: *mut c_void) {
    // SAFETY: `info` is the boxed view pointer the timer context was created with.
    let view = unsafe { *(info as *const Id) };
    if view.is_null() {
        return;
    }
    unsafe { msg_void_id(view, sel("pwTick:"), std::ptr::null_mut()) };
}

// ---------------------------------------------------------------------------
// Face state.

/// One drag in progress (plate coordinates; `dy` is press.y - current.y, up is positive).
#[derive(Clone)]
struct Drag {
    idx: usize,
    key: String,
    start: f32,
    moved: bool,
    press: (f32, f32),
}

/// Where a meter's needle reads from.
#[derive(Clone)]
enum Src {
    Gr,
    Off,
    Level,
    Ctl(String, Vec<String>),
}

/// One meter, parsed from the face JSON and laid out exactly like the app's
/// `k_needles_model` (the needle picture is stretched into a 1040-wide box whose pivot sits
/// at `(npx, npy)`; the `win` rect clips it).
#[derive(Clone)]
struct Meter {
    win: [f32; 4],
    px: f32,
    py: f32,
    len: f32,
    radius: f32,
    needle: String,
    npx: f32,
    npy: f32,
    nlen: f32,
    source: Src,
    sweep: (f32, f32),
    scale_vu: bool,
    marks_top: f32,
    zero_left: bool,
}

pub struct UiState {
    /// The AudioUnit handle the host handed the view (the public API path for everything).
    au: Id,
    kind: FxKind,
    face: String,
    unit: Value,
    ctls: Vec<kardeaa::Ctl>,
    meters: Vec<Meter>,
    /// Face values, keyed by control id or group (radio buttons share one value).
    values: HashMap<String, f32>,
    /// The animated angle each knob/notched control shows (approaches the value's angle).
    shown: HashMap<String, f32>,
    /// The spring velocity of each notched control.
    vel: HashMap<String, f32>,
    /// A notched control's lean toward the next notch while dragged, in degrees.
    tension: HashMap<String, f32>,
    /// The last normalized value the engine reported for a linked parameter.
    last_seen: HashMap<usize, f32>,
    /// The last needle angles, for change detection.
    needles: Vec<f32>,
    /// The live DSP readings (gr dB, output VU), refreshed each tick.
    last_gr: f32,
    last_level: f32,
    /// Whether the face was powered the last tick (drives the LEDs).
    power_last: bool,
    drag: Option<Drag>,
    /// View size in points and the plate size in face pixels (aspect-fit like the app).
    w: f64,
    h: f64,
    pw: f64,
    ph: f64,
    timer: Id,
}

fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

fn kind_of_subtype(subtype: u32) -> Option<FxKind> {
    match subtype {
        s if s == fourcc(b"pwF1") => Some(FxKind::Fet76),
        s if s == fourcc(b"pwO2") => Some(FxKind::Opto2a),
        s if s == fourcc(b"pwBc") => Some(FxKind::BusVca),
        s if s == fourcc(b"pwCv") => Some(FxKind::ClassicVca),
        _ => None,
    }
}

fn key_of(c: &kardeaa::Ctl) -> String {
    c.group.clone().unwrap_or_else(|| c.id.clone())
}

/// The value a face control has: its own, or its group's (radio buttons).
fn value(state: &UiState, c: &kardeaa::Ctl) -> f32 {
    let key = key_of(c);
    state.values.get(&key).copied().unwrap_or(c.def)
}

fn parse_meters(unit: &Value) -> Vec<Meter> {
    let f = |m: &Value, k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let mut out = Vec::new();
    for m in unit["meters"].as_array().into_iter().flatten() {
        let source = match &m["source"] {
            Value::String(s) => match s.as_str() {
                "gr" => Src::Gr,
                "off" => Src::Off,
                _ => Src::Level,
            },
            Value::Object(o) => {
                let ctl = o.get("ctl").and_then(Value::as_str).unwrap_or("").to_string();
                let map = o
                    .get("map")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default();
                Src::Ctl(ctl, map)
            }
            _ => Src::Gr,
        };
        let win: Vec<f32> = m["win"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
            .unwrap_or_default();
        if win.len() < 4 {
            continue;
        }
        let needle = m["needle"].as_str().unwrap_or("needle_black");
        let (npx, npy, nlen) = if needle == "needle_white" {
            (520.0, 831.0, 731.0)
        } else {
            (519.5, 840.0, 741.0)
        };
        let sweep = m["sweep"].as_array().map_or((-45.0, 45.0), |a| {
            (a[0].as_f64().unwrap_or(-45.0) as f32, a[1].as_f64().unwrap_or(45.0) as f32)
        });
        let round = m["round"].as_bool() == Some(true);
        let radius = if round {
            (win[2] - win[0]) / 2.0
        } else {
            f(m, "radius").max(2.0)
        };
        let marks_top = m["marks"]
            .as_array()
            .and_then(|a| a.last())
            .and_then(Value::as_f64)
            .unwrap_or(20.0) as f32;
        out.push(Meter {
            win: [win[0], win[1], win[2], win[3]],
            px: f(m, "px"),
            py: f(m, "py"),
            len: f(m, "len"),
            radius,
            needle: needle.to_string(),
            npx,
            npy,
            nlen,
            source,
            sweep,
            scale_vu: m["scale"].as_str() == Some("vu"),
            marks_top,
            zero_left: m["zeroLeft"].as_bool() == Some(true),
        });
    }
    out
}

fn needle_angle(m: &Meter, source: &str, gr: f32, level_vu: f32) -> f32 {
    let (a0, a1) = m.sweep;
    if m.scale_vu {
        let vu = match source {
            "gr" => -gr,
            "off" => -40.0,
            _ => level_vu,
        };
        let f = (10f32.powf(vu / 20.0) / 10f32.powf(3.0 / 20.0)).clamp(-0.03, 1.08);
        a0 + (a1 - a0) * f
    } else {
        let f = (gr / m.marks_top).clamp(-0.02, 1.03);
        if m.zero_left {
            a0 + (a1 - a0) * f
        } else {
            a1 - (a1 - a0) * f
        }
    }
}

fn meter_source(m: &Meter, state: &UiState) -> String {
    match &m.source {
        Src::Gr => "gr".to_string(),
        Src::Off => "off".to_string(),
        Src::Level => String::new(),
        Src::Ctl(ctl, map) => {
            let i = state.values.get(ctl).copied().unwrap_or(0.0) as usize;
            map.get(i).cloned().unwrap_or_else(|| "gr".to_string())
        }
    }
}

/// Whether a face control shows as on (LEDs follow the power switch and the GR threshold;
/// group buttons light at their position; others at > 0.5).
fn state_on(state: &UiState, c: &kardeaa::Ctl) -> bool {
    let power = ["power", "in", "inSw"]
        .iter()
        .all(|id| state.values.get(*id).map_or(true, |v| *v > 0.5));
    match c.kind.as_str() {
        "led" => match c.id.as_str() {
            id if id.starts_with("below") => power && state.last_gr < 0.5,
            id if id.starts_with("above") => power && state.last_gr >= 0.5,
            _ => power,
        },
        _ if c.group.is_some() => (value(state, c) - c.v).abs() < 1e-3,
        _ => value(state, c) > 0.5,
    }
}

impl UiState {
    /// One line describing the opened face, for the examples.
    pub fn summary(&self) -> String {
        format!(
            "face {}: {}x{} plate, {} controls, {} meters",
            self.face,
            self.pw,
            self.ph,
            self.ctls.len(),
            self.meters.len()
        )
    }

    /// Builds the face state from the AudioUnit: subtype picks the face, every linked control
    /// reads the engine's current value, the power switch reads the bypass flag.
    pub fn new(au: Id) -> UiState {
        let mut kind = FxKind::Fet76;
        let mut bypass = false;
        if !au.is_null() {
            // SAFETY: `au` is a live AudioUnit and the out slots are writable.
            unsafe {
                let mut m = crate::AuMeters { gr_db: 0.0, out_dbfs: 0.0, bypass: 0, subtype: 0 };
                let mut size = std::mem::size_of::<crate::AuMeters>() as u32;
                let status = AudioUnitGetProperty(
                    au,
                    PROP_METERS,
                    SCOPE_GLOBAL,
                    0,
                    (&mut m as *mut crate::AuMeters).cast(),
                    &mut size,
                );
                if status == 0 {
                    if let Some(k) = kind_of_subtype(m.subtype) {
                        kind = k;
                    }
                    bypass = m.bypass != 0;
                }
            }
        }
        let face = kardeaa::default_face(kind).unwrap_or("03").to_string();
        let unit = kardeaa::unit(&face).unwrap_or_else(|| serde_json::json!({}));
        let ctls = kardeaa::controls(&unit);
        let mut state = UiState {
            au,
            kind,
            face,
            meters: parse_meters(&unit),
            unit,
            ctls,
            values: HashMap::new(),
            shown: HashMap::new(),
            vel: HashMap::new(),
            tension: HashMap::new(),
            last_seen: HashMap::new(),
            needles: Vec::new(),
            last_gr: 0.0,
            last_level: -120.0 + 18.0,
            power_last: false,
            drag: None,
            w: 0.0,
            h: 0.0,
            pw: 0.0,
            ph: 0.0,
            timer: std::ptr::null_mut(),
        };
        // The face starts from its defaults (group buttons start at their marked position),
        // then the engine's live settings overwrite every linked control, exactly like the
        // app's `open_kardeaa`.
        for c in &state.ctls {
            let key = key_of(c);
            if c.group.is_some() {
                if c.def > 0.5 {
                    state.values.insert(key, c.v);
                }
            } else {
                state.values.insert(key, c.def);
            }
        }
        let keys: Vec<String> = state.values.keys().cloned().collect();
        let infos = state.kind.params();
        for key in keys {
            if let Some(l) = kardeaa::link(&state.face, &key) {
                let mut norm = 0.0f32;
                // SAFETY: `au` is live; `norm` is writable.
                if !state.au.is_null() && unsafe {
                    AudioUnitGetParameter(state.au, l.param as u32, SCOPE_GLOBAL, 0, &mut norm)
                } == 0
                {
                    let natural = infos[l.param].from_norm(norm);
                    state.values.insert(key.clone(), (l.to_face)(natural));
                    state.last_seen.insert(l.param, norm);
                }
            }
            if kardeaa::bypass_switch(&state.face) == Some(key.as_str()) {
                state.values.insert(key, if bypass { 0.0 } else { 1.0 });
            }
        }
        for c in &state.ctls {
            if c.kind == "knob" || c.kind == "step" {
                let target = kardeaa::angle(c, value(&state, c));
                state.shown.insert(c.id.clone(), target);
            }
        }
        // The plate's pixel size is the face's coordinate space (the app takes it from the
        // plate image).
        if let Some(img) = decoded(&format!("{}_plate", state.face)) {
            state.pw = img.width as f64;
            state.ph = img.height as f64;
        }
        state
    }
}

/// Maps a view point (origin bottom-left, unflipped) to plate coordinates (origin top-left).
fn to_plate(state: &UiState, p: NSPoint) -> (f32, f32) {
    if state.pw <= 0.0 || state.ph <= 0.0 {
        return (0.0, 0.0);
    }
    let s = (state.w / state.pw).min(state.h / state.ph);
    let tx = (state.w - state.pw * s) / 2.0;
    let ty = (state.h - state.ph * s) / 2.0;
    let px = (p.x - tx) / s;
    let py = (ty + state.ph * s - p.y) / s;
    (px as f32, py as f32)
}

/// The control under a plate point (LEDs are display-only), matching the Slint touch areas
/// (the whole d x d square).
fn hit(ctls: &[kardeaa::Ctl], px: f32, py: f32) -> Option<usize> {
    ctls.iter()
        .position(|c| {
            c.kind != "led"
                && (px - c.x).abs() <= c.d / 2.0
                && (py - c.y).abs() <= c.d / 2.0
        })
}

/// A face control's new value goes to the engine (when the engine has that control), and the
/// host is notified so automation records it.
pub fn push_key(state: &UiState, key: &str, v: f32) {
    if state.au.is_null() {
        return;
    }
    unsafe {
        if kardeaa::bypass_switch(&state.face) == Some(key) {
            // The power switch drives kAudioUnitProperty_BypassEffect; the render zeroes the
            // output while set.
            let b: u32 = u32::from(v >= 0.5);
            AudioUnitSetProperty(
                state.au,
                PROP_BYPASS,
                SCOPE_GLOBAL,
                0,
                (&b as *const u32).cast(),
                4,
            );
            return;
        }
        if let Some(l) = kardeaa::link(&state.face, key) {
            let natural = (l.to_engine)(v);
            let info = state.kind.params()[l.param];
            let norm = info.to_norm(natural);
            AudioUnitSetParameter(state.au, l.param as u32, SCOPE_GLOBAL, 0, norm, 0);
            // Announce the UI-originated change to the host's listeners: the documented
            // flow is the AU calling SetParameter followed by AUParameterListenerNotify.
            let param = AudioUnitParameter {
                m_audio_unit: state.au,
                m_parameter_id: l.param as u32,
                m_scope: SCOPE_GLOBAL,
                m_element: 0,
            };
            AUParameterListenerNotify(std::ptr::null(), std::ptr::null(), &param);
        }
    }
}

/// One tick of the 30 Hz timer: host sync, the app's control feel, needle angles. Returns
/// whether the view needs a repaint.
pub fn tick(state: &mut UiState, dt: f32) -> bool {
    let mut changed = false;
    // 1. Host sync: the bypass flag and every linked parameter (skipped while its control is
    //    being dragged, so the hand does not fight automation).
    if !state.au.is_null() {
        unsafe {
            let mut b = 0u32;
            if AudioUnitGetProperty(state.au, PROP_BYPASS, SCOPE_GLOBAL, 0, (&mut b as *mut u32).cast(), &mut 4) == 0 {
                if let Some(k) = kardeaa::bypass_switch(&state.face) {
                    let v = if b != 0 { 0.0 } else { 1.0 };
                    if state.values.get(k).copied() != Some(v) {
                        state.values.insert(k.to_string(), v);
                        changed = true;
                    }
                }
            }
        }
        let infos = state.kind.params();
        let mut syncs: Vec<(String, usize, f32)> = Vec::new();
        for c in &state.ctls {
            let key = key_of(c);
            let dragging = state.drag.as_ref().map_or(false, |d| d.key == key);
            if dragging {
                continue;
            }
            if let Some(l) = kardeaa::link(&state.face, &key) {
                let mut norm = 0.0f32;
                // SAFETY: `au` is live and `norm` is writable.
                if unsafe {
                    AudioUnitGetParameter(state.au, l.param as u32, SCOPE_GLOBAL, 0, &mut norm)
                } == 0
                {
                    syncs.push((key, l.param, norm));
                }
            }
        }
        for (key, param, norm) in syncs {
            let last = state.last_seen.get(&param).copied().unwrap_or(norm);
            if (norm - last).abs() > 1e-4 {
                let natural = infos[param].from_norm(norm);
                let face_v = kardeaa::link(&state.face, &key).map_or(norm, |l| (l.to_face)(natural));
                state.values.insert(key, face_v);
                changed = true;
            }
            state.last_seen.insert(param, norm);
        }
    }
    // 2. The live meters (gr dB, output RMS dBFS + 18 VU).
    if !state.au.is_null() {
        let mut m = crate::AuMeters { gr_db: 0.0, out_dbfs: 0.0, bypass: 0, subtype: 0 };
        let mut size = std::mem::size_of::<crate::AuMeters>() as u32;
        // SAFETY: `au` is live and `m` is writable.
        if unsafe {
            AudioUnitGetProperty(state.au, PROP_METERS, SCOPE_GLOBAL, 0, (&mut m as *mut crate::AuMeters).cast(), &mut size)
        } == 0
        {
            if (m.gr_db - state.last_gr).abs() > 1e-3 || (m.out_dbfs + 18.0 - state.last_level).abs() > 1e-3 {
                changed = true;
            }
            state.last_gr = m.gr_db;
            state.last_level = m.out_dbfs + 18.0;
        }
    }
    // 3. The control feel, ported from the app's `k_controls_model`: continuous knobs glide
    //    with a 30 ms lag; notched ("step") controls spring (k=1900, ζ=0.62, 4 sub-steps).
    let power = ["power", "in", "inSw"]
        .iter()
        .all(|id| state.values.get(*id).map_or(true, |v| *v > 0.5));
    if power != state.power_last {
        state.power_last = power;
        changed = true;
    }
    let mut shown_updates: Vec<(String, f32)> = Vec::new();
    for c in &state.ctls {
        if c.kind != "knob" && c.kind != "step" {
            continue;
        }
        let target = kardeaa::angle(c, value(state, c));
        let mut shown = *state.shown.get(&c.id).unwrap_or(&target);
        if c.kind == "step" {
            let want = target + *state.tension.get(&c.id).unwrap_or(&0.0);
            let mut vel = *state.vel.get(&c.id).unwrap_or(&0.0);
            for _ in 0..4 {
                let h = dt / 4.0;
                vel += (1900.0 * (want - shown) - 2.0 * 43.6 * 0.62 * vel) * h;
                shown += vel * h;
            }
            if (want - shown).abs() < 0.005 && vel.abs() < 0.05 {
                shown = want;
                vel = 0.0;
            }
            state.vel.insert(c.id.clone(), vel);
        } else {
            shown += (target - shown) * (1.0 - (-dt / 0.03).exp());
            if (target - shown).abs() < 0.005 {
                shown = target;
            }
        }
        shown_updates.push((c.id.clone(), shown));
    }
    for (id, shown) in shown_updates {
        if state.shown.get(&id).map_or(true, |o| (*o - shown).abs() > 1e-4) {
            state.shown.insert(id, shown);
            changed = true;
        }
    }
    // 4. Needle angles (quantized to 0.25 degrees like the app).
    let mut angles: Vec<f32> = Vec::with_capacity(state.meters.len());
    let gr = state.last_gr;
    let level = state.last_level;
    for m in &state.meters {
        let source = meter_source(m, state);
        let mut a = needle_angle(m, &source, gr, level);
        a = (a * 4.0).round() / 4.0;
        angles.push(a);
    }
    if state.needles.len() != angles.len() {
        state.needles = angles;
        changed = true;
    } else {
        for (old, new) in state.needles.iter().zip(angles.iter()) {
            if (old - new).abs() > 0.01 {
                state.needles = angles;
                changed = true;
                break;
            }
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// Image decoding: webp -> premultiplied RGBA -> CGImage (cached for the process lifetime).

struct Decoded {
    width: usize,
    height: usize,
    image: Raw,
}

static IMG_CACHE: Mutex<Option<HashMap<String, Decoded>>> = Mutex::new(None);
static CROP_CACHE: Mutex<Option<HashMap<(String, i32, i32), Raw>>> = Mutex::new(None);

fn premultiply(data: &mut [u8]) {
    for px in data.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        if a < 255 {
            px[0] = ((u32::from(px[0]) * a + 127) / 255) as u8;
            px[1] = ((u32::from(px[1]) * a + 127) / 255) as u8;
            px[2] = ((u32::from(px[2]) * a + 127) / 255) as u8;
        }
    }
}

/// Decodes an embedded webp and makes a CGImage from it (kept alive for the process).
fn decoded(name: &str) -> Option<Decoded> {
    {
        let cache = IMG_CACHE.lock().expect("image cache");
        if let Some(map) = cache.as_ref() {
            if let Some(d) = map.get(name) {
                return Some(Decoded { width: d.width, height: d.height, image: d.image });
            }
        }
    }
    let bytes = kardeaa::image_bytes(name)?;
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let (w, h) = (w as usize, h as usize);
    let mut data = img.into_raw();
    premultiply(&mut data);
    let mut cache = IMG_CACHE.lock().expect("image cache");
    // The cache may have filled meanwhile.
    if let Some(map) = cache.as_ref() {
        if let Some(d) = map.get(name) {
            return Some(Decoded { width: d.width, height: d.height, image: d.image });
        }
    }
    let d = unsafe {
        let ptr = Box::leak(data.into_boxed_slice());
        let provider = CGDataProviderCreateWithData(
            std::ptr::null_mut(),
            ptr.as_ptr().cast(),
            w * h * 4,
            std::ptr::null(),
        );
        let space = CGColorSpaceCreateDeviceRGB();
        let image = CGImageCreate(w, h, 8, 32, w * 4, space, BITMAP_INFO, provider, std::ptr::null(), 1, 0);
        Decoded { width: w, height: h, image: Raw(image) }
    };
    if d.image.0.is_null() {
        return None;
    }
    let map = cache.get_or_insert_with(HashMap::new);
    map.insert(name.to_string(), Decoded { width: d.width, height: d.height, image: d.image });
    Some(d)
}

/// A 320x320 knob frame cropped out of a filmstrip (shares the strip's pixels; cheap).
fn crop(name: &str, cx: i32, cy: i32) -> Option<CGImageRef> {
    {
        let cache = CROP_CACHE.lock().expect("crop cache");
        if let Some(map) = cache.as_ref() {
            if let Some(&img) = map.get(&(name.to_string(), cx, cy)) {
                return Some(img.0);
            }
        }
    }
    let strip = decoded(name)?.image.0;
    let img = unsafe {
        CGImageCreateWithImageInRect(
            strip,
            CGRect {
                origin: CGPoint { x: cx as f64, y: cy as f64 },
                size: CGSize { width: 320.0, height: 320.0 },
            },
        )
    };
    if img.is_null() {
        return None;
    }
    let mut cache = CROP_CACHE.lock().expect("crop cache");
    let map = cache.get_or_insert_with(HashMap::new);
    map.insert((name.to_string(), cx, cy), Raw(img));
    Some(img)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width: w, height: h },
    }
}

fn color(r: f64, g: f64, b: f64, a: f64) -> CGColorRef {
    unsafe { CGColorCreateSRGB(r, g, b, a) }
}

/// Draws an embedded image into a rect, upright in the y-down plate space. CoreGraphics
/// renders CGContextDrawImage upright in a y-up space, so in this flipped space each image
/// is drawn through a per-image vertical flip around its rect (verified against a
/// CGBitmapContext: without the flip every image comes out vertically mirrored).
fn draw_img(cg: CGContextRef, name: &str, x: f64, y: f64, w: f64, h: f64) {
    let Some(d) = decoded(name) else { return };
    unsafe {
        CGContextSaveGState(cg);
        CGContextTranslateCTM(cg, x, y + h);
        CGContextScaleCTM(cg, 1.0, -1.0);
        CGContextDrawImage(cg, rect(0.0, 0.0, w, h), d.image.0);
        CGContextRestoreGState(cg);
    }
}

// ---------------------------------------------------------------------------
// The renderer.

/// Draws the whole faceplate into a CGContext sized `w` x `h` (the same function the view's
/// drawRect: uses; the face_shot example calls it with the same AppKit-backed context).
pub fn draw(state: &UiState, cg: CGContextRef, w: f64, h: f64) {
    if state.pw <= 0.0 || state.ph <= 0.0 {
        return;
    }
    unsafe {
        CGContextSaveGState(cg);
        // Normalize the incoming CTM (a plain CGBitmapContext is y-up identity; an AppKit
        // context may already be flipped) to y-up identity, then map the plate's pixels
        // (origin top-left, y down) onto it with a mirrored scale so positive rotations stay
        // clockwise, exactly like the app's transform-rotation.
        let ctm = CGContextGetCTM(cg);
        if ctm.d < 0.0 {
            CGContextTranslateCTM(cg, 0.0, h);
            CGContextScaleCTM(cg, 1.0, -1.0);
        }
        // The window background the app shows around the plate.
        let bg = color(20.0 / 255.0, 22.0 / 255.0, 25.0 / 255.0, 1.0);
        CGContextSetFillColorWithColor(cg, bg);
        CGColorRelease(bg);
        CGContextFillRect(cg, rect(0.0, 0.0, w, h));
        // The plate, centered and scaled as one piece (like the Slint window).
        let s = (w / state.pw).min(h / state.ph);
        let tx = (w - state.pw * s) / 2.0;
        let ty = (h - state.ph * s) / 2.0;
        CGContextTranslateCTM(cg, tx, ty + state.ph * s);
        CGContextScaleCTM(cg, s, -s);
        draw_img(cg, &format!("{}_plate", state.face), 0.0, 0.0, state.pw, state.ph);
        if std::env::var_os("PROWAVE_AU_PLATE_ONLY").is_none() {
        draw_img(cg, &format!("{}_print", state.face), 0.0, 0.0, state.pw, state.ph);
        // Controls: knobs and steps show their filmstrip frame plus the remainder rotation;
        // toggles/buttons/leds show their on/off sprite.
        for c in &state.ctls {
            match c.kind.as_str() {
                "knob" | "step" => {
                    // The contact shadow under the knob (as in the Slint window).
                    let sh = color(0.0, 0.0, 0.0, 0x55 as f64 / 255.0);
                    CGContextSetFillColorWithColor(cg, sh);
                    CGColorRelease(sh);
                    let shadow = rect(
                        (c.x - c.d * 0.38) as f64,
                        (c.y + c.d * 0.03 - c.d * 0.38) as f64,
                        (c.d * 0.76) as f64,
                        (c.d * 0.76) as f64,
                    );
                    CGContextFillEllipseInRect(cg, shadow);
                    let target = kardeaa::angle(c, value(state, c));
                    let shown = *state.shown.get(&c.id).unwrap_or(&target);
                    let (cx, cy, rest) = kardeaa::frame(shown);
                    if let Some(frame) = crop(&format!("strip_{}", c.sprite), cx, cy) {
                        CGContextSaveGState(cg);
                        CGContextTranslateCTM(cg, c.x as f64, c.y as f64);
                        // Positive `rest` rotates clockwise in the y-down space, matching the
                        // app's transform-rotation.
                        CGContextRotateCTM(cg, rest as f64 * std::f64::consts::PI / 180.0);
                        // The frame bitmap is upright in y-up space; flip it around the
                        // (rotated) knob rect so the pointer keeps its filmstrip direction.
                        CGContextTranslateCTM(cg, -(c.d as f64) / 2.0, (c.d as f64) / 2.0);
                        CGContextScaleCTM(cg, 1.0, -1.0);
                        CGContextDrawImage(cg, rect(0.0, 0.0, c.d as f64, c.d as f64), frame);
                        CGContextRestoreGState(cg);
                    }
                }
                _ => {
                    let name = if state_on(state, c) { &c.on } else { &c.off };
                    if !name.is_empty() {
                        draw_img(cg, name, (c.x - c.d / 2.0) as f64, (c.y - c.d / 2.0) as f64, c.d as f64, c.d as f64);
                    }
                }
            }
        }
        // Meters: each needle is clipped to its window (rounded corners) and rotated about
        // its pivot, exactly like the app's KNeedle.
        let no_needle = std::env::var_os("PROWAVE_AU_NO_NEEDLE").is_some();
        if !no_needle {
            for (i, m) in state.meters.iter().enumerate() {
            let angle = state.needles.get(i).copied().unwrap_or_else(|| {
                let source = meter_source(m, state);
                let a = needle_angle(m, &source, state.last_gr, state.last_level);
                (a * 4.0).round() / 4.0
            });
            let sc = m.len / m.nlen;
            let nsize = 1040.0 * sc;
            let nx = m.px - m.win[0] - m.npx * sc;
            let ny = m.py - m.win[1] - m.npy * sc;
            let ox = m.npx * sc;
            let oy = m.npy * sc;
            CGContextSaveGState(cg);
            let win = rect(
                m.win[0] as f64,
                m.win[1] as f64,
                (m.win[2] - m.win[0]) as f64,
                (m.win[3] - m.win[1]) as f64,
            );
            let path = CGPathCreateWithRoundedRect(win, m.radius as f64, m.radius as f64, std::ptr::null());
            CGContextAddPath(cg, path);
            CGContextClip(cg);
            CGPathRelease(path);
            CGContextSaveGState(cg);
            CGContextTranslateCTM(cg, (m.win[0] + nx + ox) as f64, (m.win[1] + ny + oy) as f64);
            CGContextRotateCTM(cg, angle as f64 * std::f64::consts::PI / 180.0);
            draw_img(cg, &m.needle, -ox as f64, -oy as f64, nsize as f64, nsize as f64);
            CGContextRestoreGState(cg);
            CGContextRestoreGState(cg);
            }
        }
        // The glass (reflections) sits over everything.
        draw_img(cg, &format!("{}_glass", state.face), 0.0, 0.0, state.pw, state.ph);
        } // plate-only
        CGContextRestoreGState(cg);
    }
}

// ---------------------------------------------------------------------------
// Helpers for the examples and tests.

/// The view's UiState pointer (the example drives ticks/drags through it).
pub fn view_state(view: Id) -> *mut UiState {
    unsafe { state_of(view) }
}

/// Advances the view one tick (the same function the 30 Hz timer calls).
pub fn view_tick(view: Id, dt: f32) {
    let state = unsafe { state_of(view) };
    if state.is_null() {
        return;
    }
    // SAFETY: the view owns the state; called from the main thread.
    let changed = tick(unsafe { &mut *state }, dt);
    if changed {
        unsafe { msg_void_bool(view, sel("setNeedsDisplay:"), true) };
    }
}

/// Applies a drag update to a knob/step exactly like mouseDragged: (plate-pixel dy, positive
/// up; Shift x0.2 for knobs). The example uses this to stage a mid-drag knob.
pub fn view_drag(view: Id, ctl: usize, dy: f32, shift: bool) {
    let state = unsafe { state_of(view) };
    if state.is_null() {
        return;
    }
    // SAFETY: the view owns the state; called from the main thread.
    let state = unsafe { &mut *state };
    let Some(c) = state.ctls.get(ctl).cloned() else { return };
    if c.kind != "knob" && c.kind != "step" {
        return;
    }
    if state.drag.as_ref().map_or(true, |d| d.idx != ctl) {
        let v = value(state, &c);
        state.drag = Some(Drag { idx: ctl, key: key_of(&c), start: v, moved: false, press: (c.x, c.y) });
    }
    let (idx, start, mut moved) = {
        let d = state.drag.as_ref().expect("drag");
        (d.idx, d.start, d.moved)
    };
    if dy.abs() > 3.0 {
        moved = true;
        state.drag.as_mut().expect("drag").moved = true;
    }
    if !moved {
        return;
    }
    let v = if c.kind == "step" {
        let raw = start + dy / 85.0; // heavier again: one notch per 85 px
        let n = raw.round();
        let v = n.clamp(0.0, (c.positions.len().max(1) - 1) as f32);
        state.tension.insert(c.id.clone(), ((raw - n) * 5.0).clamp(-2.5, 2.5));
        v
    } else {
        let k = if shift { 0.2 } else { 1.0 };
        (start + dy * 0.18 * (c.max - c.min) / 100.0 * k).clamp(c.min, c.max)
    };
    state.values.insert(c.id.clone(), v);
    push_key(state, &key_of(&c), v);
    let _ = idx;
}

/// Draws the view into `cg` (the exact function drawRect: uses).
pub fn view_draw(view: Id, cg: CGContextRef, w: f64, h: f64) {
    let state = unsafe { state_of(view) };
    if state.is_null() {
        return;
    }
    // SAFETY: the view owns the state; called from the main thread.
    draw(unsafe { &*state }, cg, w, h);
}

/// The registered ObjC class (for tests that NSClassFromString like a host would).
pub fn view_class() -> Id {
    let name = CString::new(VIEW_CLASS_NAME).unwrap();
    unsafe { objc_getClass(name.as_ptr()) }
}

/// Probes whether an embedded asset decodes into a CGImage (for the examples' diagnostics).
pub fn decode_probe(name: &str) -> Option<(usize, usize)> {
    decoded(name).map(|d| (d.width, d.height))
}
