//! What Quire remembers between launches, in SQLite: each file's place, zoom and marks, the
//! recent-files list, and bookmarks. Pure Rust (rusqlite with bundled SQLite), so it builds
//! and tests on any OS; tests use an in-memory database.

use std::path::{Path, PathBuf};

use quire_core::{Bookmark, DocState, Fit, Pos};
use rusqlite::OptionalExtension;

pub type Result<T> = rusqlite::Result<T>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    opened INTEGER NOT NULL,
    page INTEGER,
    fy REAL,
    zoom REAL,
    fit TEXT,
    dual INTEGER,
    rotation INTEGER
);
CREATE TABLE IF NOT EXISTS marks (
    path TEXT NOT NULL,
    letter TEXT NOT NULL,
    page INTEGER NOT NULL,
    fy REAL NOT NULL,
    PRIMARY KEY (path, letter)
);
CREATE TABLE IF NOT EXISTS bookmarks (
    name TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    page INTEGER NOT NULL,
    fy REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS highlights (
    hash TEXT NOT NULL,
    page INTEGER NOT NULL,
    start INTEGER NOT NULL,
    len INTEGER NOT NULL,
    color TEXT NOT NULL,
    text TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS highlights_by_hash ON highlights (hash);
PRAGMA user_version = 2;
";

pub struct Store {
    db: rusqlite::Connection,
}

fn fit_name(f: Fit) -> &'static str {
    match f {
        Fit::None => "none",
        Fit::Width => "width",
        Fit::Page => "page",
        Fit::TextWidth => "text",
    }
}

fn fit_from(s: &str) -> Fit {
    match s {
        "none" => Fit::None,
        "page" => Fit::Page,
        "text" => Fit::TextWidth,
        _ => Fit::Width,
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl Store {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(rusqlite::Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(rusqlite::Connection::open_in_memory()?)
    }

    fn init(db: rusqlite::Connection) -> Result<Self> {
        // Another window or a second Quire may hold a write lock for a moment.
        db.busy_timeout(std::time::Duration::from_millis(500))?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db })
    }

    /// Remember `state` for `path` and mark it opened at `when` (Unix seconds).
    pub fn save_state(&self, path: &Path, state: &DocState, when: i64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let k = key(path);
        tx.execute(
            "INSERT INTO files (path, opened, page, fy, zoom, fit, dual, rotation) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(path) DO UPDATE SET opened = ?2, page = ?3, fy = ?4, zoom = ?5, fit = ?6, dual = ?7, rotation = ?8",
            rusqlite::params![
                k,
                when,
                state.pos.page,
                state.pos.fy,
                state.zoom as f64,
                fit_name(state.fit),
                state.dual,
                state.rotation
            ],
        )?;
        tx.execute("DELETE FROM marks WHERE path = ?1", [&k])?;
        for (c, p) in &state.marks {
            tx.execute(
                "INSERT INTO marks (path, letter, page, fy) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![k, c.to_string(), p.page, p.fy],
            )?;
        }
        tx.commit()
    }

    pub fn load_state(&self, path: &Path) -> Result<Option<DocState>> {
        let k = key(path);
        let row = self
            .db
            .query_row(
                "SELECT page, fy, zoom, fit, dual, rotation FROM files WHERE path = ?1 AND page IS NOT NULL",
                [&k],
                |r| {
                    Ok(DocState {
                        pos: Pos { page: r.get(0)?, fy: r.get(1)? },
                        zoom: r.get::<_, f64>(2)? as f32,
                        fit: fit_from(&r.get::<_, String>(3)?),
                        dual: r.get(4)?,
                        rotation: r.get(5)?,
                        marks: vec![],
                    })
                },
            )
            .optional()?;
        let Some(mut state) = row else { return Ok(None) };
        let mut q = self.db.prepare("SELECT letter, page, fy FROM marks WHERE path = ?1 ORDER BY rowid")?;
        state.marks = q
            .query_map([&k], |r| {
                let letter: String = r.get(0)?;
                Ok((letter.chars().next().unwrap_or('?'), Pos { page: r.get(1)?, fy: r.get(2)? }))
            })?
            .collect::<Result<_>>()?;
        Ok(Some(state))
    }

    /// Note that `path` was opened at `when`, without changing its saved place.
    pub fn touch(&self, path: &Path, when: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO files (path, opened) VALUES (?1, ?2) ON CONFLICT(path) DO UPDATE SET opened = ?2",
            rusqlite::params![key(path), when],
        )?;
        Ok(())
    }

    /// Recently opened files, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<PathBuf>> {
        let mut q = self.db.prepare("SELECT path FROM files ORDER BY opened DESC LIMIT ?1")?;
        q.query_map([limit as i64], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?.collect()
    }

    /// Add a bookmark, replacing one with the same name.
    pub fn add_bookmark(&self, b: &Bookmark) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO bookmarks (name, path, page, fy) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![b.name, key(&b.path), b.pos.page, b.pos.fy],
        )?;
        Ok(())
    }

    pub fn delete_bookmark(&self, name: &str) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM bookmarks WHERE name = ?1", [name])? > 0)
    }

    /// Save a highlight for the file whose content hash is `hash`.
    pub fn add_highlight(&self, hash: &str, h: &quire_core::Highlight) -> Result<()> {
        self.db.execute(
            "INSERT INTO highlights (hash, page, start, len, color, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![hash, h.page, h.start, h.len, h.color.to_string(), h.text],
        )?;
        Ok(())
    }

    /// A file's highlights in page and character order.
    pub fn highlights(&self, hash: &str) -> Result<Vec<quire_core::Highlight>> {
        let mut q = self.db.prepare(
            "SELECT page, start, len, color, text FROM highlights WHERE hash = ?1 ORDER BY page, start, rowid",
        )?;
        q.query_map([hash], |r| {
            Ok(quire_core::Highlight {
                page: r.get(0)?,
                start: r.get(1)?,
                len: r.get(2)?,
                color: r.get::<_, String>(3)?.chars().next().unwrap_or('a'),
                text: r.get(4)?,
            })
        })?
        .collect()
    }

    /// Every bookmark, by name.
    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        let mut q = self.db.prepare("SELECT name, path, page, fy FROM bookmarks ORDER BY name")?;
        q.query_map([], |r| {
            Ok(Bookmark {
                name: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                pos: Pos { page: r.get(2)?, fy: r.get(3)? },
            })
        })?
        .collect()
    }
}

#[cfg(test)]
mod tests;
