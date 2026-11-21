//! A plug-in's own window, for a plug-in running inside Pro Wave.
//!
//! A plug-in in a process of its own used to be the only kind that could show a window; the
//! in-process path returned nothing, so once in-process became the default no plug-in GUI could
//! appear at all (`Instance::open_editor` was a no-op for `Kind::Local`). This module is the
//! missing half: it makes an `NSWindow`, gives the plug-in a layer-backed `NSView` inside it and
//! asks the plug-in to build its view there.
//!
//! Layer-backed matters for the GPU plug-ins: one that draws with Metal/MetalKit needs a
//! `wantsLayer` view at the screen's scale, otherwise it presents nothing — or draws on the CPU.
//!
//! Everything here runs on the main thread, from the UI; the audio thread never touches it.

#![cfg(target_os = "macos")]

use crate::{Backend, Instance, Kind};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use crate::mac::{class, frame, msg, Id, Rect, Size};

/// One open plug-in window: the window itself and the view the plug-in built inside it.
struct Open {
    window: Id,
}

// SAFETY: the map is only ever touched from the main thread (the UI), which is the only thread
// that may create or destroy AppKit windows at all.
unsafe impl Send for Open {}

fn open_windows() -> &'static Mutex<HashMap<usize, Open>> {
    static OPEN: std::sync::OnceLock<Mutex<HashMap<usize, Open>>> = std::sync::OnceLock::new();
    OPEN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A key for one instance: the address of its shared state, stable for its life.
fn key(instance: &Instance) -> Option<usize> {
    match &instance.0 {
        Kind::Local(local) => Some(std::sync::Arc::as_ptr(local.shared()) as usize),
        #[cfg(unix)]
        Kind::Remote(_) => None,
    }
}

const TITLED: u64 = 1 << 0;
const CLOSABLE: u64 = 1 << 1;
const RESIZABLE: u64 = 1 << 3;
/// `NSBackingStoreBuffered`: the window owns its backing store. What every plug-in window uses.
const BACKING: u64 = 2;

/// Opens (or refocuses) the plug-in's window. Returns whether it has one.
pub fn open(instance: &Instance, title: &str) -> bool {
    let Some(key) = key(instance) else {
        return false;
    };
    let backend = match &instance.0 {
        Kind::Local(local) => local.backend(),
        #[cfg(unix)]
        Kind::Remote(_) => return false,
    };
    if !backend.main_has_editor() {
        return false;
    }
    let mut open = match open_windows().lock() {
        Ok(open) => open,
        Err(_) => return false,
    };
    if let Some(existing) = open.get(&key) {
        // The user can close the window from its own red button, which never tells us; so the
        // window's real visibility decides, not our record of it. A closed one is forgotten and
        // a fresh one is made below, or the plug-in could never be reopened.
        // SAFETY: `existing.window` is a live NSWindow while it is in this map.
        let visible: bool = unsafe { msg!(bool, existing.window, "isVisible") };
        if visible {
            // SAFETY: as above; ordering a visible window to the front is safe.
            unsafe {
                msg!((), existing.window, "makeKeyAndOrderFront:", Id: std::ptr::null_mut());
            }
            return true;
        }
        if let Some(gone) = open.remove(&key) {
            if let Kind::Local(local) = &instance.0 {
                // Let the plug-in drop the view it built in the window that just closed.
                local.backend().main_editor_close();
            }
            // SAFETY: removed from the map, so nothing else will touch it.
            unsafe {
                msg!((), gone.window, "release");
            }
        }
    }
    // SAFETY: AppKit is called on the main thread (the UI thread) with the argument types each
    // selector takes. Every object made here is kept alive by the window's own ownership rules
    // and released by `close`.
    unsafe {
        let cls = class("NSWindow");
        if cls.is_null() {
            return false;
        }
        let alloc = msg!(Id, cls, "alloc");
        let window = msg!(Id, alloc, "initWithContentRect:styleMask:backing:defer:",
            Rect: Rect { x: 0.0, y: 0.0, w: 640.0, h: 420.0 },
            u64: TITLED | CLOSABLE | RESIZABLE,
            u64: BACKING,
            bool: false);
        if window.is_null() {
            return false;
        }
        msg!((), window, "setReleasedWhenClosed:", bool: false);
        let name = crate::mac::ns_string(title);
        msg!((), window, "setTitle:", Id: name);
        msg!((), name, "release");
        let content: Id = msg!(Id, window, "contentView");
        if content.is_null() {
            msg!((), window, "release");
            return false;
        }
        // A layer-backed, Retina-scaled host view: what a Metal/MetalKit plug-in needs in order
        // to present its own drawing instead of falling back to the CPU.
        msg!((), content, "setWantsLayer:", bool: true);
        let _: f64 = msg!(f64, window, "backingScaleFactor");
        let scale: f64 = msg!(f64, window, "backingScaleFactor");
        if let Some(layer) = content_layer(content) {
            msg!((), layer, "setContentsScale:", f64: scale);
        }
        // The plug-in builds its view inside `content` and tells us its size.
        match backend.main_editor_open(content.cast::<c_void>()) {
            Some((w, h)) => {
                let (w, h) = (f64::from(w.max(120)), f64::from(h.max(80)));
                msg!((), window, "setContentSize:", Size: Size { w, h });
                // The content view's own frame follows the window's content size.
                msg!((), content, "setFrame:",
                    Rect: Rect { x: 0.0, y: 0.0, w, h });
            }
            None => {
                msg!((), window, "release");
                return false;
            }
        }
        msg!((), window, "center");
        msg!((), window, "makeKeyAndOrderFront:", Id: std::ptr::null_mut());
        msg!((), window, "makeFirstResponder:", Id: content);
        let _ = frame(content);
        open.insert(key, Open { window });
        true
    }
}

/// The content view's backing layer, if it has one.
///
/// SAFETY: caller passes a live view.
unsafe fn content_layer(view: Id) -> Option<Id> {
    let layer: Id = msg!(Id, view, "layer");
    (!layer.is_null()).then_some(layer)
}

/// Whether the plug-in's window is on screen.
pub fn is_open(instance: &Instance) -> bool {
    let Some(key) = key(instance) else {
        return false;
    };
    open_windows()
        .lock()
        .is_ok_and(|open| open.contains_key(&key))
}

/// Closes the plug-in's window and tells the plug-in to let go of its view.
pub fn close(instance: &Instance) {
    let Some(key) = key(instance) else {
        return;
    };
    let window = open_windows()
        .lock()
        .ok()
        .and_then(|mut open| open.remove(&key).map(|entry| entry.window));
    let Some(window) = window else {
        return;
    };
    if let Kind::Local(local) = &instance.0 {
        local.backend().main_editor_close();
    }
    // SAFETY: the window is live and removed from the map, so nothing else will touch it.
    unsafe {
        msg!((), window, "orderOut:", Id: std::ptr::null_mut());
        msg!((), window, "close");
        msg!((), window, "release");
    }
}
