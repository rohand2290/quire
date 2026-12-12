# Quire

A native macOS PDF reader in Rust: zathura-style minimal chrome and vim keys, with
sioyek-style tools for papers and problem sets. PDFKit does the PDF work, AppKit (via
`objc2`) the window, and wgpu on Metal the drawing. macOS 14 or later.

The design and build plan lives in `Rust PDF reader for macOS design and build plan.md`.

## Status: M5 (paper tools)

- Opens a PDF from the command line, Finder (Open With, double-click), `open -a`, the Dock,
  File > Open (Cmd-O) or `:open`. Closing a window releases its document and tiles.
- Continuous vertical scrolling, pinch zoom, fit width and fit page; pages render on
  background threads in tiles, with placeholders so the screen never shows an empty page.
- Vim-style keys with counts (`3j`, `12G`) and a 1-second timeout for ambiguous prefixes.
- A one-line statusbar (path, `[page/total]` with the page label when it differs, zoom, and
  pending keys) and a `:` inputbar with Tab completion of commands and `:set` options.
- `~/.config/quire/quirerc` (or `$XDG_CONFIG_HOME/quire/quirerc`) sets options, colors and
  key bindings, and is re-read within a second whenever it or a file it includes changes.
  Bad lines are skipped and reported in the inputbar with their line number.
- Recoloring on the GPU (`Ctrl-r`): ink and paper become two theme colors, either as plain
  lightness or keeping the hue of colored figures (`recolor-keephue`). Four built-in themes
  (`:theme gruvbox-dark|nord|paper|solarized-light`, or `include themes/<name>` in the rc).
- Two-page mode (`d`), optionally with the first page alone like a book's cover.
- Rotation in 90° steps (`r`); tiles stay upright in the cache and turn on the GPU.
- Fit text width (`zw`): PDFKit measures the text on the pages around the view, and the
  view crops the margins and lines up with the text's left edge.

- Search (`/`, `?`, `n`, `N`) with every match highlighted and a match count; link hints
  (`f`); the outline in a fuzzy picker (`Tab`); marks, a jump list (`Ctrl-o`, `Ctrl-i`) and
  printed page numbers for `<n>G`.
- A changed PDF reloads in place (a LaTeX or Typst build), keeping the place, zoom and marks.
- Each file's place, zoom and marks come back when it is reopened; named bookmarks across
  files (`:bmark`, `:blist`); `o` picks a recent file or a PDF in the same folder. Kept in
  `~/Library/Application Support/Quire/quire.sqlite3`.

- Reference peek (`gd`, or hold Cmd over a reference): citations `[12]`, `Figure 3`,
  `Table 1`, `Eq. (4)`, `Theorem 2.1` and `Section 2` open their target (the reference list
  entry, caption, statement, equation number or heading) in a box over the page; `Enter`
  goes there.
- Reading ruler (`gr`): the current text line stays bright and the rest is dimmed; `j`/`k`
  and counts step by lines across pages.
- Split view (`Ctrl-w v`, `:split [path]`, `Ctrl-w w`, `Ctrl-w o`): two panes side by side,
  of the same PDF (problems next to the solutions at the back) or of two files, each with
  its own place, zoom, fit and rotation.
- Highlights: `v` selects whole lines from the ruler, `h<letter>` saves them in that
  letter's color. They are stored by the file's content hash, so they follow a renamed or
  moved file, and `:export_highlights` writes them to `<name>-highlights.md` beside the PDF.
- Recoloring recolors photos with the page; `set recolor-images false` keeps photos and
  other raster images in their true colors instead.

Not yet: a signed and notarized bundle, a Homebrew cask, presentation mode (M6).

## Keys

Every key below is a `map` line in `assets/default.quirerc` and can be remapped or unmapped.
A count before a key repeats it, or for `G` picks the page.

| Keys | Action |
| --- | --- |
| `j` `k` `h` `l`, arrows | Scroll by `scroll-step` |
| `Ctrl-d` `Ctrl-u` | Half a screen down / up |
| `Space` `Shift-Space`, `Ctrl-f` `Ctrl-b` | A screen down / up |
| `J` `K`, `PageDown` `PageUp` | Next / previous page |
| `gg` `G`, `Home` `End`, `<n>G` | First / last page, page n (its printed number when the PDF has page labels) |
| `Ctrl-o` `Ctrl-i` | Back / forward through jumps (`G`, marks, search, links, outline, bookmarks) |
| `m<letter>`, `'<letter>`, `''` | Set a mark, go to it, go back to before the last jump |
| `/` `?`, `n` `N` | Search forward / backward (lower case ignores case), next / previous match |
| `f` | Label the links on screen; type a label to follow it |
| `gd`, Cmd + pointer | Label the references on screen; a label (or the pointer) previews its target, `Enter` goes there, any other key closes |
| `gr` | Reading ruler on / off; while on, `j` `k` and counts move by lines |
| `v`, then `h<letter>` | Select lines from the ruler (`j` `k` extend), save them as a highlight in that letter's color |
| `Ctrl-w v`, `Ctrl-w w`, `Ctrl-w o` | Split this document, switch panes, keep only this pane |
| `Tab` | Outline |
| `H` `L` | Top / bottom of the current page |
| `+` `-` `=` | Zoom in / out (`zoom-step` %) / 100 % |
| `a` `s` `zw` | Fit page / fit width / fit text width |
| `d` | Two-page mode on / off |
| `r`, `<n>r` | Rotate 90° clockwise, n times |
| `Ctrl-r` | Recolor on / off |
| `Ctrl-n` | Toggle the statusbar |
| `F11`, `Ctrl-Cmd-F` | Full screen |
| `:` | Command line |
| `o` | Pick a recent file or a PDF in this folder |
| `O` | `:open ` |
| `Esc` | Clear pending keys and messages |
| `q` | Quit |
| Trackpad scroll, mouse wheel, pinch | Scroll, zoom around the cursor |
| Cmd-= / Cmd-- / Cmd-0, Cmd-1 / Cmd-2 | Zoom in / out / 100 %, fit width / fit page |
| Cmd-O, Cmd-W, Cmd-Q | Open, close, quit |

In the inputbar: `Tab` / `Shift-Tab` complete, `Left` `Right` `Home` `End` `Ctrl-a` `Ctrl-e`
move, `Backspace` `Ctrl-w` `Ctrl-u` delete, `Enter` runs, `Esc` cancels.

## Commands

Typed after `:`, and usable as the target of any `map` line.

| Command | Does |
| --- | --- |
| `abort` | Clear pending keys, messages and search highlights |
| `adjust width\|page\|text\|none` | Fit mode |
| `bmark <name>`, `blist`, `bdelete <name>` | Add, list (and go to), remove a bookmark |
| `focus_inputbar [text]` | Open the inputbar with `text` typed (`:`, `/` or `?` first) |
| `export_highlights` | Write this document's highlights to `<name>-highlights.md` |
| `focus_next` | The other pane |
| `follow` | Link hints |
| `fullscreen` | Toggle full screen |
| `goto top\|bottom` | First / last page; with a count, that page |
| `jumplist backward\|forward` | Walk the jump list |
| `map [mode] <keys> <command> [args]`, `unmap [mode] <keys>` | Change bindings for this session |
| `mark_add`, `mark_evaluate` | Set / go to the mark named by the next key |
| `navigate next\|previous` | Next / previous page |
| `open <path>` | Open a PDF in a new window (`~` expands) |
| `only` | Close the other pane |
| `open_recent` | The recent-files picker |
| `peek` | Reference peek labels |
| `page <n\|label>` | Go to a page by number or printed label (`:page iv`) |
| `quit`, `q` | Quit |
| `recolor` | Recolor on / off |
| `rotate` | Rotate 90° clockwise; with a count, that many times |
| `search forward\|backward` | Next / previous match |
| `scroll down\|up\|left\|right\|half-down\|half-up\|full-down\|full-up\|page-top\|page-bottom` | Scroll |
| `set <option> <value>` | Change an option for this session |
| `split [path]` | A second pane: this document again, or another PDF |
| `source` | Read the rc again |
| `theme <name>` | Apply a theme: built-in, or a file in `~/.config/quire/themes/` |
| `toggle_index` | Outline |
| `toggle_page_mode` | Two-page mode on / off |
| `toggle_ruler` | Reading ruler on / off |
| `toggle_statusbar` | Show or hide the statusbar |
| `visual` | Select lines from the ruler for a highlight |
| `zoom in\|out\|reset\|<percent>` | Zoom |

## Build and run

```sh
cargo run -p quire-app -- tests/fixtures/rotated.pdf   # development
./scripts/bundle.sh                                    # target/Quire.app, ad-hoc signed
open -a "$PWD/target/Quire.app" paper.pdf
```

Regenerate the icon with `swift scripts/make_icon.swift`. Fixtures are described in
`tests/fixtures/README.md`.

## Options

Set with `set <option> <value>` in the rc or at `:`. Colors are `#rrggbb`, `#rrggbbaa` or
`rgba(r,g,b,a)`. Options marked with a milestone are parsed now and take effect then.

| Option | Type | Default | Meaning |
| --- | --- | --- | --- |
| `font` | string | `Menlo 12` | UI font family and size |
| `hint-chars` | string | `asdfghjkl` | Letters for link hint labels |
| `page-padding` | int 0..200 | `1` | Gap between pages in px |
| `scroll-step` | int 1..10000 | `40` | Points per j/k |
| `zoom-step` | int 1..100 | `10` | Percent per zoom in/out |
| `keymap-timeout` | int 0..10000 | `1000` | ms before an ambiguous key prefix fires |
| `adjust-open` | `none`\|`width`\|`page`\|`text` | `width` | Fit mode for new documents |
| `statusbar-visible` | bool | `true` | Show the statusbar |
| `first-page-alone` | bool | `false` | In two-page mode, page 1 sits alone |
| `n-completion-items` | int 1..100 | `15` | Completion list height in lines |
| `recolor` | bool | `false` | Recolor pages |
| `recolor-darkcolor` | color | `#ebdbb2` | Ink becomes this |
| `recolor-lightcolor` | color | `#1d2021` | Paper becomes this |
| `recolor-keephue` | bool | `false` | Keep hue of colored content |
| `recolor-images` | bool | `true` | Also recolor raster images; `false` keeps photos in true color |
| `recolor-gamma` | number 0.1..10.0 | `1.0` | Lightness curve |
| `render-threads` | int 1..32 | `3` | Render worker count (at launch) |
| `cache-size` | int 64..65536 | `512` | Tile cache in MB (at launch) |
| `reload-debounce` | int 0..10000 | `150` | ms of quiet before auto-reload |
| `use-page-labels` | bool | `true` | Use the PDF's page labels |
| `window-title-basename` | bool | `false` | Window title shows the file name only, not the path |
| `default-bg` | color | `#1d2021` | Canvas color |
| `default-fg` | color | `#ebdbb2` | Canvas text color (not used yet) |
| `statusbar-bg` | color | `#282828` | Statusbar background |
| `statusbar-fg` | color | `#ebdbb2` | Statusbar text |
| `inputbar-bg` | color | `#1d2021` | Inputbar background |
| `inputbar-fg` | color | `#ebdbb2` | Inputbar text |
| `completion-bg` | color | `#282828` | Completion background |
| `completion-fg` | color | `#ebdbb2` | Completion text |
| `completion-highlight-bg` | color | `#458588` | Selected completion background |
| `completion-highlight-fg` | color | `#ebdbb2` | Selected completion text |
| `completion-group-bg` | color | `#1d2021` | Completion group header background (not used yet) |
| `completion-group-fg` | color | `#a89984` | Completion group header text (not used yet) |
| `notification-bg` | color | `#282828` | Message background |
| `notification-fg` | color | `#ebdbb2` | Message text |
| `notification-error-bg` | color | `#cc241d` | Error background |
| `notification-error-fg` | color | `#ebdbb2` | Error text |
| `notification-warning-bg` | color | `#d79921` | Warning background |
| `notification-warning-fg` | color | `#1d2021` | Warning text |
| `highlight-color` | color | `rgba(250,189,47,0.5)` | Search match, hint label background |
| `highlight-active-color` | color | `rgba(254,128,25,0.5)` | Current search match |
| `highlight-fg` | color | `#1d2021` | Hint label text |
| `selection-color` | color | `rgba(69,133,136,0.4)` | Text selection (M4) |
| `index-bg` | color | `#1d2021` | Outline background (M4) |
| `index-fg` | color | `#ebdbb2` | Outline text (M4) |
| `index-active-bg` | color | `#458588` | Selected outline entry (M4) |
| `index-active-fg` | color | `#ebdbb2` | Selected outline entry text (M4) |
| `ruler-color` | color | `rgba(250,189,47,0.25)` | Tint on the reading ruler's line |
| `ruler-dim` | number 0.0..1.0 | `0.5` | How dark the page outside the ruler gets |

`QUIRE_RENDER_THREADS` overrides `render-threads`. An example rc:

```
set font          "JetBrains Mono 13"
set scroll-step   60
set statusbar-bg  "#3c3836"
map <C-d>         scroll half-down
map D             zoom 150
unmap q
map ZZ            quit
```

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
cargo test -p quire-core -p quire-config -p quire-input -p quire-ui -p quire-render   # any OS
```
