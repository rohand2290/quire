//! Scheduler tests with a fake renderer that records every call.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Condvar, Mutex};
use quire_core::{DocId, TileKey};
use quire_render::{Done, Renderer, Scheduler, Tile};

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Open(DocId, String),
    Close(DocId),
    Render(TileKey),
}

struct Fake {
    log: Arc<Mutex<Vec<Call>>>,
    open: HashMap<DocId, ()>,
    delay: Duration,
    gate: Option<Arc<Gate>>,
}

/// Holds page 0's render after it starts, until the test opens the gate, so a test can act
/// while a tile is in flight without guessing how long that takes.
#[derive(Default)]
struct Gate {
    /// (page 0 started, gate open)
    state: Mutex<(bool, bool)>,
    cv: Condvar,
}

impl Gate {
    fn hold(&self) {
        let mut st = self.state.lock();
        st.0 = true;
        self.cv.notify_all();
        while !st.1 {
            self.cv.wait(&mut st);
        }
    }

    fn wait_started(&self) {
        let mut st = self.state.lock();
        while !st.0 {
            assert!(!self.cv.wait_for(&mut st, Duration::from_secs(5)).timed_out(), "page 0 never started");
        }
    }

    fn open(&self) {
        self.state.lock().1 = true;
        self.cv.notify_all();
    }
}

impl Renderer for Fake {
    fn open(&mut self, doc: DocId, path: &Path) -> Result<(), String> {
        self.log.lock().push(Call::Open(doc, path.display().to_string()));
        if path.ends_with("broken.pdf") {
            return Err("cannot open".into());
        }
        self.open.insert(doc, ());
        Ok(())
    }
    fn close(&mut self, doc: DocId) {
        self.log.lock().push(Call::Close(doc));
        self.open.remove(&doc);
    }
    fn render(&mut self, key: TileKey) -> Result<Tile, String> {
        if !self.open.contains_key(&key.doc) {
            return Err(format!("doc {} not open", key.doc));
        }
        if let Some(g) = self.gate.as_ref().filter(|_| key.page == 0) {
            g.hold();
        }
        std::thread::sleep(self.delay);
        self.log.lock().push(Call::Render(key));
        Ok(Tile { key, w: 1, h: 1, rgba: vec![key.page as u8, 0, 0, 255] })
    }
}

fn scheduler(workers: usize, delay_ms: u64) -> (Scheduler, Arc<Mutex<Vec<Call>>>) {
    scheduler_with(workers, delay_ms, None)
}

fn scheduler_with(workers: usize, delay_ms: u64, gate: Option<Arc<Gate>>) -> (Scheduler, Arc<Mutex<Vec<Call>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    let factory = Arc::new(move || {
        Box::new(Fake {
            log: l.clone(),
            open: HashMap::new(),
            delay: Duration::from_millis(delay_ms),
            gate: gate.clone(),
        }) as Box<dyn Renderer>
    });
    (Scheduler::new(workers, factory, Arc::new(|| {})), log)
}

fn k(doc: DocId, page: u32) -> TileKey {
    TileKey { doc, page, scale_milli: 1000, col: 0, row: 0 }
}

fn collect(s: &Scheduler, n: usize) -> Vec<Done> {
    (0..n).map(|_| s.recv_timeout(Duration::from_secs(5)).expect("result within 5 s")).collect()
}

#[test]
fn every_worker_opens_its_own_copy() {
    let (s, log) = scheduler(3, 0);
    s.open(1, "/tmp/a.pdf".into());
    s.want(vec![k(1, 0)]);
    collect(&s, 1);
    std::thread::sleep(Duration::from_millis(50));
    let opens = log.lock().iter().filter(|c| matches!(c, Call::Open(1, _))).count();
    assert_eq!(opens, 3);
}

#[test]
fn renders_wanted_tiles_exactly_once_and_returns_pixels() {
    let (s, log) = scheduler(3, 1);
    s.open(1, "/tmp/a.pdf".into());
    let keys: Vec<_> = (0..20).map(|p| k(1, p)).collect();
    s.want(keys.clone());
    let done = collect(&s, 20);
    let mut got: Vec<_> = done
        .iter()
        .map(|d| match d {
            Done::Tile(t) => {
                assert_eq!(t.rgba[0], t.key.page as u8);
                t.key
            }
            Done::Error { msg, .. } => panic!("{msg}"),
        })
        .collect();
    got.sort_by_key(|k| k.page);
    assert_eq!(got, keys);
    std::thread::sleep(Duration::from_millis(50));
    assert!(s.try_recv().is_none(), "no extra results");
    let renders = log.lock().iter().filter(|c| matches!(c, Call::Render(_))).count();
    assert_eq!(renders, 20, "no duplicate work");
}

#[test]
fn a_single_worker_renders_in_priority_order() {
    let (s, log) = scheduler(1, 0);
    s.open(1, "/tmp/a.pdf".into());
    s.want(vec![k(1, 5), k(1, 2), k(1, 9)]);
    collect(&s, 3);
    let order: Vec<_> = log
        .lock()
        .iter()
        .filter_map(|c| match c {
            Call::Render(k) => Some(k.page),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![5, 2, 9]);
}

#[test]
fn replacing_the_wanted_set_cancels_queued_tiles() {
    let gate = Arc::new(Gate::default());
    let (s, log) = scheduler_with(1, 0, Some(gate.clone()));
    s.open(1, "/tmp/a.pdf".into());
    s.want((0..10).map(|p| k(1, p)).collect());
    gate.wait_started(); // the worker is busy with page 0, and stays so until the gate opens
    s.want(vec![k(1, 42)]);
    gate.open();
    // Page 0 was already being rendered; it is dropped on receipt, as nobody wants it now.
    let done = collect(&s, 1);
    std::thread::sleep(Duration::from_millis(100));
    assert!(s.try_recv().is_none());
    let pages: Vec<_> = done
        .iter()
        .filter_map(|d| match d {
            Done::Tile(t) => Some(t.key.page),
            _ => None,
        })
        .collect();
    assert_eq!(pages, vec![42]);
    assert_eq!(log.lock().iter().filter(|c| matches!(c, Call::Render(_))).count(), 2);
}

#[test]
fn open_failure_and_unknown_documents_are_errors_not_panics() {
    let (s, _log) = scheduler(1, 0);
    s.open(1, "/tmp/broken.pdf".into());
    let done = collect(&s, 1);
    assert!(matches!(&done[0], Done::Error { key: None, .. }));
    s.want(vec![k(1, 0)]);
    let done = collect(&s, 1);
    assert!(matches!(&done[0], Done::Error { key: Some(_), .. }));
}

#[test]
fn close_is_delivered_to_every_worker() {
    let (s, log) = scheduler(2, 0);
    s.open(1, "/tmp/a.pdf".into());
    s.close(1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(log.lock().iter().filter(|c| matches!(c, Call::Close(1))).count(), 2);
}

#[test]
fn wake_is_called_after_each_result() {
    let count = Arc::new(Mutex::new(0));
    let c = count.clone();
    let log = Arc::new(Mutex::new(Vec::new()));
    let factory = Arc::new(move || {
        Box::new(Fake { log: log.clone(), open: HashMap::new(), delay: Duration::ZERO, gate: None })
            as Box<dyn Renderer>
    });
    let s = Scheduler::new(1, factory, Arc::new(move || *c.lock() += 1));
    s.open(1, "/tmp/a.pdf".into());
    s.want(vec![k(1, 0), k(1, 1)]);
    collect(&s, 2);
    std::thread::sleep(Duration::from_millis(20));
    assert!(*count.lock() >= 2);
}

/// Wait until the fake has rendered `n` tiles, then a little longer so the result is sent.
fn wait_for_renders(log: &Mutex<Vec<Call>>, n: usize) {
    let start = std::time::Instant::now();
    while log.lock().iter().filter(|c| matches!(c, Call::Render(_))).count() < n {
        assert!(start.elapsed() < Duration::from_secs(5), "{n} renders within 5 s");
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(20));
}

#[test]
fn a_finished_tile_is_not_rendered_again_before_the_main_thread_receives_it() {
    // A pinch re-sends the wanted list every frame, while finished tiles wait for upload.
    let (s, log) = scheduler(2, 0);
    s.open(1, "/tmp/a.pdf".into());
    s.want(vec![k(1, 0)]);
    wait_for_renders(&log, 1);
    for _ in 0..5 {
        s.want(vec![k(1, 0)]);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(50));
    let renders = log.lock().iter().filter(|c| matches!(c, Call::Render(_))).count();
    assert_eq!(renders, 1, "rendered once, however often it is asked for");
    assert_eq!(s.backlog(), (0, 1), "an unreceived tile still counts as in flight");
    assert!(matches!(s.try_recv(), Some(Done::Tile(t)) if t.key == k(1, 0)));
    assert!(s.try_recv().is_none(), "one copy only");
    assert_eq!(s.backlog(), (0, 0));
}

#[test]
fn finished_tiles_no_longer_wanted_are_dropped_on_receipt() {
    let (s, log) = scheduler(1, 0);
    s.open(1, "/tmp/a.pdf".into());
    s.want(vec![k(1, 0), k(1, 1)]);
    wait_for_renders(&log, 2);
    s.want(vec![k(1, 1), k(1, 2)]); // zoomed on: page 0 is not wanted any more
    let got: Vec<_> = collect(&s, 2)
        .into_iter()
        .map(|d| match d {
            Done::Tile(t) => t.key.page,
            Done::Error { msg, .. } => panic!("{msg}"),
        })
        .collect();
    assert_eq!(got, vec![1, 2]);
    assert!(s.try_recv().is_none());
    assert_eq!(s.backlog(), (0, 0));
}
