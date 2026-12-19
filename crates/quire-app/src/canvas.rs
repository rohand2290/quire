//! CanvasView: the NSView subclass that hosts the wgpu surface, turns AppKit events into core
//! events, and draws frames from a display link that runs only while something changes.

use std::cell::{Cell, OnceCell, RefCell};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventPhase, NSResponder, NSView};
use objc2_foundation::{NSObject, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use quire_core::{App, DocId, Document, Effect, Event, RectF, TileKey};
use quire_gpu::recolor::{Mode, Recolor};
use quire_gpu::{Gpu, PageQuad, Scene, TextQuad};
use quire_input::{KeyPress, Mods};
use quire_render::compose::compose;
use quire_ui::{Align, Item};
use raw_window_handle::{AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle, RawWindowHandle};

use crate::bench::Bench;
use crate::chrome::Backdrop;
use crate::shell::{self, SURFACE_FORMAT};
use crate::text::TextRaster;

/// The least time between two batches of search matches.
const SEARCH_BATCH: Duration = Duration::from_millis(100);

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Replace the system clipboard's contents with `text`.
fn copy_to_clipboard(text: &str) {
    let pb = objc2_app_kit::NSPasteboard::generalPasteboard();
    pb.clearContents();
    // SAFETY: an AppKit constant, read on the main thread.
    let kind = unsafe { objc2_app_kit::NSPasteboardTypeString };
    if !pb.setString_forType(&objc2_foundation::NSString::from_str(text), kind) {
        log::warn!("could not write to the clipboard");
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// A config color (sRGB) as the linear color the shaders blend in.
fn linear(c: [f32; 4]) -> [f32; 4] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), c[3]]
}

/// Logical px to device px, snapped to whole pixels.
fn device(r: [f32; 4], s: f32) -> RectF {
    let (x0, y0) = ((r[0] * s).round(), (r[1] * s).round());
    let (x1, y1) = (((r[0] + r[2]) * s).round(), ((r[1] + r[3]) * s).round());
    RectF { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// The page shader's settings from the recolor options.
fn recolor_settings(c: &quire_config::Config) -> Recolor {
    let mode = match (c.bool("recolor"), c.bool("recolor-keephue")) {
        (false, _) => Mode::Off,
        (true, false) => Mode::Plain,
        (true, true) => Mode::KeepHue,
    };
    Recolor::from_srgb(
        mode,
        c.color("recolor-darkcolor"),
        c.color("recolor-lightcolor"),
        c.float("recolor-gamma") as f32,
    )
}

/// The window's backdrop from the canvas color and the window options.
fn backdrop(c: &quire_config::Config) -> Backdrop {
    crate::chrome::backdrop(c.color("default-bg"), c.float("window-opacity"), c.int("window-blur"))
}

/// Send a tick to every window: a key timeout or a notification may have come due.
fn tick_all() {
    for v in shell::with(|s| s.live_canvases()) {
        v.send(Event::Tick(Instant::now()));
    }
}

fn wake_after(d: std::time::Duration) {
    // A little late rather than early, so the deadline has passed when the tick arrives.
    let when = dispatch2::DispatchTime::NOW.time((d.as_nanos() as i64).saturating_add(5_000_000));
    let _ = dispatch2::DispatchQueue::main().after(when, tick_all);
}

pub struct CanvasState {
    app: App,
    doc: DocId,
    id: usize,
    surface: Option<wgpu::Surface<'static>>,
    /// The surface's size in device px, and whether it is see-through.
    configured: (u32, u32, bool),
    /// The last wanted list from the core, re-sent if cached tiles get evicted.
    wanted: Vec<TileKey>,
    bench: Option<Bench>,
    closed: bool,
    text: Option<TextRaster>,
    /// The document's file, for measuring text (fit text width); opened on first use on the
    /// main thread, separate from the render workers' copies.
    path: std::path::PathBuf,
    pdf: Option<quire_pdf::PdfDoc>,
    /// Watches the PDF for auto-reload; dropped with the window.
    watcher: Option<notify::RecommendedWatcher>,
    /// Documents opened for a second pane (`:split <path>`), released with the window.
    split_docs: Vec<quire_core::DocId>,
    /// SHA-256 of the file as opened: highlights are kept by content, so they follow a moved
    /// or renamed file.
    hash: Option<String>,
    /// Counts searches, so that only the newest one's matches are used.
    search_generation: Arc<AtomicU64>,
    /// The canvas color and backdrop the window was last painted with, and the
    /// button and title bar settings.
    chrome: Option<([f32; 4], Backdrop, bool, bool)>,
}

pub struct CanvasIvars {
    state: RefCell<CanvasState>,
    /// Outside the RefCell: set from wake-ups while the state may be borrowed.
    dirty: Cell<bool>,
    link: OnceCell<Retained<CADisplayLink>>,
    /// Seconds the last frame spent waiting for a drawable (vsync), excluded from work time.
    acquire_wait: Cell<f64>,
    first_page_logged: Cell<bool>,
}

define_class!(
    // SAFETY: NSView may be subclassed; only documented methods are overridden, and the
    // wgpu surface in the ivars is dropped (in `close`) before the view goes away.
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
            self.send_resize();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn did_move_to_window(&self) {
            // SAFETY: forwarding to NSView's implementation.
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            self.track_mouse();
            let hz = self.window().and_then(|w| w.screen()).map(|s| s.maximumFramesPerSecond()).unwrap_or(60);
            if let Ok(mut st) = self.ivars().state.try_borrow_mut()
                && let Some(b) = st.bench.as_mut()
            {
                b.set_refresh_hz(hz as f64);
            }
            self.send_resize();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn did_change_backing(&self) {
            // SAFETY: forwarding to NSView's implementation.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.send_resize();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, ev: &NSEvent) {
            match self.key_press(ev) {
                Some(k) => {
                    self.send(Event::Tick(Instant::now()));
                    self.send(Event::Key(k));
                }
                // SAFETY: forwarding to NSResponder's implementation with the same event.
                None => unsafe { msg_send![super(self), keyDown: ev] },
            }
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, ev: &NSEvent) {
            self.send_hover(ev.locationInWindow(), ev.modifierFlags());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, ev: &NSEvent) {
            let at = self.point_of(ev);
            let shift = ev.modifierFlags().contains(NSEventModifierFlags::Shift);
            self.send(Event::MouseDown { at, clicks: ev.clickCount().max(1) as u32, shift });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, ev: &NSEvent) {
            self.send(Event::MouseDrag { at: self.point_of(ev) });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, ev: &NSEvent) {
            self.send(Event::MouseUp { at: self.point_of(ev) });
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, ev: &NSEvent) {
            if let Some(w) = self.window() {
                self.send_hover(w.mouseLocationOutsideOfEventStream(), ev.modifierFlags());
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, ev: &NSEvent) {
            let (dx, dy, precise) = (ev.scrollingDeltaX(), ev.scrollingDeltaY(), ev.hasPreciseScrollingDeltas());
            self.send(Event::Scroll { dx, dy, precise });
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, ev: &NSEvent) {
            let p = self.convertPoint_fromView(ev.locationInWindow(), None);
            let factor = 1.0 + ev.magnification();
            self.send(Event::Magnify { factor, at: (p.x as f32, p.y as f32) });
            if ev.phase().intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
                self.send(Event::MagnifyEnded);
            }
        }

        // View menu items; they share the core command table with key bindings (M2).
        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.command("zoom", &["in"]);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.command("zoom", &["out"]);
        }

        #[unsafe(method(zoomActualSize:))]
        fn zoom_actual(&self, _sender: Option<&AnyObject>) {
            self.command("zoom", &["reset"]);
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            self.command("copy", &[]);
        }

        #[unsafe(method(fitWidth:))]
        fn fit_width(&self, _sender: Option<&AnyObject>) {
            self.command("adjust", &["width"]);
        }

        #[unsafe(method(fitPage:))]
        fn fit_page(&self, _sender: Option<&AnyObject>) {
            self.command("adjust", &["page"]);
        }

        /// Called once per display refresh while the link is unpaused.
        #[unsafe(method(onFrame:))]
        fn on_frame(&self, link: &CADisplayLink) {
            self.frame(link.timestamp());
        }
    }
);

impl CanvasView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect, doc: Document) -> Retained<Self> {
        let (config, errors) = crate::config::current();
        let state = CanvasState {
            app: App::with_config(config),
            doc: doc.id,
            id: 0,
            surface: None,
            configured: (0, 0, false),
            wanted: Vec::new(),
            bench: Bench::from_env(),
            closed: false,
            text: None,
            path: doc.path.clone(),
            pdf: None,
            watcher: None,
            split_docs: Vec::new(),
            hash: None,
            search_generation: Default::default(),
            chrome: None,
        };
        let ivars = CanvasIvars {
            state: RefCell::new(state),
            dirty: Cell::new(true),
            link: OnceCell::new(),
            acquire_wait: Cell::new(0.0),
            first_page_logged: Cell::new(false),
        };
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setWantsLayer(true);
        let id = shell::with(|s| s.register(&this));
        {
            let mut st = this.ivars().state.borrow_mut();
            st.id = id;
            st.app.set_home(crate::config::home());
            let debounce = Duration::from_millis(st.app.config.int("reload-debounce").max(0) as u64);
            st.watcher = crate::watch::watch_doc(id, &st.path.clone(), debounce);
        }
        // Request the first tiles before setting up the GPU, so the workers' first (cold)
        // PDFKit render overlaps surface and device creation.
        this.send_resize();
        let path = doc.path.clone();
        this.send(Event::DocOpened(doc));
        let saved = crate::store::with(|s| {
            s.touch(&path, crate::store::now())?;
            s.load_state(&path)
        });
        this.load_highlights();
        if let Some(Some(state)) = saved {
            log::info!(
                "restoring page {} at {:.0}% ({} marks)",
                state.pos.page + 1,
                state.zoom * 100.0,
                state.marks.len()
            );
            this.send(Event::RestoreState(state));
        }
        if !errors.is_empty() {
            let config = this.ivars().state.borrow().app.config.clone();
            this.send(Event::Tick(Instant::now()));
            this.send(Event::ConfigReloaded { config: Box::new(config), errors });
        }
        this.create_surface();
        this.start_display_link();
        this
    }

    fn create_surface(&self) {
        let view = NonNull::from(self).cast();
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
            raw_window_handle: RawWindowHandle::AppKit(AppKitWindowHandle::new(view)),
        };
        // SAFETY: the surface lives in this view's ivars and is dropped in `close`, before the view.
        let surface = match shell::with(|s| unsafe { s.instance.create_surface_unsafe(target) }) {
            Ok(s) => s,
            Err(e) => return log::error!("surface: {e}"),
        };
        log::debug!("surface at {:.0} ms", crate::since_start_ms());
        let ok = shell::with(|s| {
            if s.gpu.is_none() {
                match pollster::block_on(Gpu::with_instance(s.instance.clone(), Some(&surface), SURFACE_FORMAT)) {
                    Ok(g) => s.gpu = Some(std::rc::Rc::new(g)),
                    Err(e) => log::error!("gpu: {e}"),
                }
            }
            s.gpu.is_some()
        });
        log::debug!("gpu ready at {:.0} ms", crate::since_start_ms());
        if ok {
            self.ivars().state.borrow_mut().surface = Some(surface);
        }
    }

    fn start_display_link(&self) {
        // SAFETY: `self` implements onFrame:, taking the CADisplayLink as its argument.
        let link = unsafe { self.displayLinkWithTarget_selector(self, sel!(onFrame:)) };
        // Ask for ProMotion rates; the system clamps to what the display offers.
        link.setPreferredFrameRateRange(CAFrameRateRange { minimum: 60.0, maximum: 120.0, preferred: 120.0 });
        // SAFETY: adding to the main run loop in common modes, so it also fires during live resize.
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        let _ = self.ivars().link.set(link);
    }

    fn pause(&self, paused: bool) {
        if let Some(l) = self.ivars().link.get() {
            l.setPaused(paused);
        }
    }

    /// A worker finished something: look at it on the next frame.
    pub fn wake(&self) {
        self.pause(false);
    }

    fn send_resize(&self) {
        let size = self.bounds().size;
        let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0);
        self.send(Event::Resize { width: size.width as f32, height: size.height as f32, scale: scale as f32 });
    }

    /// The key press for a key-down, or None to let AppKit have it: keys Quire has no name
    /// for, and Command shortcuts the keymap does not use (they belong to the menus).
    /// Pointer moves for Cmd-hover reference peek, once per view.
    fn track_mouse(&self) {
        use objc2_app_kit::{NSTrackingArea, NSTrackingAreaOptions};
        if !self.trackingAreas().is_empty() {
            return;
        }
        let opts = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view owns the area and outlives it; InVisibleRect ignores the rect.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                objc2::AllocAnyThread::alloc(),
                self.bounds(),
                opts,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
    }

    /// Where a mouse event happened, in view px from the top-left corner.
    fn point_of(&self, ev: &NSEvent) -> (f32, f32) {
        let p = self.convertPoint_fromView(ev.locationInWindow(), None);
        (p.x as f32, p.y as f32)
    }

    fn send_hover(&self, in_window: objc2_foundation::NSPoint, flags: objc2_app_kit::NSEventModifierFlags) {
        let p = self.convertPoint_fromView(in_window, None);
        let cmd = flags.contains(objc2_app_kit::NSEventModifierFlags::Command);
        self.send(Event::Hover { at: (p.x as f32, p.y as f32), cmd });
    }

    fn key_press(&self, ev: &NSEvent) -> Option<KeyPress> {
        let f = ev.modifierFlags();
        let mods = Mods {
            ctrl: f.contains(NSEventModifierFlags::Control),
            alt: f.contains(NSEventModifierFlags::Option),
            shift: f.contains(NSEventModifierFlags::Shift),
            cmd: f.contains(NSEventModifierFlags::Command),
        };
        let chars = ev.characters().map(|s| s.to_string()).unwrap_or_default();
        let plain = ev.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default();
        let k = quire_input::from_mac(ev.keyCode(), &chars, &plain, mods)?;
        if mods.cmd {
            let st = self.ivars().state.try_borrow().ok()?;
            let typing = st.app.mode() == quire_core::Mode::Command;
            if typing || !st.app.config.keymap(quire_input::Mode::Normal).starts_with(&k) {
                return None;
            }
        }
        Some(k)
    }

    fn command(&self, name: &str, args: &[&str]) {
        self.send(Event::Command {
            name: name.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            count: None,
        });
    }

    pub fn send(&self, ev: Event) {
        let Ok(mut st) = self.ivars().state.try_borrow_mut() else { return };
        if st.closed {
            return;
        }
        let effects = st.app.handle(ev);
        if let Some(err) = st.app.last_error.take() {
            log::warn!("{err}");
        }
        // AppKit work waits until the state is released: it can call back into this view.
        let mut later = Vec::new();
        for e in effects {
            match e {
                Effect::RequestTiles(tiles) => {
                    st.wanted = tiles.clone();
                    let id = st.id;
                    shell::with(|s| s.want(id, tiles));
                }
                Effect::Redraw => self.ivars().dirty.set(true),
                other => later.push(other),
            }
        }
        let title = st.app.window_title();
        let bg = st.app.config.color("default-bg");
        let buttons = st.app.config.bool("window-buttons-visible");
        let titlebar = st.app.config.bool("window-titlebar-visible");
        let bd = backdrop(&st.app.config);
        let chrome_changed = st.chrome != Some((bg, bd, buttons, titlebar));
        drop(st);
        if let Some(w) = self.window() {
            if w.title().to_string() != title {
                w.setTitle(&objc2_foundation::NSString::from_str(&title));
            }
            // The title bar follows the theme's canvas color.
            if chrome_changed {
                crate::chrome::apply(&w, bg, &bd, buttons, titlebar);
                self.ivars().state.borrow_mut().chrome = Some((bg, bd, buttons, titlebar));
            }
        }
        self.pause(false);
        for e in later {
            match e {
                Effect::WakeAfter(d) => wake_after(d),
                Effect::Quit => NSApplication::sharedApplication(self.mtm()).terminate(None),
                Effect::ToggleFullscreen => {
                    if let Some(w) = self.window() {
                        w.toggleFullScreen(None);
                    }
                }
                Effect::OpenDocument(path) => crate::app::open_path_from(path, self),
                Effect::SourceConfig => crate::config::reload(),
                Effect::ReloadDoc(doc) => {
                    if doc != self.ivars().state.borrow().doc {
                        self.send(Event::Error("only the window's own document can be reloaded".into()));
                    } else {
                        match self.reload_doc() {
                            Ok(()) => self.send(Event::Message("reloaded".into())),
                            Err(e) => self.send(Event::Error(format!("reload failed: {e}"))),
                        }
                    }
                }
                Effect::FindTextBounds { doc, pages } => {
                    let bounds = self.text_bounds(&pages);
                    self.send(Event::TextBounds { doc, bounds });
                }
                Effect::Search { doc, query } => self.search(doc, query),
                Effect::FindLinks { doc, pages } => {
                    let links = self.with_pdf(|pdf| pages.iter().map(|&p| (p, pdf.links(p))).collect());
                    self.send(Event::Links { doc, links: links.unwrap_or_default() });
                }
                Effect::OpenUrl(url) => open_url(&url),
                Effect::FindOutline { doc } => {
                    let items = self.with_pdf(|pdf| pdf.outline()).unwrap_or_default();
                    self.send(Event::Outline { doc, items });
                }
                Effect::OpenDocumentAt { path, at } => crate::app::open_path_at(path, at, self),
                Effect::SaveBookmark(b) => {
                    crate::store::with(|s| s.add_bookmark(&b));
                }
                Effect::DeleteBookmark { name } => {
                    if crate::store::with(|s| s.delete_bookmark(&name)) == Some(false) {
                        self.send(Event::Error(format!("no bookmark named {name}")));
                    }
                }
                Effect::ListBookmarks => {
                    let list = crate::store::with(|s| s.bookmarks()).unwrap_or_default();
                    self.send(Event::Bookmarks(list));
                }
                Effect::ListFiles { dir } => {
                    let recent = crate::store::with(|s| s.recent(50)).unwrap_or_default();
                    let recent = recent.into_iter().filter(|p| p.is_file()).collect();
                    self.send(Event::Files { recent, folder: dir.map(|d| pdfs_in(&d)).unwrap_or_default() });
                }
                Effect::ListDir { dir } => {
                    let (dirs, pdfs) = dir_entries(&dir);
                    self.send(Event::Dir { dir, dirs, pdfs });
                }
                Effect::OpenSplit(path) => match crate::password::unlock_if_locked(self.mtm(), &path) {
                    Ok(true) => match crate::window::read_pages(&path) {
                        Ok(pages) => {
                            let id = shell::with(|s| s.open_doc(path.clone()));
                            self.ivars().state.borrow_mut().split_docs.push(id);
                            self.send(Event::SplitOpened(quire_core::Document { id, path, pages }));
                        }
                        Err(e) => self.send(Event::Error(e)),
                    },
                    Ok(false) => {}
                    Err(e) => self.send(Event::Error(e)),
                },
                Effect::CloseDoc(id) => {
                    self.ivars().state.borrow_mut().split_docs.retain(|d| *d != id);
                    shell::with(|s| s.close_doc(id));
                }
                Effect::FindLines { doc, page } => {
                    let lines = self.with_pdf(|pdf| pdf.lines(page)).unwrap_or_default();
                    self.send(Event::Lines { doc, page, lines });
                }
                Effect::FindChars { doc, page } => {
                    let boxes = self.with_pdf(|pdf| pdf.char_boxes(page)).unwrap_or_default();
                    self.send(Event::Chars { doc, page, boxes });
                }
                Effect::SaveHighlight(h) => {
                    let hash = self.ivars().state.borrow().hash.clone();
                    if let Some(hash) = hash {
                        crate::store::with(|s| s.add_highlight(&hash, &h));
                    }
                }
                Effect::CopyText(text) => copy_to_clipboard(&text),
                Effect::ExportHighlights { path, markdown } => match std::fs::write(&path, markdown) {
                    Ok(()) => self.send(Event::Message(format!("highlights written to {}", path.display()))),
                    Err(e) => self.send(Event::Error(format!("{}: {e}", path.display()))),
                },
                Effect::FindRefs { doc, pages } => {
                    let refs =
                        self.with_pdf(|pdf| pages.iter().map(|&p| (p, pdf.refs(p))).collect()).unwrap_or_default();
                    self.send(Event::Refs { doc, refs });
                }
                Effect::FindImages { doc, pages } => {
                    let images = self
                        .with_pdf(|pdf| pages.iter().map(|&p| (p, pdf.image_rects(p))).collect())
                        .unwrap_or_default();
                    self.send(Event::Images { doc, images });
                }
                Effect::RequestTiles(_) | Effect::Redraw => {}
            }
        }
    }

    /// Search on a background thread with its own PDFKit document, outward from the page in
    /// view. Matches come back to this window on the main thread as they are found. A newer
    /// search stops this one.
    fn search(&self, doc: quire_core::DocId, query: String) {
        let (canvas, path, (from, backward), latest) = {
            let st = self.ivars().state.borrow();
            (st.id, st.path.clone(), st.app.search_start(), st.search_generation.clone())
        };
        let mine = latest.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            objc2::rc::autoreleasepool(|_| {
                let started = Instant::now();
                let send = |hits: Vec<(u32, quire_core::RectF)>, done: bool| {
                    let (query, latest) = (query.clone(), latest.clone());
                    dispatch2::DispatchQueue::main().exec_async(move || {
                        // Checked here too: an older search for the same words must not add
                        // its matches to the newer one.
                        if latest.load(Ordering::SeqCst) != mine {
                            return;
                        }
                        if let Some(view) = shell::with(|s| s.canvas(canvas)) {
                            view.send(if done {
                                Event::SearchResults { doc, query, hits }
                            } else {
                                Event::SearchPartial { doc, query, hits }
                            });
                        }
                    });
                };
                let mut batch = vec![];
                let mut sent: Option<Instant> = None;
                let mut count = 0;
                match quire_pdf::PdfDoc::open(&path) {
                    Ok(d) => d.find_each(&query, from, backward, &mut |page, rect| {
                        batch.push((page, rect));
                        count += 1;
                        // The first match at once, then in batches so redraws stay few.
                        if sent.is_none_or(|t| t.elapsed() >= SEARCH_BATCH) {
                            if sent.is_none() {
                                log::debug!("search {query:?}: first match in {:.0} ms", ms_since(started));
                            }
                            send(std::mem::take(&mut batch), false);
                            sent = Some(Instant::now());
                        }
                        latest.load(Ordering::SeqCst) == mine
                    }),
                    Err(e) => log::error!("search: {e}"),
                }
                log::debug!("search {query:?}: {count} matches in {:.0} ms", ms_since(started));
                send(batch, true);
            });
        });
    }

    /// Run `f` on this window's main-thread PDFKit document, opened on first use. None when
    /// the file no longer opens.
    fn with_pdf<R>(&self, f: impl FnOnce(&quire_pdf::PdfDoc) -> R) -> Option<R> {
        let mut st = self.ivars().state.borrow_mut();
        if st.pdf.is_none() {
            st.pdf = quire_pdf::PdfDoc::open(&st.path).ok();
        }
        st.pdf.as_ref().map(f)
    }

    /// Measure the text on `pages` with PDFKit. A file that no longer opens has no text.
    fn text_bounds(&self, pages: &[u32]) -> Vec<(u32, Option<quire_core::RectF>)> {
        let found = self.with_pdf(|pdf| pages.iter().map(|&p| (p, pdf.text_bounds(p))).collect());
        found.unwrap_or_else(|| pages.iter().map(|&p| (p, None)).collect())
    }

    fn frame(&self, timestamp: f64) {
        let started = Instant::now();
        let (uploaded, more) = shell::with(|s| s.drain());
        if uploaded > 0 {
            self.ivars().dirty.set(true);
        }
        let events = {
            let mut st = self.ivars().state.borrow_mut();
            let st = &mut *st;
            st.bench.as_mut().map(|b| b.events(timestamp, &st.app)).unwrap_or_default()
        };
        for ev in events {
            self.send(ev);
        }
        let bench_running = self.ivars().state.borrow().bench.is_some();
        let mut blank = false;
        if self.ivars().dirty.replace(false) || bench_running {
            blank = self.draw();
            if !blank && !self.ivars().first_page_logged.replace(true) {
                log::info!("first page on screen {:.0} ms after launch", crate::since_start_ms());
            }
        }
        if bench_running {
            let cache_mb = shell::with(|s| s.cache.bytes()) as f64 / (1 << 20) as f64;
            let mut st = self.ivars().state.borrow_mut();
            let Some(b) = st.bench.as_mut() else { return };
            // CPU work only: the wait for a free drawable is vsync, not work.
            let work = started.elapsed().as_secs_f64() - self.ivars().acquire_wait.replace(0.0);
            let finished = b.record(timestamp, work, blank, cache_mb);
            if finished {
                if let Some(b) = st.bench.take() {
                    b.finish(cache_mb);
                }
                drop(st);
                std::process::exit(0);
            }
            return;
        }
        let idle = shell::with(|s| s.idle());
        if !more && idle && !self.ivars().dirty.get() {
            self.pause(true);
        }
    }

    /// Draw one frame. Returns whether any visible page had nothing on it but a background.
    fn draw(&self) -> bool {
        let mut st = self.ivars().state.borrow_mut();
        if st.surface.is_none() || st.closed {
            return false;
        }
        let frame = st.app.frame();
        let px = ((frame.viewport.0 * frame.scale).round() as u32, (frame.viewport.1 * frame.scale).round() as u32);
        if px.0 == 0 || px.1 == 0 {
            return false;
        }
        let Some(gpu) = shell::with(|s| s.gpu.clone()) else { return false };
        let bd = backdrop(&st.app.config);
        if st.configured != (px.0, px.1, bd.translucent) {
            let surface = st.surface.as_ref().expect("surface");
            let Some(mut config) = surface.get_default_config(&gpu.adapter, px.0, px.1) else { return false };
            config.format = SURFACE_FORMAT;
            config.present_mode = wgpu::PresentMode::Fifo;
            // Premultiplied lets the layer be see-through where the canvas clears to nothing.
            config.alpha_mode =
                if bd.translucent { wgpu::CompositeAlphaMode::PreMultiplied } else { wgpu::CompositeAlphaMode::Opaque };
            surface.configure(&gpu.device, &config);
            st.configured = (px.0, px.1, bd.translucent);
        }
        let waited = Instant::now();
        let acquired = st.surface.as_ref().expect("surface").get_current_texture();
        self.ivars().acquire_wait.set(waited.elapsed().as_secs_f64());
        let surface_tex = match acquired {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            other => {
                log::warn!("skipping frame: {other:?}");
                st.configured = (0, 0, false);
                self.ivars().dirty.set(true);
                return false;
            }
        };
        let view = surface_tex.texture.create_view(&Default::default());
        let rc = recolor_settings(&st.app.config);
        // Paper is as see-through as the window; ink and photos stay solid.
        gpu.set_recolor(&rc.uniforms().with_paper_alpha(bd.paper));
        // Blank page backgrounds are paper: recolored paper when recoloring.
        let paper = match rc.mode {
            Mode::Off => [1.0, 1.0, 1.0, bd.paper],
            _ => [rc.light[0], rc.light[1], rc.light[2], bd.paper],
        };
        let (over, text) = self.ui(&mut st, &frame, &gpu);
        let text_quads: Vec<TextQuad> =
            text.iter().map(|(t, dest, color)| TextQuad { texture: t, dest: *dest, color: *color }).collect();
        let (missing, blank) = shell::with(|s| {
            let c = compose(&frame, &s.cache);
            for (k, _) in &c.tiles {
                s.cache.get(k); // mark recently used
            }
            let under: Vec<_> = c.pages.iter().map(|r| (*r, paper)).collect();
            let tiles: Vec<_> = c
                .placed
                .iter()
                .filter_map(|t| {
                    s.cache.peek(&t.key).map(|texture| PageQuad {
                        texture,
                        dest: t.dest,
                        rotation: t.rotation,
                        clip: Some(t.clip),
                        recolor: t.recolor,
                    })
                })
                .collect();
            let scene = Scene { under: &under, tiles: &tiles, over: &over, text: &text_quads };
            gpu.draw(&view, (px.0 as f32, px.1 as f32), bd.clear, &scene);
            (c.missing, c.blank_pages > 0)
        });
        gpu.queue.present(surface_tex);
        // Tiles evicted while still wanted: ask again once the workers are idle.
        if !missing.is_empty() && shell::with(|s| s.scheduler.backlog() == (0, 0)) {
            let (id, wanted) = (st.id, st.wanted.clone());
            shell::with(|s| s.want(id, wanted));
        }
        blank
    }

    /// The frame's UI items as device-px rects and text quads.
    #[allow(clippy::type_complexity)]
    fn ui(
        &self,
        st: &mut CanvasState,
        frame: &quire_core::Frame,
        gpu: &Gpu,
    ) -> (Vec<(RectF, [f32; 4])>, Vec<(std::rc::Rc<quire_gpu::PageTexture>, RectF, [f32; 4])>) {
        let s = frame.scale;
        let raster = st.text.get_or_insert_with(|| TextRaster::new(st.app.config.str("font")));
        raster.set_font(st.app.config.str("font"));
        let mut rects = Vec::new();
        let mut text = Vec::new();
        for item in &frame.ui {
            match item {
                Item::Rect { rect, color } => rects.push((device(*rect, s), linear(*color))),
                Item::Text { x, y, h, text: t, color, align } => {
                    let Some((tex, (w, th))) = raster.run(gpu, t, s, *h) else { continue };
                    let left = match align {
                        Align::Left => *x,
                        Align::Right => *x - raster.width(t),
                    };
                    let dest = device([left, *y + (*h - th) / 2.0, w, th], s);
                    // Keep the texture's exact pixel size so glyphs are not resampled.
                    let dest = RectF { w: tex.size.0 as f32, h: tex.size.1 as f32, ..dest };
                    text.push((tex, dest, linear(*color)));
                }
                Item::Caret { x, y, h, before, color } => {
                    let cx = *x + raster.width(before);
                    let ch = (*h * 0.7).round();
                    rects.push((device([cx, *y + (*h - ch) / 2.0, 1.0 / s * 2.0, ch], s), linear(*color)));
                }
            }
        }
        raster.end_frame();
        (rects, text)
    }

    /// The PDF changed on disk: read it again under a new id, keep the view's place, and let
    /// the old document's tiles go.
    pub fn reload_doc(&self) -> Result<(), String> {
        let path = self.ivars().state.borrow().path.clone();
        let pages = crate::window::read_pages(&path)?;
        let new = shell::with(|s| s.open_doc(path.clone()));
        let old = {
            let mut st = self.ivars().state.borrow_mut();
            st.pdf = None;
            std::mem::replace(&mut st.doc, new)
        };
        self.send(Event::DocReloaded { old, doc: quire_core::Document { id: new, path, pages } });
        shell::with(|s| s.close_doc(old));
        // Highlights belong to the file's content: a rebuilt file brings its own.
        self.load_highlights();
        Ok(())
    }

    /// Hash the file and send its saved highlights.
    fn load_highlights(&self) {
        let (path, doc) = {
            let st = self.ivars().state.borrow();
            (st.path.clone(), st.doc)
        };
        let hash = match std::fs::read(&path) {
            Ok(bytes) => {
                use sha2::Digest;
                sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>()
            }
            Err(e) => return log::warn!("cannot hash {}: {e}", path.display()),
        };
        let list = crate::store::with(|s| s.highlights(&hash)).unwrap_or_default();
        self.ivars().state.borrow_mut().hash = Some(hash);
        if !list.is_empty() {
            self.send(Event::Highlights { doc, list });
        }
    }

    /// Remember this document's place, zoom and marks.
    pub fn save_state(&self) {
        let Some((path, state)) = self.ivars().state.borrow().app.doc_state() else { return };
        crate::store::with(|s| s.save_state(&path, &state, crate::store::now()));
    }

    /// Go to `pos` (a bookmark) instead of the saved place, keeping the saved zoom.
    pub fn restore_at(&self, pos: quire_core::Pos) {
        let Some((_, mut state)) = self.ivars().state.borrow().app.doc_state() else { return };
        state.pos = pos;
        self.send(Event::RestoreState(state));
    }

    /// The window is closing: stop drawing, release the surface and the document's tiles.
    pub fn close(&self) {
        self.save_state();
        if let Some(l) = self.ivars().link.get() {
            l.invalidate();
        }
        let mut st = self.ivars().state.borrow_mut();
        st.closed = true;
        st.surface = None;
        st.watcher = None;
        let (id, doc) = (st.id, st.doc);
        let split_docs = std::mem::take(&mut st.split_docs);
        drop(st);
        shell::with(|s| {
            for d in split_docs {
                s.close_doc(d);
            }
            s.close(id, doc)
        });
    }
}

/// Open a web link in the default browser. Only web and mail links: a PDF can name any URL
/// scheme, and a reader should not launch arbitrary handlers.
fn open_url(url: &str) {
    let allowed = ["http://", "https://", "mailto:"];
    if !allowed.iter().any(|p| url.to_ascii_lowercase().starts_with(p)) {
        log::warn!("not opening link with an unexpected scheme: {url}");
        return;
    }
    let Some(u) = objc2_foundation::NSURL::URLWithString(&objc2_foundation::NSString::from_str(url)) else {
        return log::warn!("bad link: {url}");
    };
    objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&u);
}

/// The PDFs directly in `dir`, by name.
fn pdfs_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    dir_entries(dir).1
}

/// The subfolders and PDFs in `dir`, each sorted by name. Nothing when it can't be read.
fn dir_entries(dir: &std::path::Path) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return (vec![], vec![]) };
    let (mut dirs, mut pdfs) = (vec![], vec![]);
    for p in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        if p.is_dir() {
            dirs.push(p);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) && p.is_file() {
            pdfs.push(p);
        }
    }
    dirs.sort();
    pdfs.sort();
    (dirs, pdfs)
}
