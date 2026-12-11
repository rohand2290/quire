//! CanvasView: the NSView subclass that hosts the wgpu surface and draws pages.
//!
//! M0 draws the first page, fit to the window, re-rendered at the exact pixel scale on every
//! resize or backing-scale change. Tiles, the scheduler and the display link arrive in M1.

use std::cell::{OnceCell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSResponder, NSView};
use objc2_foundation::{NSObject, NSRect, NSSize};
use quire_core::layout::fit_page;
use quire_gpu::{Gpu, PageQuad, PageTexture};
use quire_pdf::{PdfDoc, TileRect};
use raw_window_handle::{
    AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle, RawWindowHandle,
};

const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
/// `default-bg` until the config arrives in M2 (#1d2021).
const DEFAULT_BG: [u8; 3] = [0x1d, 0x20, 0x21];

thread_local! {
    static INSTANCE: wgpu::Instance = quire_gpu::new_instance();
    /// One device for every window, made with the first window's surface.
    static GPU: OnceCell<Rc<Gpu>> = const { OnceCell::new() };
}

fn srgb_to_linear(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

struct Page {
    /// Pixel size the texture was rendered at.
    px: (u32, u32),
    texture: PageTexture,
}

pub struct CanvasState {
    doc: PdfDoc,
    gpu: Option<Rc<Gpu>>,
    surface: Option<wgpu::Surface<'static>>,
    configured: (u32, u32),
    page: Option<Page>,
}

pub struct CanvasIvars {
    state: RefCell<CanvasState>,
}

define_class!(
    // SAFETY: NSView may be subclassed; only documented methods are overridden, and the
    // wgpu surface in the ivars is dropped with the view.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CanvasIvars]
    pub struct CanvasView;

    impl CanvasView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true // top-left origin, matches core
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: forwarding to NSView's implementation with the same argument.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.redraw();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn did_change_backing(&self) {
            // SAFETY: forwarding to NSView's implementation.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.redraw();
        }
    }
);

impl CanvasView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect, doc: PdfDoc) -> Retained<Self> {
        let state = CanvasState {
            doc,
            gpu: None,
            surface: None,
            configured: (0, 0),
            page: None,
        };
        let this = Self::alloc(mtm).set_ivars(CanvasIvars {
            state: RefCell::new(state),
        });
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setWantsLayer(true);
        this
    }

    fn ensure_gpu(&self, st: &mut CanvasState) -> Option<()> {
        if st.surface.is_some() {
            return Some(());
        }
        let view = NonNull::from(self).cast();
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
            raw_window_handle: RawWindowHandle::AppKit(AppKitWindowHandle::new(view)),
        };
        // SAFETY: the surface lives in this view's ivars and is dropped with the view.
        let surface = INSTANCE
            .with(|i| unsafe { i.create_surface_unsafe(target) })
            .map_err(|e| log::error!("surface: {e}"))
            .ok()?;
        let gpu = GPU.with(|cell| {
            if let Some(g) = cell.get() {
                return Some(g.clone());
            }
            let instance = INSTANCE.with(|i| i.clone());
            let g =
                pollster::block_on(Gpu::with_instance(instance, Some(&surface), SURFACE_FORMAT))
                    .map_err(|e| log::error!("gpu: {e}"))
                    .ok()?;
            Some(cell.get_or_init(|| Rc::new(g)).clone())
        })?;
        st.surface = Some(surface);
        st.gpu = Some(gpu);
        Some(())
    }

    pub fn redraw(&self) {
        let mut st = self.ivars().state.borrow_mut();
        if self.ensure_gpu(&mut st).is_none() {
            return;
        }
        let bounds = self.bounds();
        let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0);
        let px = (
            (bounds.size.width * scale).round() as u32,
            (bounds.size.height * scale).round() as u32,
        );
        if px.0 == 0 || px.1 == 0 {
            return;
        }
        let gpu = st.gpu.clone().expect("gpu");
        if st.configured != px {
            let surface = st.surface.as_ref().expect("surface");
            let Some(mut config) = surface.get_default_config(&gpu.adapter, px.0, px.1) else {
                return;
            };
            config.format = SURFACE_FORMAT;
            config.present_mode = wgpu::PresentMode::Fifo;
            surface.configure(&gpu.device, &config);
            st.configured = px;
        }

        // Fit page 1 in device pixels and render it at exactly that size.
        let Ok(info) = st.doc.page_info(0) else {
            return;
        };
        let (zoom, dest) = fit_page((info.width, info.height), (px.0 as f32, px.1 as f32), 0.0);
        let max = gpu.device.limits().max_texture_dimension_2d as f32;
        let tex_scale = zoom.min(max / info.width).min(max / info.height) as f64;
        let tex_px = (
            (info.width as f64 * tex_scale).ceil() as u32,
            (info.height as f64 * tex_scale).ceil() as u32,
        );
        if st.page.as_ref().map(|p| p.px) != Some(tex_px) && tex_px.0 > 0 && tex_px.1 > 0 {
            let tile = TileRect {
                x: 0,
                y: 0,
                w: tex_px.0,
                h: tex_px.1,
            };
            match st.doc.render_tile(0, tex_scale, &tile) {
                Ok(rgba) => {
                    let texture = PageTexture::upload(&gpu, tex_px.0, tex_px.1, &rgba);
                    st.page = Some(Page {
                        px: tex_px,
                        texture,
                    });
                }
                Err(e) => log::error!("render page 1: {e}"),
            }
        }

        let surface = st.surface.as_ref().expect("surface");
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            other => {
                log::warn!("skipping frame: {other:?}");
                st.configured = (0, 0);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let clear = [
            srgb_to_linear(DEFAULT_BG[0]),
            srgb_to_linear(DEFAULT_BG[1]),
            srgb_to_linear(DEFAULT_BG[2]),
            1.0,
        ];
        let quads: Vec<PageQuad> = st
            .page
            .iter()
            .map(|p| PageQuad {
                texture: &p.texture,
                dest,
            })
            .collect();
        gpu.draw(&view, (px.0 as f32, px.1 as f32), clear, &quads);
        gpu.queue.present(frame);
    }
}
