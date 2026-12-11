# Rust PDF reader for macOS: design and build plan

Dec 11, 2026 · @Rohan

## Summary

Build **Quire** (working name), a native macOS PDF reader written in Rust that looks and behaves like zathura and adds sioyek-style tools for papers and problem sets. Apple's **PDFKit** does all PDF work: opening, rendering, text, links, outline and search. AppKit (through `objc2`) provides the window, menus and events, and **wgpu on Metal** draws page tiles, the zathura-style statusbar and inputbar, and recolors pages in a shader so themes switch instantly. The target is macOS 14 Sonoma or later on Apple silicon and Intel.

This document is written to be handed to a coding agent. Every section that the agent must implement has a code sketch with real crate APIs (checked against `objc2-pdf-kit` 0.3.2, `objc2-app-kit` 0.3.2, `objc2-core-graphics` 0.3.2, `objc2` 0.6.5 and `wgpu` 31 on Dec 11, 2026). Sketches show shape and API usage; they are not compiled, and the agent should fix small signature drift against docs.rs.

**Goals**

- Minimal chrome: the page fills the window, with a one-line statusbar and an inputbar that appears for `:` commands and `/` search.
- Vim-style modal keys, fully remappable from a plain-text rc file in the zathurarc style.
- Custom color schemes for the UI and PDF recoloring with configurable dark and light colors, plus a keep-hue mode.
- Native Mac behavior: opens from Finder and `open -a Quire file.pdf`, Open Recent menu, native fullscreen, trackpad pinch zoom, Retina and ProMotion.
- Fast: first page on screen in under 150 ms for a typical paper, scrolling at the display refresh rate.
- Paper and problem-set workflow: reference peek, reading ruler, split view, highlights, marks, and automatic reload whenever the PDF file changes on disk (for example when a `typst watch` run rewrites it).

**Non-goals for v1**

- Editing PDFs, filling forms, signing.
- Windows and Linux. PDFKit makes Quire macOS-only by design.
- EPUB and DjVu.
- Any zathura or sioyek name, logo or assets. The look is a similar minimal style built from scratch.

## Handoff notes for the coding agent

Work milestone by milestone (see Milestones). Do not start a milestone until the previous one meets its acceptance checks. Commit at least once per completed checklist item.

**Repository layout**

```text
quire/
  Cargo.toml                 # workspace
  rust-toolchain.toml        # stable, edition 2024
  crates/
    quire-app/               # binary: AppKit shell, main(), wiring
    quire-core/              # pure Rust state machine: views, modes, commands, jump list
    quire-config/            # rc parser, option registry, key-sequence parser
    quire-input/             # keymap trie, counts, timeouts
    quire-pdf/               # PDFKit wrapper: the ONLY crate with unsafe PDFKit calls
    quire-render/            # tile scheduler, worker threads, LRU cache
    quire-gpu/               # wgpu device, page quads, recolor shader, UI text
    quire-ui/                # statusbar, inputbar, completion, index, hints as draw lists
    quire-store/             # SQLite: history, marks, bookmarks, highlights
  assets/
    default.quirerc          # built-in bindings and options
    themes/                  # gruvbox-dark, nord, solarized-light, paper
    Info.plist
  tests/fixtures/            # text-paper.pdf, color-plots.pdf, scanned-pset.pdf, rotated.pdf, outline.pdf
```

**Rules**

- `quire-core`, `quire-config` and `quire-input` must not depend on objc2, wgpu or PDFKit, so they build and test on any OS with `cargo test`.
- All `unsafe` PDFKit and Core Graphics calls live in `quire-pdf` and `quire-app`, each block with a `// SAFETY:` comment.
- PDFKit objects are `!Send`. Never move a `PDFDocument`, `PDFPage` or `PDFSelection` across threads; send plain Rust data (`PageIndex`, `RectF`, `String`, byte buffers) instead.
- AppKit objects are main-thread only. Workers talk to the main thread through a channel plus a wake-up (see App shell).
- No panics on bad input: a broken PDF, a bad rc line or a missing file shows an error in the inputbar.
- Lints: `cargo clippy -- -D warnings` and `cargo fmt --check` pass on every commit.

**Test-driven development (required)**

Build every behavior test first. The loop for each item on a milestone checklist:

1. **Red.** Write one test that names the behavior (`reload_keeps_relative_position`, `count_prefix_repeats_scroll`). Run it and confirm it fails for the expected reason, not because it does not compile.
2. **Green.** Write the least code that makes it pass. No extra features, no speculative options.
3. **Refactor.** Clean up with all tests green. Run the whole suite.
4. **Commit.** Commit the failing test first (`test: ...`), then the implementation (`feat: ...`), so the history shows the order.

Bug fixes follow the same loop: first a test that reproduces the bug, then the fix.

**Where tests live**

| Crate | How it is tested | Runs on |
| --- | --- | --- |
| `quire-core` | Unit tests drive `App::handle(Event)` and assert on the returned `Effect`s and on view state; no PDFKit, no GPU | any OS |
| `quire-config`, `quire-input` | Unit tests for tokenizing, colors, includes, key parsing, the trie and counts | any OS |
| `quire-store` | Unit tests against an in-memory SQLite database | any OS |
| `quire-gpu` recolor math | CPU port of the shader functions, unit-tested; then golden-image tests that render fixture pages offscreen through the real shader | macOS |
| `quire-pdf` | Integration tests on `tests/fixtures/*.pdf`: page counts, sizes, rotation mapping, search hits, links, outline, pixel checks on rendered tiles | macOS |
| `quire-render` | Scheduler tests with a fake renderer (priority order, cancellation, no duplicate work) | any OS |
| `quire-app` | Kept thin on purpose; covered by the manual acceptance checks in Milestones | macOS, by hand |

**Test seams.** Core never calls PDFKit: it emits effects and receives events, so any scenario can be scripted as a list of events. Text features (ruler, reference peek, fit text width) take a `TextSource` trait instead of `PdfDoc`, so they are tested with fake page text and line boxes. The scheduler takes a `Renderer` trait, so its tests use a fake that records calls.

```rust
// quire-core/src/text.rs
pub trait TextSource {
    fn page_text(&self, page: PageIndex) -> String;
    fn line_at(&self, page: PageIndex, x: f32, y: f32) -> Option<RectF>;
    fn search(&self, query: &str) -> Vec<(PageIndex, RectF)>;
}
// quire-pdf implements it for PdfDoc; tests implement it for a FakeText { lines: Vec<(PageIndex, RectF, String)> }.
```

**Fixtures.** Commit small PDFs to `tests/fixtures/` and never regenerate them in CI: `text-paper.pdf` (two-column paper with citations, figures, equations and an outline), `color-plots.pdf`, `scanned-pset.pdf`, `rotated.pdf` (pages at 0, 90, 180, 270 degrees), `labels.pdf` (roman then arabic page labels) and `broken.pdf` (truncated). Record how each was made in `tests/fixtures/README.md`.

Coverage target: 80 percent line coverage on the pure crates, measured with `cargo llvm-cov` in CI. The only code allowed without a test written first is AppKit glue in `quire-app` and wgpu pipeline setup, which the acceptance checks and golden images cover.

**Definition of done for each milestone**

- [ ] Every behavior in the milestone has a test that was written and seen failing before the code (test commit precedes feature commit).
- [ ] `cargo test` passes on macOS; pure-crate tests also pass on Linux.
- [ ] Coverage on pure crates is at least 80 percent.
- [ ] Golden-image tests pass for the recolor modes (from M3).
- [ ] Acceptance checks in the Milestones section pass by hand on the fixture PDFs.
- [ ] README updated with new options and bindings.

## Platform and stack

PDFKit is the PDF engine, AppKit is the app shell, and wgpu draws. PDFKit ships with macOS, so there is no C library to build or bundle, the license question disappears, and text, search and links use the same engine as Preview. The trade-offs to design around: PDFKit objects cannot cross threads (each worker opens its own `PDFDocument`), PDFKit has no API for image regions (Quire scans page content with `CGPDFScanner` instead), and Quire is macOS-only.

| Layer | Crate | Used for |
| --- | --- | --- |
| PDF engine | `objc2-pdf-kit` 0.3.2 | `PDFDocument`, `PDFPage`, `PDFSelection`, `PDFOutline`, `PDFAnnotation`, actions |
| Rasterizing | `objc2-core-graphics` 0.3.2 | `CGBitmapContextCreate`, `CGPDFScanner` for image boxes |
| App shell | `objc2` 0.6.5, `objc2-app-kit` 0.3.2, `objc2-foundation` 0.3.2 | `NSApplication`, `NSWindow`, custom `NSView` subclass, menus, open-file events |
| Display timing | `objc2-quartz-core` 0.3.2 | `CADisplayLink` from `NSView::displayLinkWithTarget_selector` (macOS 14) |
| GPU | `wgpu` 31 (Metal) + `raw-window-handle` 0.6 | Page tile quads, recolor shader, UI quads |
| UI text | `glyphon` 0.12 | Statusbar, inputbar, completion, hints |
| Storage | `rusqlite` (bundled) | History, marks, bookmarks, highlights |
| Misc | `notify`, `crossbeam-channel`, `lru`, `regex`, `directories`, `anyhow`, `thiserror`, `log` + `env_logger` | File watching, channels, cache, reference patterns, paths, errors, logging |

**Workspace Cargo.toml**

```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
edition = "2024"
version = "0.1.0"
license = "MIT OR Apache-2.0"

[workspace.dependencies]
objc2 = "0.6.5"
objc2-foundation = "0.3.2"
objc2-app-kit = "0.3.2"
objc2-pdf-kit = { version = "0.3.2", features = ["objc2-core-graphics", "objc2-app-kit"] }
objc2-core-graphics = "0.3.2"
objc2-core-foundation = "0.3.2"
objc2-quartz-core = "0.3.2"
wgpu = { version = "31", default-features = false, features = ["metal", "wgsl"] }
raw-window-handle = "0.6"
glyphon = "0.12"
rusqlite = { version = "0.37", features = ["bundled"] }
notify = "8"
crossbeam-channel = "0.5"
lru = "0.16"
regex = "1"
directories = "6"
anyhow = "1"
thiserror = "2"
log = "0.4"
env_logger = "0.11"
pollster = "0.4"
parking_lot = "0.12"
dispatch2 = "0.3"
sha2 = "0.10"
bytemuck = { version = "1", features = ["derive"] }
```

The objc2 framework crates enable every class by default, so feature flags are only needed for cross-framework methods (for example `PDFPage::drawWithBox_toContext` needs `objc2-core-graphics`). Pin minor versions of rusqlite, notify and lru to whatever is current when the agent starts; the versions above are a starting point.

## Architecture

The core is a pure state machine: AppKit events go in, a list of effects comes out, and the shell carries the effects out (render tiles, run a search, redraw, copy text). Core never calls PDFKit or the GPU, so all navigation, keymap and layout logic is unit-tested without a Mac.

&#91;embedded content: architecture · main thread, workers, PDFKit wrapper\]

**Core types** (`quire-core/src/lib.rs`)

```rust
pub type PageIndex = u32;
pub type DocId = u32;

/// Rect in PDF points, origin top-left of the page as displayed (after rotation).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RectF { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

#[derive(Clone, Debug)]
pub struct PageInfo { pub width: f32, pub height: f32, pub rotation: u16, pub label: Option<String> }

#[derive(Clone, Debug)]
pub struct OutlineItem { pub title: String, pub page: Option<PageIndex>, pub y: f32, pub children: Vec<OutlineItem> }

pub struct Document {
    pub id: DocId,
    pub path: std::path::PathBuf,
    pub hash: [u8; 32],          // SHA-256 of the file, key for marks/highlights
    pub pages: Vec<PageInfo>,
    pub outline: Vec<OutlineItem>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit { None, Width, Page, TextWidth }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout { Single, Dual { first_alone: bool } }

pub struct View {
    pub doc: DocId,
    pub scroll: (f64, f64),       // document-space offset in points * zoom
    pub zoom: f32,                 // 1.0 = 100 %
    pub fit: Fit,
    pub layout: Layout,
    pub rotation: u16,             // extra user rotation, 0/90/180/270
    pub viewport: (f32, f32),      // logical px
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mode { Normal, Visual, Index, Hints, Presentation, Input(InputKind) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputKind { Command, SearchForward, SearchBackward }

/// Everything the shell can tell the core.
pub enum Event {
    Key(quire_input::KeyPress),
    Scroll { dx: f64, dy: f64, precise: bool },
    Magnify { factor: f64, at: (f32, f32) },
    Mouse(MouseEvent),
    Resize { width: f32, height: f32, scale: f32 },
    DocOpened(Document),
    SearchResults { doc: DocId, query: String, hits: Vec<(PageIndex, RectF)> },
    LineAt { page: PageIndex, rect: RectF },
    FileChanged(std::path::PathBuf),
    DocReloaded { old: DocId, doc: Document },
    ReloadFailed { path: std::path::PathBuf, reason: String },
    ConfigReloaded(quire_config::Config),
    OpenPath(std::path::PathBuf),
    Tick(std::time::Instant),
}

/// Everything the core can ask the shell to do.
pub enum Effect {
    OpenDocument(std::path::PathBuf),
    ReopenDocument { old: DocId, path: std::path::PathBuf },
    RequestTiles(Vec<TileKey>),
    CancelTilesExcept(Vec<TileKey>),
    Search { doc: DocId, query: String, backwards: bool },
    FindLine { doc: DocId, page: PageIndex, at: (f32, f32) },
    Redraw,
    SetTitle(String),
    Copy(String),
    OpenUrl(String),
    Persist(StoreOp),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileKey { pub doc: DocId, pub page: PageIndex, pub scale_milli: u32, pub col: u16, pub row: u16 }

impl App {
    pub fn handle(&mut self, ev: Event) -> Vec<Effect> { /* match on mode, then event */ todo!() }
    pub fn frame(&self) -> Frame { /* visible page quads + UI draw list for the GPU */ todo!() }
}
```

`Frame` is a plain description of one screen: a list of page quads (tile keys, destination rects, recolor flag) and a UI draw list (rects and text runs with colors). The GPU crate only draws a `Frame`; it holds no app state.

## App shell

The shell is a plain AppKit app built with `objc2`: an app delegate, one `NSWindow` per document, and a custom `CanvasView` (an `NSView` subclass) that receives keys, scrolls and pinches and hosts the wgpu surface. A `CADisplayLink` drives drawing while something is animating or dirty and is paused when idle to save battery. Worker threads wake the main thread with `dispatch2::DispatchQueue::main().exec_async`.

**main and the app delegate** (`quire-app/src/main.rs`)

```rust
use std::cell::{OnceCell, RefCell};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, sel, MainThreadOnly, DefinedClass};
use objc2_app_kit::*;
use objc2_foundation::*;

#[derive(Default)]
struct DelegateIvars {
    windows: RefCell<Vec<Retained<NSWindow>>>,
    shell: OnceCell<std::rc::Rc<RefCell<crate::Shell>>>,   // owns App, Gpu, Scheduler
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateIvars]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _n: &NSNotification) {
            let mtm = self.mtm();
            crate::menu::install_main_menu(mtm);          // Quire, File (Open, Open Recent), View, Window
            let shell = crate::Shell::new(mtm);           // loads config, starts workers
            let _ = self.ivars().shell.set(shell);
            // Files passed on the command line: `quire paper.pdf`
            for path in std::env::args().skip(1) {
                self.open_path(std::path::PathBuf::from(path));
            }
        }

        // Finder double-click, `open -a Quire x.pdf`, drag onto Dock icon.
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            for url in urls.iter() {
                if let Some(p) = unsafe { url.path() } {
                    self.open_path(std::path::PathBuf::from(p.to_string()));
                }
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quit_after_last(&self, _app: &NSApplication) -> bool { true }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars::default());
        unsafe { msg_send![super(this), init] }
    }
    fn open_path(&self, path: std::path::PathBuf) {
        let shell = self.ivars().shell.get().expect("launched").clone();
        let window = crate::window::make_document_window(self.mtm(), shell, path);
        self.ivars().windows.borrow_mut().push(window);
    }
}

fn main() {
    env_logger::init();
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
}
```

**The canvas view** (`quire-app/src/canvas.rs`)

```rust
use objc2_quartz_core::CADisplayLink;

pub struct CanvasIvars {
    pub shell: std::rc::Rc<RefCell<crate::Shell>>,
    pub view_id: usize,                      // index into App.views
    pub link: OnceCell<Retained<CADisplayLink>>,
}

define_class!(
    // SAFETY: NSView may be subclassed; we only override documented methods.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CanvasIvars]
    pub struct CanvasView;

    impl CanvasView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool { true }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool { true }            // top-left origin, matches core

        // Catch Cmd-combos before the menu does, so rc maps like <D-r> work.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, ev: &NSEvent) -> bool {
            self.dispatch_key(ev, /*from_equivalent=*/ true)
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, ev: &NSEvent) { self.dispatch_key(ev, false); }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, ev: &NSEvent) {
            let (dx, dy, precise) = unsafe {
                (ev.scrollingDeltaX(), ev.scrollingDeltaY(), ev.hasPreciseScrollingDeltas())
            };
            self.send(quire_core::Event::Scroll { dx, dy, precise });
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, ev: &NSEvent) {
            let p = self.convertPoint_fromView(unsafe { ev.locationInWindow() }, None);
            let factor = 1.0 + unsafe { ev.magnification() };
            self.send(quire_core::Event::Magnify { factor, at: (p.x as f32, p.y as f32) });
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0);
            self.send(quire_core::Event::Resize { width: size.width as f32, height: size.height as f32, scale: scale as f32 });
        }

        // Called once per display refresh while the link is unpaused.
        #[unsafe(method(onFrame:))]
        fn on_frame(&self, _link: &CADisplayLink) {
            let mut shell = self.ivars().shell.borrow_mut();
            shell.drain_worker_messages();          // tiles, search hits, file events
            let still_busy = shell.draw(self.ivars().view_id);
            if !still_busy { self.pause_link(true); }
        }
    }
);

impl CanvasView {
    fn send(&self, ev: quire_core::Event) {
        let effects = self.ivars().shell.borrow_mut().app.handle(ev);
        self.ivars().shell.borrow_mut().run_effects(effects);
        self.pause_link(false);                     // wake drawing
    }

    fn start_display_link(&self) {
        // macOS 14+: NSView vends a display link tied to the screen it is on.
        let link = unsafe { self.displayLinkWithTarget_selector(self, sel!(onFrame:)) };
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        let _ = self.ivars().link.set(link);
    }

    fn pause_link(&self, paused: bool) {
        if let Some(l) = self.ivars().link.get() { unsafe { l.setPaused(paused) } }
    }
}
```

**Key events to KeyPress.** Use `charactersIgnoringModifiers` for the base character, `modifierFlags` for Ctrl, Option, Shift and Command, and `keyCode` for named keys (Escape 53, Return 36, Tab 48, Delete 51, arrows 123 to 126, PageUp 116, PageDown 121, Home 115, End 119, F5 96). In input mode, append `characters` (with modifiers applied) to the inputbar text instead. IME composition is out of scope for v1.

```rust
fn key_press(ev: &NSEvent) -> Option<quire_input::KeyPress> {
    use quire_input::{Key, KeyPress, Mods};
    let flags = unsafe { ev.modifierFlags() };
    let mods = Mods {
        ctrl: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        shift: flags.contains(NSEventModifierFlags::Shift),
        cmd: flags.contains(NSEventModifierFlags::Command),
    };
    let key = match unsafe { ev.keyCode() } {
        53 => Key::Esc, 36 => Key::Enter, 48 => Key::Tab, 51 => Key::Backspace,
        123 => Key::Left, 124 => Key::Right, 125 => Key::Down, 126 => Key::Up,
        116 => Key::PageUp, 121 => Key::PageDown, 115 => Key::Home, 119 => Key::End,
        96 => Key::F(5), 49 => Key::Space,
        _ => {
            let s = unsafe { ev.charactersIgnoringModifiers() }?.to_string();
            let c = s.chars().next()?;
            // Shift is folded into the character for printable keys: 'G', not Shift+g.
            return Some(KeyPress { key: Key::Char(if mods.shift { c.to_ascii_uppercase() } else { c }),
                                   mods: Mods { shift: false, ..mods } });
        }
    };
    Some(KeyPress { key, mods })
}
```

**wgpu surface on the view**

```rust
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, RawDisplayHandle, AppKitDisplayHandle};

pub fn create_surface(instance: &wgpu::Instance, view: &CanvasView) -> wgpu::Surface<'static> {
    view.setWantsLayer(true);
    let ns_view = std::ptr::NonNull::from(view).cast();
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::AppKit(AppKitWindowHandle::new(ns_view)),
    };
    // SAFETY: the view outlives the surface; both are dropped when the window closes.
    unsafe { instance.create_surface_unsafe(target) }.expect("metal surface")
}
```

Configure the surface with `PresentMode::Fifo` (vsync), format `Bgra8UnormSrgb`, and the view's pixel size (`bounds * backingScaleFactor`). Reconfigure on `Resize` and when `viewDidChangeBackingProperties` fires (moving between a Retina and a non-Retina screen).

## PDFKit backend

`quire-pdf` wraps PDFKit in a small safe API that returns plain Rust types. A `PdfDoc` is deliberately `!Send`: each thread that needs PDFKit opens its own copy from the file path. Every job on a worker thread runs inside `objc2::rc::autoreleasepool`, otherwise PDFKit's autoreleased objects pile up and memory grows without bound.

**Coordinate spaces.** PDFKit page space has its origin at the bottom-left of the media box and ignores `/Rotate`. Core uses displayed space: points, origin at the top-left of the crop box after rotation. All conversion happens in `to_display`, and nothing outside `quire-pdf` sees PDFKit coordinates. Unit-test it with `tests/fixtures/rotated.pdf` (pages at 0, 90, 180 and 270 degrees).

```rust
// quire-pdf/src/lib.rs
use std::path::{Path, PathBuf};
use objc2::rc::Retained;
use objc2::AllocAnyThread;
use objc2_foundation::{NSString, NSURL, NSPoint, NSRect, NSRange, NSStringCompareOptions};
use objc2_pdf_kit::{PDFDocument, PDFPage, PDFDisplayBox, PDFOutline, PDFActionGoTo, PDFActionURL};
use quire_core::{PageIndex, PageInfo, RectF, OutlineItem};

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("cannot open {0}")] Open(PathBuf),
    #[error("document is password protected")] Locked,
    #[error("page {0} out of range")] Page(PageIndex),
    #[error("bitmap allocation failed")] Bitmap,
}

pub struct PdfDoc { doc: Retained<PDFDocument>, path: PathBuf }

impl PdfDoc {
    pub fn open(path: &Path) -> Result<Self, PdfError> {
        let s = NSString::from_str(&path.to_string_lossy());
        let url = NSURL::fileURLWithPath(&s);
        // SAFETY: valid file URL; PDFDocument has no thread affinity, only !Send.
        let doc = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }
            .ok_or_else(|| PdfError::Open(path.into()))?;
        if unsafe { doc.isLocked() } { return Err(PdfError::Locked); }
        Ok(Self { doc, path: path.into() })
    }

    pub fn unlock(&self, password: &str) -> bool {
        unsafe { self.doc.unlockWithPassword(&NSString::from_str(password)) }
    }

    pub fn page_count(&self) -> u32 { unsafe { self.doc.pageCount() as u32 } }

    fn page(&self, i: PageIndex) -> Result<Retained<PDFPage>, PdfError> {
        unsafe { self.doc.pageAtIndex(i as usize) }.ok_or(PdfError::Page(i))
    }

    pub fn page_info(&self, i: PageIndex) -> Result<PageInfo, PdfError> {
        let p = self.page(i)?;
        let b = unsafe { p.boundsForBox(PDFDisplayBox::CropBox) };
        let rotation = (unsafe { p.rotation() }.rem_euclid(360)) as u16;
        let (w, h) = if rotation % 180 == 90 { (b.size.height, b.size.width) } else { (b.size.width, b.size.height) };
        let label = unsafe { p.label() }.map(|s| s.to_string());
        Ok(PageInfo { width: w as f32, height: h as f32, rotation, label })
    }

    /// PDFKit page space -> displayed space (top-left origin, rotation applied).
    fn to_display(page: &PDFPage, r: NSRect) -> RectF {
        let c = unsafe { page.boundsForBox(PDFDisplayBox::CropBox) };
        let rot = unsafe { page.rotation() }.rem_euclid(360);
        let (cx, cy, cw, ch) = (c.origin.x, c.origin.y, c.size.width, c.size.height);
        let map = |x: f64, y: f64| -> (f64, f64) {
            match rot {
                90  => (y - cy, x - cx),
                180 => (cx + cw - x, y - cy),
                270 => (cy + ch - y, cx + cw - x),
                _   => (x - cx, cy + ch - y),
            }
        };
        let (x0, y0) = map(r.origin.x, r.origin.y);
        let (x1, y1) = map(r.origin.x + r.size.width, r.origin.y + r.size.height);
        RectF { x: x0.min(x1) as f32, y: y0.min(y1) as f32, w: (x1 - x0).abs() as f32, h: (y1 - y0).abs() as f32 }
    }
    // The inverse, from_display(page, x, y) -> NSPoint, follows the same table.
}
```

**Rendering a tile.** Draw into a `CGBitmapContext` that wraps a Rust `Vec<u8>`. With `PremultipliedLast | ByteOrder32Big` the bytes are RGBA, row 0 is the top of the image, and the buffer uploads straight into an `Rgba8UnormSrgb` texture. The page is painted on opaque white, so premultiplication does not matter.

```rust
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGColorSpace, CGContext, CGImageAlphaInfo,
    CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_core_foundation::{CGRect, CGPoint, CGSize};

/// A tile in device pixels within the displayed page at `scale` (points -> pixels).
pub struct TileRect { pub x: u32, pub y: u32, pub w: u32, pub h: u32 }

impl PdfDoc {
    pub fn render_tile(&self, i: PageIndex, scale: f64, t: &TileRect) -> Result<Vec<u8>, PdfError> {
        let page = self.page(i)?;
        let info = self.page_info(i)?;
        let (w, h) = (t.w as usize, t.h as usize);
        let mut buf = vec![0u8; w * h * 4];
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        let bitmap_info = CGImageAlphaInfo::PremultipliedLast.0 | CGBitmapInfo::ByteOrder32Big.0;
        // SAFETY: buf outlives ctx (ctx is dropped at the end of this function).
        let ctx = unsafe {
            CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), bitmap_info)
        }.ok_or(PdfError::Bitmap)?;
        let c = Some(&*ctx);
        CGContext::set_interpolation_quality(c, CGInterpolationQuality::High);
        CGContext::set_rgb_fill_color(c, 1.0, 1.0, 1.0, 1.0);
        CGContext::fill_rect(c, CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)));
        // CG's origin is the bitmap's bottom-left; shift so this tile's slice of the page lands in it.
        let page_h_px = info.height as f64 * scale;
        CGContext::translate_ctm(c, -(t.x as f64), -(page_h_px - (t.y + t.h) as f64));
        CGContext::scale_ctm(c, scale, scale);
        // drawWithBox applies the crop-box origin and /Rotate. Verify on rotated.pdf in M0;
        // if rotation is missing, call page.transformContext_forBox(&ctx, CropBox) first.
        unsafe { page.drawWithBox_toContext(PDFDisplayBox::CropBox, &ctx) };
        drop(ctx);
        Ok(buf)
    }
}
```

**Text, search, links and outline**

```rust
impl PdfDoc {
    /// Smart case: case-insensitive unless the query has an uppercase letter.
    pub fn search(&self, query: &str) -> Vec<(PageIndex, RectF)> {
        let mut opts = NSStringCompareOptions::DiacriticInsensitiveSearch;
        if !query.chars().any(char::is_uppercase) { opts |= NSStringCompareOptions::CaseInsensitiveSearch; }
        let sels = unsafe { self.doc.findString_withOptions(&NSString::from_str(query), opts) };
        let mut out = Vec::new();
        for sel in sels.iter() {
            for page in unsafe { sel.pages() }.iter() {
                let idx = unsafe { self.doc.indexForPage(&page) } as PageIndex;
                let r = unsafe { sel.boundsForPage(&page) };
                out.push((idx, Self::to_display(&page, r)));
            }
        }
        out
    }

    pub fn page_text(&self, i: PageIndex) -> String {
        self.page(i).ok().and_then(|p| unsafe { p.string() }).map(|s| s.to_string()).unwrap_or_default()
    }

    /// Bounding box of characters [start, start+len) on a page, one rect per line.
    pub fn text_rects(&self, i: PageIndex, start: usize, len: usize) -> Vec<RectF> {
        let Ok(p) = self.page(i) else { return vec![] };
        let Some(sel) = (unsafe { p.selectionForRange(NSRange::new(start, len)) }) else { return vec![] };
        unsafe { sel.selectionsByLine() }.iter()
            .map(|line| Self::to_display(&p, unsafe { line.boundsForPage(&p) }))
            .collect()
    }

    /// Line under a displayed-space point: the reading ruler and line selection use this.
    pub fn line_at(&self, i: PageIndex, x: f32, y: f32) -> Option<RectF> {
        let p = self.page(i).ok()?;
        let pt = Self::from_display(&p, x, y);
        let sel = unsafe { p.selectionForLineAtPoint(pt) }?;
        Some(Self::to_display(&p, unsafe { sel.boundsForPage(&p) }))
    }

    pub fn links(&self, i: PageIndex) -> Vec<Link> {
        let Ok(p) = self.page(i) else { return vec![] };
        let mut out = Vec::new();
        for a in unsafe { p.annotations() }.iter() {
            let rect = Self::to_display(&p, unsafe { a.bounds() });
            let Some(action) = (unsafe { a.action() }) else { continue };
            if let Ok(goto) = action.clone().downcast::<PDFActionGoTo>() {
                let dest = unsafe { goto.destination() };
                if let Some(tp) = unsafe { dest.page() } {
                    let page = unsafe { self.doc.indexForPage(&tp) } as PageIndex;
                    let y = Self::to_display(&tp, NSRect::new(unsafe { dest.point() }, Default::default())).y;
                    out.push(Link { rect, target: LinkTarget::Page { page, y } });
                }
            } else if let Ok(u) = action.downcast::<PDFActionURL>() {
                if let Some(url) = unsafe { u.URL() }.and_then(|u| unsafe { u.absoluteString() }) {
                    out.push(Link { rect, target: LinkTarget::Url(url.to_string()) });
                }
            }
        }
        out
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        fn walk(doc: &PdfDoc, node: &PDFOutline) -> Vec<OutlineItem> {
            (0..unsafe { node.numberOfChildren() }).filter_map(|k| {
                let child = unsafe { node.childAtIndex(k) }?;
                let title = unsafe { child.label() }.map(|s| s.to_string()).unwrap_or_default();
                let (page, y) = unsafe { child.destination() }
                    .and_then(|d| unsafe { d.page() }.map(|p| (p, unsafe { d.point() })))
                    .map(|(p, pt)| (Some(unsafe { doc.doc.indexForPage(&p) } as PageIndex),
                                    PdfDoc::to_display(&p, NSRect::new(pt, Default::default())).y))
                    .unwrap_or((None, 0.0));
                Some(OutlineItem { title, page, y, children: walk(doc, &child) })
            }).collect()
        }
        unsafe { self.doc.outlineRoot() }.map(|root| walk(self, &root)).unwrap_or_default()
    }
}

pub struct Link { pub rect: RectF, pub target: LinkTarget }
pub enum LinkTarget { Page { page: PageIndex, y: f32 }, Url(String) }
```

Some link annotations carry a `destination` instead of an action; check `PDFAnnotation::destination` as a fallback in `links`.

## Rendering pipeline

On every scroll, zoom or resize, core computes the visible pages, splits them into 1024 by 1024 px tiles at the current scale (zoom times the Retina factor) and emits `RequestTiles` for what is visible plus one screen ahead. The scheduler drops queued jobs that are no longer wanted, workers render with PDFKit, and finished buffers come back to the main thread to be uploaded as textures. Until a sharp tile arrives, the GPU stretches the best cached tile of that page at another scale, so the screen is never blank.

**Scheduler and workers** (`quire-render/src/lib.rs`)

```rust
use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::Arc};
use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::Mutex;
use quire_core::{DocId, TileKey};

pub const TILE: u32 = 1024;

pub enum Job { Open { doc: DocId, path: PathBuf }, Close(DocId), Tile(TileKey) }
pub enum Done { Tile { key: TileKey, w: u32, h: u32, rgba: Vec<u8>, image_mask: Vec<quire_core::RectF> }, Error(String) }

/// Newest-first work list shared by workers. Core replaces the wanted set each frame.
#[derive(Default)]
struct Queue { wanted: Vec<TileKey>, in_flight: std::collections::HashSet<TileKey> }

pub struct Scheduler { queue: Arc<Mutex<Queue>>, ctl: Vec<Sender<Job>>, pub done: Receiver<Done>, wake: Arc<dyn Fn() + Send + Sync> }

thread_local! {
    // Each worker keeps its own PDFKit documents. PdfDoc is !Send, so it never leaves the thread.
    static DOCS: RefCell<HashMap<DocId, quire_pdf::PdfDoc>> = RefCell::new(HashMap::new());
}

impl Scheduler {
    pub fn new(workers: usize, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let queue = Arc::new(Mutex::new(Queue::default()));
        let (done_tx, done) = unbounded();
        let mut ctl = Vec::new();
        for n in 0..workers {
            let (tx, rx) = unbounded::<Job>();
            ctl.push(tx);
            let (q, done_tx, wake) = (queue.clone(), done_tx.clone(), wake.clone());
            std::thread::Builder::new().name(format!("render-{n}")).spawn(move || {
                worker_loop(rx, q, done_tx, wake)
            }).unwrap();
        }
        Self { queue, ctl, done, wake }
    }

    /// Broadcast document lifecycle to every worker so each opens its own copy.
    pub fn open(&self, doc: DocId, path: PathBuf) { for tx in &self.ctl { let _ = tx.send(Job::Open { doc, path: path.clone() }); } }
    pub fn close(&self, doc: DocId) { for tx in &self.ctl { let _ = tx.send(Job::Close(doc)); } }

    /// Replace the wanted set (visible first, then prefetch). Cheap; called every frame that changes.
    pub fn want(&self, tiles: Vec<TileKey>) { self.queue.lock().wanted = tiles; }
}

fn worker_loop(rx: Receiver<Job>, q: Arc<Mutex<Queue>>, done: Sender<Done>, wake: Arc<dyn Fn() + Send + Sync>) {
    loop {
        // Lifecycle messages first.
        while let Ok(job) = rx.try_recv() {
            match job {
                Job::Open { doc, path } => DOCS.with(|d| match quire_pdf::PdfDoc::open(&path) {
                    Ok(pd) => { d.borrow_mut().insert(doc, pd); }
                    Err(e) => { let _ = done.send(Done::Error(e.to_string())); }
                }),
                Job::Close(doc) => DOCS.with(|d| { d.borrow_mut().remove(&doc); }),
                Job::Tile(_) => {}
            }
        }
        // Take the most important tile nobody else is rendering.
        let key = { let mut g = q.lock(); let k = g.wanted.iter().copied().find(|k| !g.in_flight.contains(k)); if let Some(k) = k { g.in_flight.insert(k); } k };
        let Some(key) = key else { std::thread::park_timeout(std::time::Duration::from_millis(4)); continue };
        objc2::rc::autoreleasepool(|_| {
            DOCS.with(|d| {
                if let Some(doc) = d.borrow().get(&key.doc) {
                    let scale = key.scale_milli as f64 / 1000.0;
                    let info = doc.page_info(key.page).unwrap();
                    let (pw, ph) = ((info.width as f64 * scale).ceil() as u32, (info.height as f64 * scale).ceil() as u32);
                    let t = quire_pdf::TileRect { x: key.col as u32 * TILE, y: key.row as u32 * TILE,
                                                 w: TILE.min(pw - key.col as u32 * TILE), h: TILE.min(ph - key.row as u32 * TILE) };
                    match doc.render_tile(key.page, scale, &t) {
                        Ok(rgba) => { let image_mask = doc.image_rects(key.page); let _ = done.send(Done::Tile { key, w: t.w, h: t.h, rgba, image_mask }); }
                        Err(e) => { let _ = done.send(Done::Error(e.to_string())); }
                    }
                }
            });
        });
        q.lock().in_flight.remove(&key);
        wake();   // main thread: DispatchQueue::main().exec_async(|| unpause display link)
    }
}
```

Replace the `park_timeout` poll with a `Condvar` once it works; it is there to keep the first version simple. Use 3 render workers by default (`render-threads` option). Cache `page_info` and `image_rects` per page inside the worker so they are computed once.

**Tile cache and upload** (`quire-gpu/src/tiles.rs`)

```rust
pub struct GpuTile { pub tex: wgpu::Texture, pub view: wgpu::TextureView, pub bytes: usize, pub size: (u32, u32) }

pub struct TileCache { lru: lru::LruCache<TileKey, GpuTile>, bytes: usize, budget: usize }

impl TileCache {
    pub fn insert(&mut self, dev: &wgpu::Device, queue: &wgpu::Queue, key: TileKey, w: u32, h: u32, rgba: &[u8]) {
        let tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("page tile"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,   // sampling returns linear RGB for the shader
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let view = tex.create_view(&Default::default());
        let bytes = (w * h * 4) as usize;
        self.bytes += bytes;
        if let Some((_, old)) = self.lru.push(key, GpuTile { tex, view, bytes, size: (w, h) }) { self.bytes -= old.bytes; }
        while self.bytes > self.budget { if let Some((_, t)) = self.lru.pop_lru() { self.bytes -= t.bytes } else { break } }
    }

    /// Exact tile, else the closest scale of the same page region for a blurry placeholder.
    pub fn best(&mut self, key: &TileKey) -> Option<&GpuTile> { /* exact hit, else scan same doc/page */ todo!() }
}
```

`cache-size` defaults to 512 MB of tile memory. One 1024 by 1024 tile is 4 MB, so the default holds 128 tiles, about 20 Retina pages at fit-width on a 14-inch screen.

**Drawing a frame.** One render pass: clear to `default-bg`, draw each visible tile as a textured quad through the page pipeline (recolor shader), draw search highlights, selections, link hints and the ruler as translucent quads, then the statusbar and inputbar backgrounds and the glyphon text on top.

## Look and feel

The window is a dark canvas with pages stacked vertically, no toolbar, no sidebar and no scrollbars. Two text lines sit at the bottom, both in a monospace font from the config.

- **Statusbar** (always shown, toggle with `Ctrl-n`): left side shows the file path with `~` for home; right side shows `[page/total]`, the page label when it differs (for example `iv`), zoom percent and a mode tag such as `-- VISUAL --` or `[R]` when recoloring is on.
- **Inputbar** (shown only while typing): replaces the statusbar line for `:` commands and `/` or `?` search, with a completion list that grows upward, one item per line, the selected item in the highlight color.
- **Notifications**: errors and info messages flash in the inputbar line for 2 seconds in `notification-error-bg` or `notification-bg`.
- **Index view** (`Tab`): the outline replaces the page view as an indented tree navigated with `j`, `k`, `l`, `h` and `Enter`, styled like the completion list.
- **Link hints** (`f`): each visible link gets a small label in the highlight colors; typing the label follows it.
- **Pages**: a configurable gap between pages (`page-padding`, default 1 px), centered horizontally, with `default-bg` around them.

**Every color is a config option**, so a theme is just a file of `set` lines. The full list:

| Group | Options |
| --- | --- |
| Canvas | `default-bg`, `default-fg` |
| Statusbar | `statusbar-bg`, `statusbar-fg` |
| Inputbar | `inputbar-bg`, `inputbar-fg` |
| Completion | `completion-bg`, `completion-fg`, `completion-highlight-bg`, `completion-highlight-fg`, `completion-group-bg`, `completion-group-fg` |
| Notifications | `notification-bg`, `notification-fg`, `notification-error-bg`, `notification-error-fg`, `notification-warning-bg`, `notification-warning-fg` |
| Search and selection | `highlight-color`, `highlight-active-color`, `highlight-fg`, `selection-color` |
| Index | `index-bg`, `index-fg`, `index-active-bg`, `index-active-fg` |
| Recolor | `recolor-darkcolor`, `recolor-lightcolor` |
| Reading aids | `ruler-color`, `ruler-dim` |

Ship four built-in themes as rc files: a gruvbox-like dark, a Nord-like cool dark, a Solarized-like light and a plain paper theme. Users add their own with `include ~/.config/quire/themes/mytheme`.

## PDF recoloring

Recoloring runs in the page fragment shader, never on the CPU bitmaps. Tiles are always rendered in true color and cached; `Ctrl-r` or a theme change only updates a uniform buffer, so the switch is instant and the cache stays valid.

| Option | Default | Effect |
| --- | --- | --- |
| `recolor` | `false` | Turn recoloring on or off |
| `recolor-darkcolor` | `#ebdbb2` | Color that black ink becomes (the text color) |
| `recolor-lightcolor` | `#1d2021` | Color that white paper becomes (the background) |
| `recolor-keephue` | `false` | Keep hue and saturation of colored content, remap only lightness |
| `recolor-images` | `false` | When false, raster images keep their true colors |
| `recolor-gamma` | `1.0` | Curve on the lightness map, to soften or sharpen contrast |

**Plain mode.** Luminance l from linear RGB blends between the two colors, so paper (l = 1) becomes the light color and ink (l = 0) the dark color:

```latex
l = 0.2126\,R + 0.7152\,G + 0.0722\,B, \qquad \text{out} = C_{dark} + l^{\gamma}\,(C_{light} - C_{dark})
```

**Keep-hue mode.** Convert to OKLab (L, a, b), remap only L between the two theme colors' lightness, keep a and b, add the theme tint in proportion to lightness so gray text picks up the theme color, convert back and clamp to gamut. Red plot lines stay red and stay readable on a dark background.

```latex
L' = L_{dark} + L^{\gamma}\,(L_{light} - L_{dark}), \qquad (a', b') = (a, b) + \mathrm{mix}\big((a,b)_{dark}, (a,b)_{light}, L\big)
```

**Uniforms** (`quire-gpu/src/recolor.rs`). Colors are converted to linear RGB and OKLab on the CPU once per config change.

```rust
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RecolorUniforms {
    pub dark: [f32; 4],        // linear RGB, a unused
    pub light: [f32; 4],
    pub dark_lab: [f32; 4],    // OKLab of dark color
    pub light_lab: [f32; 4],
    pub mode: u32,             // 0 off, 1 plain, 2 keep-hue
    pub skip_images: u32,      // 1 when recolor-images = false
    pub gamma: f32,
    pub image_count: u32,      // rects used in `images`
    pub images: [[f32; 4]; 16],// image rects in page UV (x0, y0, x1, y1), 0..1
}

pub fn hex_to_linear(hex: &str) -> [f32; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let srgb = [(v >> 16) & 255, (v >> 8) & 255, v & 255].map(|c| c as f32 / 255.0);
    srgb.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
}
```

The global part (colors, mode, gamma) lives in one buffer; the per-page image rects go in a small per-quad buffer (or a dynamic-offset uniform). Pages with more than 16 images fall back to recoloring everything on that page.

**Shader** (`quire-gpu/src/page.wgsl`)

```wgsl
struct Recolor {
    dark: vec4<f32>, light: vec4<f32>,
    dark_lab: vec4<f32>, light_lab: vec4<f32>,
    mode: u32, skip_images: u32, gamma: f32, image_count: u32,
    images: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> rc: Recolor;
@group(1) @binding(0) var tile_tex: texture_2d<f32>;
@group(1) @binding(1) var tile_samp: sampler;

struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) page_uv: vec2<f32> };

fn cbrt(x: f32) -> f32 { return sign(x) * pow(abs(x), 1.0 / 3.0); }

fn to_oklab(c: vec3<f32>) -> vec3<f32> {
    let l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    let m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    let s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    let l_ = cbrt(l); let m_ = cbrt(m); let s_ = cbrt(s);
    return vec3<f32>(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_);
}

fn from_oklab(c: vec3<f32>) -> vec3<f32> {
    let l_ = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
    let m_ = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
    let s_ = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
    let l = l_ * l_ * l_; let m = m_ * m_ * m_; let s = s_ * s_ * s_;
    return vec3<f32>(
         4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s);
}

fn in_image(p: vec2<f32>) -> bool {
    for (var i = 0u; i < rc.image_count; i = i + 1u) {
        let r = rc.images[i];
        if (p.x >= r.x && p.y >= r.y && p.x <= r.z && p.y <= r.w) { return true; }
    }
    return false;
}

@fragment
fn fs_page(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tile_tex, tile_samp, in.uv).rgb;   // linear (Rgba8UnormSrgb)
    if (rc.mode == 0u || (rc.skip_images == 1u && in_image(in.page_uv))) {
        return vec4<f32>(c, 1.0);
    }
    if (rc.mode == 1u) {
        let l = pow(clamp(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0), rc.gamma);
        return vec4<f32>(mix(rc.dark.rgb, rc.light.rgb, l), 1.0);
    }
    var lab = to_oklab(c);
    let t = pow(clamp(lab.x, 0.0, 1.0), rc.gamma);
    lab.x = mix(rc.dark_lab.x, rc.light_lab.x, t);
    lab = vec3<f32>(lab.x, lab.yz + mix(rc.dark_lab.yz, rc.light_lab.yz, t));
    return vec4<f32>(clamp(from_oklab(lab), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
```

The surface format is `Bgra8UnormSrgb`, so the shader outputs linear values and Metal encodes them to sRGB. Port `to_oklab`, `from_oklab` and both modes to Rust in `quire-gpu/src/recolor.rs` for unit tests (white maps to the light color, black to the dark color, pure red keeps hue within 2 degrees in keep-hue mode).

**Image regions.** PDFKit has no API for where images sit on a page, so `quire-pdf` scans the page content stream with `CGPDFScanner`. It tracks the current transform through `q`, `Q` and `cm`, and on `Do` checks whether the named XObject has `/Subtype /Image`; if so, the unit square under the current transform is the image's box. Inline images (`BI` ... `EI`) are handled the same way. Form XObjects are not descended into in v1.

```rust
// quire-pdf/src/images.rs (sketch; the crate exposes these C functions as free fns)
struct ScanState { ctm: [f64; 6], stack: Vec<[f64; 6]>, rects: Vec<NSRect>, xobjects: CGPDFDictionaryRef }

unsafe extern "C-unwind" fn op_q(_s: CGPDFScannerRef, info: *mut c_void) {
    let st = &mut *(info as *mut ScanState); st.stack.push(st.ctm);
}
unsafe extern "C-unwind" fn op_big_q(_s: CGPDFScannerRef, info: *mut c_void) {
    let st = &mut *(info as *mut ScanState); if let Some(m) = st.stack.pop() { st.ctm = m; }
}
unsafe extern "C-unwind" fn op_cm(s: CGPDFScannerRef, info: *mut c_void) {
    let st = &mut *(info as *mut ScanState);
    let mut v = [0.0f64; 6];
    for k in (0..6).rev() { CGPDFScannerPopNumber(s, &mut v[k]); }   // operands pop in reverse
    st.ctm = concat(v, st.ctm);                                        // new = v x ctm
}
unsafe extern "C-unwind" fn op_do(s: CGPDFScannerRef, info: *mut c_void) {
    let st = &mut *(info as *mut ScanState);
    let mut name: *const c_char = std::ptr::null();
    if !CGPDFScannerPopName(s, &mut name) { return; }
    // Look up name in /Resources /XObject, read /Subtype; if it is /Image:
    if xobject_is_image(st.xobjects, name) { st.rects.push(unit_square_bbox(st.ctm)); }
}

impl PdfDoc {
    pub fn image_rects(&self, i: PageIndex) -> Vec<RectF> {
        // page.pageRef() -> CGPDFPage; CGPDFContentStreamCreateWithPage; CGPDFOperatorTableCreate;
        // set callbacks for "q", "Q", "cm", "Do", "BI"; CGPDFScannerCreate(stream, table, &mut state);
        // CGPDFScannerScan; release all three; map state.rects through to_display; normalize by page size.
        todo!()
    }
}
```

This is the riskiest piece of recoloring, so it ships in M5. M3 ships plain and keep-hue modes with `recolor-images` treated as true.

## Config format

Keep the zathurarc shape: one command per line, read from `~/.config/quire/quirerc`, reloaded live when the file changes or on `:source`. It is easy to diff, easy to share as a dotfile, and familiar to anyone coming from zathura. A TOML file was considered and rejected because key maps read worse in it.

**Grammar**

- `set <option> <value>`: strings may be quoted; booleans are `true` or `false`; colors are `#rrggbb`, `#rrggbbaa` or `rgba(r,g,b,a)`.
- `map [mode] <keys> <command> [argument]`: modes are `normal`, `fullscreen`, `presentation`, `index`, `visual`; the default is `normal`.
- `unmap [mode] <keys>` and `unmap-all`.
- `include <path>`: pulls in a theme or a shared file, with `~` expanded and cycles detected.
- `#` starts a comment.
- Key syntax: plain characters, `<C-d>`, `<S-Space>`, `<D-c>` for Command, `<A-x>` for Option, `<Tab>`, `<Esc>`, `<CR>`, and sequences such as `gg` or `zi`.

Parse errors never block startup: the bad line is skipped and reported in the inputbar with its line number.

**Example**

```
# ~/.config/quire/quirerc
include ~/.config/quire/themes/gruvbox-dark

set font                "JetBrains Mono 12"
set page-padding        2
set scroll-step         60
set adjust-open         width
set selection-clipboard clipboard
set window-title-basename true

set recolor             true
set recolor-keephue     true
set recolor-images      false

set reload-debounce     150

map <C-d>  scroll half-down
map <C-u>  scroll half-up
map D      toggle_page_mode
map <D-r>  recolor
map gr     ruler toggle
unmap      q
map ZZ     quit
```

```
# ~/.config/quire/themes/gruvbox-dark
set default-bg              "#1d2021"
set statusbar-bg            "#282828"
set statusbar-fg            "#ebdbb2"
set inputbar-bg             "#1d2021"
set inputbar-fg             "#ebdbb2"
set completion-highlight-bg "#458588"
set highlight-color         "rgba(250,189,47,0.5)"
set highlight-active-color  "rgba(254,128,25,0.5)"
set recolor-darkcolor       "#ebdbb2"
set recolor-lightcolor      "#1d2021"
```

**Parser and option registry** (`quire-config/src/lib.rs`)

Options live in one static table, so `:set` completion, type checking, the README option list and defaults all come from the same place. The parser is line-based and returns errors with line numbers instead of failing.

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum Value { Bool(bool), Int(i64), Float(f64), Str(String), Color([f32; 4]) }

#[derive(Clone, Copy)]
pub enum Kind { Bool, Int, Float, Str, Color }

pub struct OptionSpec { pub name: &'static str, pub kind: Kind, pub default: &'static str, pub help: &'static str }

pub static OPTIONS: &[OptionSpec] = &[
    OptionSpec { name: "font",               kind: Kind::Str,   default: "Menlo 12", help: "UI font family and size" },
    OptionSpec { name: "page-padding",       kind: Kind::Int,   default: "1",        help: "Gap between pages in px" },
    OptionSpec { name: "scroll-step",        kind: Kind::Int,   default: "40",       help: "Points per j/k" },
    OptionSpec { name: "adjust-open",        kind: Kind::Str,   default: "width",    help: "none | width | page | text" },
    OptionSpec { name: "recolor",            kind: Kind::Bool,  default: "false",    help: "Recolor pages" },
    OptionSpec { name: "recolor-darkcolor",  kind: Kind::Color, default: "#ebdbb2",  help: "Ink becomes this" },
    OptionSpec { name: "recolor-lightcolor", kind: Kind::Color, default: "#1d2021",  help: "Paper becomes this" },
    OptionSpec { name: "recolor-keephue",    kind: Kind::Bool,  default: "false",    help: "Keep hue of colored content" },
    OptionSpec { name: "recolor-images",     kind: Kind::Bool,  default: "false",    help: "Also recolor raster images" },
    OptionSpec { name: "recolor-gamma",      kind: Kind::Float, default: "1.0",      help: "Lightness curve" },
    OptionSpec { name: "render-threads",     kind: Kind::Int,   default: "3",        help: "Render worker count" },
    OptionSpec { name: "cache-size",         kind: Kind::Int,   default: "512",      help: "Tile cache in MB" },
    OptionSpec { name: "default-bg",         kind: Kind::Color, default: "#1d2021",  help: "Canvas color" },
    // ... every color option from the Look and feel table, plus reload-debounce, use-page-labels,
    //     selection-clipboard, window-title-basename, ruler-color, ruler-dim
];

#[derive(Debug)]
pub enum Directive {
    Set { name: String, value: Value },
    Map { mode: Option<String>, keys: Vec<quire_input::KeyPress>, command: String, args: Vec<String> },
    Unmap { mode: Option<String>, keys: Vec<quire_input::KeyPress> },
    UnmapAll,
    Include(std::path::PathBuf),
}

#[derive(Debug)]
pub struct ParseError { pub file: std::path::PathBuf, pub line: usize, pub msg: String }

/// Split a line into words, honoring double quotes and backslash escapes; stop at an unquoted '#'.
pub fn tokenize(line: &str) -> Vec<String> { /* small state machine */ todo!() }

pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            6 => Some([((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]),
            8 => Some([((v >> 24) & 255) as f32 / 255.0, ((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]),
            _ => None,
        };
    }
    let inner = s.strip_prefix("rgba(")?.strip_suffix(')')?;
    let p: Vec<f32> = inner.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    (p.len() == 4).then(|| [p[0] / 255.0, p[1] / 255.0, p[2] / 255.0, p[3]])
}

pub fn parse_file(path: &std::path::Path, seen: &mut Vec<std::path::PathBuf>) -> (Vec<Directive>, Vec<ParseError>) {
    let mut out = Vec::new();
    let mut errs = Vec::new();
    let canon = path.canonicalize().unwrap_or(path.into());
    if seen.contains(&canon) { errs.push(ParseError { file: path.into(), line: 0, msg: "include cycle".into() }); return (out, errs); }
    seen.push(canon);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    for (n, raw) in text.lines().enumerate() {
        let words = tokenize(raw);
        let Some(cmd) = words.first() else { continue };
        let err = |msg: &str| ParseError { file: path.into(), line: n + 1, msg: msg.into() };
        match (cmd.as_str(), &words[1..]) {
            ("set", [name, value]) => match typed_value(name, value) {
                Ok(v) => out.push(Directive::Set { name: name.clone(), value: v }),
                Err(m) => errs.push(err(&m)),
            },
            ("set", [name]) => out.push(Directive::Set { name: name.clone(), value: Value::Bool(true) }),
            ("map", rest) | ("unmap", rest) => match parse_map(cmd, rest) { Ok(d) => out.push(d), Err(m) => errs.push(err(&m)) },
            ("unmap-all", []) => out.push(Directive::UnmapAll),
            ("include", [p]) => {
                let p = expand_tilde(p, path.parent());
                let (d, e) = parse_file(&p, seen); out.extend(d); errs.extend(e);
            }
            _ => errs.push(err(&format!("unknown command: {raw}"))),
        }
    }
    (out, errs)
}
```

Apply directives in order onto a `Config` that starts from `assets/default.quirerc` (embedded with `include_str!`). Watch the rc file and every included file with `notify`; on change, re-parse, and if it parses, send `Event::ConfigReloaded`.

## Keybindings and commands

Defaults follow vim and zathura conventions so muscle memory carries over. Every binding is a `map` line in a built-in default rc that users can override. Keys are matched by a trie per mode, with a count prefix (`12G`, `3j`) and a 1-second timeout for ambiguous sequences such as `g` versus `gg`. Standard macOS shortcuts (`Cmd-q`, `Cmd-w`, `Cmd-o`, `Cmd-c`, `Cmd-f`) also work.

| Area | Keys | Action |
| --- | --- | --- |
| Scroll | `j` `k` `h` `l`, arrows | Scroll by `scroll-step` |
| Scroll | `Ctrl-d` `Ctrl-u`, `Space` `Shift-Space` | Half page / full page down and up |
| Pages | `J` `K`, `PageDown` `PageUp` | Next / previous page |
| Pages | `gg` `G`, `<n>G` | First / last / page n (uses page labels when `use-page-labels` is on) |
| Pages | `H` `L` | Top / bottom of current page |
| Zoom | `+` `-` `=` | Zoom in / out / reset |
| Zoom | `a` `s`, `zw` | Fit page / fit width / fit text width (crop margins) |
| Layout | `d`, `r`, `Ctrl-n` | Toggle two-page mode, rotate 90 degrees, toggle statusbar |
| Layout | `F11` or `Ctrl-Cmd-f`, `F5` | Fullscreen, presentation mode |
| Search | `/` `?`, `n` `N` | Search forward / backward, next / previous match |
| Links | `f`, `F` | Follow link with hints, show link target without following |
| Index | `Tab` | Open outline; `j` `k` move, `l` `h` expand and collapse, `Enter` jumps |
| Marks | `m<a-z>`, `'<a-z>` | Set mark, jump to mark (saved per file across sessions) |
| Jumps | `Ctrl-o` `Ctrl-i`, `''` | Back / forward through jump history, swap to last position |
| Recolor | `Ctrl-r` | Toggle recoloring |
| Selection | `v`, `y` | Visual mode by mouse or keyboard, copy selection |
| Files | `o`, `R`, `q` | Open with fuzzy file finder, reload, quit |
| Help | `?` in index, `:help` | Show bindings for the current mode |

**Commands** (typed after `:` with tab completion): `open`, `close`, `reload`, `set`, `map`, `source`, `page <n>`, `zoom <pct>`, `theme <name>`, `bmark <name>`, `blist`, `bdelete`, `mark`, `highlights`, `print`, `export-highlights <path>`, `split`, `info`, `quit`.

Sioyek-style bindings added on top are listed with each feature in the next section.

**Keymap trie and dispatch** (`quire-input/src/lib.rs`)

One trie per mode. A key press either completes a binding, extends a pending prefix (`g` waiting for `g`), adds to the count (`1`, `2` before `G`), or is unbound. When a pending prefix is itself bound (rare) and no key follows within `keymap-timeout` ms (default 1000), the prefix's own binding fires on `Event::Tick`.

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key { Char(char), Esc, Enter, Tab, Backspace, Space, Up, Down, Left, Right, PageUp, PageDown, Home, End, F(u8) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods { pub ctrl: bool, pub alt: bool, pub shift: bool, pub cmd: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyPress { pub key: Key, pub mods: Mods }

#[derive(Clone, Debug, PartialEq)]
pub struct Binding { pub command: String, pub args: Vec<String> }

#[derive(Default)]
struct Node { binding: Option<Binding>, next: std::collections::HashMap<KeyPress, Node> }

#[derive(Default)]
pub struct Keymap { root: Node }

pub enum Lookup { Fire { binding: Binding, count: Option<u32> }, Pending, Unbound }

impl Keymap {
    pub fn bind(&mut self, keys: &[KeyPress], b: Binding) {
        let mut n = &mut self.root;
        for k in keys { n = n.next.entry(*k).or_default(); }
        n.binding = Some(b);
    }
    pub fn unbind(&mut self, keys: &[KeyPress]) { /* walk and clear binding; prune empty nodes */ }
}

/// Per-mode input state machine.
#[derive(Default)]
pub struct Matcher { pending: Vec<KeyPress>, count: Option<u32> }

impl Matcher {
    pub fn feed(&mut self, map: &Keymap, k: KeyPress) -> Lookup {
        // Digits build a count, except a leading 0 (reserved for future "0" binding).
        if let Key::Char(c @ '0'..='9') = k.key {
            if self.pending.is_empty() && k.mods == Mods::default() && !(c == '0' && self.count.is_none()) {
                self.count = Some(self.count.unwrap_or(0).saturating_mul(10) + c.to_digit(10).unwrap());
                return Lookup::Pending;
            }
        }
        self.pending.push(k);
        let mut n = &map.root;
        for p in &self.pending {
            match n.next.get(p) { Some(c) => n = c, None => { self.reset(); return Lookup::Unbound; } }
        }
        if n.next.is_empty() {
            let out = Lookup::Fire { binding: n.binding.clone().unwrap(), count: self.count };
            self.reset();
            out
        } else {
            Lookup::Pending
        }
    }
    pub fn reset(&mut self) { self.pending.clear(); self.count = None; }
    pub fn pending_text(&self) -> String { /* "12g" shown at the right of the statusbar */ todo!() }
}

/// Parse "gg", "<C-d>", "<S-Space>", "<D-r>", "<A-x>", "<Tab>", "<CR>", "<Esc>" into key presses.
pub fn parse_keys(s: &str) -> Result<Vec<KeyPress>, String> { /* small lexer over '<...>' groups */ todo!() }
```

**Command dispatch** (`quire-core/src/commands.rs`). Bindings and `:` commands share one table, so anything bindable is also typeable and vice versa.

```rust
pub type CommandFn = fn(&mut App, args: &[String], count: Option<u32>) -> Result<Vec<Effect>, String>;

pub static COMMANDS: &[(&str, CommandFn, &str)] = &[
    ("scroll",            cmd_scroll,       "scroll <down|up|left|right|half-down|half-up|full-down|full-up>"),
    ("goto",              cmd_goto,         "goto <top|bottom|page N>"),
    ("zoom",              cmd_zoom,         "zoom <in|out|reset|PCT>"),
    ("adjust",            cmd_adjust,       "adjust <width|page|text|none>"),
    ("search",            cmd_search,       "search <forward|backward|next|prev>"),
    ("recolor",           cmd_recolor,      "toggle recoloring"),
    ("toggle_page_mode",  cmd_dual,         "toggle two-page layout"),
    ("rotate",            cmd_rotate,       "rotate 90 degrees"),
    ("follow",            cmd_follow,       "show link hints"),
    ("index",             cmd_index,        "open outline"),
    ("mark",              cmd_mark,         "set mark <a-z>"),
    ("jump",              cmd_jump,         "jump <back|forward|mark X>"),
    ("ruler",             cmd_ruler,        "ruler <toggle|next|prev>"),
    ("set",               cmd_set,          "set <option> <value>"),
    ("open",              cmd_open,         "open <path>"),
    ("reload",            cmd_reload,       "reload document"),
    ("quit",              cmd_quit,         "quit"),
    // bmark, blist, bdelete, highlights, export-highlights, split, theme, info ...
];

fn cmd_scroll(app: &mut App, args: &[String], count: Option<u32>) -> Result<Vec<Effect>, String> {
    let n = count.unwrap_or(1) as f64;
    let step = app.config.int("scroll-step") as f64;
    let v = app.focused_view_mut();
    let page_h = v.viewport.1 as f64;
    match args.first().map(String::as_str) {
        Some("down") => v.scroll.1 += step * n,
        Some("up") => v.scroll.1 -= step * n,
        Some("half-down") => v.scroll.1 += page_h / 2.0 * n,
        Some("half-up") => v.scroll.1 -= page_h / 2.0 * n,
        Some("full-down") => v.scroll.1 += page_h * n,
        Some("full-up") => v.scroll.1 -= page_h * n,
        Some("left") => v.scroll.0 -= step * n,
        Some("right") => v.scroll.0 += step * n,
        other => return Err(format!("scroll: bad argument {other:?}")),
    }
    app.clamp_scroll();
    Ok(app.visible_tile_effects())
}
```

The default bindings live in `assets/default.quirerc` as ordinary `map` lines, for example `map j scroll down`, `map <C-d> scroll half-down`, `map gg goto top`, `map G goto bottom`, `map <C-r> recolor`.

## Features for papers and problem sets

These are the sioyek-inspired additions, chosen for reading papers (constant jumps to references, figures and equations) and working problem sets (flipping between a question, notes and solutions while the PDF is rebuilt in the background). The PDFKit column names the call each feature rests on.

| Feature | Keys | What it does | PDFKit / API | Milestone |
| --- | --- | --- | --- | --- |
| Fit text width | `zw` | Crops margins using the union of text line boxes | `selectionsByLine` over the page | M3 |
| Jump list | `Ctrl-o` `Ctrl-i` | Every jump (link, reference, search, `G`) is pushed, so returning is one key | none (core) | M4 |
| Page labels | `<n>G` | Jumps by printed page numbers (roman front matter, journal offsets) | `PDFPage::label` | M4 |
| Bookmarks | `:bmark`, `:blist` | Named positions with fuzzy search across files | SQLite | M4 |
| Auto-reload | automatic | On file change, reopen and keep page, zoom and scroll | `notify` + reopen `PDFDocument` | M4 |
| Fuzzy open | `o` | Recent files and current folder, restoring last position | SQLite | M4 |
| Reference peek | `gd` on hint, `Cmd`-hover | Finds `[12]`, `Figure 3`, `Eq. (4)`, `Theorem 2.1`, previews the target in a floating box | link annotations first, else `page.string` + regex + `findString` | M5 |
| Reading ruler | `gr`, then `j` `k` | Highlights the current line and dims the rest | `selectionForLineAtPoint` | M5 |
| Split view | `:split`, `Ctrl-w v`, `Ctrl-w w` | Two views side by side: problem left, solutions or notes right | none (two `View`s, one window) | M5 |
| Highlights | `v` select, then `ha` to `hz` | Colored highlights by letter, stored in SQLite by file hash, exported as Markdown | `selectionForRange`, `characterIndexAtPoint` | M5 |
| Image-preserving recolor | `set recolor-images false` | Photos keep true colors in dark themes | `CGPDFScanner` | M5 |
| Presentation mode | `F5` | One page at a time, centered, no UI | none | M6 |

**Auto-reload.** Quire integrates with no editor or compiler. It only watches the open PDF and reloads it when the file changes, whatever wrote it. Three details make this reliable:

- **Watch the folder, not the file.** Many tools write a temp file and rename it over the PDF, which replaces the file and silently ends a watch on the old one. Watch the parent directory non-recursively and filter events by file name; this also survives the file being deleted and recreated.
- **Debounce, then wait for a complete file.** Wait until no event has arrived for `reload-debounce` ms (default 150). Then require that size and modification time are stable across two checks 50 ms apart, the file starts with `%PDF-`, and `%%EOF` appears in its last 1024 bytes. Give up after 2 seconds and show `[reload pending]` in the statusbar; the next change event retries.
- **Keep the reader's place.** Before reloading, record each view's anchor: page index, position within that page as a fraction of page height, horizontal offset, zoom and fit. After reloading, restore it, clamping to the last page if pages were removed. If the new file fails to open, keep showing the old version. If the SHA-256 is unchanged, do nothing.

Tests to write first (these are the red tests for this feature):

```rust
// quire-core/tests/reload.rs
#[test]
fn reload_keeps_page_offset_and_zoom() {
    let mut app = test_app_with_doc(10, (612.0, 792.0));          // 10 Letter pages
    app.handle(Event::Key(key("5G")));                             // go to page 5
    app.handle(Event::Scroll { dx: 0.0, dy: 200.0, precise: true });
    app.handle(Event::Key(key("+")));
    let before = app.focused_view().anchor(app.doc(0));
    let fx = app.handle(Event::FileChanged("/tmp/a.pdf".into()));
    assert!(fx.iter().any(|e| matches!(e, Effect::ReopenDocument { .. })));
    app.handle(Event::DocReloaded { old: 0, doc: fake_doc(10, (612.0, 792.0)) });
    assert_eq!(app.focused_view().anchor(app.current_doc()), before);
}

#[test]
fn reload_clamps_when_pages_removed() {
    let mut app = test_app_with_doc(10, (612.0, 792.0));
    app.handle(Event::Key(key("9G")));
    app.handle(Event::FileChanged("/tmp/a.pdf".into()));
    app.handle(Event::DocReloaded { old: 0, doc: fake_doc(4, (612.0, 792.0)) });
    assert_eq!(app.focused_view().anchor(app.current_doc()).page, 3);
}

#[test]
fn reload_failure_keeps_old_document() {
    let mut app = test_app_with_doc(10, (612.0, 792.0));
    app.handle(Event::ReloadFailed { path: "/tmp/a.pdf".into(), reason: "truncated".into() });
    assert_eq!(app.current_doc().pages.len(), 10);
    assert!(app.status_text().contains("reload"));
}

// quire-app/src/watch.rs (pure helper, unit-tested on any OS)
#[test]
fn incomplete_pdf_is_rejected() {
    assert!(!is_complete_pdf(b"%PDF-1.7\n1 0 obj", 4096));
    assert!(is_complete_pdf(b"%PDF-1.7\n...trailer\n%%EOF\n", 4096));
    assert!(!is_complete_pdf(b"<html>", 6));
}
```

Implementation sketch:

```rust
// quire-app/src/watch.rs
use std::{path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant, SystemTime}};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

pub enum WatchMsg { Changed(PathBuf), Pending(PathBuf) }

/// `bytes` is the head and tail of the file joined; `len` is the file length.
pub fn is_complete_pdf(bytes: &[u8], len: u64) -> bool {
    let tail_start = bytes.len().saturating_sub(1024);
    len > 0 && bytes.starts_with(b"%PDF-") && bytes[tail_start..].windows(5).any(|w| w == b"%%EOF")
}

fn snapshot(p: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

fn read_head_tail(p: &Path) -> std::io::Result<(Vec<u8>, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p)?;
    let len = f.metadata()?.len();
    let mut head = vec![0u8; 8.min(len as usize)];
    f.read_exact(&mut head)?;
    let tail_len = 1024.min(len);
    f.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail)?;
    head.extend(tail);
    Ok((head, len))
}

fn wait_until_complete(p: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let a = snapshot(p);
        std::thread::sleep(Duration::from_millis(50));
        if a.is_some() && a == snapshot(p) {
            if let Ok((bytes, len)) = read_head_tail(p) { if is_complete_pdf(&bytes, len) { return true; } }
        }
    }
    false
}

pub fn watch(target: &Path, debounce: Duration, tx: crossbeam_channel::Sender<WatchMsg>,
             wake: Arc<dyn Fn() + Send + Sync>) -> notify::Result<RecommendedWatcher> {
    let target = target.canonicalize()?;
    let dir = target.parent().expect("file has a parent").to_path_buf();
    let name = target.file_name().expect("file name").to_owned();
    let (raw_tx, raw_rx) = crossbeam_channel::unbounded::<()>();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if ev.paths.iter().any(|p| p.file_name() == Some(name.as_os_str())) { let _ = raw_tx.send(()); }
        }
    })?;
    w.watch(&dir, RecursiveMode::NonRecursive)?;
    std::thread::Builder::new().name("reload-watch".into()).spawn(move || {
        while raw_rx.recv().is_ok() {
            while raw_rx.recv_timeout(debounce).is_ok() {}          // quiet period
            let msg = if wait_until_complete(&target, Duration::from_secs(2)) {
                WatchMsg::Changed(target.clone())
            } else {
                WatchMsg::Pending(target.clone())
            };
            let _ = tx.send(msg);
            wake();
        }
    }).expect("spawn watcher");
    Ok(w)   // keep it alive for as long as the document is open
}
```

On `WatchMsg::Changed`, the shell sends `Event::FileChanged`; core answers with `Effect::ReopenDocument`; the shell opens the file on the text worker (to read page sizes, labels and outline), assigns a new `DocId`, tells render workers to open the new id and close the old one, drops the old tiles from the cache, and sends `Event::DocReloaded`. The `ReopenDocument`, `DocReloaded` and `ReloadFailed` variants are already in the core types above. Quire also offers `:reload` and the `R` key for a manual reload.

**Reading ruler.** Find the line nearest the top third of the viewport, then step line by line with `j` and `k`. The text worker answers `FindLine` effects; the main thread draws a `ruler-color` band over the line and a `ruler-dim` overlay elsewhere.

```rust
// text worker: next line below `after_y` on page i (displayed space)
pub fn next_line(doc: &PdfDoc, i: PageIndex, after_y: f32) -> Option<RectF> {
    let info = doc.page_info(i).ok()?;
    let mut y = after_y + 2.0;
    while y < info.height {
        // Probe a few x positions: columns and indented lines have no text at the left margin.
        for x in [info.width * 0.25, info.width * 0.5, info.width * 0.75] {
            if let Some(r) = doc.line_at(i, x, y) { if r.y > after_y { return Some(r); } }
        }
        y += 4.0;
    }
    None   // caller moves to page i + 1 at y = 0
}
```

**Reference peek.** Prefer real link annotations (Typst, and LaTeX with `hyperref`, emit them for citations, figures and equations). If the clicked or hinted text has no link, match it against patterns and search for the target text.

```rust
use regex::Regex;
use std::sync::LazyLock;

static REFS: LazyLock<Vec<(RefKind, Regex)>> = LazyLock::new(|| vec![
    (RefKind::Citation, Regex::new(r"\[(\d+(?:[,–-]\s*\d+)*)\]").unwrap()),
    (RefKind::Figure,   Regex::new(r"\b(?:Fig\.|Figure)\s+(\d+(?:\.\d+)?)").unwrap()),
    (RefKind::Table,    Regex::new(r"\bTable\s+(\d+(?:\.\d+)?)").unwrap()),
    (RefKind::Equation, Regex::new(r"\b(?:Eq\.|Equation)\s*\((\d+(?:\.\d+)?)\)").unwrap()),
    (RefKind::Theorem,  Regex::new(r"\b(Theorem|Lemma|Proposition|Corollary|Definition)\s+(\d+(?:\.\d+)*)").unwrap()),
]);

/// Where the definition of a reference probably is.
pub fn find_target(doc: &PdfDoc, kind: RefKind, label: &str) -> Option<(PageIndex, RectF)> {
    let needle = match kind {
        RefKind::Citation => format!("[{label}]"),           // search the bibliography, take the LAST hit
        RefKind::Figure   => format!("Figure {label}:"),
        RefKind::Table    => format!("Table {label}:"),
        RefKind::Equation => format!("({label})"),           // equation numbers sit at the right margin
        RefKind::Theorem  => format!("{label}."),
    };
    let hits = doc.search(&needle);
    match kind { RefKind::Citation => hits.last().copied(), _ => hits.first().copied() }
}
```

The preview is a floating panel drawn by the GPU: it renders the target page region (about 40 percent of page height around the hit) from the tile cache at the current scale, with a 1 px `completion-highlight-bg` border. `Enter` jumps (and pushes the jump list), `Esc` closes.

**Storage schema** (`quire-store/src/schema.sql`)

```sql
CREATE TABLE IF NOT EXISTS files (
  hash TEXT PRIMARY KEY,          -- SHA-256 of file bytes; survives renames
  path TEXT NOT NULL,
  last_opened INTEGER NOT NULL,   -- unix seconds
  page INTEGER NOT NULL DEFAULT 0,
  scroll_y REAL NOT NULL DEFAULT 0,
  zoom REAL NOT NULL DEFAULT 1,
  fit TEXT NOT NULL DEFAULT 'width'
);
CREATE TABLE IF NOT EXISTS marks (
  hash TEXT NOT NULL, mark TEXT NOT NULL, page INTEGER NOT NULL, y REAL NOT NULL,
  PRIMARY KEY (hash, mark)
);
CREATE TABLE IF NOT EXISTS bookmarks (
  id INTEGER PRIMARY KEY, hash TEXT NOT NULL, name TEXT NOT NULL, page INTEGER NOT NULL, y REAL NOT NULL, created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS highlights (
  id INTEGER PRIMARY KEY, hash TEXT NOT NULL, page INTEGER NOT NULL,
  start_char INTEGER NOT NULL, len INTEGER NOT NULL,   -- index into PDFPage.string
  kind TEXT NOT NULL,                                  -- 'a'..'z', colors from config
  text TEXT NOT NULL, note TEXT, created INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS highlights_by_file ON highlights(hash, page);
```

The database lives at `~/Library/Application Support/Quire/quire.sqlite3`. Highlights are stored as character ranges and re-projected to rectangles with `text_rects` at draw time, so they survive zoom and rotation.

## Milestones

Seven milestones, each ending in something you can open and use. M3 is the gate: from there Quire is the default PDF app, and later work follows what daily use shows is missing. The agent should not start a milestone until the checks of the previous one pass.

&#91;embedded content: milestones · 7 phases with acceptance checks, gate at M3\]

Each milestone ends with a tagged release and a changelog entry. CI runs on GitHub Actions macOS runners: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, and from M3 the golden-image recolor tests (render a fixture page through the shader offscreen and compare with a stored PNG within a small per-pixel tolerance).

## Packaging

Ship a standard `Quire.app` bundle. During development, `cargo run -- file.pdf` works because the delegate sets the activation policy; Finder integration (Open With, double-click, Dock drop) needs the bundle, so build it from M0 with a small script rather than leaving it to M6.

```text
Quire.app/
  Contents/
    Info.plist
    MacOS/quire            # the release binary
    Resources/Quire.icns   # original icon, not derived from any other app
```

**Info.plist** (`assets/Info.plist`)

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Quire</string>
  <key>CFBundleIdentifier</key><string>dev.quire.reader</string>
  <key>CFBundleExecutable</key><string>quire</string>
  <key>CFBundleIconFile</key><string>Quire</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>PDF Document</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>com.adobe.pdf</string></array>
    </dict>
  </array>
</dict>
</plist>
```

**Build script** (`scripts/bundle.sh`)

```sh
#!/bin/sh
set -eu
cargo build --release -p quire-app
APP=target/Quire.app
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/quire "$APP/Contents/MacOS/quire"
cp assets/Info.plist "$APP/Contents/Info.plist"
cp assets/Quire.icns "$APP/Contents/Resources/"
# Local use: ad-hoc signature. Distribution: Developer ID + hardened runtime, then notarize.
codesign --force --sign "${SIGN_ID:--}" --options runtime "$APP"
# xcrun notarytool submit Quire.zip --keychain-profile quire --wait && xcrun stapler staple "$APP"
```

For a universal binary, build `aarch64-apple-darwin` and `x86_64-apple-darwin` and join them with `lipo -create`. Distribution through a Homebrew cask is the M6 target; the Mac App Store is out of scope for v1, because sandboxing would need security-scoped bookmarks for recent files and for reading the rc file.

## Risks and open questions

| Risk | Impact | Mitigation |
| --- | --- | --- |
| PDFKit on background threads | Apple documents no thread-safety guarantees beyond "one object, one thread" | Each worker opens its own `PDFDocument`; nothing PDFKit crosses threads; stress-test with 3 workers and fast zooming in M1. Fallback: 1 render thread plus aggressive caching |
| Autorelease leaks on workers | Memory grows while scrolling | Every worker job inside `autoreleasepool`; watch RSS in Instruments during M1 |
| PDFKit speed on heavy scans | Large scanned pages render slower than MuPDF would | Tiles plus low-res placeholders hide it; render visible tiles before prefetch; measure on scanned-pset.pdf in M1 |
| objc2 binding drift | Method names or `unsafe` markers change between 0.3.x releases | Pin exact versions in Cargo.lock; all calls are isolated in `quire-pdf` and `quire-app` |
| No image-region API in PDFKit | `recolor-images false` needs a content-stream scanner | `CGPDFScanner` sketch above, shipped in M5; until then images recolor with the page |
| Search inside PDFKit text | Ligatures and hyphenation can split matches | Use `DiacriticInsensitiveSearch`; accept PDFKit's behavior (same as Preview) |
| Reference peek accuracy | Unusual citation styles are missed | Link annotations first, regex fallback, patterns configurable in the rc |
| macOS-only | No Linux or Windows build | Accepted by design; pure crates stay portable |

**Open questions for Rohan**

- Is "Quire" fine as the working name?
- Minimum macOS version: this plan assumes macOS 14 (for `NSView` display links). Is that fine for your Mac?
