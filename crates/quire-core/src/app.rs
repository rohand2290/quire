//! The core state machine.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use quire_config::{Config, Directive, Value};
use quire_input::{Lookup, Matcher};

use crate::commands::COMMANDS;
use crate::input::InputLine;
use crate::layout::DocLayout;
use crate::tiles::page_px;
use crate::{
    DocId, Document, Effect, Event, Fit, Frame, MAX_ZOOM, MIN_ZOOM, Mode, PageQuad, RectF, THUMB_SCALE_MILLI, TILE,
    TileKey, View,
};

/// Logical px left on each side of the text in fit text width.
pub const TEXT_MARGIN: f64 = 10.0;
/// Pages on each side of the current one measured for fit text width.
const TEXT_PAGES_AROUND: usize = 2;

/// How long a notification stays in the inputbar line.
pub const NOTIFICATION_TIME: Duration = Duration::from_secs(2);

/// Options the core reads on every event, derived from the config.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Logical px per j/k and per mouse-wheel line (`scroll-step`).
    pub scroll_step: f64,
    /// Gap between pages in logical px (`page-padding`).
    pub page_padding: f64,
    /// Fit mode for newly opened documents (`adjust-open`).
    pub adjust_open: Fit,
    /// Factor per `zoom in` / `zoom out` step (`zoom-step`).
    pub zoom_step: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self::from_config(&Config::default())
    }
}

impl Settings {
    pub fn from_config(c: &Config) -> Self {
        let adjust_open = match c.str("adjust-open") {
            "none" => Fit::None,
            "page" => Fit::Page,
            "text" => Fit::TextWidth,
            _ => Fit::Width,
        };
        Self {
            scroll_step: c.int("scroll-step") as f64,
            page_padding: c.int("page-padding") as f64,
            adjust_open,
            zoom_step: 1.0 + c.int("zoom-step") as f32 / 100.0,
        }
    }
}

/// One completion row: the text and a description (a command's usage, an option's value).
pub type CompletionRow = (String, String);

#[derive(Clone, Debug)]
struct Notification {
    text: String,
    level: crate::Level,
    until: Option<Instant>,
}

pub struct App {
    pub settings: Settings,
    pub config: Config,
    pub docs: Vec<Document>,
    pub views: Vec<View>,
    pub(crate) focused: usize,
    /// The whole window, logical px. Pages get this minus the statusbar line.
    window: (f32, f32),
    scale: f32,
    /// The last command error, for the shell's log.
    pub last_error: Option<String>,
    home: Option<PathBuf>,
    pub(crate) mode: Mode,
    matcher: Matcher,
    /// When the pending key prefix fires on its own.
    pending_deadline: Option<Instant>,
    pub(crate) input: InputLine,
    notification: Option<Notification>,
    /// The latest `Event::Tick`.
    now: Option<Instant>,
    /// Measured text bounds per (document, page); None for a page without text.
    pub(crate) text_bounds: std::collections::HashMap<(DocId, crate::PageIndex), Option<RectF>>,
    /// Positions before each jump, oldest first, and where Ctrl-o / Ctrl-i stand in them.
    pub(crate) jumps: Vec<crate::Pos>,
    pub(crate) jump_cursor: usize,
    /// Marks per document, by letter.
    pub(crate) marks: std::collections::HashMap<DocId, std::collections::BTreeMap<char, crate::Pos>>,
    /// A command waiting for one more key (the letter after `m` or `'`).
    pub(crate) awaiting: Option<crate::nav::Await>,
    /// The last search and its matches.
    pub(crate) search: Option<crate::search::Search>,
    /// Links per (document, page), read on demand.
    pub(crate) links: std::collections::HashMap<(DocId, crate::PageIndex), Vec<crate::Link>>,
    pub(crate) hints: Option<crate::hints::Hints>,
    pub(crate) picker: Option<crate::picker::Picker>,
    pub(crate) outlines: std::collections::HashMap<DocId, Vec<crate::OutlineItem>>,
    /// Tab was pressed before the outline arrived.
    pub(crate) outline_wanted: bool,
    /// The views on screen left to right when split; empty means just the focused one.
    pub(crate) panes: Vec<usize>,
    pub(crate) ruler: Option<crate::ruler::Ruler>,
    /// Text lines per (document, page), read on demand for the ruler.
    pub(crate) lines: std::collections::HashMap<(DocId, crate::PageIndex), Vec<crate::TextLine>>,
    pub(crate) lines_requested: HashSet<(DocId, crate::PageIndex)>,
    pub(crate) highlights: std::collections::HashMap<DocId, Vec<crate::Highlight>>,
    pub(crate) visual: Option<crate::highlights::Visual>,
    pub(crate) refs: std::collections::HashMap<(DocId, crate::PageIndex), Vec<crate::Ref>>,
    pub(crate) refs_requested: HashSet<(DocId, crate::PageIndex)>,
    pub(crate) peek: Option<crate::peek::Peek>,
    /// A Cmd-hover waiting for the refs of the pages on screen.
    pub(crate) hover_at: Option<(f32, f32)>,
    /// Raster image areas per page (displayed points), for image-preserving recolor.
    pub(crate) images: std::collections::HashMap<(DocId, crate::PageIndex), Vec<RectF>>,
    pub(crate) images_requested: HashSet<(DocId, crate::PageIndex)>,
    /// A selection made with the mouse.
    pub(crate) mouse: Option<crate::mouse::MouseSel>,
    /// Character boxes per (document, page), read on demand for mouse selection.
    pub(crate) chars: std::collections::HashMap<(DocId, crate::PageIndex), Vec<RectF>>,
    pub(crate) chars_requested: HashSet<(DocId, crate::PageIndex)>,
}

/// A spot on a page, as fractions of the page's width and height, used to keep the reader's
/// place across zoom and resize.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Anchor {
    page: usize,
    fx: f64,
    fy: f64,
}

impl App {
    /// A bare core with `settings` and no statusbar: the page area is the whole window.
    pub fn new(settings: Settings) -> Self {
        let mut config = Config::default();
        let _ = config.apply(&Directive::Set { name: "statusbar-visible".into(), value: Value::Bool(false) });
        let mut app = Self::with_config(config);
        app.settings = settings;
        app
    }

    /// The full app: options, bindings and colors from `config`, with the statusbar.
    pub fn with_config(config: Config) -> Self {
        Self {
            settings: Settings::from_config(&config),
            config,
            docs: Vec::new(),
            views: Vec::new(),
            focused: 0,
            window: (800.0, 600.0),
            scale: 1.0,
            last_error: None,
            home: None,
            mode: Mode::Normal,
            matcher: Matcher::default(),
            pending_deadline: None,
            input: InputLine::default(),
            notification: None,
            now: None,
            text_bounds: Default::default(),
            jumps: Vec::new(),
            jump_cursor: 0,
            marks: Default::default(),
            awaiting: None,
            search: None,
            links: Default::default(),
            hints: None,
            picker: None,
            outlines: Default::default(),
            outline_wanted: false,
            panes: Vec::new(),
            ruler: None,
            lines: Default::default(),
            lines_requested: Default::default(),
            highlights: Default::default(),
            visual: None,
            refs: Default::default(),
            refs_requested: Default::default(),
            peek: None,
            hover_at: None,
            images: Default::default(),
            images_requested: Default::default(),
            mouse: None,
            chars: Default::default(),
            chars_requested: Default::default(),
        }
    }

    /// Home directory, shown as `~` in paths and expanded in `:open ~/x`.
    pub fn set_home(&mut self, home: Option<PathBuf>) {
        self.home = home;
    }

    pub(crate) fn home(&self) -> Option<&std::path::Path> {
        self.home.as_deref()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The inputbar's text, prompt included (":zoom 2"), while it is open.
    pub fn input_text(&self) -> Option<&str> {
        (self.mode == Mode::Command).then_some(self.input.text.as_str())
    }

    /// The message in the inputbar line and whether it is an error.
    pub fn notification(&self) -> Option<(&str, bool)> {
        self.notification.as_ref().map(|n| (n.text.as_str(), n.level == crate::Level::Error))
    }

    /// Completion rows (text, description) and the selected row, while the list is open.
    pub fn completion(&self) -> Option<(Vec<CompletionRow>, Option<usize>)> {
        if self.mode != Mode::Command {
            return None;
        }
        self.input.completion.as_ref().map(|c| (c.rows.clone(), c.selected))
    }

    /// The open picker (outline, bookmarks, files): its input line, rows and selected row.
    pub fn picker(&self) -> Option<(String, Vec<CompletionRow>, usize)> {
        self.picker.as_ref().map(|p| (p.line(), p.rows(), p.selected))
    }

    pub fn notification_level(&self) -> Option<crate::Level> {
        self.notification.as_ref().map(|n| n.level)
    }

    /// The window title: the path (with `~`), or the file name with `window-title-basename`.
    pub fn window_title(&self) -> String {
        let Some(path) = self.focused_index().and_then(|i| self.doc(self.views[i].doc)).map(|d| d.path.clone()) else {
            return "Quire".into();
        };
        if self.config.bool("window-title-basename") {
            return path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        self.tilde(&path)
    }

    /// `path` with the home directory shown as `~`.
    pub(crate) fn tilde(&self, path: &std::path::Path) -> String {
        match self.home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
    }

    /// Marks set in the focused document, by letter.
    pub fn marks(&self) -> Vec<(char, crate::Pos)> {
        let Some(v) = self.focused_view() else { return vec![] };
        self.marks.get(&v.doc).map(|m| m.iter().map(|(c, p)| (*c, *p)).collect()).unwrap_or_default()
    }

    pub fn focused_view(&self) -> Option<&View> {
        self.views.get(self.focused)
    }

    pub fn doc(&self, id: DocId) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    /// Height of one UI text line: 1.5 times the font size at the end of `font`.
    pub fn line_height(&self) -> f32 {
        let size = self.config.str("font").rsplit(' ').next().and_then(|s| s.parse::<f32>().ok());
        (size.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(12.0) * 1.5).round()
    }

    fn statusbar_visible(&self) -> bool {
        self.config.bool("statusbar-visible")
    }

    /// The part of the window pages are drawn in.
    pub(crate) fn page_area(&self) -> (f32, f32) {
        let bar = if self.statusbar_visible() { self.line_height() } else { 0.0 };
        (self.window.0, (self.window.1 - bar).max(0.0))
    }

    pub fn handle(&mut self, ev: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        // The peek box's view sits after the real ones: close it before they change.
        if matches!(
            ev,
            Event::Resize { .. }
                | Event::DocOpened(_)
                | Event::DocReloaded { .. }
                | Event::SplitOpened(_)
                | Event::RestoreState(_)
                | Event::Scroll { .. }
                | Event::Magnify { .. }
                | Event::MouseDown { .. }
        ) {
            self.close_peek();
        }
        match ev {
            Event::Resize { width, height, scale } => {
                self.window = (width, height);
                self.scale = scale;
                self.relayout();
            }
            Event::DocOpened(doc) => {
                let view = View {
                    doc: doc.id,
                    scroll: (0.0, 0.0),
                    zoom: 1.0,
                    fit: self.settings.adjust_open,
                    layout: crate::Layout::Single,
                    rotation: 0,
                    text_span: None,
                    viewport: self.page_area(),
                    scale: self.scale,
                    pinching: false,
                };
                self.docs.retain(|d| d.id != doc.id);
                self.docs.push(doc);
                self.views.push(view);
                self.focused = self.views.len() - 1;
                self.panes.clear();
                let i = self.focused;
                self.refit(i);
                self.clamp(i);
                if self.views[i].fit == Fit::TextWidth {
                    fx.extend(self.want_text(i));
                }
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
                let (ox, oy) = self.pane_origin(i);
                self.zoom_about(i, zoom, ((at.0 - ox) as f64, (at.1 - oy) as f64));
            }
            Event::MagnifyEnded => {
                let Some(i) = self.focused_index() else { return vec![] };
                self.views[i].pinching = false;
            }
            Event::Command { name, args, count } => {
                if let Err(e) = self.run(&name, &args, count, &mut fx) {
                    self.notify_error(e, &mut fx);
                    fx.push(Effect::Redraw);
                    return fx;
                }
            }
            Event::Key(k) => self.key(k, &mut fx),
            Event::Error(e) => self.notify_error(e, &mut fx),
            Event::DocReloaded { old, doc } => self.reload(old, doc, &mut fx),
            Event::SearchPartial { doc, query, hits } => self.search_batch(doc, &query, hits, false, &mut fx),
            Event::SearchResults { doc, query, hits } => self.search_batch(doc, &query, hits, true, &mut fx),
            Event::Links { doc, links } => self.links_arrived(doc, links, &mut fx),
            Event::Outline { doc, items } => self.outline_arrived(doc, items, &mut fx),
            Event::RestoreState(s) => self.restore_state(s, &mut fx),
            Event::SplitOpened(doc) => self.split_opened(doc),
            Event::Lines { doc, page, lines } => self.lines_arrived(doc, page, lines, &mut fx),
            Event::Highlights { doc, list } => self.highlights_arrived(doc, list),
            Event::Message(m) => self.notify(m, false, &mut fx),
            Event::Refs { doc, refs } => self.refs_arrived(doc, refs, &mut fx),
            Event::Hover { at, cmd } => fx.extend(self.hover(at, cmd)),
            Event::MouseDown { at, clicks, shift } => fx.extend(self.mouse_down(at, clicks, shift)),
            Event::MouseDrag { at } => fx.extend(self.mouse_drag(at)),
            Event::MouseUp { at } => self.mouse_up(at, &mut fx),
            Event::Chars { doc, page, boxes } => self.chars_arrived(doc, page, boxes),
            Event::Images { doc, images } => {
                for (p, rects) in images {
                    self.images_requested.remove(&(doc, p));
                    self.images.insert((doc, p), rects);
                }
            }
            Event::Bookmarks(list) => self.bookmarks_arrived(list, &mut fx),
            Event::Files { recent, folder } => self.files_arrived(recent, folder, &mut fx),
            Event::Dir { dir, dirs, pdfs } => self.dir_arrived(dir, dirs, pdfs),
            Event::TextBounds { doc, bounds } => {
                for (p, b) in bounds {
                    self.text_bounds.insert((doc, p), b);
                }
                for i in 0..self.views.len() {
                    let v = &self.views[i];
                    if v.doc == doc && v.fit == Fit::TextWidth && v.text_span.is_none() {
                        self.fit_text(i, &mut fx);
                    }
                }
            }
            Event::Tick(t) => {
                if !self.tick(t, &mut fx) {
                    return fx;
                }
            }
            Event::ConfigReloaded { config, errors } => {
                self.set_config(*config);
                self.matcher.reset();
                self.pending_deadline = None;
                if let Some(first) = errors.first() {
                    let more = match errors.len() {
                        1 => String::new(),
                        n => format!(" (and {} more)", n - 1),
                    };
                    self.notify_error(format!("{first}{more}"), &mut fx);
                }
            }
        }
        fx.extend(self.want_highlight_lines());
        fx.extend(self.want_images());
        if let Some(i) = self.focused_index() {
            let mut wanted = self.peek_tiles();
            let mut seen: HashSet<TileKey> = wanted.iter().copied().collect();
            wanted.extend(self.plan(i).0.into_iter().filter(|k| seen.insert(*k)));
            for j in self.pane_views().into_iter().filter(|&j| j != i) {
                wanted.extend(self.plan(j).0.into_iter().filter(|k| seen.insert(*k)));
            }
            fx.push(Effect::RequestTiles(wanted));
        }
        fx.push(Effect::Redraw);
        fx
    }

    fn key(&mut self, k: quire_input::KeyPress, fx: &mut Vec<Effect>) {
        self.notification = None;
        if self.peek.is_some() {
            self.peek_key(k);
            return;
        }
        if self.mode == Mode::Command {
            if let Err(e) = self.input_key(k, fx) {
                self.notify_error(e, fx);
            }
            return;
        }
        if self.picker.as_ref().is_some_and(|p| !p.navigating()) {
            self.picker_key(k, fx);
            return;
        }
        if self.hints.is_some() {
            self.hint_key(k, fx);
            return;
        }
        if let Some(a) = self.awaiting.take() {
            if let Err(e) = self.finish_await(a, k, fx) {
                self.notify_error(e, fx);
            }
            return;
        }
        // `h` in a line selection takes a color letter instead of scrolling.
        if (self.visual.is_some() || self.has_mouse_selection())
            && k.key == quire_input::Key::Char('h')
            && !k.mods.ctrl
            && !k.mods.cmd
            && !self.matcher.is_pending()
        {
            self.awaiting = Some(crate::nav::Await::Highlight);
            return;
        }
        let looked = self.matcher.feed(self.config.keymap(self.key_mode()), k);
        self.pending_deadline = None;
        match looked {
            Lookup::Fire { binding, count } => {
                // With the ruler on, the line-scrolling keys step through lines instead.
                if self.ruler.is_some() && self.picker.is_none() && binding.command == "scroll" {
                    let n = count.unwrap_or(1).min(10_000) as i64;
                    match binding.args.first().map(String::as_str) {
                        Some("down") => return fx.extend(self.ruler_step(n)),
                        Some("up") => return fx.extend(self.ruler_step(-n)),
                        _ => {}
                    }
                }
                if let Err(e) = self.run(&binding.command, &binding.args, count, fx) {
                    self.notify_error(e, fx);
                }
            }
            Lookup::Pending => {
                // A count alone waits for its command; a key prefix may time out.
                let text = self.matcher.pending_text();
                if !text.chars().all(|c| c.is_ascii_digit()) {
                    let wait = Duration::from_millis(self.config.int("keymap-timeout").max(0) as u64);
                    self.pending_deadline = self.now.map(|t| t + wait);
                    fx.push(Effect::WakeAfter(wait));
                }
            }
            Lookup::Unbound => {}
        }
    }

    /// The keymap keys go through: the outline's while it is open, else normal.
    fn key_mode(&self) -> quire_input::Mode {
        if self.picker.as_ref().is_some_and(|p| p.navigating()) {
            quire_input::Mode::Index
        } else {
            quire_input::Mode::Normal
        }
    }

    /// Time passed. Returns whether anything changed.
    fn tick(&mut self, t: Instant, fx: &mut Vec<Effect>) -> bool {
        self.now = Some(t);
        let mut changed = false;
        if self.pending_deadline.is_some_and(|d| t >= d) {
            self.pending_deadline = None;
            changed = true;
            if let Some(Lookup::Fire { binding, count }) = self.matcher.timeout(self.config.keymap(self.key_mode()))
                && let Err(e) = self.run(&binding.command, &binding.args, count, fx)
            {
                self.notify_error(e, fx);
            }
        }
        if let Some(n) = &mut self.notification {
            match n.until {
                Some(u) if t >= u => {
                    self.notification = None;
                    changed = true;
                }
                Some(_) => {}
                None => {
                    n.until = Some(t + NOTIFICATION_TIME);
                    fx.push(Effect::WakeAfter(NOTIFICATION_TIME));
                }
            }
        }
        changed
    }

    pub(crate) fn notify_error(&mut self, text: String, fx: &mut Vec<Effect>) {
        self.last_error = Some(text.clone());
        self.notify(text, true, fx);
    }

    /// Show a message in the inputbar line for a moment.
    pub(crate) fn notify(&mut self, text: String, error: bool, fx: &mut Vec<Effect>) {
        let level = if error { crate::Level::Error } else { crate::Level::Info };
        self.notify_level(text, level, fx);
    }

    pub(crate) fn notify_level(&mut self, text: String, level: crate::Level, fx: &mut Vec<Effect>) {
        self.notification = Some(Notification { text, level, until: self.now.map(|t| t + NOTIFICATION_TIME) });
        fx.push(Effect::WakeAfter(NOTIFICATION_TIME));
    }

    /// Run a command from the shared table (or a `:set`/`:map` line handled by the config).
    pub(crate) fn run(
        &mut self,
        name: &str,
        args: &[String],
        count: Option<u32>,
        fx: &mut Vec<Effect>,
    ) -> Result<(), String> {
        let name = if name == "q" { "quit" } else { name };
        let Some((_, f, _)) = COMMANDS.iter().find(|(n, _, _)| *n == name) else {
            return Err(format!("unknown command: {name}"));
        };
        fx.extend(f(self, args, count)?);
        Ok(())
    }

    /// Apply one rc line typed at `:` (set, map, unmap) to the running config.
    pub(crate) fn apply_line(&mut self, words: &[String]) -> Result<(), String> {
        if let Some(d) = quire_config::parse_words(words)? {
            let mut config = self.config.clone();
            config.apply(&d)?;
            self.set_config(config);
        }
        Ok(())
    }

    pub(crate) fn set_config(&mut self, config: Config) {
        self.config = config;
        self.settings = Settings::from_config(&self.config);
        let first_alone = self.config.bool("first-page-alone");
        for v in &mut self.views {
            if let crate::Layout::Dual { .. } = v.layout {
                v.layout = crate::Layout::Dual { first_alone };
            }
        }
        self.relayout();
    }

    /// The page area changed (window, statusbar, padding): refit every view, keeping its place.
    pub(crate) fn relayout(&mut self) {
        let scale = self.scale;
        let panes = self.pane_views();
        for i in 0..self.views.len() {
            let k = panes.iter().position(|&v| v == i).unwrap_or(0);
            let r = self.pane_rect(k, panes.len());
            let old_w = self.views[i].viewport.0;
            let anchor = self.anchor_at(i, (old_w / 2.0) as f64, 0.0);
            let v = &mut self.views[i];
            v.viewport = (r.w, r.h);
            v.scale = scale;
            self.refit(i);
            self.restore(i, anchor, (r.w / 2.0) as f64, 0.0);
            self.align_text(i);
        }
    }

    pub fn frame(&self) -> Frame {
        let panes = self.pane_views();
        let mut pages = Vec::new();
        for (k, &i) in panes.iter().enumerate() {
            let pane = self.pane_rect(k, panes.len());
            for mut q in self.plan(i).1 {
                q.rect.x += pane.x;
                q.rect.y += pane.y;
                q.clip = pane;
                pages.push(q);
            }
        }
        pages.extend(self.peek_quads());
        let rotation = self.focused_index().map_or(0, |i| self.views[i].rotation);
        Frame { viewport: self.window, scale: self.scale, pages, rotation, ui: self.ui() }
    }

    fn ui(&self) -> Vec<quire_ui::Item> {
        let mut out = self.highlight_items();
        out.extend(self.ruler_items());
        out.extend(self.divider_items());
        out.extend(self.search_items());
        out.extend(self.hint_items());
        out.extend(self.peek_items());
        out.extend(self.bars());
        out
    }

    /// The statusbar, inputbar, completion or a notification.
    fn bars(&self) -> Vec<quire_ui::Item> {
        let c = |n: &str| self.config.color(n);
        let (w, h) = self.window;
        let lh = self.line_height();
        let y = h - lh;
        if let Some(p) = &self.picker {
            let line = p.line();
            let mut out = quire_ui::input(w, y, lh, &line, line.chars().count(), c("inputbar-bg"), c("inputbar-fg"));
            let colors = quire_ui::CompletionColors {
                bg: c("completion-bg"),
                fg: c("completion-fg"),
                highlight_bg: c("completion-highlight-bg"),
                highlight_fg: c("completion-highlight-fg"),
            };
            let max = self.config.int("n-completion-items").max(1) as usize;
            out.extend(quire_ui::completion(w, y, lh, &p.drawn_rows(), Some(p.selected), max, &colors));
            return out;
        }
        if self.mode == Mode::Command {
            let mut out =
                quire_ui::input(w, y, lh, &self.input.text, self.input.cursor, c("inputbar-bg"), c("inputbar-fg"));
            if let Some(comp) = &self.input.completion {
                let colors = quire_ui::CompletionColors {
                    bg: c("completion-bg"),
                    fg: c("completion-fg"),
                    highlight_bg: c("completion-highlight-bg"),
                    highlight_fg: c("completion-highlight-fg"),
                };
                let max = self.config.int("n-completion-items").max(1) as usize;
                out.extend(quire_ui::completion(w, y, lh, &comp.rows, comp.selected, max, &colors));
            }
            return out;
        }
        if let Some(n) = &self.notification {
            let (bg, fg) = match n.level {
                crate::Level::Error => (c("notification-error-bg"), c("notification-error-fg")),
                crate::Level::Warning => (c("notification-warning-bg"), c("notification-warning-fg")),
                crate::Level::Info => (c("notification-bg"), c("notification-fg")),
            };
            return quire_ui::bar(w, y, lh, &quire_ui::Line { left: &n.text, right: "", bg, fg });
        }
        if !self.statusbar_visible() {
            return vec![];
        }
        let (left, right) = self.statusbar_text();
        quire_ui::bar(
            w,
            y,
            lh,
            &quire_ui::Line { left: &left, right: &right, bg: c("statusbar-bg"), fg: c("statusbar-fg") },
        )
    }

    /// Left: the path with `~` for home. Right: pending keys, `[label (n/total)]`, zoom.
    pub fn statusbar_text(&self) -> (String, String) {
        let mut right = self.awaiting.map(|a| a.text().to_string()).unwrap_or_default();
        right.push_str(&self.matcher.pending_text());
        if let Some(c) = self.search_count() {
            if !right.is_empty() {
                right.push_str("  ");
            }
            right.push_str(&c);
        }
        let Some(i) = self.focused_index() else { return (String::new(), right) };
        let v = &self.views[i];
        let Some(doc) = self.doc(v.doc) else { return (String::new(), right) };
        let path = self.tilde(&doc.path);
        let page = self.current_page(i);
        let n = page + 1;
        let total = doc.pages.len();
        let label = doc.pages.get(page).and_then(|p| p.label.as_deref()).filter(|l| *l != n.to_string());
        if !right.is_empty() {
            right.push_str("  ");
        }
        match label {
            Some(l) if self.config.bool("use-page-labels") => right.push_str(&format!("[{l} ({n}/{total})]")),
            _ => right.push_str(&format!("[{n}/{total}]")),
        }
        right.push_str(&format!("  {}%", (v.zoom * 100.0).round()));
        if self.config.bool("recolor") {
            right.push_str("  [R]");
        }
        (path, right)
    }

    /// The page at the top of the view.
    pub(crate) fn current_page(&self, i: usize) -> usize {
        self.layout(i).page_at_y(self.views[i].scroll.1.max(0.0))
    }

    pub(crate) fn focused_index(&self) -> Option<usize> {
        let v = self.views.get(self.focused)?;
        self.doc(v.doc).map(|_| self.focused)
    }

    pub(crate) fn layout(&self, i: usize) -> DocLayout {
        let v = &self.views[i];
        DocLayout::with(&self.shown_pages(i), v.zoom as f64, self.settings.page_padding, v.layout)
    }

    /// The document's pages as the view shows them: width and height swapped when turned.
    fn shown_pages(&self, i: usize) -> Vec<crate::PageInfo> {
        let v = &self.views[i];
        let pages = self.doc(v.doc).map(|d| d.pages.as_slice()).unwrap_or(&[]);
        if !crate::tiles::turned(v.rotation) {
            return pages.to_vec();
        }
        pages.iter().map(|p| crate::PageInfo { width: p.height, height: p.width, ..p.clone() }).collect()
    }

    /// Turn the view's pages to `rotation`, keeping the page at the top in view.
    pub(crate) fn set_rotation(&mut self, i: usize, rotation: u16) {
        let page = self.current_page(i);
        self.views[i].rotation = rotation % 360;
        self.views[i].text_span = None;
        self.refit(i);
        let y = self.layout(i).pages.get(page).map_or(0.0, |p| p[1]);
        self.views[i].scroll.1 = y;
        self.clamp(i);
    }

    /// Zoom for the view's fit mode, or its current zoom when it has none. Fits the widest
    /// (and for fit page, the tallest) row, gaps included.
    pub(crate) fn refit(&mut self, i: usize) {
        let v = &self.views[i];
        if self.doc(v.doc).is_none() {
            return;
        }
        let (vw, vh) = (v.viewport.0 as f64, v.viewport.1 as f64);
        let pad = self.settings.page_padding;
        let rows = DocLayout::row_sizes(&self.shown_pages(i), v.layout);
        let fit_w = rows
            .iter()
            .filter(|r| r.0 > 0.0)
            .map(|&(w, _, gaps)| (vw - pad * gaps as f64).max(1.0) / w)
            .fold(f64::INFINITY, f64::min);
        let fit_h = rows.iter().filter(|r| r.1 > 0.0).map(|&(_, h, _)| vh / h).fold(f64::INFINITY, f64::min);
        if !fit_w.is_finite() || !fit_h.is_finite() {
            return;
        }
        let zoom = match v.fit {
            Fit::None => return,
            Fit::Width => fit_w,
            Fit::Page => fit_w.min(fit_h),
            Fit::TextWidth => match v.text_span {
                Some((l, r)) if r > l => (vw - 2.0 * TEXT_MARGIN).max(1.0) / (r - l),
                _ => fit_w,
            },
        };
        self.views[i].zoom = (zoom as f32).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Line the text's left edge up with the margin (fit text width).
    fn align_text(&mut self, i: usize) {
        let v = &mut self.views[i];
        if let (Fit::TextWidth, Some((left, _))) = (v.fit, v.text_span) {
            v.scroll.0 = left * v.zoom as f64 - TEXT_MARGIN;
        }
        self.clamp(i);
    }

    /// Ask the shell for the text bounds of the pages around the view that are not measured.
    pub(crate) fn want_text(&self, i: usize) -> Vec<Effect> {
        let v = &self.views[i];
        let n = self.doc(v.doc).map_or(0, |d| d.pages.len());
        let cur = self.current_page(i);
        let pages: Vec<u32> = (cur.saturating_sub(TEXT_PAGES_AROUND)..(cur + TEXT_PAGES_AROUND + 1).min(n))
            .filter(|&p| !self.text_bounds.contains_key(&(v.doc, p as u32)))
            .map(|p| p as u32)
            .collect();
        if pages.is_empty() { vec![] } else { vec![Effect::FindTextBounds { doc: v.doc, pages }] }
    }

    /// Fit text width from the measured pages around the view, or fall back to fit width when
    /// they hold no text. Waits (asking for bounds) while some are not measured yet.
    pub(crate) fn fit_text(&mut self, i: usize, fx: &mut Vec<Effect>) {
        self.views[i].fit = Fit::TextWidth;
        if self.views[i].text_span.is_none() {
            let wanted = self.want_text(i);
            if !wanted.is_empty() {
                fx.extend(wanted);
                return;
            }
            let v = &self.views[i];
            let Some(doc) = self.doc(v.doc) else { return };
            // The page frames at 100 %, so spans of pages in one row share a coordinate system.
            let l = DocLayout::with(&self.shown_pages(i), 1.0, self.settings.page_padding, v.layout);
            let cur = self.current_page(i);
            let around = cur.saturating_sub(TEXT_PAGES_AROUND)..(cur + TEXT_PAGES_AROUND + 1).min(doc.pages.len());
            let mut span: Option<(f64, f64)> = None;
            for p in around {
                let Some(Some(b)) = self.text_bounds.get(&(v.doc, p as u32)) else { continue };
                let info = &doc.pages[p];
                let b = crate::tiles::rotate_rect(*b, (info.width, info.height), v.rotation);
                let (x0, x1) = (l.pages[p][0] + b.x as f64, l.pages[p][0] + (b.x + b.w) as f64);
                span = Some(span.map_or((x0, x1), |(a, z)| (a.min(x0), z.max(x1))));
            }
            match span {
                Some(s) => self.views[i].text_span = Some(s),
                None => {
                    self.notify_error("fit text width: no text on these pages".into(), fx);
                    self.set_fit(i, Fit::Width);
                    return;
                }
            }
        }
        let page = self.current_page(i);
        let top = self.layout(i).pages.get(page).map_or(0.0, |p| p[1]);
        let within = self.views[i].scroll.1 - top;
        let old_zoom = self.views[i].zoom as f64;
        self.refit(i);
        // Keep the same spot of the top page in view vertically.
        let top = self.layout(i).pages.get(page).map_or(0.0, |p| p[1]);
        self.views[i].scroll.1 = top + within * self.views[i].zoom as f64 / old_zoom;
        self.align_text(i);
    }

    /// Switch the view's page arrangement, keeping the page at the top in view.
    pub(crate) fn set_layout(&mut self, i: usize, layout: crate::Layout) {
        let page = self.current_page(i);
        self.views[i].layout = layout;
        self.views[i].text_span = None;
        self.refit(i);
        let y = self.layout(i).pages.get(page).map_or(0.0, |p| p[1]);
        self.views[i].scroll.1 = y;
        self.clamp(i);
    }

    pub(crate) fn clamp(&mut self, i: usize) {
        let l = self.layout(i);
        let v = &mut self.views[i];
        let (vw, vh) = (v.viewport.0 as f64, v.viewport.1 as f64);
        let axis = |pos: f64, doc: f64, view: f64| {
            if doc <= view { (doc - view) / 2.0 } else { pos.clamp(0.0, doc - view) }
        };
        v.scroll = (axis(v.scroll.0, l.width, vw), axis(v.scroll.1, l.height, vh));
    }

    /// The page spot under viewport point `(px, py)`.
    pub(crate) fn anchor_at(&self, i: usize, px: f64, py: f64) -> Option<Anchor> {
        let l = self.layout(i);
        let v = &self.views[i];
        let (dx, dy) = (v.scroll.0 + px, v.scroll.1 + py);
        let page = l.page_at_y(dy);
        let [x, y, w, h] = *l.pages.get(page)?;
        let frac = |d: f64, o: f64, s: f64| if s > 0.0 { (d - o) / s } else { 0.0 };
        Some(Anchor { page, fx: frac(dx, x, w), fy: frac(dy, y, h) })
    }

    /// Scroll so the anchored page spot sits under viewport point `(px, py)`.
    pub(crate) fn restore(&mut self, i: usize, anchor: Option<Anchor>, px: f64, py: f64) {
        if let Some(a) = anchor {
            let l = self.layout(i);
            if let Some([x, y, w, h]) = l.pages.get(a.page.min(l.pages.len().saturating_sub(1))).copied() {
                self.views[i].scroll = (x + a.fx * w - px, y + a.fy * h - py);
            }
        }
        self.clamp(i);
    }

    pub(crate) fn zoom_about(&mut self, i: usize, zoom: f32, at: (f64, f64)) {
        let anchor = self.anchor_at(i, at.0, at.1);
        let v = &mut self.views[i];
        v.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        v.fit = Fit::None;
        self.restore(i, anchor, at.0, at.1);
    }

    pub(crate) fn set_fit(&mut self, i: usize, fit: Fit) {
        let (vw, vh) = self.views[i].viewport;
        let center = ((vw / 2.0) as f64, (vh / 2.0) as f64);
        let anchor = self.anchor_at(i, center.0, center.1);
        self.views[i].fit = fit;
        self.refit(i);
        self.restore(i, anchor, center.0, center.1);
    }

    /// Wanted tiles in priority order, and the visible pages with their sharp tiles.
    pub(crate) fn plan_view(&self, i: usize) -> (Vec<TileKey>, Vec<PageQuad>) {
        self.plan(i)
    }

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
        let rot = v.rotation;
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
            // The visible part of the page, back on the upright page the tiles are cut from.
            let shown =
                RectF { x: (ix0 - px) as f32, y: (iy0 - py) as f32, w: (ix1 - ix0) as f32, h: (iy1 - iy0) as f32 };
            let up = crate::tiles::unrotate_rect(shown, (pw as f32, ph as f32), rot);
            let (ux0, ux1) = (up.x as f64, (up.x + up.w) as f64);
            let (uy0, uy1) = (up.y as f64, (up.y + up.h) as f64);
            let (c0, c1) = (cell(ux0, last(tw)), cell(ux1 - 1e-6, last(tw)));
            let (r0, r1) = (cell(uy0, last(th)), cell(uy1 - 1e-6, last(th)));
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
                rotation: v.rotation,
                keep: self.keep_areas(i, p as u32, (px - x0, py - y0)),
                clip: RectF { x: 0.0, y: 0.0, w: vw as f32, h: vh as f32 },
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
