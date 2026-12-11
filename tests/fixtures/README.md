# Test fixtures

Committed PDFs used by the `quire-pdf` integration tests. Do not regenerate them in CI;
regenerate by hand only when a fixture must change, and commit the result.

| File | Made by | Contents |
| --- | --- | --- |
| `rotated.pdf` | `python3 tests/fixtures/src/make_raw.py` (no dependencies) | 4 US Letter pages with `/Rotate` 0, 90, 180, 270. Content is counter-rotated so a correct viewer shows each page upright with a black 100 x 100 pt square in the displayed top-left corner and the label "Page N - Rotate R". |
| `broken.pdf` | same script | The first half of `rotated.pdf`: no xref, trailer or `%%EOF`. |
| `text-paper.pdf` | `typst compile tests/fixtures/src/text-paper.typ tests/fixtures/text-paper.pdf` (typst 0.15.1) | Two-column paper with numbered headings (PDF outline), citations `[1]`-`[3]`, a figure, a table, numbered equations, a theorem, internal links and one URL link. |
| `labels.pdf` | `typst compile tests/fixtures/src/labels.typ tests/fixtures/labels.pdf` | 6 pages labelled i, ii, iii, then 1, 2, 3. |

Still to add, in the milestone that first needs them: `color-plots.pdf` (M3 golden images)
and `scanned-pset.pdf` (M1 render-speed checks).
