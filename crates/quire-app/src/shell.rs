//! Main-thread state shared by every window: the GPU, the render workers and the tile cache.
//!
//! Workers wake the main thread through the main dispatch queue; the wake-up only unpauses
//! display links, and each canvas drains finished tiles at the start of its next frame.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::{Retained, Weak};
use quire_core::{DocId, TileKey};
use quire_gpu::{Gpu, PageTexture};
use quire_render::pdf::PdfRenderer;
use quire_render::{Done, Renderer, Scheduler, TileCache};

use crate::canvas::CanvasView;

pub const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
/// Stop uploading finished tiles after this long in one frame (at least one tile always goes),
/// so a burst of fast renders cannot push a frame past its deadline.
const UPLOAD_BUDGET: std::time::Duration = std::time::Duration::from_micros(2000);

static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

pub struct Shell {
    pub instance: wgpu::Instance,
    pub gpu: Option<Rc<Gpu>>,
    pub scheduler: Scheduler,
    pub cache: TileCache<PageTexture>,
    /// Wanted tiles per canvas; merged with the frontmost window first.
    wanted: Vec<(usize, Vec<TileKey>)>,
    canvases: Vec<(usize, Weak<CanvasView>)>,
    open_docs: Vec<DocId>,
    next_doc: DocId,
    next_canvas: usize,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
}

/// Run `f` with the shell, creating it on first use. Never call AppKit inside `f`: AppKit may
/// call back into a view that needs the shell again.
pub fn with<R>(f: impl FnOnce(&mut Shell) -> R) -> R {
    SHELL.with(|cell| {
        let mut slot = cell.borrow_mut();
        let shell = slot.get_or_insert_with(Shell::new);
        f(shell)
    })
}

/// Called from worker threads after each finished job.
fn wake_from_worker() {
    if !WAKE_PENDING.swap(true, Ordering::AcqRel) {
        dispatch2::DispatchQueue::main().exec_async(|| {
            WAKE_PENDING.store(false, Ordering::Release);
            let views: Vec<Retained<CanvasView>> = with(|s| s.live_canvases());
            for v in views {
                v.wake();
            }
        });
    }
}

impl Shell {
    fn new() -> Self {
        let factory = Arc::new(|| Box::new(PdfRenderer::default()) as Box<dyn Renderer>);
        // `render-threads` and `cache-size` apply at launch; QUIRE_RENDER_THREADS overrides.
        let (config, _) = crate::config::current();
        let workers = std::env::var("QUIRE_RENDER_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(config.int("render-threads").max(1) as usize);
        let cache_bytes = (config.int("cache-size").max(64) as usize) << 20;
        Self {
            instance: quire_gpu::new_instance(),
            gpu: None,
            scheduler: Scheduler::new(workers, factory, Arc::new(wake_from_worker)),
            cache: TileCache::new(cache_bytes),
            wanted: Vec::new(),
            canvases: Vec::new(),
            open_docs: Vec::new(),
            next_doc: 1,
            next_canvas: 1,
        }
    }

    pub fn register(&mut self, view: &CanvasView) -> usize {
        let id = self.next_canvas;
        self.next_canvas += 1;
        self.canvases.push((id, Weak::from(view)));
        id
    }

    pub fn live_canvases(&mut self) -> Vec<Retained<CanvasView>> {
        self.canvases.retain(|(_, w)| w.load().is_some());
        self.canvases.iter().filter_map(|(_, w)| w.load()).collect()
    }

    pub fn canvas(&mut self, id: usize) -> Option<Retained<CanvasView>> {
        self.canvases.iter().find(|(c, _)| *c == id).and_then(|(_, w)| w.load())
    }

    /// Forget a document's render state and tiles (after a reload replaced it).
    pub fn close_doc(&mut self, doc: DocId) {
        self.open_docs.retain(|d| *d != doc);
        self.scheduler.close(doc);
        self.cache.remove_doc(doc);
    }

    pub fn open_doc(&mut self, path: std::path::PathBuf) -> DocId {
        let id = self.next_doc;
        self.next_doc += 1;
        self.open_docs.push(id);
        self.scheduler.open(id, path);
        id
    }

    pub fn close(&mut self, canvas: usize, doc: DocId) {
        self.open_docs.retain(|d| *d != doc);
        self.scheduler.close(doc);
        self.cache.remove_doc(doc);
        self.canvases.retain(|(id, _)| *id != canvas);
        self.wanted.retain(|(id, _)| *id != canvas);
        self.push_wanted();
    }

    /// Replace one canvas's wanted tiles (cached ones are skipped) and refill the queue,
    /// with `canvas` first.
    pub fn want(&mut self, canvas: usize, tiles: Vec<TileKey>) {
        let tiles: Vec<_> = tiles.into_iter().filter(|k| !self.cache.contains(k)).collect();
        self.wanted.retain(|(id, _)| *id != canvas);
        self.wanted.insert(0, (canvas, tiles));
        self.push_wanted();
    }

    fn push_wanted(&self) {
        let all = self.wanted.iter().flat_map(|(_, t)| t.iter().copied()).collect();
        self.scheduler.want(all);
    }

    /// Upload finished tiles, up to the per-frame budget. Returns (tiles uploaded, more waiting).
    pub fn drain(&mut self) -> (usize, bool) {
        let Some(gpu) = self.gpu.clone() else { return (0, false) };
        let started = std::time::Instant::now();
        let mut n = 0;
        while n == 0 || started.elapsed() < UPLOAD_BUDGET {
            match self.scheduler.done.try_recv() {
                Ok(Done::Tile(t)) => {
                    if !self.open_docs.contains(&t.key.doc) {
                        continue;
                    }
                    if self.cache.is_empty() {
                        log::debug!("first tile {:?} uploaded at {:.0} ms", t.key, crate::since_start_ms());
                    }
                    let tex = PageTexture::upload(&gpu, t.w, t.h, &t.rgba);
                    n += 1;
                    let size = tex.bytes();
                    self.cache.insert(t.key, tex, size);
                }
                Ok(Done::Error { key, msg }) => log::error!("render {key:?}: {msg}"),
                Err(_) => return (n, false),
            }
        }
        (n, !self.scheduler.done.is_empty())
    }

    /// No queued or in-flight work for anyone.
    pub fn idle(&self) -> bool {
        self.scheduler.backlog() == (0, 0) && self.scheduler.done.is_empty()
    }
}
