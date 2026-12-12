//! Auto-reload: each window watches its PDF and re-reads it in place when it changes, as a
//! LaTeX or Typst build rewrites it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::shell;

/// How often to try again when the file cannot be read yet (a build still writing it).
const RETRY: Duration = Duration::from_millis(100);
const RETRIES: u32 = 20;

/// Watch `path` for canvas `canvas`. The watcher stops when dropped.
pub fn watch_doc(canvas: usize, path: &Path, debounce: Duration) -> Option<RecommendedWatcher> {
    let target = path.to_path_buf();
    let pending = Arc::new(AtomicBool::new(false));
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        if !ev.paths.iter().any(|p| crate::config::same_file(p, &target)) {
            return;
        }
        if pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = pending.clone();
        let changed = Instant::now();
        let when = dispatch2::DispatchTime::NOW.time(debounce.as_nanos() as i64);
        let _ = dispatch2::DispatchQueue::main().after(when, move || {
            pending.store(false, Ordering::Release);
            reload(canvas, changed, RETRIES);
        });
    })
    .map_err(|e| log::warn!("cannot watch {}: {e}", path.display()))
    .ok()?;
    // The directory, not the file: builds often replace the file rather than write it.
    let dir: PathBuf = path.parent()?.to_path_buf();
    if let Err(e) = watcher.watch(&dir, RecursiveMode::NonRecursive) {
        log::warn!("cannot watch {}: {e}", dir.display());
        return None;
    }
    Some(watcher)
}

/// On the main thread: read the file again and hand it to the canvas, retrying while it is
/// half-written.
fn reload(canvas: usize, changed: Instant, tries: u32) {
    let Some(view) = shell::with(|s| s.canvas(canvas)) else { return };
    match view.reload_doc() {
        Ok(()) => log::info!("reloaded {:.0} ms after the change", changed.elapsed().as_secs_f64() * 1000.0),
        Err(e) if tries > 0 => {
            log::debug!("reload not ready: {e}");
            let when = dispatch2::DispatchTime::NOW.time(RETRY.as_nanos() as i64);
            let _ = dispatch2::DispatchQueue::main().after(when, move || reload(canvas, changed, tries - 1));
        }
        Err(e) => log::warn!("reload failed: {e}"),
    }
}
