# Test fixtures

Committed PDFs used by the `quire-pdf` integration tests. Do not regenerate them in CI;
regenerate by hand only when a fixture must change, and commit the result.

| File | Made by | Contents |
| --- | --- | --- |
| `rotated.pdf` | `python3 tests/fixtures/src/make_raw.py` (no dependencies) | 4 US Letter pages with `/Rotate` 0, 90, 180, 270. Content is counter-rotated so a correct viewer shows each page upright with a black 100 x 100 pt square in the displayed top-left corner and the label "Page N - Rotate R". |
| `broken.pdf` | same script | The first half of `rotated.pdf`: no xref, trailer or `%%EOF`. |
| `locked.pdf` | `swift tests/fixtures/src/make_locked.swift` | `rotated.pdf` encrypted with the user password `quire`. |
| `text-paper.pdf` | `typst compile tests/fixtures/src/text-paper.typ tests/fixtures/text-paper.pdf` (typst 0.15.1) | Two-column paper with numbered headings (PDF outline), citations `[1]`-`[3]`, a figure, a table, numbered equations, a theorem, internal links and one URL link. |
| `scanned-pset.pdf` | `python3 tests/fixtures/src/make_scan.py --pages 3 --distinct 3 --dpi 100 --noise 0 --out tests/fixtures/scanned-pset.pdf` | 3 US Letter pages, each one full-page 850 x 1100 grayscale image of text-like rows, like a scan. |
| `labels.pdf` | `typst compile tests/fixtures/src/labels.typ tests/fixtures/labels.pdf` | 6 pages labelled i, ii, iii, then 1, 2, 3. |
| `color-plots.pdf` | `typst compile tests/fixtures/src/color-plots.typ tests/fixtures/color-plots.pdf` | 1 page: black, gray, red and blue text; a line plot with red, blue and green series on a light-gray panel; colored bars; a 60-step hue strip. Used by the recolor golden images. |
| `photo-page.pdf` | `python3 tests/fixtures/src/make_photo.py` (no dependencies) | 1 US Letter page of black text with two RGB photos: a hue gradient at displayed (72, 300) 240 x 180 pt, and a red/blue checker inside a scaled form XObject at (350, 300) 160 x 160 pt. Used by image-preserving recolor. |

The M1 scrolling benchmark uses a 500-page scan that is too large to commit. Build it locally
(about 90 MB, 30 s) with:

    python3 tests/fixtures/src/make_scan.py --pages 500 --distinct 50 --dpi 200 --noise 12 --out target/bench/scan-500.pdf
