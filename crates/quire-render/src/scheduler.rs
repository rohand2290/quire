//! Worker threads. Each worker builds its own `Renderer` on its own thread, because PDFKit
//! documents are `!Send`; only plain data (keys, paths, pixel buffers) crosses threads.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use parking_lot::{Condvar, Mutex};
use quire_core::{DocId, TileKey};

use crate::Queue;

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

enum Ctl {
    Open(DocId, PathBuf),
    Close(DocId),
}

#[derive(Default)]
struct Shared {
    queue: Queue,
    /// Per-worker lifecycle messages, handled before any tile.
    ctl: Vec<VecDeque<Ctl>>,
    shutdown: bool,
}

struct Inner {
    state: Mutex<Shared>,
    work: Condvar,
}

pub struct Scheduler {
    inner: Arc<Inner>,
    /// Finished jobs. Read through `try_recv`, which marks tiles received.
    done: Receiver<Done>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Scheduler {
    /// Start `workers` threads; `wake` is called after every finished job so the main thread
    /// can drain `done`.
    pub fn new(workers: usize, factory: RendererFactory, wake: Wake) -> Self {
        let workers = workers.max(1);
        let inner = Arc::new(Inner {
            state: Mutex::new(Shared { ctl: (0..workers).map(|_| VecDeque::new()).collect(), ..Default::default() }),
            work: Condvar::new(),
        });
        let (tx, done) = crossbeam_channel::unbounded();
        let threads = (0..workers)
            .map(|n| {
                let (inner, tx, factory, wake) = (inner.clone(), tx.clone(), factory.clone(), wake.clone());
                std::thread::Builder::new()
                    .name(format!("render-{n}"))
                    .spawn(move || worker_loop(n, &inner, &tx, factory(), &*wake))
                    .expect("spawn render worker")
            })
            .collect();
        Self { inner, done, threads }
    }

    fn broadcast(&self, make: impl Fn() -> Ctl) {
        let mut st = self.inner.state.lock();
        for q in &mut st.ctl {
            q.push_back(make());
        }
        self.inner.work.notify_all();
    }

    /// Every worker opens its own copy of the document.
    pub fn open(&self, doc: DocId, path: PathBuf) {
        self.broadcast(|| Ctl::Open(doc, path.clone()));
    }

    pub fn close(&self, doc: DocId) {
        self.broadcast(|| Ctl::Close(doc));
    }

    /// Replace the wanted tiles, most important first.
    pub fn want(&self, tiles: Vec<TileKey>) {
        self.inner.state.lock().queue.want(tiles);
        self.inner.work.notify_all();
    }

    /// The next finished job, if one is waiting. Finished tiles the latest `want` no longer
    /// lists are dropped here, so they cost no upload.
    pub fn try_recv(&self) -> Option<Done> {
        loop {
            let done = self.done.try_recv().ok()?;
            if let Some(d) = self.receive(done) {
                return Some(d);
            }
        }
    }

    /// The next finished job, waiting up to `timeout` for one.
    pub fn recv_timeout(&self, timeout: std::time::Duration) -> Option<Done> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let done = self.done.recv_deadline(deadline).ok()?;
            if let Some(d) = self.receive(done) {
                return Some(d);
            }
        }
    }

    /// A job came out of the channel: its tile is no longer in flight, so a later `want` may
    /// queue it again. None for a tile nobody wants now.
    fn receive(&self, done: Done) -> Option<Done> {
        let key = match &done {
            Done::Tile(t) => t.key,
            Done::Error { key: Some(k), .. } => {
                let _ = self.inner.state.lock().queue.finish(k);
                return Some(done);
            }
            Done::Error { key: None, .. } => return Some(done),
        };
        self.inner.state.lock().queue.finish(&key).then_some(done)
    }

    /// Finished jobs waiting to be received.
    pub fn has_results(&self) -> bool {
        !self.done.is_empty()
    }

    /// Tiles queued and in flight, for stats.
    pub fn backlog(&self) -> (usize, usize) {
        let st = self.inner.state.lock();
        (st.queue.pending(), st.queue.in_flight())
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.inner.state.lock().shutdown = true;
        self.inner.work.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

enum Job {
    Ctl(Ctl),
    Tile(TileKey),
}

fn worker_loop(
    n: usize,
    inner: &Inner,
    tx: &Sender<Done>,
    mut renderer: Box<dyn Renderer>,
    wake: &(dyn Fn() + Send + Sync),
) {
    loop {
        let job = {
            let mut st = inner.state.lock();
            loop {
                if st.shutdown {
                    return;
                }
                if let Some(c) = st.ctl[n].pop_front() {
                    break Job::Ctl(c);
                }
                if let Some(k) = st.queue.take() {
                    break Job::Tile(k);
                }
                inner.work.wait(&mut st);
            }
        };
        match job {
            Job::Ctl(Ctl::Open(doc, path)) => {
                if let Err(msg) = renderer.open(doc, &path) {
                    // Every worker fails the same way; report it once.
                    if n == 0 {
                        let _ = tx.send(Done::Error { key: None, msg: format!("{}: {msg}", path.display()) });
                        wake();
                    }
                }
            }
            Job::Ctl(Ctl::Close(doc)) => renderer.close(doc),
            Job::Tile(key) => {
                let result = match renderer.render(key) {
                    Ok(tile) => Done::Tile(tile),
                    Err(msg) => Done::Error { key: Some(key), msg },
                };
                // The key stays in flight until the main thread receives the result, so a
                // wanted list sent meanwhile does not queue it again.
                let _ = tx.send(result);
                wake();
            }
        }
    }
}
