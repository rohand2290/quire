# Quire

A native macOS PDF reader in Rust: zathura-style minimal chrome and vim keys, with
sioyek-style tools for papers and problem sets. PDFKit does the PDF work, AppKit (via
`objc2`) the window, and wgpu on Metal the drawing. macOS 14 or later.

The design and build plan lives in `Rust PDF reader for macOS design and build plan.md`.

## Status: M1 (viewer core)

- Opens a PDF from the command line, Finder (Open With, double-click), `open -a`, the Dock,
  or File > Open (Cmd-O). Closing a window releases its document and tiles.
- Continuous vertical scrolling through every page with the trackpad or mouse wheel.
- Pinch to zoom around the cursor; zoom and fit modes from the View menu.
- Pages render on 3 background threads in 1024 px tiles at the exact Retina scale, into a
  512 MB GPU tile cache. A small thumbnail of every nearby page renders first, so the screen
  never shows an empty page; while zooming, the nearest cached scale stands in until sharp
  tiles arrive.
- The display link runs only while something changes, so an idle window uses no CPU.

Not yet: keyboard bindings, the rc file, statusbar and themes (M2 and M3).

## Shortcuts

| Keys | Action |
| --- | --- |
| Trackpad scroll, mouse wheel | Scroll (wheel: 40 px per line) |
| Pinch | Zoom around the cursor |
| Cmd-= / Cmd-- / Cmd-0 | Zoom in / out (10 % steps) / 100 % |
| Cmd-1 / Cmd-2 | Fit width / fit page |
| Ctrl-Cmd-F | Full screen |
| Cmd-O, Cmd-W, Cmd-Q | Open, close, quit |

## Build and run

```sh
cargo run -p quire-app -- tests/fixtures/rotated.pdf   # development
./scripts/bundle.sh                                    # target/Quire.app, ad-hoc signed
open -a "$PWD/target/Quire.app" paper.pdf
```

Regenerate the icon with `swift scripts/make_icon.swift`. Fixtures are described in
`tests/fixtures/README.md`.

## Options

None yet: the rc file arrives in M2. Built-in defaults: `scroll-step 40`, `page-padding 1`,
`adjust-open width`, `render-threads 3` (override with `QUIRE_RENDER_THREADS`), `cache-size 512`.

## Benchmark mode

`QUIRE_BENCH=scroll` or `QUIRE_BENCH=zoom` drives the window with synthetic trackpad input,
prints frame timing, dropped frames and blank-page frames, and quits. `QUIRE_BENCH_SECONDS`
(default 20) and `QUIRE_BENCH_SPEED` (scroll, px/s, default 3000) tune it.

```sh
python3 tests/fixtures/src/make_scan.py --pages 500 --distinct 50 --dpi 200 --noise 12 --out target/bench/scan-500.pdf
cargo build --release -p quire-app
QUIRE_BENCH=scroll ./target/release/quire target/bench/scan-500.pdf
QUIRE_BENCH=zoom ./target/release/quire tests/fixtures/text-paper.pdf
```

`RUST_LOG=quire=debug` also logs launch timing and any frame slower than 8 ms.

## Tests

```sh
cargo test --workspace        # macOS: all crates, including PDFKit and offscreen GPU tests
cargo test -p quire-core -p quire-render   # any OS
```
