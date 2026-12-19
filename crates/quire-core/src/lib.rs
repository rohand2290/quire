//! Pure Rust state for Quire. No objc2, wgpu or PDFKit: builds and tests on any OS.
//!
//! The core is a state machine: the shell feeds it `Event`s, it answers with `Effect`s, and
//! `App::frame` describes what to draw.

pub mod app;
pub mod commands;
mod highlights;
mod hints;
mod images;
mod input;
pub mod layout;
mod mouse;
mod nav;
mod panes;
mod peek;
mod persist;
mod picker;
mod ruler;
mod search;
pub mod tiles;

pub use app::{App, Settings};
pub use quire_input::{Key, KeyPress, Mods};

/// How loud a notification is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

/// What keys do right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Keys go through the normal-mode keymap.
    Normal,
    /// Keys edit the `:` inputbar.
    Command,
}

pub type PageIndex = u32;
pub type DocId = u32;

/// Rect in PDF points, origin top-left of the page as displayed (after rotation).
/// Also used for logical-pixel rects in viewport space, where noted.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageInfo {
    pub width: f32,
    pub height: f32,
    pub rotation: u16,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<PageIndex>,
    pub y: f32,
    pub children: Vec<OutlineItem>,
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// A page of this document; `y` in displayed points from the page top, when given.
    Page {
        page: PageIndex,
        y: Option<f32>,
    },
    Url(String),
}

/// A link annotation: where it sits on its page (displayed points) and where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub rect: RectF,
    pub target: LinkTarget,
}

/// An open document as the core sees it: sizes only, no PDFKit objects.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub id: DocId,
    pub path: std::path::PathBuf,
    pub pages: Vec<PageInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    None,
    Width,
    Page,
    /// The width of the text, margins cropped (`zw`).
    TextWidth,
}

/// How pages are arranged in rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Single,
    /// Two pages per row; with `first_alone`, page 1 sits alone (a book's cover).
    Dual { first_alone: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub doc: DocId,
    /// Offset of the viewport's top-left corner in document space (logical px = points * zoom).
    /// Negative x centers a document narrower than the viewport.
    pub scroll: (f64, f64),
    /// 1.0 = 100 %: one PDF point per logical pixel.
    pub zoom: f32,
    pub fit: Fit,
    pub layout: Layout,
    /// Extra clockwise rotation on top of the page's own: 0, 90, 180 or 270.
    pub rotation: u16,
    /// For fit text width: the text's left and right edge in points, measured on the layout
    /// at 100 % zoom. None until measured.
    pub text_span: Option<(f64, f64)>,
    /// Logical px.
    pub viewport: (f32, f32),
    /// Backing scale factor (2.0 on Retina).
    pub scale: f32,
    /// A pinch is in progress: tiles are requested on a coarse scale ladder so the workers
    /// are not asked for a new scale every frame.
    pub pinching: bool,
}

/// A reading position that survives zoom, resize and layout changes: a page and how far
/// down it the top of the view is, as a fraction of the page's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos {
    pub page: PageIndex,
    pub fy: f64,
}

/// What is remembered about a document between launches.
#[derive(Clone, Debug, PartialEq)]
pub struct DocState {
    pub pos: Pos,
    pub zoom: f32,
    pub fit: Fit,
    pub dual: bool,
    pub rotation: u16,
    pub marks: Vec<(char, Pos)>,
}

/// A named spot in some file.
#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub name: String,
    pub path: std::path::PathBuf,
    pub pos: Pos,
}

/// One line of a page's text: its box (displayed points), its characters, and their text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub rect: RectF,
    pub start: u32,
    pub len: u32,
    pub text: String,
}

/// A reference in a page's text ("[12]", "Figure 3", "Eq. (4)", "Theorem 2.1"), with
/// where it points when that was found. Rects are displayed page points.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub rect: RectF,
    pub text: String,
    pub target: Option<(PageIndex, RectF)>,
}

/// A saved highlight: a character range on a page, in a letter's color, with its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub page: PageIndex,
    pub start: u32,
    pub len: u32,
    pub color: char,
    pub text: String,
}

/// The color for highlights made with `h<letter>`.
pub fn highlight_color(letter: char) -> [f32; 4] {
    // Yellow, green, blue, pink, orange, purple, by letter.
    const PALETTE: [[f32; 3]; 6] = [
        [0.98, 0.84, 0.18],
        [0.45, 0.85, 0.35],
        [0.35, 0.65, 0.98],
        [0.98, 0.45, 0.7],
        [0.98, 0.6, 0.2],
        [0.7, 0.5, 0.95],
    ];
    let k = (letter.to_ascii_lowercase() as u32).wrapping_sub('a' as u32) as usize % PALETTE.len();
    let [r, g, b] = PALETTE[k];
    [r, g, b, 0.35]
}

/// Square tile edge in device pixels.
pub const TILE: u32 = 1024;
/// Scale (device px per point, times 1000) of the small whole-page placeholder rendered for
/// every page near the viewport. A Letter page becomes 184 x 238 px.
pub const THUMB_SCALE_MILLI: u32 = 300;
pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub doc: DocId,
    pub page: PageIndex,
    pub scale_milli: u32,
    pub col: u16,
    pub row: u16,
}

/// Everything the shell can tell the core.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Trackpad (`precise`, in logical px) or mouse wheel (in lines). Positive dy scrolls
    /// toward the top of the document, as AppKit reports it.
    Scroll {
        dx: f64,
        dy: f64,
        precise: bool,
    },
    /// Pinch: multiply zoom by `factor`, keeping the document point under `at` (logical px,
    /// top-left origin) fixed.
    Magnify {
        factor: f64,
        at: (f32, f32),
    },
    /// The pinch gesture ended (AppKit's `NSEventPhaseEnded`).
    MagnifyEnded,
    Resize {
        width: f32,
        height: f32,
        scale: f32,
    },
    DocOpened(Document),
    /// The file behind `old` changed and was read again as `doc` (a new id: its tiles are
    /// new). Views keep their place, zoom and marks.
    DocReloaded {
        old: DocId,
        doc: Document,
    },
    Key(KeyPress),
    /// Text bounds the core asked for with `FindTextBounds`: per page, the union of its text
    /// in displayed points, or None for a page without text.
    TextBounds {
        doc: DocId,
        bounds: Vec<(PageIndex, Option<RectF>)>,
    },
    /// Some matches for a search still running, in displayed page points; a batch covers
    /// whole or part pages, and batches come outward from `App::search_start`. Hits are in
    /// the order met, so a backward search sends the later ones first (here and in the
    /// `SearchResults` that ends it).
    SearchPartial {
        doc: DocId,
        query: String,
        hits: Vec<(PageIndex, RectF)>,
    },
    /// The last matches of a search (all of them when none came before): it is finished.
    SearchResults {
        doc: DocId,
        query: String,
        hits: Vec<(PageIndex, RectF)>,
    },
    /// The links on pages the core asked about with `FindLinks`.
    Links {
        doc: DocId,
        links: Vec<(PageIndex, Vec<Link>)>,
    },
    /// The document's outline, asked for with `FindOutline`.
    Outline {
        doc: DocId,
        items: Vec<OutlineItem>,
    },
    /// The saved state of the document just opened.
    RestoreState(DocState),
    /// Every bookmark, asked for with `ListBookmarks`.
    Bookmarks(Vec<Bookmark>),
    /// Files to offer in the open picker: recently opened first, then PDFs in the folder.
    Files {
        recent: Vec<std::path::PathBuf>,
        folder: Vec<std::path::PathBuf>,
    },
    /// The subfolders and PDFs in `dir`, asked for with `ListDir`, each sorted by name.
    Dir {
        dir: std::path::PathBuf,
        dirs: Vec<std::path::PathBuf>,
        pdfs: Vec<std::path::PathBuf>,
    },
    /// Text line boxes of a page in reading order (displayed points), for the ruler.
    Lines {
        doc: DocId,
        page: PageIndex,
        lines: Vec<TextLine>,
    },
    /// The references on these pages.
    Refs {
        doc: DocId,
        refs: Vec<(PageIndex, Vec<Ref>)>,
    },
    /// Raster image areas on these pages (displayed points).
    Images {
        doc: DocId,
        images: Vec<(PageIndex, Vec<RectF>)>,
    },
    /// The pointer moved (window px), with Cmd held or not.
    Hover {
        at: (f32, f32),
        cmd: bool,
    },
    /// The primary button went down at `at` (window px). `clicks` counts quick clicks in a
    /// row: 2 selects a word, 3 a line. With `shift`, the selection is extended instead.
    MouseDown {
        at: (f32, f32),
        clicks: u32,
        shift: bool,
    },
    /// The pointer moved with the button down (window px).
    MouseDrag {
        at: (f32, f32),
    },
    /// The button came up (window px).
    MouseUp {
        at: (f32, f32),
    },
    /// The box of every character on a page (displayed points), by PDFKit character index,
    /// as `TextLine::start` counts them; zero-sized for characters without one.
    Chars {
        doc: DocId,
        page: PageIndex,
        boxes: Vec<RectF>,
    },
    /// The document's saved highlights.
    Highlights {
        doc: DocId,
        list: Vec<Highlight>,
    },
    /// A document opened for the second pane (`:split <path>`).
    SplitOpened(Document),
    /// Something the shell did for this window worked (an export was written).
    Message(String),
    /// Something the shell did for this window failed (`:open` of a missing file).
    Error(String),
    /// The current time. The shell sends one before each key press and when a `WakeAfter`
    /// it was asked for comes due; timeouts and notifications are measured from these.
    Tick(std::time::Instant),
    /// The rc file (or something it includes) changed and was parsed again. `errors` are
    /// formatted `file:line: message`.
    ConfigReloaded {
        config: Box<quire_config::Config>,
        errors: Vec<String>,
    },
    /// A named command with arguments, from a menu item now and from key bindings and `:`
    /// commands in M2. Both share one table.
    Command {
        name: String,
        args: Vec<String>,
        count: Option<u32>,
    },
}

/// Everything the core can ask the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Replace the set of wanted tiles, most important first. Tiles no longer listed may be
    /// dropped from the render queue.
    RequestTiles(Vec<TileKey>),
    Redraw,
    /// Send `Event::Tick` after this long (a key timeout or a notification ending).
    WakeAfter(std::time::Duration),
    OpenDocument(std::path::PathBuf),
    /// Open a document at a saved spot (a bookmark, a recent file).
    OpenDocumentAt {
        path: std::path::PathBuf,
        at: Option<Pos>,
    },
    /// Measure these pages' text and answer with `Event::TextBounds`.
    FindTextBounds {
        doc: DocId,
        pages: Vec<PageIndex>,
    },
    /// Find `query` in the document (smart case) and answer with `Event::SearchPartial` batches and
    /// a final `Event::SearchResults`.
    Search {
        doc: DocId,
        query: String,
    },
    /// Read these pages' links and answer with `Event::Links`.
    FindLinks {
        doc: DocId,
        pages: Vec<PageIndex>,
    },
    SaveBookmark(Bookmark),
    DeleteBookmark {
        name: String,
    },
    /// Answer with `Event::Bookmarks`.
    ListBookmarks,
    /// Answer with `Event::Files`: recent files, and the PDFs in `dir`.
    ListFiles {
        dir: Option<std::path::PathBuf>,
    },
    /// Answer with `Event::Dir`: the subfolders and PDFs in `dir`, for path completion.
    ListDir {
        dir: std::path::PathBuf,
    },
    /// Read the document's outline and answer with `Event::Outline`.
    FindOutline {
        doc: DocId,
    },
    /// Open a web link in the default browser.
    OpenUrl(String),
    /// Read a page's text lines and answer with `Event::Lines`.
    FindLines {
        doc: DocId,
        page: PageIndex,
    },
    /// Read the boxes of a page's characters and answer with `Event::Chars`.
    FindChars {
        doc: DocId,
        page: PageIndex,
    },
    SaveHighlight(Highlight),
    /// Put this text on the system clipboard.
    CopyText(String),
    /// Find the raster images on these pages and answer with `Event::Images`.
    FindImages {
        doc: DocId,
        pages: Vec<PageIndex>,
    },
    /// Find the references on these pages and answer with `Event::Refs`.
    FindRefs {
        doc: DocId,
        pages: Vec<PageIndex>,
    },
    /// Write `markdown` to `path`.
    ExportHighlights {
        path: std::path::PathBuf,
        markdown: String,
    },
    /// Open a document for a second pane; answer with `Event::SplitOpened`.
    OpenSplit(std::path::PathBuf),
    /// A document no pane shows any more: let its tiles go.
    CloseDoc(DocId),
    /// Read the rc file again (`:source`).
    SourceConfig,
    /// Read this document's file again and answer with `Event::DocReloaded`.
    ReloadDoc(DocId),
    ToggleFullscreen,
    Quit,
}

/// One screen, as plain data for the GPU.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Logical px.
    pub viewport: (f32, f32),
    pub scale: f32,
    pub pages: Vec<PageQuad>,
    /// Clockwise rotation of every page in `pages`: tiles are upright and turned when drawn.
    pub rotation: u16,
    /// Statusbar, inputbar, notifications and completion, drawn over the pages.
    pub ui: Vec<quire_ui::Item>,
}

/// A visible page: where it goes and which sharp tiles cover the visible part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct PageQuad {
    pub doc: DocId,
    pub page: PageIndex,
    /// Page size in points.
    pub size: (f32, f32),
    /// Destination in logical px, viewport coordinates (top-left origin).
    pub rect: RectF,
    /// The sharp scale for this frame.
    pub scale_milli: u32,
    pub tiles: Vec<TileKey>,
    /// Clockwise turn of this page's tiles (its view's rotation).
    pub rotation: u16,
    /// The pane this page is drawn in (logical px); nothing outside it is drawn.
    pub clip: RectF,
    /// Image areas to draw in true colors while recoloring, relative to `rect`'s
    /// top-left corner (logical px, as shown).
    pub keep: Vec<RectF>,
}
