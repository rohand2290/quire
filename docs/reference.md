# Quire reference

Keys, commands, options and benchmark mode. See the [README](../README.md) for installation.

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
| `v`, then `y`; Cmd-C | Select lines from the ruler, copy their text to the clipboard |
| `Ctrl-w v`, `Ctrl-w w`, `Ctrl-w o` | Split this document, switch panes, keep only this pane |
| `Tab` | Outline, folded to the section you are reading (keys below) |
| `H` `L` | Top / bottom of the current page |
| `+` `-` `=` | Zoom in / out (`zoom-step` %) / 100 % |
| `a` `s` `zw` | Fit page / fit width / fit text width |
| `d` | Two-page mode on / off |
| `r`, `<n>r` | Rotate 90° clockwise, n times |
| `R` | Reload the PDF now, keeping your place (it also reloads by itself when the file changes) |
| `Ctrl-r` | Recolor on / off |
| `Ctrl-n` | Toggle the statusbar |
| `F11`, `Ctrl-Cmd-F` | Full screen |
| `:` | Command line |
| `o` | `:open`: pick a recent file or a PDF in this folder, or type a path to complete |
| `O` | `:open ` |
| `Esc` | Clear pending keys and messages |
| `q` | Quit |
| Trackpad scroll, mouse wheel, pinch | Scroll, zoom around the cursor |
| Drag; double-click; triple-click | Select text; a word; a line (then `y` or Cmd-C copies, `h<letter>` highlights) |
| Shift-click | Extend the selection |
| Click a link | Follow it (a jump, so `Ctrl-o` comes back) |
| Cmd-= / Cmd-- / Cmd-0, Cmd-1 / Cmd-2 | Zoom in / out / 100 %, fit width / fit page |
| Cmd-O, Cmd-W, Cmd-Q | Open, close, quit |

In the inputbar: `Tab` / `Shift-Tab` complete, `Left` `Right` `Home` `End` `Ctrl-a` `Ctrl-e`
move, `Backspace` `Ctrl-w` `Ctrl-u` delete, `Enter` runs, `Esc` cancels.

In the outline, ▸ marks an entry with folded sections and ▾ an open one. Its keys are the
`[index]` keymap, so `map [index] …` changes these:

| Keys | Action |
| --- | --- |
| `j` `k`, `Down` `Up`, `Ctrl-n` `Ctrl-p` | Next / previous entry, with a count |
| `l` `h`, `Right` `Left` | Unfold / fold; `h` on an entry with nothing open goes to its parent |
| `L` `H` | Unfold / fold everything |
| `gg` `G` | First / last entry |
| `Enter`, `Space` | Go to the entry (a jump, so `Ctrl-o` comes back) |
| `/` | Search the whole outline as you type; `Backspace` on an empty search comes back |
| `Tab`, `q`, `Esc` | Close |

## Commands

Typed after `:`, and usable as the target of any `map` line.

| Command | Does |
| --- | --- |
| `abort` | Clear pending keys, messages and search highlights |
| `adjust width\|page\|text\|none` | Fit mode |
| `bmark <name>`, `blist`, `bdelete <name>` | Add, list (and go to), remove a bookmark |
| `copy` | Copy the selected text to the clipboard |
| `focus_inputbar [text]` | Open the inputbar with `text` typed (`:`, `/` or `?` first) |
| `export_highlights` | Write this document's highlights to `<name>-highlights.md` |
| `focus_next` | The other pane |
| `follow` | Link hints |
| `fullscreen` | Toggle full screen |
| `goto top\|bottom` | First / last page; with a count, that page |
| `jumplist backward\|forward` | Walk the jump list |
| `map [mode] <keys> <command> [args]`, `unmap [mode] <keys>` | Change bindings for this session |
| `mark_add`, `mark_evaluate` | Set / go to the mark named by the next key |
| `outline down\|up\|expand\|collapse\|expand-all\|collapse-all\|top\|bottom\|select\|search\|close` | Act in the open outline |
| `navigate next\|previous` | Next / previous page |
| `open [path]` | Open a PDF in a new window (`~` expands). Without a path, the open picker: recent files and PDFs in this folder; type a path (`/`, `~` or `.` first) to complete it, Tab to fill in a row |
| `only` | Close the other pane |
| `peek` | Reference peek labels |
| `page <n\|label>` | Go to a page by number or printed label (`:page iv`) |
| `quit`, `q` | Quit |
| `recolor` | Recolor on / off |
| `reload` | Read the document's file again |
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

## Options

Set with `set <option> <value>` in the rc or at `:`. Colors are `#rrggbb`, `#rrggbbaa` or
`rgba(r,g,b,a)`. Options marked "not used yet" are parsed and checked, but nothing reads
them yet.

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
| `recolor-reverse-video` | bool | | Accepted from zathurarc files: `true` sets `recolor-images false` |
| `recolor-gamma` | number 0.1..10.0 | `1.0` | Lightness curve |
| `render-threads` | int 1..32 | `3` | Render worker count (at launch) |
| `cache-size` | int 64..65536 | `256` | Tile cache in MB (at launch) |
| `reload-debounce` | int 0..10000 | `150` | ms of quiet before auto-reload |
| `use-page-labels` | bool | `true` | Use the PDF's page labels |
| `selection-clipboard` | `clipboard`\|`none` | `clipboard` | Where selections are copied: `none` leaves the clipboard alone |
| `window-title-basename` | bool | `false` | Window title shows the file name only, not the path |
| `window-buttons-visible` | bool | `true` | Show the close, minimize and zoom buttons |
| `window-titlebar-visible` | bool | `false` | Show the title bar with the file's path; when off, the page fills the window and the buttons float over it |
| `window-opacity` | number 0.0..1.0 | `1.0` | Opacity of the backgrounds: the canvas, the title bar and page paper (recolored or not). Text, photos and the statusbar stay solid |
| `window-blur` | int 0..100 | `0` | Blur radius in points for what shows through the window when `window-opacity` is below 1 |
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
| `selection-color` | color | `rgba(69,133,136,0.4)` | Text selection (not used yet) |
| `index-bg` | color | `#1d2021` | Outline background (not used yet) |
| `index-fg` | color | `#ebdbb2` | Outline text (not used yet) |
| `index-active-bg` | color | `#458588` | Selected outline entry (not used yet) |
| `index-active-fg` | color | `#ebdbb2` | Selected outline entry text (not used yet) |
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
(default 20), `QUIRE_BENCH_SPEED` (scroll, px/s, default 3000) and `QUIRE_BENCH_ZOOM` (zoom,
peak as a multiple of the starting zoom, at least 1, default 3) tune it.

```sh
python3 tests/fixtures/src/make_scan.py --pages 500 --distinct 50 --dpi 200 --noise 12 --out target/bench/scan-500.pdf
cargo build --release -p quire-app
QUIRE_BENCH=scroll ./target/release/quire target/bench/scan-500.pdf
QUIRE_BENCH=zoom ./target/release/quire tests/fixtures/text-paper.pdf
```

`RUST_LOG=quire=debug` also logs launch timing and any frame slower than 8 ms.

