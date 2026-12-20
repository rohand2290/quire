# Quire [![CI](https://github.com/rohand2290/quire/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rohand2290/quire/actions/workflows/ci.yml)

<img src="assets/icon.svg" alt="Quire logo" width="240" align="right">

A fast, keyboard-driven PDF reader for macOS, written in Rust. It has a minimal window
and vim keys, plus tools for reading papers and problem sets: reference previews, a
reading ruler, split view and highlights.

PDFKit handles the PDFs, AppKit the window, and wgpu on Metal the drawing. See
[ARCHITECTURE.md](ARCHITECTURE.md) for how the crates fit together.

![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-lightgrey)
![Rust 2024](https://img.shields.io/badge/rust-2024%20edition-orange)
![License: GPL v3 or later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)

![Quire showing a two-column paper in dark mode](docs/screenshot.png)

## Features

- Smooth continuous scrolling, pinch zoom, fit width, fit page and fit text width
- Vim-style keys with counts (`3j`, `12G`), marks, a jump list and a `:` command line
- Search, link hints, and the outline in a fuzzy picker
- Reference peek: preview a citation, figure, table, equation or theorem without losing
  your place
- Dark mode by recoloring pages on the GPU, with built-in themes
- Two-page mode, rotation, and split view with two panes
- Highlights that you can export to Markdown
- Opens password-protected PDFs; the password stays in memory and is never saved
- Reloads automatically when the PDF changes, which is handy for LaTeX and Typst builds
- Remembers your place, zoom and marks in each file
- A plain-text config file that is reloaded live

## Installation

You need macOS 14 or later. With [Homebrew](https://brew.sh):

```sh
brew tap rohand2290/quire https://github.com/rohand2290/quire
brew trust rohand2290/quire
brew install --cask rohand2290/quire/quire
```

Quire is ad-hoc signed, not notarized, so the cask clears the quarantine flag that would
make Gatekeeper refuse to open it.

Without Homebrew, download `Quire-<version>.zip` from the
[releases page](https://github.com/rohand2290/quire/releases), unzip it and move
`Quire.app` to `/Applications`. Because Quire is signed but not notarized, the first launch
asks for a one-time approval instead of failing with "Quire is damaged":

- **macOS 15 and later:** macOS says it could not verify that Quire is free of malware.
  Click **Done**, open **System Settings > Privacy & Security**, click **Open Anyway** next
  to the message about Quire, and confirm.
- **macOS 14:** Control-click Quire in Finder, choose **Open**, then **Open** again.

After that it opens normally. To skip the prompt, clear the quarantine flag yourself:

```sh
xattr -dr com.apple.quarantine /Applications/Quire.app
```

To build from source you need a stable [Rust toolchain](https://rustup.rs):

```sh
git clone https://github.com/rohand2290/quire.git
cd quire
./scripts/bundle.sh                 # builds target/Quire.app (ad-hoc signed)
cp -R target/Quire.app /Applications/
```

You can also run it straight from the source tree:

```sh
cargo run --release -p quire-app -- paper.pdf
```

## Usage

Open a PDF from the terminal, or through Finder (Open With), the Dock, or File > Open (Cmd-O):

```sh
quire paper.pdf          # installed by the Homebrew cask
open -a Quire paper.pdf  # same thing, without the cask
```

Run `quire` with no file, or open Quire from the Dock, and it reopens the most recent PDF
that still exists, at the place you left it.

Common keys:

| Keys | Action |
| --- | --- |
| `j` `k`, `Ctrl-d` `Ctrl-u` | Scroll, half a screen |
| `gg` `G`, `<n>G` | First / last page, page n |
| `/` `?`, `n` `N` | Search, next / previous match |
| `f` | Follow a link |
| `gd` | Preview a reference |
| `Tab` | Outline |
| `a` `s` `zw` | Fit page / width / text width |
| `+` `-` `=` | Zoom in / out / 100% |
| `Ctrl-r` | Recolor (dark mode) |
| `R` | Reload the PDF |
| `gr` | Reading ruler |
| `v` then `y` | Select lines and copy them |
| Drag, then Cmd-C | Select text with the mouse and copy it |
| Click a link | Follow it |
| `Ctrl-w v` | Split view |
| `o` | Recent files |
| `:` | Command line |
| `q` | Quit |

Settings, colors and key bindings live in `~/.config/quire/quirerc`:

```
set scroll-step 60
map D zoom 150
include themes/nord
```

The defaults are in [`assets/default.quirerc`](assets/default.quirerc). The full list of
keys, commands and options is in [docs/reference.md](docs/reference.md).

## Tiling window managers

Quire opens a normal window with a full-screen button, so tiling window managers such as
AeroSpace tile it instead of floating it. Keep `window-buttons-visible` on, since hiding
the buttons may make a window manager treat the window as a dialog. The bundle ID is
`dev.quire.reader`, for rules in your window manager's config. In AeroSpace:

```toml
[[on-window-detected]]
if.app-id = 'dev.quire.reader'
run = 'move-node-to-workspace 2'
```

## Development

The workspace is split so that most of the logic builds and tests on any OS:

| Crate | What it does |
| --- | --- |
| `quire-core` | The app state machine: takes events, returns effects and a frame to draw |
| `quire-input` | Keys, key sequences, the keymap and counts |
| `quire-config` | The quirerc parser and built-in themes |
| `quire-ui` | Statusbar, inputbar and completion list as draw lists |
| `quire-store` | Saved places, marks, recent files and bookmarks (SQLite) |
| `quire-render` | Tile queue, render workers, tile cache |
| `quire-pdf` | The PDFKit wrapper (macOS only) |
| `quire-gpu` | wgpu drawing and shaders (macOS only) |
| `quire-app` | The AppKit shell and the `quire` binary (macOS only) |

Before you open a pull request, run the same checks as CI:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace   # all crates, including the PDFKit and GPU tests (macOS)
```

CI also requires 80% line coverage on the platform-independent crates.

## License

GPL version 3 or, at your option, any later version. See [LICENSE](LICENSE).
