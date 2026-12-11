# Quire

A native macOS PDF reader in Rust: zathura-style minimal chrome and vim keys, with
sioyek-style tools for papers and problem sets. PDFKit does the PDF work, AppKit (via
`objc2`) the window, and wgpu on Metal the drawing. macOS 14 or later.

The design and build plan lives in `Rust PDF reader for macOS design and build plan.md`.

## Status: M0 (spike)

- Opens a PDF from the command line, Finder (Open With, double-click), `open -a`, the Dock,
  or File > Open (Cmd-O).
- Shows page 1 fit to the window, rendered by PDFKit at the exact Retina pixel size and drawn
  through wgpu. Resizing re-renders it sharp.
- Honors `/Rotate` (all four pages of `tests/fixtures/rotated.pdf` render upright).
- Files that fail to open show an alert; the app does not crash.

Not yet: scrolling, other pages, keys, config, themes (M1 onward).

## Build and run

```sh
cargo run -p quire-app -- tests/fixtures/rotated.pdf   # development
./scripts/bundle.sh                                    # target/Quire.app, ad-hoc signed
open -a "$PWD/target/Quire.app" paper.pdf
```

Regenerate the icon with `swift scripts/make_icon.swift`. Fixtures are described in
`tests/fixtures/README.md`.

## Options and bindings

None yet: the rc file and keymap arrive in M2.

## Tests

```sh
cargo test --workspace        # macOS: all crates, including PDFKit and offscreen GPU tests
cargo test -p quire-core      # any OS
```
