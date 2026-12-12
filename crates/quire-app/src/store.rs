//! The SQLite store, opened on first use on the main thread. Failures are logged, never
//! fatal: a reader that cannot remember is still a reader.

use std::cell::RefCell;
use std::path::PathBuf;

use quire_store::Store;

thread_local! {
    static STORE: RefCell<Option<Option<Store>>> = const { RefCell::new(None) };
}

/// `~/Library/Application Support/Quire/quire.sqlite3`; `QUIRE_DB` overrides it (tests and
/// trying things out without touching the real one).
fn db_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("QUIRE_DB") {
        return Some(PathBuf::from(p));
    }
    Some(crate::config::home()?.join("Library/Application Support/Quire/quire.sqlite3"))
}

fn open() -> Option<Store> {
    let path = db_path()?;
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        log::warn!("cannot create {}: {e}", dir.display());
        return None;
    }
    Store::open(&path).map_err(|e| log::warn!("cannot open {}: {e}", path.display())).ok()
}

/// Run `f` with the store; None when it cannot be opened or `f` fails (logged).
pub fn with<R>(f: impl FnOnce(&Store) -> quire_store::Result<R>) -> Option<R> {
    STORE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let store = slot.get_or_insert_with(open).as_ref()?;
        f(store).map_err(|e| log::warn!("store: {e}")).ok()
    })
}

/// Unix seconds now.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
