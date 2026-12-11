//! Worker threads. Each worker builds its own `Renderer` on its own thread, because PDFKit
//! documents are `!Send`; only plain data (keys, paths, pixel buffers) crosses threads.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::Receiver;
use quire_core::{DocId, TileKey};

/// A rendered tile: tightly packed RGBA, row 0 at the top.
#[derive(Debug)]
pub struct Tile {
    pub key: TileKey,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
pub enum Done {
    Tile(Tile),
    Error { key: Option<TileKey>, msg: String },
}

/// What a worker uses to render. The real one wraps PDFKit; tests use a fake.
pub trait Renderer {
    fn open(&mut self, doc: DocId, path: &Path) -> Result<(), String>;
    fn close(&mut self, doc: DocId);
    fn render(&mut self, key: TileKey) -> Result<Tile, String>;
}

pub type RendererFactory = Arc<dyn Fn() -> Box<dyn Renderer> + Send + Sync>;
pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Scheduler {
    pub done: Receiver<Done>,
}

impl Scheduler {
    /// Start `workers` threads; `wake` is called after every finished job so the main thread
    /// can drain `done`.
    pub fn new(workers: usize, factory: RendererFactory, wake: Wake) -> Self {
        let _ = (workers, factory, wake);
        let (_tx, done) = crossbeam_channel::unbounded();
        Self { done }
    }

    /// Every worker opens its own copy of the document.
    pub fn open(&self, doc: DocId, path: PathBuf) {
        let _ = (doc, path);
    }

    pub fn close(&self, doc: DocId) {
        let _ = doc;
    }

    /// Replace the wanted tiles, most important first.
    pub fn want(&self, tiles: Vec<TileKey>) {
        let _ = tiles;
    }

    /// Tiles queued and in flight, for stats.
    pub fn backlog(&self) -> (usize, usize) {
        (0, 0)
    }
}
