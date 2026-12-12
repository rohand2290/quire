# Changelog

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
