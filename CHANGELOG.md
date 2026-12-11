# Changelog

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
