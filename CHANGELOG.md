# Changelog

## M6 polish and ship (in progress)

- Homebrew cask: `Casks/quire.rb` installs `Quire.app` from the GitHub release zip and
  clears its quarantine flag, since the app is ad-hoc signed rather than notarized.
  `scripts/release.sh` builds a universal (arm64 and x86_64) bundle, zips it to
  `target/dist/Quire-<version>.zip` and writes the cask's version and sha256 from
  `scripts/quire.rb.in`. `UNIVERSAL=1 scripts/bundle.sh` builds the universal bundle alone.
- The cask puts a `quire` command on the PATH: a wrapper that runs `open -a Quire "$@"`, so
  the shell is free and a running Quire opens the file in a new window.

## M5 paper tools (v0.0.0-m5)

- Split view: `Ctrl-w v` or `:split` shows the document twice, `:split <path>` another PDF;
  `Ctrl-w w` switches panes and `Ctrl-w o` keeps one. Panes have their own place, zoom, fit
  and rotation; each page quad carries its rotation and pane, and the GPU scissors each
  tile to its pane. Search, hints and pinch work in the focused pane.
- Reading ruler (`gr`): PDFKit's line selections give each line's box and characters;
  `j`/`k` and counts step through lines, cross pages and scroll to keep the line in view.
  `ruler-dim` and `ruler-color` style it.
- Highlights: `v` selects lines from the ruler, `h<letter>` saves one highlight per page as a
  character range with its text, in a palette color by letter. Stored in SQLite by the
  file's SHA-256, reloaded with the file, and drawn over their lines. `:export_highlights`
  writes Markdown grouped by page (labels when the PDF has them).
- Reference peek (`gd`, Cmd-hover): a regex over each page's text finds citations, figures,
  tables, equations, theorems, lemmas and sections; a link annotation over one gives its
  target, otherwise the text does (a reference list entry, a caption or statement starting
  its line, an equation number ending its line, a heading). The target shows in a bordered
  box drawn by a hidden view with its own tiles; `Enter` jumps there (`Ctrl-o` comes back).
- Image-preserving recolor: CGPDFScanner follows `q`/`Q`/`cm` and form matrices to find
  where image XObjects are drawn; with `recolor-images false` those areas are drawn again
  from the same tiles with recoloring off. `photo-page.pdf` and a GPU test check that photos
  keep their true colors.
- Page backgrounds are clipped to their pane or peek box.
- The title bar is transparent over the theme's `default-bg`, with the dark or light system
  look to match, so it blends into the page area and follows `:theme` and rc changes.
- `recolor-images` defaults to true: photos are recolored with the page unless it is set
  to false.

## M4 navigation (v0.0.0-m4)

- Jump list (`Ctrl-o`, `Ctrl-i`): `G`, `:page`, marks, search, links, the outline and
  bookmarks record where you were. Positions are a page and a fraction of it, so they
  survive zoom, rotation and reloads.
- Marks: `m<letter>` sets one, `'<letter>` goes there, `''` goes back to before the last jump.
- `<n>G` and `:page` use printed page labels (roman front matter, journal offsets) when the
  PDF has them and `use-page-labels` is on.
- Search: `/` and `?` with smart case, run on a background thread with its own PDFKit
  copy; every visible match is highlighted, the current one in the active color; `n`/`N`
  wrap with a warning; the statusbar counts matches.
- Link hints (`f`): labels from `hint-chars` on every link on screen; internal links are
  jumps, web and mail links open in the browser (other URL schemes are refused).
- Outline (`Tab`) in a fuzzy picker, indented by depth with page labels.
- Auto-reload: each window watches its PDF's folder and re-reads it after
  `reload-debounce` ms, retrying while a build is still writing; about 160 ms from the write
  to the new document in a debug build.
- `quire-store`: SQLite (bundled) at `~/Library/Application Support/Quire/quire.sqlite3`,
  `QUIRE_DB` overrides. Each file's place, zoom, fit, two-page mode, rotation and marks are
  saved on close and quit and restored on open; bookmarks (`:bmark`, `:blist`,
  `:bdelete`); `o` picks a recent file or a PDF in the same folder, and `O` types a path.
- Window titles follow `window-title-basename`.

## M3 daily driver (v0.0.0-m3)

- Recolor shader: plain mode maps luminance from the ink color to the paper color with a
  gamma curve; keep-hue mode remaps OKLab lightness and keeps the hue of colored content.
  `Ctrl-r` or `recolor` toggles it; the statusbar shows `[R]` while it is on.
- Four built-in themes (gruvbox-dark, nord, paper, solarized-light) with `:theme <name>` and
  Tab completion; `include themes/<name>` falls back to the built-in when no file exists.
- Golden-image tests for plain and keep-hue on three fixtures (text, color plots, scan).
- Two-page mode (`d`): rows of two, centered, as tall as their tallest page; `J`/`K` move by
  row, fit width fits the row, and `first-page-alone` sets the cover on its own row.
- Rotation (`r`, `<n>r`): the layout and fitting use the turned page while tiles stay
  upright, so turning never re-renders; compose and the GPU turn each tile into place.
- Fit text width (`zw`, `adjust text`, `adjust-open text`): PDFKit measures the text on the
  two pages either side of the view; the view fits that width with a 10 px margin, keeps
  the text's left edge lined up while scrolling and resizing, and falls back to fit width
  with a message on pages without text.

## M2 zathura-style UI (v0.0.0-m2)

- Keys: a keymap trie per mode with counts (`3j`, `12G`) and a 1-second timeout for an
  ambiguous prefix; every binding is a `map` line in `assets/default.quirerc`.
- One command table for bindings, menu items and `:` lines: scroll, navigate, goto, page,
  zoom, adjust, toggle_statusbar, fullscreen, focus_inputbar, abort, open, set, map, unmap,
  source, quit.
- Statusbar with the path (`~` for home), `[page/total]` with the page label when it differs,
  zoom and pending keys; `Ctrl-n` hides it and gives the pages the line back.
- Inputbar with line editing, Tab / Shift-Tab completion of commands and `:set` options, and
  a completion list that grows upward. Errors flash in the inputbar line for 2 seconds.
- quirerc: `set`, `map`, `unmap`, `unmap-all`, `include`, quoted values, every color an
  option. Loaded at launch and re-read within a second when it or an include changes, or
  on `:source`; bad lines are skipped and reported with their line number.
- UI text is rasterized by AppKit in the configured `font` and tinted on the GPU; UI rects
  and text draw over the page tiles.

## M1 viewer core (v0.0.0-m1)

- Core state machine: continuous layout, trackpad and wheel scrolling, pinch zoom around the
  cursor, zoom and adjust commands, fit width and fit page that follow window resizes, and
  reading position kept across zoom and resize.
- Tile pipeline: 1024 px tiles at the exact Retina scale, a priority queue refilled every
  frame (visible thumbnails, visible tiles, then one screen of prefetch), 3 condvar render
  workers each with their own PDFKit document, and a 512 MB LRU GPU tile cache.
- Placeholders: page thumbnails and the nearest cached scale stand in until sharp tiles
  arrive; while pinching, tiles are requested on a 2^(1/4) scale ladder.
- Display link that pauses when idle; worker wake-ups through the main dispatch queue;
  window close releases the document.
- View menu: zoom in, out, actual size, fit width, fit page.
- `QUIRE_BENCH` benchmark mode; `scanned-pset.pdf` fixture and a 500-page scan generator.

## M0 spike (v0.0.0-m0)

- PDFKit backend: open, page sizes and rotation, page labels, outline, tile rendering into RGBA.
- wgpu page pipeline drawing uploaded tiles; fit-page layout.
- AppKit shell: opens files from the command line, Finder, `open -a` and File > Open; shows page 1 fit to the window at Retina resolution.
- `scripts/bundle.sh` builds an ad-hoc signed `Quire.app` with an original icon.
- Fixtures: rotated, broken, text-paper, labels.
