//! What Quire remembers between launches, in SQLite: each file's place, zoom and marks, the
//! recent-files list, and bookmarks. Pure Rust (rusqlite with bundled SQLite), so it builds
//! and tests on any OS; tests use an in-memory database.

use std::path::{Path, PathBuf};

use quire_core::{Bookmark, DocState};

pub type Result<T> = rusqlite::Result<T>;

pub struct Store {
    _db: rusqlite::Connection,
}

impl Store {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self { _db: rusqlite::Connection::open(path)? })
    }

    pub fn in_memory() -> Result<Self> {
        Ok(Self { _db: rusqlite::Connection::open_in_memory()? })
    }

    /// Remember `state` for `path` and mark it opened at `when` (Unix seconds).
    pub fn save_state(&self, path: &Path, state: &DocState, when: i64) -> Result<()> {
        let _ = (path, state, when);
        Ok(())
    }

    pub fn load_state(&self, path: &Path) -> Result<Option<DocState>> {
        let _ = path;
        Ok(None)
    }

    /// Note that `path` was opened at `when`, without changing its saved place.
    pub fn touch(&self, path: &Path, when: i64) -> Result<()> {
        let _ = (path, when);
        Ok(())
    }

    /// Recently opened files, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<PathBuf>> {
        let _ = limit;
        Ok(vec![])
    }

    /// Add a bookmark, replacing one with the same name.
    pub fn add_bookmark(&self, b: &Bookmark) -> Result<()> {
        let _ = b;
        Ok(())
    }

    pub fn delete_bookmark(&self, name: &str) -> Result<bool> {
        let _ = name;
        Ok(false)
    }

    /// Every bookmark, by name.
    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests;
