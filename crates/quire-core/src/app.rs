//! The core state machine.

use std::collections::HashSet;

use crate::layout::DocLayout;
use crate::tiles::page_px;
use crate::{
    DocId, Document, Effect, Event, Fit, Frame, MAX_ZOOM, MIN_ZOOM, PageQuad, RectF, THUMB_SCALE_MILLI, TILE, TileKey,
    View,
};

/// Options the core needs. The rc file feeds these from M2; M1 uses the built-in defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Logical px per mouse-wheel line (`scroll-step`).
    pub scroll_step: f64,
    /// Gap between pages in logical px (`page-padding`).
    pub page_padding: f64,
    /// Fit mode for newly opened documents (`adjust-open`).
    pub adjust_open: Fit,
    /// Factor per `zoom in` / `zoom out` step.
    pub zoom_step: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { scroll_step: 40.0, page_padding: 1.0, adjust_open: Fit::Width, zoom_step: 1.1 }
    }
}

/// One completion row: the text and a description (a command's usage, an option's value).
pub type CompletionRow = (String, String);

pub type CommandFn = fn(&mut App, args: &[String], count: Option<u32>) -> Result<(), String>;

/// Bindings, menu items and (from M2) `:` commands share this one table.
pub static COMMANDS: &[(&str, CommandFn, &str)] =
    &[("zoom", cmd_zoom, "zoom <in|out|reset|PCT>"), ("adjust", cmd_adjust, "adjust <width|page|none>")];

pub struct App {
    pub settings: Settings,
    pub docs: Vec<Document>,
    pub views: Vec<View>,
    focused: usize,
    viewport: (f32, f32),
    scale: f32,
    /// The last command error, shown in the inputbar from M2.
    pub last_error: Option<String>,
}

/// A spot on a page, as fractions of the page's width and height, used to keep the reader's
/// place across zoom and resize.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    page: usize,
    fx: f64,
    fy: f64,
}

impl App {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            docs: Vec::new(),
            views: Vec::new(),
            focused: 0,
            viewport: (800.0, 600.0),
            scale: 1.0,
            last_error: None,
        }
    }

    /// The full app: options, bindings and colors from `config`, with the statusbar.
    pub fn with_config(config: quire_config::Config) -> Self {
        let _ = config;
        Self::new(Settings::default())
    }

    /// Home directory, shown as `~` in paths and expanded in `:open ~/x`.
    pub fn set_home(&mut self, home: Option<std::path::PathBuf>) {
        let _ = home;
    }

    pub fn mode(&self) -> crate::Mode {
        crate::Mode::Normal
    }

    /// The inputbar's text, prompt included (":zoom 2"), while it is open.
    pub fn input_text(&self) -> Option<&str> {
        None
    }

    /// The message in the inputbar line and whether it is an error.
    pub fn notification(&self) -> Option<(&str, bool)> {
        None
    }

    /// Completion rows (text, description) and the selected row, while the list is open.
    pub fn completion(&self) -> Option<(Vec<CompletionRow>, Option<usize>)> {
        None
    }

    pub fn focused_view(&self) -> Option<&View> {
        self.views.get(self.focused)
    }

    pub fn doc(&self, id: DocId) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    pub fn handle(&mut self, ev: Event) -> Vec<Effect> {
        match ev {
            Event::Resize { width, height, scale } => {
                let old = self.viewport;
                self.viewport = (width, height);
                self.scale = scale;
                let Some(i) = self.focused_index() else {
                    return vec![];
                };
                let anchor = self.anchor_at(i, (old.0 / 2.0) as f64, 0.0);
                let v = &mut self.views[i];
                v.viewport = (width, height);
                v.scale = scale;
                self.refit(i);
                self.restore(i, anchor, (width / 2.0) as f64, 0.0);
            }
            Event::DocOpened(doc) => {
                let view = View {
                    doc: doc.id,
                    scroll: (0.0, 0.0),
                    zoom: 1.0,
                    fit: self.settings.adjust_open,
                    viewport: self.viewport,
                    scale: self.scale,
                    pinching: false,
                };
                self.docs.retain(|d| d.id != doc.id);
                self.docs.push(doc);
                self.views.push(view);
                self.focused = self.views.len() - 1;
                let i = self.focused;
                self.refit(i);
                self.clamp(i);
            }
            Event::Scroll { dx, dy, precise } => {
                let Some(i) = self.focused_index() else {
                    return vec![];
                };
                let k = if precise { 1.0 } else { self.settings.scroll_step };
                let v = &mut self.views[i];
                v.scroll.0 -= dx * k;
                v.scroll.1 -= dy * k;
                self.clamp(i);
            }
            Event::Magnify { factor, at } => {
                let Some(i) = self.focused_index() else {
                    return vec![];
                };
                self.views[i].pinching = true;
                let zoom = self.views[i].zoom * factor as f32;
                self.zoom_about(i, zoom, (at.0 as f64, at.1 as f64));
            }
            Event::MagnifyEnded => {
                let Some(i) = self.focused_index() else { return vec![] };
                self.views[i].pinching = false;
            }
            Event::Command { name, args, count } => {
                if self.focused_index().is_none() {
                    return vec![];
                }
                let Some((_, f, _)) = COMMANDS.iter().find(|(n, _, _)| *n == name) else {
                    self.last_error = Some(format!("unknown command: {name}"));
                    return vec![];
                };
                if let Err(e) = f(self, &args, count) {
                    self.last_error = Some(e);
                    return vec![];
                }
            }
            Event::Key(_) | Event::Tick(_) | Event::ConfigReloaded { .. } => return vec![],
        }
        match self.focused_index() {
            Some(i) => vec![Effect::RequestTiles(self.plan(i).0), Effect::Redraw],
            None => vec![],
        }
    }

    pub fn frame(&self) -> Frame {
        let pages = self.focused_index().map(|i| self.plan(i).1).unwrap_or_default();
        Frame { viewport: self.viewport, scale: self.scale, pages, ui: vec![] }
    }

    fn focused_index(&self) -> Option<usize> {
        let v = self.views.get(self.focused)?;
        self.doc(v.doc).map(|_| self.focused)
    }

    fn layout(&self, i: usize) -> DocLayout {
        let v = &self.views[i];
        let pages = self.doc(v.doc).map(|d| d.pages.as_slice()).unwrap_or(&[]);
        DocLayout::new(pages, v.zoom as f64, self.settings.page_padding)
    }

    /// Zoom for the view's fit mode, or its current zoom when it has none.
    fn refit(&mut self, i: usize) {
        let v = &self.views[i];
        let Some(doc) = self.doc(v.doc) else { return };
        let max_w = doc.pages.iter().map(|p| p.width).fold(0.0, f32::max);
        let max_h = doc.pages.iter().map(|p| p.height).fold(0.0, f32::max);
        if max_w <= 0.0 || max_h <= 0.0 {
            return;
        }
        let (vw, vh) = v.viewport;
        let zoom = match v.fit {
            Fit::None => return,
            Fit::Width => vw / max_w,
            Fit::Page => (vw / max_w).min(vh / max_h),
        };
        self.views[i].zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    fn clamp(&mut self, i: usize) {
        let l = self.layout(i);
        let v = &mut self.views[i];
        let (vw, vh) = (v.viewport.0 as f64, v.viewport.1 as f64);
        let axis = |pos: f64, doc: f64, view: f64| {
            if doc <= view { (doc - view) / 2.0 } else { pos.clamp(0.0, doc - view) }
        };
        v.scroll = (axis(v.scroll.0, l.width, vw), axis(v.scroll.1, l.height, vh));
    }

    /// The page spot under viewport point `(px, py)`.
    fn anchor_at(&self, i: usize, px: f64, py: f64) -> Option<Anchor> {
        let l = self.layout(i);
        let v = &self.views[i];
        let (dx, dy) = (v.scroll.0 + px, v.scroll.1 + py);
        let page = l.page_at_y(dy);
        let [x, y, w, h] = *l.pages.get(page)?;
        let frac = |d: f64, o: f64, s: f64| if s > 0.0 { (d - o) / s } else { 0.0 };
        Some(Anchor { page, fx: frac(dx, x, w), fy: frac(dy, y, h) })
    }

    /// Scroll so the anchored page spot sits under viewport point `(px, py)`.
    fn restore(&mut self, i: usize, anchor: Option<Anchor>, px: f64, py: f64) {
        if let Some(a) = anchor {
            let l = self.layout(i);
            if let Some([x, y, w, h]) = l.pages.get(a.page.min(l.pages.len().saturating_sub(1))).copied() {
                self.views[i].scroll = (x + a.fx * w - px, y + a.fy * h - py);
            }
        }
        self.clamp(i);
    }

    fn zoom_about(&mut self, i: usize, zoom: f32, at: (f64, f64)) {
        let anchor = self.anchor_at(i, at.0, at.1);
        let v = &mut self.views[i];
        v.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        v.fit = Fit::None;
        self.restore(i, anchor, at.0, at.1);
    }

    fn set_fit(&mut self, i: usize, fit: Fit) {
        let (vw, vh) = self.views[i].viewport;
        let center = ((vw / 2.0) as f64, (vh / 2.0) as f64);
        let anchor = self.anchor_at(i, center.0, center.1);
        self.views[i].fit = fit;
        self.refit(i);
        self.restore(i, anchor, center.0, center.1);
    }

    /// Wanted tiles in priority order, and the visible pages with their sharp tiles.
    fn plan(&self, i: usize) -> (Vec<TileKey>, Vec<PageQuad>) {
        let v = &self.views[i];
        let Some(doc) = self.doc(v.doc) else {
            return (vec![], vec![]);
        };
        let l = self.layout(i);
        let (vw, vh) = (v.viewport.0 as f64, v.viewport.1 as f64);
        let (x0, x1) = (v.scroll.0, v.scroll.0 + vw);
        let (y0, y1) = (v.scroll.1, v.scroll.1 + vh);
        let sharp = sharp_scale_milli(v.zoom as f64 * v.scale as f64, v.pinching);
        let device = v.scale as f64; // device px per logical px

        let pages_in = |a: f64, b: f64| -> Vec<usize> {
            if l.pages.is_empty() {
                return vec![];
            }
            let mut out = Vec::new();
            let mut p = l.page_at_y(a);
            while p < l.pages.len() && l.pages[p][1] < b {
                if l.pages[p][1] + l.pages[p][3] > a {
                    out.push(p);
                }
                p += 1;
            }
            out
        };
        let thumb = |p: usize| TileKey { doc: doc.id, page: p as u32, scale_milli: THUMB_SCALE_MILLI, col: 0, row: 0 };
        // Sharp tiles of page p that intersect the document-space region.
        let tiles_in = |p: usize, (rx0, rx1): (f64, f64), (ry0, ry1): (f64, f64)| -> Vec<TileKey> {
            let [px, py, pw, ph] = l.pages[p];
            let (ix0, ix1) = (rx0.max(px), rx1.min(px + pw));
            let (iy0, iy1) = (ry0.max(py), ry1.min(py + ph));
            if ix0 >= ix1 || iy0 >= iy1 {
                return vec![];
            }
            let info = &doc.pages[p];
            let (tw, th) = page_px((info.width, info.height), sharp);
            let last = |px_len: u32| (px_len.max(1) - 1) / TILE;
            let cell = |d: f64, max: u32| ((d * device).max(0.0) as u32 / TILE).min(max);
            let (c0, c1) = (cell(ix0 - px, last(tw)), cell(ix1 - px - 1e-6, last(tw)));
            let (r0, r1) = (cell(iy0 - py, last(th)), cell(iy1 - py - 1e-6, last(th)));
            let mut out = Vec::new();
            for row in r0..=r1 {
                for col in c0..=c1 {
                    out.push(TileKey {
                        doc: doc.id,
                        page: p as u32,
                        scale_milli: sharp,
                        col: col as u16,
                        row: row as u16,
                    });
                }
            }
            out
        };

        let visible = pages_in(y0, y1);
        let ahead = pages_in(y0 - vh, y1 + vh);
        let mut seen = HashSet::new();
        let mut wanted = Vec::new();
        let mut push = |k: TileKey, wanted: &mut Vec<TileKey>| {
            if seen.insert(k) {
                wanted.push(k);
            }
        };
        for &p in &visible {
            push(thumb(p), &mut wanted);
        }
        let mut quads = Vec::new();
        for &p in &visible {
            let tiles = tiles_in(p, (x0, x1), (y0, y1));
            for &k in &tiles {
                push(k, &mut wanted);
            }
            let [px, py, pw, ph] = l.pages[p];
            let info = &doc.pages[p];
            quads.push(PageQuad {
                doc: doc.id,
                page: p as u32,
                size: (info.width, info.height),
                rect: RectF { x: (px - x0) as f32, y: (py - y0) as f32, w: pw as f32, h: ph as f32 },
                scale_milli: sharp,
                tiles,
            });
        }
        for &p in &ahead {
            push(thumb(p), &mut wanted);
        }
        // Prefetch the screen below first (the usual reading direction), then the one above.
        for (a, b) in [(y1, y1 + vh), (y0 - vh, y0)] {
            for p in pages_in(a, b) {
                for k in tiles_in(p, (x0, x1), (a, b)) {
                    push(k, &mut wanted);
                }
            }
        }
        (wanted, quads)
    }
}

/// Device px per point (times 1000) to render sharp tiles at. While pinching, round up to the
/// next rung of a 2^(1/4) ladder so a continuous zoom asks for a handful of scales instead of
/// a new one every frame; rounding up keeps text from getting blurrier than the screen.
fn sharp_scale_milli(scale: f64, pinching: bool) -> u32 {
    let s = if pinching && scale > 0.0 { 2f64.powf((scale.log2() * 4.0 - 1e-9).ceil() / 4.0) } else { scale };
    (s * 1000.0).round().max(1.0) as u32
}

fn focused(app: &App) -> usize {
    app.focused_index().expect("commands run only with a document open")
}

fn cmd_zoom(app: &mut App, args: &[String], _count: Option<u32>) -> Result<(), String> {
    let i = focused(app);
    let cur = app.views[i].zoom;
    let zoom = match args.first().map(String::as_str) {
        Some("in") => cur * app.settings.zoom_step,
        Some("out") => cur / app.settings.zoom_step,
        Some("reset") => 1.0,
        Some(pct) => match pct.trim_end_matches('%').parse::<f32>() {
            Ok(p) if p.is_finite() && p > 0.0 => p / 100.0,
            _ => return Err(format!("zoom: bad argument {pct:?}")),
        },
        None => return Err("zoom: missing argument".into()),
    };
    let (vw, vh) = app.views[i].viewport;
    app.zoom_about(i, zoom, ((vw / 2.0) as f64, (vh / 2.0) as f64));
    Ok(())
}

fn cmd_adjust(app: &mut App, args: &[String], _count: Option<u32>) -> Result<(), String> {
    let fit = match args.first().map(String::as_str) {
        Some("width") => Fit::Width,
        Some("page") => Fit::Page,
        Some("none") => Fit::None,
        other => return Err(format!("adjust: bad argument {other:?}")),
    };
    let i = focused(app);
    app.set_fit(i, fit);
    Ok(())
}
