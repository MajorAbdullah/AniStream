//! Draws mpv's video under the player page on macOS.
//!
//! macOS has no `wid` embedding, so mpv renders into IOSurfaces through its render
//! API and they are shown by a layer placed below the transparent webview.
//!
//! Rendering has its own thread with an offscreen OpenGL context. It never waits for
//! the main thread, so the main thread may call into mpv or wait for the renderer to
//! finish. Only placing the view happens on the main thread, and nothing waits for it.

use std::ffi::{c_char, c_int, c_void};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSColor, NSView, NSWindow, NSWindowOrderingMode};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGColor, CGColorSpace, kCGColorSpaceSRGB};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSSize, ns_string};
use objc2_io_surface::{
    IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight,
    kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use objc2_quartz_core::{CALayer, CATransaction, kCAGravityResizeAspect};

use crate::mpv::Mpv;

/// Enough for one on screen, one queued and one being drawn.
const MAX_BUFFERS: usize = 4;

#[derive(Default)]
struct Pending {
    /// Size of the view in physical pixels.
    size: (i32, i32),
    resized: bool,
    updated: bool,
    stop: bool,
}

#[derive(Default)]
struct Signal {
    pending: Mutex<Pending>,
    wake: Condvar,
}

impl Signal {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Pending)) {
        change(&mut self.lock());
        self.wake.notify_one();
    }

    /// Waits for work. Returns the size and whether it changed, or None to stop.
    fn wait(&self) -> Option<((i32, i32), bool)> {
        let mut pending = self
            .wake
            .wait_while(self.lock(), |p| !(p.resized || p.updated || p.stop))
            .unwrap_or_else(PoisonError::into_inner);
        if pending.stop {
            return None;
        }
        pending.updated = false;
        Some((pending.size, std::mem::take(&mut pending.resized)))
    }
}

/// The video output of one mpv instance. Dropping it stops rendering and frees the
/// render context; its thread keeps mpv alive until that is done.
pub struct Video {
    signal: Arc<Signal>,
    thread: Option<JoinHandle<()>>,
}

impl Video {
    /// Must be called before a file is loaded, or mpv finds no video output.
    pub fn start(window: &tauri::WebviewWindow, mpv: Arc<Mpv>) -> Result<Self, String> {
        let signal = Arc::new(Signal::default());
        let layer = Layer(CALayer::new());
        layer.0.setOpaque(true);
        layer
            .0
            .setBackgroundColor(Some(&CGColor::new_generic_gray(0.0, 1.0)));
        // SAFETY: a constant exported by QuartzCore.
        layer
            .0
            .setContentsGravity(unsafe { kCAGravityResizeAspect });

        let (ready, started) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("video".into())
            .spawn({
                let (signal, layer) = (signal.clone(), layer.clone());
                move || match Renderer::new(&mpv, signal.clone()) {
                    Ok(mut renderer) => {
                        let _ = ready.send(Ok(()));
                        while let Some((size, resized)) = signal.wait() {
                            autoreleasepool(|_| renderer.draw(&layer, size, resized));
                        }
                        layer.show(None);
                    }
                    Err(err) => {
                        let _ = ready.send(Err(err));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let video = Self {
            signal: signal.clone(),
            thread: Some(thread),
        };
        started
            .recv()
            .map_err(|_| "the video renderer stopped unexpectedly".to_string())??;

        let target = window.clone();
        window
            .run_on_main_thread(move || {
                if !signal.lock().stop {
                    attach(&target, &layer, signal);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(video)
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.signal.change(|p| p.stop = true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Puts the layer at the bottom of the window, replacing the previous video's.
fn attach(window: &tauri::WebviewWindow, layer: &Layer, signal: Arc<Signal>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(ns_window) = window.ns_window() else {
        return;
    };
    // SAFETY: Tauri returns its live NSWindow and we are on the main thread.
    let ns_window: &NSWindow = unsafe { &*ns_window.cast() };
    let Some(content) = ns_window.contentView() else {
        return;
    };
    // Only the page has to be transparent. An opaque window keeps the desktop from
    // showing through before the first frame.
    ns_window.setOpaque(true);
    ns_window.setBackgroundColor(Some(&NSColor::blackColor()));

    let view = VideoView::alloc(mtm).set_ivars(signal);
    // SAFETY: NSView's designated initializer.
    let view: Retained<VideoView> =
        unsafe { msg_send![super(view), initWithFrame: content.bounds()] };
    // Setting the layer first makes the view host it instead of managing its own.
    view.setLayer(Some(&layer.0));
    view.setWantsLayer(true);
    for old in content.subviews() {
        if old.downcast_ref::<VideoView>().is_some() {
            old.removeFromSuperview();
        }
    }
    content.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
    // The content view reaches under the title bar, its safe area does not.
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    let safe = content.safeAreaLayoutGuide();
    for constraint in [
        view.topAnchor().constraintEqualToAnchor(&safe.topAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&safe.bottomAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&safe.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&safe.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }
}

define_class!(
    // SAFETY: NSView has no subclassing requirements and there is no Drop impl.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Arc<Signal>]
    struct VideoView;

    impl VideoView {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: forwards to the overridden method.
            unsafe { msg_send![super(self), setFrameSize: size] }
            self.report_size();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn moved_to_window(&self) {
            // SAFETY: forwards to the overridden method.
            unsafe { msg_send![super(self), viewDidMoveToWindow] }
            self.report_size();
        }

        /// The window moved between a Retina and a standard display.
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: forwards to the overridden method.
            unsafe { msg_send![super(self), viewDidChangeBackingProperties] }
            self.report_size();
        }
    }
);

impl VideoView {
    fn report_size(&self) {
        // Without a window the scale is unknown.
        if self.window().is_none() {
            return;
        }
        let size = self.convertSizeToBacking(self.bounds().size);
        let size = (size.width.round() as i32, size.height.round() as i32);
        if self.ivars().lock().size != size {
            self.ivars().change(|p| {
                p.size = size;
                p.resized = true;
            });
        }
    }
}

#[derive(Clone)]
struct Layer(Retained<CALayer>);

// SAFETY: Core Animation layers may be changed from any thread inside a transaction.
unsafe impl Send for Layer {}
unsafe impl Sync for Layer {}

impl Layer {
    fn show(&self, surface: Option<&IOSurfaceRef>) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: an IOSurface is a supported kind of layer contents.
        unsafe { self.0.setContents(surface.map(|s| s.as_ref())) };
        CATransaction::commit();
    }
}

/// Keeps the display on while it exists.
pub struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    pub fn new() -> Self {
        Self(
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled,
                ns_string!("Playing video"),
            ),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the token came from beginActivityWithOptions.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
    }
}

type RenderContext = *mut c_void;
type UpdateCallback = unsafe extern "C" fn(*mut c_void);

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
}

impl Param {
    const END: Self = Self {
        kind: 0,
        data: std::ptr::null_mut(),
    };
}

#[repr(C)]
struct OpenGlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    width: c_int,
    height: c_int,
    internal_format: c_int,
}

/// The functions of mpv/render.h.
struct Api {
    create: unsafe extern "C" fn(*mut RenderContext, *mut c_void, *mut Param) -> c_int,
    set_update_callback: unsafe extern "C" fn(RenderContext, Option<UpdateCallback>, *mut c_void),
    update: unsafe extern "C" fn(RenderContext) -> u64,
    render: unsafe extern "C" fn(RenderContext, *mut Param) -> c_int,
    report_swap: unsafe extern "C" fn(RenderContext),
    free: unsafe extern "C" fn(RenderContext),
}

unsafe extern "C" fn on_update(signal: *mut c_void) {
    // SAFETY: the renderer keeps the signal alive until the render context is freed.
    unsafe { &*signal.cast::<Signal>() }.change(|p| p.updated = true);
}

struct Buffer {
    surface: CFRetained<IOSurfaceRef>,
    texture: u32,
    fbo: u32,
}

/// Lives on the render thread, where its OpenGL context stays current.
struct Renderer<'a> {
    api: Api,
    context: RenderContext,
    gl: GlContext,
    /// Least recently shown first.
    buffers: Vec<Buffer>,
    size: (i32, i32),
    _signal: Arc<Signal>,
    _mpv: &'a Mpv,
}

impl<'a> Renderer<'a> {
    fn new(mpv: &'a Mpv, signal: Arc<Signal>) -> Result<Self, String> {
        // SAFETY: the signatures match mpv/render.h.
        let api = unsafe {
            Api {
                create: mpv.symbol("mpv_render_context_create")?,
                set_update_callback: mpv.symbol("mpv_render_context_set_update_callback")?,
                update: mpv.symbol("mpv_render_context_update")?,
                render: mpv.symbol("mpv_render_context_render")?,
                report_swap: mpv.symbol("mpv_render_context_report_swap")?,
                free: mpv.symbol("mpv_render_context_free")?,
            }
        };
        let gl = GlContext::new()?;
        let mut init = OpenGlInit {
            get_proc_address: gl_symbol,
            context: std::ptr::null_mut(),
        };
        let mut params = [
            Param {
                kind: PARAM_API_TYPE,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: PARAM_OPENGL_INIT_PARAMS,
                data: (&raw mut init).cast(),
            },
            Param::END,
        ];
        let mut context = std::ptr::null_mut();
        // SAFETY: valid handle and parameters, with the OpenGL context current.
        let code = unsafe { (api.create)(&mut context, mpv.handle(), params.as_mut_ptr()) };
        if code < 0 {
            return Err(format!("mpv could not set up video: {}", mpv.error(code)));
        }
        // SAFETY: the signal outlives the context, see `Drop`.
        unsafe {
            (api.set_update_callback)(
                context,
                Some(on_update),
                Arc::as_ptr(&signal).cast_mut().cast(),
            );
        }
        Ok(Self {
            api,
            context,
            gl,
            buffers: Vec::new(),
            size: (0, 0),
            _signal: signal,
            _mpv: mpv,
        })
    }

    fn draw(&mut self, layer: &Layer, size: (i32, i32), resized: bool) {
        // SAFETY: called on the render thread with a valid context.
        let flags = unsafe { (self.api.update)(self.context) };
        if size.0 <= 0 || size.1 <= 0 || (flags & UPDATE_FRAME == 0 && !resized) {
            return;
        }
        if self.size != size {
            self.free_buffers();
            self.size = size;
        }
        let Some(buffer) = self.next_buffer() else {
            log::error!("could not allocate a {}x{} video surface", size.0, size.1);
            return;
        };
        let mut target = OpenGlFbo {
            fbo: buffer.fbo as c_int,
            width: size.0,
            height: size.1,
            internal_format: gl::RGBA8 as c_int,
        };
        // Not flipped: mpv's first row is the surface's first row, which is the top.
        let mut params = [
            Param {
                kind: PARAM_OPENGL_FBO,
                data: (&raw mut target).cast(),
            },
            Param::END,
        ];
        // SAFETY: a complete framebuffer of the given size. glFlush makes the result
        // available to the window server.
        let code = unsafe {
            let code = (self.api.render)(self.context, params.as_mut_ptr());
            gl::glFlush();
            code
        };
        if code >= 0 {
            layer.show(Some(&buffer.surface));
        }
        // SAFETY: as above.
        unsafe { (self.api.report_swap)(self.context) };
        self.buffers.push(buffer);
    }

    /// Takes a buffer that is not on screen.
    fn next_buffer(&mut self) -> Option<Buffer> {
        // The last one was only just handed over, so it may not count as in use yet.
        let older = self.buffers.len().saturating_sub(1);
        if let Some(free) = self.buffers[..older]
            .iter()
            .position(|b| !b.surface.is_in_use())
        {
            return Some(self.buffers.remove(free));
        }
        if self.buffers.len() < MAX_BUFFERS {
            return self.gl.buffer(self.size);
        }
        Some(self.buffers.remove(0))
    }

    fn free_buffers(&mut self) {
        for buffer in self.buffers.drain(..) {
            // SAFETY: names created by `GlContext::buffer` in the current context.
            unsafe {
                gl::glDeleteFramebuffers(1, &buffer.fbo);
                gl::glDeleteTextures(1, &buffer.texture);
            }
        }
    }
}

impl Drop for Renderer<'_> {
    fn drop(&mut self) {
        // SAFETY: the OpenGL context is still current and mpv is still alive. After
        // this returns mpv no longer calls `on_update`.
        unsafe { (self.api.free)(self.context) };
        self.free_buffers();
    }
}

/// An offscreen OpenGL context, current on the thread that made it.
struct GlContext(*mut c_void);

impl GlContext {
    fn new() -> Result<Self, String> {
        let attributes = [
            gl::PFA_ACCELERATED,
            gl::PFA_ALLOW_OFFLINE_RENDERERS,
            gl::PFA_OPENGL_PROFILE,
            gl::PROFILE_3_2_CORE,
            0,
        ];
        let mut format = std::ptr::null_mut();
        let mut count = 0;
        let mut context = std::ptr::null_mut();
        // SAFETY: a zero-terminated attribute list and valid out pointers.
        unsafe {
            let mut code = gl::CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut count);
            if code == 0 && !format.is_null() {
                code = gl::CGLCreateContext(format, std::ptr::null_mut(), &mut context);
                gl::CGLDestroyPixelFormat(format);
            }
            if context.is_null() {
                return Err(format!("OpenGL is not available (error {code})"));
            }
            gl::CGLSetCurrentContext(context);
        }
        Ok(Self(context))
    }

    fn buffer(&self, (width, height): (i32, i32)) -> Option<Buffer> {
        let surface = surface(width, height)?;
        let (mut texture, mut fbo) = (0, 0);
        // SAFETY: the context is current and the surface matches the given format.
        let complete = unsafe {
            gl::glGenTextures(1, &mut texture);
            gl::glBindTexture(gl::TEXTURE_RECTANGLE, texture);
            let code = gl::CGLTexImageIOSurface2D(
                self.0,
                gl::TEXTURE_RECTANGLE,
                gl::RGBA8,
                width,
                height,
                gl::BGRA,
                gl::UNSIGNED_INT_8_8_8_8_REV,
                &surface,
                0,
            );
            gl::glBindTexture(gl::TEXTURE_RECTANGLE, 0);
            gl::glGenFramebuffers(1, &mut fbo);
            gl::glBindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::glFramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_RECTANGLE,
                texture,
                0,
            );
            let status = gl::glCheckFramebufferStatus(gl::FRAMEBUFFER);
            gl::glBindFramebuffer(gl::FRAMEBUFFER, 0);
            let complete = code == 0 && status == gl::FRAMEBUFFER_COMPLETE;
            if !complete {
                gl::glDeleteFramebuffers(1, &fbo);
                gl::glDeleteTextures(1, &texture);
            }
            complete
        };
        complete.then_some(Buffer {
            surface,
            texture,
            fbo,
        })
    }
}

impl Drop for GlContext {
    fn drop(&mut self) {
        // SAFETY: a valid context that is not used afterwards.
        unsafe {
            gl::CGLSetCurrentContext(std::ptr::null_mut());
            gl::CGLDestroyContext(self.0);
        }
    }
}

/// A BGRA surface tagged as sRGB, which is what mpv outputs by default.
fn surface(width: i32, height: i32) -> Option<CFRetained<IOSurfaceRef>> {
    let number = CFNumber::new_i32;
    // SAFETY: constants exported by IOSurface and CoreGraphics, and a dictionary
    // with the documented value types.
    unsafe {
        let properties = CFDictionary::<CFString, CFNumber>::from_slices(
            &[
                kIOSurfaceWidth,
                kIOSurfaceHeight,
                kIOSurfaceBytesPerElement,
                kIOSurfacePixelFormat,
            ],
            &[
                &number(width),
                &number(height),
                &number(4),
                &number(i32::from_be_bytes(*b"BGRA")),
            ],
        );
        let surface = IOSurfaceRef::new(properties.as_opaque())?;
        if let Some(space) = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))
            && let Some(list) = space.property_list()
        {
            let list: &CFType = &list;
            surface.set_value(kIOSurfaceColorSpace, list);
        }
        Some(surface)
    }
}

unsafe extern "C" fn gl_symbol(_: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: mpv passes a NUL-terminated name. The framework is linked below.
    unsafe { gl::dlsym(gl::RTLD_DEFAULT, name) }
}

/// The few OpenGL calls needed around mpv's own.
mod gl {
    use super::{IOSurfaceRef, c_char, c_int, c_void};

    pub const PFA_ACCELERATED: c_int = 73;
    pub const PFA_ALLOW_OFFLINE_RENDERERS: c_int = 96;
    pub const PFA_OPENGL_PROFILE: c_int = 99;
    pub const PROFILE_3_2_CORE: c_int = 0x3200;

    pub const TEXTURE_RECTANGLE: u32 = 0x84F5;
    pub const RGBA8: u32 = 0x8058;
    pub const BGRA: u32 = 0x80E1;
    pub const UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
    pub const FRAMEBUFFER: u32 = 0x8D40;
    pub const COLOR_ATTACHMENT0: u32 = 0x8CE0;
    pub const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;

    pub const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

    unsafe extern "C" {
        pub fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        pub fn CGLChoosePixelFormat(
            attributes: *const c_int,
            format: *mut *mut c_void,
            count: *mut c_int,
        ) -> c_int;
        pub fn CGLDestroyPixelFormat(format: *mut c_void) -> c_int;
        pub fn CGLCreateContext(
            format: *mut c_void,
            share: *mut c_void,
            context: *mut *mut c_void,
        ) -> c_int;
        pub fn CGLDestroyContext(context: *mut c_void) -> c_int;
        pub fn CGLSetCurrentContext(context: *mut c_void) -> c_int;
        pub fn CGLTexImageIOSurface2D(
            context: *mut c_void,
            target: u32,
            internal_format: u32,
            width: i32,
            height: i32,
            format: u32,
            kind: u32,
            surface: &IOSurfaceRef,
            plane: u32,
        ) -> c_int;
        pub fn glGenTextures(count: i32, names: *mut u32);
        pub fn glBindTexture(target: u32, name: u32);
        pub fn glDeleteTextures(count: i32, names: *const u32);
        pub fn glGenFramebuffers(count: i32, names: *mut u32);
        pub fn glBindFramebuffer(target: u32, name: u32);
        pub fn glDeleteFramebuffers(count: i32, names: *const u32);
        pub fn glFramebufferTexture2D(
            target: u32,
            attachment: u32,
            texture_target: u32,
            texture: u32,
            level: i32,
        );
        pub fn glCheckFramebufferStatus(target: u32) -> u32;
        pub fn glFlush();
    }
}
