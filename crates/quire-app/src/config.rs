//! The user's quirerc: loaded at launch, watched with `notify`, and re-read when it or any
//! file it includes changes (or on `:source`). Every window gets the new config.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use quire_config::{Config, Loaded};
use quire_core::Event;

use crate::shell;

/// Editors write a file in several steps; wait for them to finish before reading.
const SETTLE: Duration = Duration::from_millis(100);

static RELOAD_PENDING: AtomicBool = AtomicBool::new(false);

struct State {
    config: Config,
    errors: Vec<String>,
    files: Vec<PathBuf>,
    watcher: Option<RecommendedWatcher>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn rc_path() -> Option<PathBuf> {
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    Some(quire_config::rc_path(&home()?, xdg.as_deref()))
}

fn read() -> Loaded {
    match rc_path() {
        Some(rc) => quire_config::load(&rc, home().as_deref()),
        None => Loaded { config: Config::default(), errors: vec![], files: vec![] },
    }
}

/// The current config and its errors, loading and starting the watcher on first use.
pub fn current() -> (Config, Vec<String>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.get_or_insert_with(|| {
            let started = Instant::now();
            let l = read();
            for e in &l.errors {
                log::warn!("{e}");
            }
            log::debug!("rc read in {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
            let mut st = State { config: l.config, errors: l.errors, files: l.files, watcher: None };
            watch(&mut st);
            st
        });
        (st.config.clone(), st.errors.clone())
    })
}

/// Watch the directories holding the rc and its includes: editors often replace a file
/// instead of writing it in place, which a watch on the file itself would miss.
fn watch(st: &mut State) {
    let files = st.files.clone();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        // A created parent directory counts too: the rc may be next.
        if ev.paths.iter().any(|p| files.iter().any(|f| same_file(p, f) || f.starts_with(p))) {
            schedule_reload();
        }
    });
    let mut watcher = match watcher {
        Ok(w) => w,
        Err(e) => return log::warn!("cannot watch the rc: {e}"),
    };
    // A directory that does not exist yet (no ~/.config/quire) is watched through its nearest
    // existing ancestor, so creating it and then the rc is noticed.
    let mut dirs: Vec<&Path> = st.files.iter().filter_map(|f| f.ancestors().skip(1).find(|d| d.is_dir())).collect();
    dirs.sort();
    dirs.dedup();
    for d in dirs {
        if let Err(e) = watcher.watch(d, RecursiveMode::NonRecursive) {
            log::debug!("not watching {}: {e}", d.display());
        }
    }
    st.watcher = Some(watcher);
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    // FSEvents reports canonical paths (/private/var/... for /var/...).
    let canon = |p: &Path| match (p.parent().and_then(|d| d.canonicalize().ok()), p.file_name()) {
        (Some(d), Some(n)) => Some(d.join(n)),
        _ => None,
    };
    canon(a).is_some() && canon(a) == canon(b)
}

/// From the watcher thread: reload on the main thread once writes settle.
fn schedule_reload() {
    if RELOAD_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let when = dispatch2::DispatchTime::NOW.time(SETTLE.as_nanos() as i64);
    let _ = dispatch2::DispatchQueue::main().after(when, || {
        RELOAD_PENDING.store(false, Ordering::Release);
        reload();
    });
}

/// Read the rc again, re-watch its files and send the result to every window.
pub fn reload() {
    let l = read();
    for e in &l.errors {
        log::warn!("{e}");
    }
    log::info!("rc reloaded ({} errors)", l.errors.len());
    let (config, errors) = (l.config.clone(), l.errors.clone());
    STATE.with(|s| {
        let mut st = State { config: l.config, errors: l.errors, files: l.files, watcher: None };
        watch(&mut st);
        *s.borrow_mut() = Some(st);
    });
    for canvas in shell::with(|s| s.live_canvases()) {
        canvas.send(Event::ConfigReloaded { config: Box::new(config.clone()), errors: errors.clone() });
    }
}
