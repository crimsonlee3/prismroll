//! Softbuffer implementation using CoreGraphics.
use crate::backend_interface::*;
use crate::error::InitError;
use crate::{Rect, SoftBufferError};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, MainThreadMarker, Message};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::CGColorSpace;
use objc2_foundation::{
    ns_string, NSDictionary, NSKeyValueChangeKey, NSKeyValueChangeNewKey,
    NSKeyValueObservingOptions, NSNumber, NSObject, NSObjectNSKeyValueObserverRegistration,
    NSString, NSValue,
};
use objc2_quartz_core::{kCAGravityTopLeft, CALayer, CATransaction};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use std::ffi::c_void;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::Deref;
use std::ptr;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SoftbufferObserver"]
    #[ivars = SendCALayer]
    #[derive(Debug)]
    struct Observer;

    /// NSKeyValueObserving
    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            self.update(key_path, change);
        }
    }
);

impl Observer {
    fn new(layer: &CALayer) -> Retained<Self> {
        let this = Self::alloc().set_ivars(SendCALayer(layer.retain()));
        unsafe { msg_send![super(this), init] }
    }

    fn update(
        &self,
        key_path: Option<&NSString>,
        change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
    ) {
        let layer = self.ivars();

        let change =
            change.expect("requested a change dictionary in `addObserver`, but none was provided");
        let new = change
            .objectForKey(unsafe { NSKeyValueChangeNewKey })
            .expect("requested change dictionary did not contain `NSKeyValueChangeNewKey`");

        // NOTE: Setting these values usually causes a quarter second animation to occur, which is
        // undesirable.
        //
        // However, since we're setting them inside an observer, there already is a transaction
        // ongoing, and as such we don't need to wrap this in a `CATransaction` ourselves.

        if key_path == Some(ns_string!("contentsScale")) {
            let new = new.downcast::<NSNumber>().unwrap();
            let scale_factor = new.as_cgfloat();

            // Set the scale factor of the layer to match the root layer when it changes (e.g. if
            // moved to a different monitor, or monitor settings changed).
            layer.setContentsScale(scale_factor);
        } else if key_path == Some(ns_string!("bounds")) {
            let new = new.downcast::<NSValue>().unwrap();
            let bounds = new.get_rect().expect("new bounds value was not CGRect");

            // Set `bounds` and `position` so that the new layer is inside the superlayer.
            //
            // This differs from just setting the `bounds`, as it also takes into account any
            // translation that the superlayer may have that we'd want to preserve.
            layer.setFrame(bounds);
        } else {
            panic!("unknown observed keypath {key_path:?}");
        }
    }
}

#[derive(Debug)]
pub struct CGImpl<D, W> {
    /// Our layer.
    layer: SendCALayer,
    /// The layer that our layer was created from.
    ///
    /// Can also be retrieved from `layer.superlayer()`.
    root_layer: SendCALayer,
    observer: Retained<Observer>,
    color_space: CFRetained<CGColorSpace>,
    /// The width of the underlying buffer.
    width: usize,
    /// The height of the underlying buffer.
    height: usize,
    /// Our DAW: the canvas, kept between frames.
    pixels: Vec<u32>,
    /// Our DAW: the two surfaces shown in turn, and which one is written next.
    surfaces: [Option<iosurface::Surface>; 2],
    back: usize,
    presented: bool,
    window_handle: W,
    _display: PhantomData<D>,
}

impl<D, W> Drop for CGImpl<D, W> {
    fn drop(&mut self) {
        // SAFETY: Registered in `new`, must be removed before the observer is deallocated.
        unsafe {
            self.root_layer
                .removeObserver_forKeyPath(&self.observer, ns_string!("contentsScale"));
            self.root_layer
                .removeObserver_forKeyPath(&self.observer, ns_string!("bounds"));
        }
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> SurfaceInterface<D, W> for CGImpl<D, W> {
    type Context = D;
    type Buffer<'a>
        = BufferImpl<'a, D, W>
    where
        Self: 'a;

    fn new(window_src: W, _display: &D) -> Result<Self, InitError<W>> {
        // `NSView`/`UIView` can only be accessed from the main thread.
        let _mtm = MainThreadMarker::new().ok_or(SoftBufferError::PlatformError(
            Some("can only access Core Graphics handles from the main thread".to_string()),
            None,
        ))?;

        let root_layer = match window_src.window_handle()?.as_raw() {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: The pointer came from `WindowHandle`, which ensures that the
                // `AppKitWindowHandle` contains a valid pointer to an `NSView`.
                //
                // We use `NSObject` here to avoid importing `objc2-app-kit`.
                let view: &NSObject = unsafe { handle.ns_view.cast().as_ref() };

                // Force the view to become layer backed
                let _: () = unsafe { msg_send![view, setWantsLayer: Bool::YES] };

                // SAFETY: `-[NSView layer]` returns an optional `CALayer`
                let layer: Option<Retained<CALayer>> = unsafe { msg_send![view, layer] };
                layer.expect("failed making the view layer-backed")
            }
            RawWindowHandle::UiKit(handle) => {
                // SAFETY: The pointer came from `WindowHandle`, which ensures that the
                // `UiKitWindowHandle` contains a valid pointer to an `UIView`.
                //
                // We use `NSObject` here to avoid importing `objc2-ui-kit`.
                let view: &NSObject = unsafe { handle.ui_view.cast().as_ref() };

                // SAFETY: `-[UIView layer]` returns `CALayer`
                let layer: Retained<CALayer> = unsafe { msg_send![view, layer] };
                layer
            }
            _ => return Err(InitError::Unsupported(window_src)),
        };

        // Add a sublayer, to avoid interfering with the root layer, since setting the contents of
        // e.g. a view-controlled layer is brittle.
        let layer = CALayer::new();
        root_layer.addSublayer(&layer);

        // Set the anchor point and geometry. Softbuffer's uses a coordinate system with the origin
        // in the top-left corner.
        //
        // NOTE: This doesn't really matter unless we start modifying the `position` of our layer
        // ourselves, but it's nice to have in place.
        layer.setAnchorPoint(CGPoint::new(0.0, 0.0));
        layer.setGeometryFlipped(true);

        // Do not use auto-resizing mask.
        //
        // This is done to work around a bug in macOS 14 and above, where views using auto layout
        // may end up setting fractional values as the bounds, and that in turn doesn't propagate
        // properly through the auto-resizing mask and with contents gravity.
        //
        // Instead, we keep the bounds of the layer in sync with the root layer using an observer,
        // see below.
        //
        // layer.setAutoresizingMask(kCALayerHeightSizable | kCALayerWidthSizable);

        let observer = Observer::new(&layer);
        // Observe changes to the root layer's bounds and scale factor, and apply them to our layer.
        //
        // The previous implementation updated the scale factor inside `resize`, but this works
        // poorly with transactions, and is generally inefficient. Instead, we update the scale
        // factor only when needed because the super layer's scale factor changed.
        //
        // Note that inherent in this is an explicit design decision: We control the `bounds` and
        // `contentsScale` of the layer directly, and instead let the `resize` call that the user
        // controls only be the size of the underlying buffer.
        //
        // SAFETY: Observer deregistered in `Drop` before the observer object is deallocated.
        unsafe {
            root_layer.addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("contentsScale"),
                NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Initial,
                ptr::null_mut(),
            );
            root_layer.addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("bounds"),
                NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Initial,
                ptr::null_mut(),
            );
        }

        // Set the content so that it is placed in the top-left corner if it does not have the same
        // size as the surface itself.
        //
        // TODO(madsmtm): Consider changing this to `kCAGravityResize` to stretch the content if
        // resized to something that doesn't fit, see #177.
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        // Our DAW: the canvas covers the layer; nothing below it needs compositing.
        layer.setOpaque(true);

        // Initialize color space here, to reduce work later on.
        let color_space = CGColorSpace::new_device_rgb().unwrap();

        // Grab initial width and height from the layer (whose properties have just been initialized
        // by the observer using `NSKeyValueObservingOptionInitial`).
        let size = layer.bounds().size;
        let scale_factor = layer.contentsScale();
        let width = (size.width * scale_factor) as usize;
        let height = (size.height * scale_factor) as usize;

        Ok(Self {
            layer: SendCALayer(layer),
            root_layer: SendCALayer(root_layer),
            observer,
            color_space,
            width,
            height,
            pixels: Vec::new(),
            surfaces: [None, None],
            back: 0,
            presented: false,
            _display: PhantomData,
            window_handle: window_src,
        })
    }

    #[inline]
    fn window(&self) -> &W {
        &self.window_handle
    }

    fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<(), SoftBufferError> {
        let (w, h) = (width.get() as usize, height.get() as usize);
        if (w, h) != (self.width, self.height) {
            self.width = w;
            self.height = h;
            // Our DAW: the pixels and the two surfaces are kept between frames; a new size starts them over.
            self.pixels = Vec::new();
            self.surfaces = [None, None];
            self.presented = false;
        }
        Ok(())
    }

    fn buffer_mut(&mut self) -> Result<BufferImpl<'_, D, W>, SoftBufferError> {
        let n = self.width * self.height;
        if self.pixels.len() != n {
            self.pixels = vec![0; n];
            self.presented = false;
        }
        Ok(BufferImpl { imp: self })
    }
}

/// Our DAW: the frame is shown from an IOSurface the window server reads directly (on Apple Silicon the GPU shares the
/// memory, so nothing is uploaded), and only the damaged rects are copied into it. Upstream softbuffer allocated a
/// whole-window buffer each frame, reported age 0 (so the app copied the whole canvas every frame) and made a new
/// CGImage of all of it. Two surfaces take turns so the one on screen is never written while it is shown.
mod iosurface {
    use std::ffi::c_void;

    pub type CFTypeRef = *const c_void;
    #[repr(C)]
    pub struct CFDictionaryKeyCallBacks([usize; 6]);
    #[repr(C)]
    pub struct CFDictionaryValueCallBacks([usize; 5]);

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
        static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
        fn CFNumberCreate(alloc: CFTypeRef, kind: isize, value: *const c_void) -> CFTypeRef;
        fn CFDictionaryCreate(
            alloc: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            n: isize,
            kc: *const CFDictionaryKeyCallBacks,
            vc: *const CFDictionaryValueCallBacks,
        ) -> CFTypeRef;
        pub fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "IOSurface", kind = "framework")]
    extern "C" {
        static kIOSurfaceWidth: CFTypeRef;
        static kIOSurfaceHeight: CFTypeRef;
        static kIOSurfaceBytesPerElement: CFTypeRef;
        static kIOSurfacePixelFormat: CFTypeRef;
        fn IOSurfaceCreate(props: CFTypeRef) -> CFTypeRef;
        fn IOSurfaceLock(s: CFTypeRef, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(s: CFTypeRef, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(s: CFTypeRef) -> *mut c_void;
        fn IOSurfaceGetBytesPerRow(s: CFTypeRef) -> usize;
    }

    /// One BGRA surface (the canvas's 0RGB words in little-endian order) and what it still lacks.
    #[derive(Debug)]
    pub struct Surface {
        pub raw: CFTypeRef,
        /// Rects (x, y, w, h) painted since this surface was last brought up to date; `None`: all of it.
        pub stale: Option<Vec<(usize, usize, usize, usize)>>,
    }

    impl Surface {
        pub fn new(w: usize, h: usize) -> Option<Surface> {
            unsafe {
                let num = |v: i32| CFNumberCreate(std::ptr::null(), 3 /* kCFNumberSInt32Type */, (&v as *const i32).cast());
                let keys = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
                let vals = [num(w as i32), num(h as i32), num(4), num(0x4247_5241 /* 'BGRA' */)];
                let dict = CFDictionaryCreate(
                    std::ptr::null(),
                    keys.as_ptr(),
                    vals.as_ptr(),
                    4,
                    &kCFTypeDictionaryKeyCallBacks,
                    &kCFTypeDictionaryValueCallBacks,
                );
                for v in vals {
                    CFRelease(v);
                }
                let raw = IOSurfaceCreate(dict);
                CFRelease(dict);
                (!raw.is_null()).then_some(Surface { raw, stale: None })
            }
        }

        /// Copies `rects` (or everything) of `src` (`w` words a row) in.
        pub fn update(&mut self, src: &[u32], w: usize, h: usize) {
            let rects = match self.stale.take() {
                Some(r) => r,
                None => vec![(0, 0, w, h)],
            };
            unsafe {
                if IOSurfaceLock(self.raw, 0, std::ptr::null_mut()) != 0 {
                    self.stale = None;
                    return;
                }
                let base = IOSurfaceGetBaseAddress(self.raw).cast::<u8>();
                let bpr = IOSurfaceGetBytesPerRow(self.raw);
                for (x, y, rw, rh) in rects {
                    let x1 = (x + rw).min(w);
                    let y1 = (y + rh).min(h);
                    if x >= x1 || y >= y1 {
                        continue;
                    }
                    for row in y..y1 {
                        let from = &src[row * w + x..row * w + x1];
                        let to = base.add(row * bpr + x * 4).cast::<u32>();
                        std::ptr::copy_nonoverlapping(from.as_ptr(), to, x1 - x);
                    }
                }
                IOSurfaceUnlock(self.raw, 0, std::ptr::null_mut());
            }
        }
    }

    // SAFETY: an IOSurface may be used from any thread (it is locked around writes); softbuffer already treats its
    // CALayer the same way (`SendCALayer`).
    unsafe impl Send for Surface {}
    unsafe impl Sync for Surface {}

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe { CFRelease(self.raw) }
        }
    }
}

#[derive(Debug)]
pub struct BufferImpl<'a, D, W> {
    imp: &'a mut CGImpl<D, W>,
}

impl<D: HasDisplayHandle, W: HasWindowHandle> BufferImpl<'_, D, W> {
    /// Marks `rects` (`None`: everything) painted, brings the back surface up to date and shows it.
    fn show(self, rects: Option<Vec<(usize, usize, usize, usize)>>) -> Result<(), SoftBufferError> {
        let imp = self.imp;
        let (w, h) = (imp.width, imp.height);
        if w == 0 || h == 0 {
            return Ok(());
        }
        for s in imp.surfaces.iter_mut().flatten() {
            match (&mut s.stale, &rects) {
                (Some(list), Some(r)) if list.len() + r.len() <= 64 => list.extend_from_slice(r),
                (st, _) => *st = None,
            }
        }
        let i = imp.back;
        if imp.surfaces[i].is_none() {
            imp.surfaces[i] = iosurface::Surface::new(w, h);
        }
        let Some(surface) = imp.surfaces[i].as_mut() else {
            return Err(SoftBufferError::PlatformError(Some("IOSurfaceCreate failed".into()), None));
        };
        surface.update(&imp.pixels, w, h);
        surface.stale = Some(Vec::new());
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: an IOSurfaceRef is toll-free bridged to IOSurface, which `contents` takes.
        unsafe {
            let obj: &AnyObject = &*surface.raw.cast::<AnyObject>();
            imp.layer.setContents(Some(obj));
            let _: () = msg_send![&*imp.layer, setContentsChanged];
        }
        CATransaction::commit();
        imp.back = 1 - i;
        imp.presented = true;
        Ok(())
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> BufferInterface for BufferImpl<'_, D, W> {
    fn width(&self) -> NonZeroU32 {
        NonZeroU32::new(self.imp.width as u32).unwrap()
    }

    fn height(&self) -> NonZeroU32 {
        NonZeroU32::new(self.imp.height as u32).unwrap()
    }

    #[inline]
    fn pixels(&self) -> &[u32] {
        &self.imp.pixels
    }

    #[inline]
    fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.imp.pixels
    }

    /// The pixels persist, so after the first frame they hold the last one shown.
    fn age(&self) -> u8 {
        u8::from(self.imp.presented)
    }

    fn present(self) -> Result<(), SoftBufferError> {
        self.show(None)
    }

    fn present_with_damage(self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        let rects = damage.iter().map(|r| (r.x as usize, r.y as usize, r.width.get() as usize, r.height.get() as usize)).collect();
        self.show(Some(rects))
    }
}

#[derive(Debug)]
struct SendCALayer(Retained<CALayer>);

// SAFETY: CALayer is dubiously thread safe, like most things in Core Animation.
// But since we make sure to do our changes within a CATransaction, it is
// _probably_ fine for us to use CALayer from different threads.
//
// See also:
// https://developer.apple.com/documentation/quartzcore/catransaction/1448267-lock?language=objc
// https://stackoverflow.com/questions/76250226/how-to-render-content-of-calayer-on-a-background-thread
unsafe impl Send for SendCALayer {}
// SAFETY: Same as above.
unsafe impl Sync for SendCALayer {}

impl Deref for SendCALayer {
    type Target = CALayer;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
