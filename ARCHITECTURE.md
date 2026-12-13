# Architecture

This document gives a high-level overview of how Quire is put together: which crate does
what, how a key press becomes pixels, and the rules that keep the pieces apart. For API
details, run `cargo doc --open`; every crate and most modules start with a `//!` comment
that says what they are for.

| Crate          | Description                                                                 |
| -------------- | --------------------------------------------------------------------------- |
| `quire-input`  | Keys, key sequences, and the keymap trie with counts and timeouts. Pure.    |
| `quire-config` | The quirerc format: options, parsing, includes, themes. Pure.               |
| `quire-ui`     | Statusbar, inputbar, notifications and completion list as draw lists. Pure. |
| `quire-core`   | The app state machine: views, navigation, commands, paper tools. Pure.      |
| `quire-store`  | What Quire remembers between launches, in SQLite. Pure Rust.                |
| `quire-render` | Tile rendering on worker threads, the work queue, the LRU tile cache.       |
| `quire-pdf`    | The PDFKit wrapper. The only crate that calls PDFKit.                       |
| `quire-gpu`    | wgpu drawing on Metal: page tiles, recoloring, rects and text.              |
| `quire-app`    | The AppKit shell: windows, menus, events, file watching. The `quire` binary. |

"Pure" means the crate has no macOS dependencies. It builds and tests on Linux, and CI
runs it there, with a coverage floor of 80% of lines. `quire-render` is pure apart from
`pdf.rs`, its PDFKit renderer, which only builds on macOS.

## The big picture

Quire is split into a **functional core** and an **imperative shell**.

```
               Event                         Effect
  quire-app ───────────▶ quire-core (App) ───────────▶ quire-app
  (AppKit)   key, scroll,   state machine    RequestTiles,   does the I/O:
             resize, ...                     Search, Open... PDFKit, SQLite, AppKit
                                │
                                │ App::frame()
                                ▼
                     Frame (what to draw) ──▶ quire-render::compose ──▶ quire-gpu
```

- The shell turns AppKit events into `Event`s and passes them to `App::handle`.
- The core updates its state and returns a list of `Effect`s: things it wants done but
  cannot do itself, such as "render these tiles", "search this text", "open this file" or
  "save this bookmark". The shell performs them and, where there is an answer, sends it
  back as another `Event` (for example `Effect::Search` comes back as
  `Event::SearchResults`).
- To draw, the shell asks the core for a `Frame`: the viewport and where each page quad
  goes. `quire-render::compose` combines it with what is in the tile cache into draw
  lists, and `quire-gpu` draws them.

Because the core never touches PDFKit, the GPU or the disk, almost all behavior is tested
with plain Rust tests that feed in events and check the effects and the frame. The
integration tests in `crates/quire-core/tests/` (`keys.rs`, `nav.rs`, `peek.rs` and
others) read like scripts of a user session.

## Core

`quire-core` holds everything that decides what Quire does.

`App` (`app.rs`) is the state machine. It holds the open documents, the views on them,
the mode, the config, the inputbar and pickers. `App::handle(Event) -> Vec<Effect>` is
its whole input interface, and `App::frame() -> Frame` its whole output.

A `Document` is an open file: its id, path and page sizes. A **view** is a place you are
reading in one: position, zoom, fit mode, rotation, marks. Split view shows two views
side by side, and they can be on the same document.

`commands.rs` is the command table. Key bindings, menu items and `:` lines all run
commands from here, so anything bindable is also typeable, and the other way round.
`quire-input` turns key presses into command names through the keymap; `input.rs` handles
the `:` line and its Tab completion.

`layout.rs` is the page placement math: where each page goes for a given zoom, fit mode,
rotation and single or two-page layout. `tiles.rs` splits pages into a grid of tiles keyed
by `TileKey { doc, page, scale, col, row }`, shared by the core (which tiles to request),
the workers (what to render) and the GPU side (where a tile goes).

The paper tools each have a module:

- `peek.rs`: reference peek. It shows the target of a citation, figure, equation or
  theorem reference in a floating box. The box is drawn by a hidden view kept after the
  real ones, so it reuses all the normal page drawing.
- `hints.rs`: link hints. `f` labels every link on screen; typing a label follows it.
- `search.rs`, `highlights.rs`, `ruler.rs`, `nav.rs` (marks and the jump list),
  `picker.rs` (the fuzzy picker for the outline, bookmarks and recent files).

`persist.rs` decides *what* to save (place, zoom, marks, bookmarks). The shell owns the
database and does the saving through `quire-store`.

> NOTE: A new feature usually means a new `Event` or `Effect` variant in
> `quire-core/src/lib.rs`, a command in `commands.rs`, and a test in
> `crates/quire-core/tests/`. The shell is only touched if the feature needs new I/O.

## Rendering

Pages are drawn from **tiles**: fixed-size bitmaps of part of a page at one scale.

1. Each frame, the core works out which tiles the visible pages need and returns
   `Effect::RequestTiles`.
2. The shell hands them to `quire-render`'s work queue (`queue.rs`). The queue is
   refilled every frame, so tiles that scrolled off screen are dropped before they are
   rendered.
3. Worker threads (`scheduler.rs`) render tiles with PDFKit through `quire-pdf` and send
   back pixel buffers. A tile counts as in flight until the main thread receives it, so a
   tile that is finished but not yet uploaded is never queued twice.
4. The main thread uploads finished tiles to GPU textures and stores them in the LRU
   cache (`cache.rs`), which evicts by a byte budget. Finished tiles that the latest wanted
   list no longer names (a scale zoomed past) are dropped instead of uploaded.
5. `compose.rs` builds the draw list: page backgrounds, then placeholders (the page
   thumbnail, or the nearest scale already cached), then the sharp tiles. So a page is never
   blank while you scroll or zoom; it gets sharper as tiles arrive.

`quire-gpu` draws the result with wgpu on Metal. Dark mode and themes recolor the
pages in the page shader (`page.wgsl`). `recolor.rs` ports the shader's math to Rust so it
can be unit-tested, and the golden-image tests in `crates/quire-gpu/tests/` check the
output.

## PDF

`quire-pdf` is the only crate with unsafe PDFKit calls, and it returns plain Rust types:
page sizes, text, outline, links and images.

`refs.rs` finds references in page text ("[12]", "Figure 3", "Eq. (4)",
"Theorem 2.1") and the text they point to, which reference peek uses. It is pure string
work, tested on any platform.

> NOTE: `PdfDoc` is `!Send` on purpose. PDFKit documents are not safe to share between
> threads, so each worker opens its own copy, and only plain data (keys, paths, pixel
> buffers) crosses threads.

## App (the shell)

`quire-app` is the macOS application and is kept thin. Its main pieces:

- `main.rs`: the `NSApplication` delegate. It opens files from the command line, Finder
  and the Dock, and with no file reopens the last one read (`args.rs` decides which,
  and is tested).
- `window.rs`: one `NSWindow` per document.
- `canvas.rs`: `CanvasView`, the `NSView` that hosts the wgpu surface. It turns AppKit
  events into core `Event`s, performs the core's `Effect`s, and draws frames from a
  display link that runs only while something is changing, so an idle window uses no CPU.
- `shell.rs`: state shared by every window: the GPU device, the render workers and the
  tile cache. Workers wake the main thread through the main dispatch queue.
- `chrome.rs`: the title bar and window buttons, which follow the theme's canvas color.
- `text.rs`: UI text, measured and rasterized with AppKit into textures that the GPU
  tints.
- `config.rs`: loads the quirerc, watches it and every file it includes, and re-applies it
  live. `watch.rs` watches each open PDF and reloads it in place when a LaTeX or Typst
  build rewrites it.
- `store.rs`: opens the SQLite database in `~/Library/Application Support/Quire/`.
  Failures are logged and never fatal: a reader that cannot remember is still a reader.

The shell has no unit tests beyond its few pure helpers (`args.rs`, `chrome.rs`,
`stats.rs`). It is covered by manual checks and by the benchmark mode in `bench.rs`
(`QUIRE_BENCH=scroll` or `QUIRE_BENCH=zoom`), which drives synthetic scrolling and
reports frame times and blank pages.

## Invariants

- **The core is pure.** `quire-core`, `quire-config`, `quire-input`, `quire-ui`,
  `quire-store` and `quire-render` must build and pass their tests on Linux. CI checks
  this.
- **Only `quire-pdf` calls PDFKit, only `quire-gpu` calls wgpu, and only `quire-app`
  calls AppKit.**
- **PDFKit objects never cross threads.** Each thread that needs PDFKit opens its own
  `PdfDoc`.
- **The core does not wait.** Anything slow (rendering, search, file and database work) is
  an `Effect` that the shell carries out, with the answer coming back as an `Event`.
- **Nothing in the shell is fatal.** A missing database, a bad config line or a broken
  PDF shows an error and Quire keeps running.

## Decisions

- **PDFKit for PDFs:** Quire is a native macOS app first, not a cross-platform one, so
  it uses the PDF engine built into macOS rather than a portable one such as pdfium or
  MuPDF. Keeping every PDFKit call in `quire-pdf` is what keeps the rest of the code
  portable.
- **wgpu on Metal for drawing:** dark mode and themes recolor every page, and doing that
  in a GPU shader is cheap enough to run on each frame. So pages are drawn as textures on
  the GPU instead of with AppKit or Core Graphics.
- **AppKit for UI text, not glyphon:** glyphon 0.12 depends on wgpu 30 and Quire is on
  wgpu 31, so their types do not mix. AppKit rasterizes each text run instead. Switch back
  if a glyphon release on wgpu 31 or later appears.
- **SQLite for saved state:** each change (a place, a mark, a bookmark, a highlight) is
  written on its own in a transaction, so it is safe without rewriting a whole file, even
  with several windows saving. And Quire can look up and search state across many
  documents without loading it all into memory.
- **The zathura-style config format:** the quirerc follows zathura's zathurarc (`set`,
  `map`, `include`), so it feels familiar to zathura users.
