//! Helpers shared by the M4 and later integration tests: a 612 x 800 window with the
//! statusbar, Letter pages, and keys fed through `App::handle`.
#![allow(dead_code, unused_imports)]

use std::path::Path;
use std::time::Instant;

use quire_config::{Config, parse_text};
pub use quire_core::{App, Document, Effect, Event, PageInfo, RectF};
use quire_input::parse_keys;
use quire_ui::{Align, Item};

pub const LETTER: (f32, f32) = (612.0, 792.0);
/// "Menlo 12" gives 18 px lines.
pub const LINE: f32 = 18.0;
pub const PAGE_H: f64 = 800.0 - LINE as f64;

pub fn page() -> PageInfo {
    PageInfo { width: LETTER.0, height: LETTER.1, rotation: 0, label: None }
}

pub fn doc(n: usize) -> Document {
    Document { id: 0, path: "/home/r/papers/doc.pdf".into(), pages: vec![page(); n] }
}

pub fn config(rc: &str) -> Config {
    let parsed = parse_text(rc, Path::new("quirerc"), None);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    Config::from_parsed(&parsed).0
}

pub fn app_with(rc: &str, d: Document) -> App {
    let mut app = App::with_config(config(rc));
    app.set_home(Some("/home/r".into()));
    app.handle(Event::Tick(Instant::now()));
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    app.handle(Event::DocOpened(d));
    app
}

/// A 10-page Letter document at fit width (zoom 1).
pub fn app() -> App {
    app_with("", doc(10))
}

pub fn keys(app: &mut App, s: &str) -> Vec<Effect> {
    let mut out = Vec::new();
    for k in parse_keys(s).unwrap() {
        out.extend(app.handle(Event::Key(k)));
    }
    out
}

pub fn y(app: &App) -> f64 {
    app.focused_view().unwrap().scroll.1
}

pub fn zoom(app: &App) -> f32 {
    app.focused_view().unwrap().zoom
}

/// Top of page `i` (0-based) at zoom 1 with 1 px padding.
pub fn top(i: usize) -> f64 {
    i as f64 * (792.0 + 1.0)
}

pub fn texts(app: &App) -> Vec<(String, Align)> {
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, align, .. } => Some((text.clone(), *align)),
            _ => None,
        })
        .collect()
}

/// The statusbar's right side.
pub fn right(app: &App) -> String {
    texts(app).into_iter().find(|(_, a)| *a == Align::Right).map(|(t, _)| t).unwrap_or_default()
}

/// The statusbar's (or a notification's) left side.
pub fn left(app: &App) -> String {
    texts(app).into_iter().find(|(_, a)| *a == Align::Left).map(|(t, _)| t).unwrap_or_default()
}

/// The 1-based page number the statusbar shows (even under a notification).
pub fn shown_page(app: &App) -> usize {
    let r = app.statusbar_text().1;
    let start = r.rfind('[').expect("page in statusbar") + 1;
    let inner = &r[start..];
    let inner = inner.rsplit('(').next().unwrap();
    inner.split('/').next().unwrap().trim().parse().unwrap()
}
