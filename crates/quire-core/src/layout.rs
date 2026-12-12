//! Page placement math. Pure; the shell and GPU only consume the results.

use crate::{PageInfo, RectF};

/// Scale a page to fit entirely inside `viewport` (both in logical px or points), keeping its
/// aspect ratio, with `margin` px on every side, centered. Returns the zoom (px per point) and
/// the page's destination rect in viewport coordinates (top-left origin).
pub fn fit_page(page: (f32, f32), viewport: (f32, f32), margin: f32) -> (f32, RectF) {
    let avail = ((viewport.0 - 2.0 * margin).max(0.0), (viewport.1 - 2.0 * margin).max(0.0));
    if page.0 <= 0.0 || page.1 <= 0.0 {
        return (0.0, RectF { x: viewport.0 / 2.0, y: viewport.1 / 2.0, w: 0.0, h: 0.0 });
    }
    let zoom = (avail.0 / page.0).min(avail.1 / page.1);
    let (w, h) = (page.0 * zoom, page.1 * zoom);
    let rect = RectF { x: (viewport.0 - w) / 2.0, y: (viewport.1 - h) / 2.0, w, h };
    (zoom, rect)
}

/// Pages stacked vertically in one column, centered horizontally, `padding` px apart.
/// All values in document space (logical px at a given zoom).
#[derive(Clone, Debug, PartialEq)]
pub struct DocLayout {
    /// Per page: x, y, w, h.
    pub pages: Vec<[f64; 4]>,
    pub width: f64,
    pub height: f64,
    /// Index of the first page of each row.
    pub rows: Vec<usize>,
}

impl DocLayout {
    pub fn new(pages: &[PageInfo], zoom: f64, padding: f64) -> Self {
        let width = pages.iter().map(|p| p.width as f64 * zoom).fold(0.0, f64::max);
        let mut y = 0.0;
        let mut out = Vec::with_capacity(pages.len());
        for (i, p) in pages.iter().enumerate() {
            if i > 0 {
                y += padding;
            }
            let (w, h) = (p.width as f64 * zoom, p.height as f64 * zoom);
            out.push([(width - w) / 2.0, y, w, h]);
            y += h;
        }
        let rows = (0..out.len()).collect();
        Self { pages: out, width, height: y, rows }
    }

    /// Pages in rows per `layout`: within a row, side by side `padding` apart, top-aligned
    /// and centered as a group on the widest row.
    pub fn with(pages: &[PageInfo], zoom: f64, padding: f64, layout: crate::Layout) -> Self {
        let groups = row_groups(pages.len(), layout);
        let size = |i: usize| (pages[i].width as f64 * zoom, pages[i].height as f64 * zoom);
        let row_w = |g: &[usize]| g.iter().map(|&i| size(i).0).sum::<f64>() + padding * (g.len().max(1) - 1) as f64;
        let width = groups.iter().map(|g| row_w(g)).fold(0.0, f64::max);
        let mut out = Vec::with_capacity(pages.len());
        let mut rows = Vec::with_capacity(groups.len());
        let mut y = 0.0;
        for (r, g) in groups.iter().enumerate() {
            if r > 0 {
                y += padding;
            }
            rows.push(g[0]);
            let mut x = (width - row_w(g)) / 2.0;
            let mut tallest: f64 = 0.0;
            for &i in g {
                let (w, h) = size(i);
                out.push([x, y, w, h]);
                x += w + padding;
                tallest = tallest.max(h);
            }
            y += tallest;
        }
        Self { pages: out, width, height: y, rows }
    }

    /// Pages per row for `layout`, as (width, height) in points summed and maxed per row,
    /// plus the number of gaps in the row: what the fit modes size to.
    pub fn row_sizes(pages: &[PageInfo], layout: crate::Layout) -> Vec<(f64, f64, usize)> {
        row_groups(pages.len(), layout)
            .iter()
            .map(|g| {
                let w = g.iter().map(|&i| pages[i].width as f64).sum();
                let h = g.iter().map(|&i| pages[i].height as f64).fold(0.0, f64::max);
                (w, h, g.len() - 1)
            })
            .collect()
    }

    /// The row holding `page`.
    pub fn row_of(&self, page: usize) -> usize {
        self.rows.partition_point(|&start| start <= page).saturating_sub(1)
    }

    /// Index of the page at document-space `y`: the page whose box, plus the gap below it,
    /// contains `y`. Clamped to the first and last page.
    pub fn page_at_y(&self, y: f64) -> usize {
        // Pages are sorted by top; the answer is the last page whose top is <= y.
        let n = self.pages.partition_point(|p| p[1] <= y);
        let mut i = n.saturating_sub(1).min(self.pages.len().saturating_sub(1));
        // Pages in a row share a top: answer with the row's first page.
        while i > 0 && self.pages[i - 1][1] == self.pages[i][1] {
            i -= 1;
        }
        i
    }
}

/// Page indices grouped into rows.
fn row_groups(n: usize, layout: crate::Layout) -> Vec<Vec<usize>> {
    match layout {
        crate::Layout::Single => (0..n).map(|i| vec![i]).collect(),
        crate::Layout::Dual { first_alone } => {
            let start = usize::from(first_alone && n > 0);
            let mut groups: Vec<Vec<usize>> = if start == 1 { vec![vec![0]] } else { vec![] };
            groups.extend((start..n).collect::<Vec<_>>().chunks(2).map(<[usize]>::to_vec));
            groups
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: f32, h: f32) -> PageInfo {
        PageInfo { width: w, height: h, rotation: 0, label: None }
    }

    #[test]
    fn tall_page_in_wide_window_fits_height_and_centers_horizontally() {
        let (zoom, r) = fit_page((612.0, 792.0), (1000.0, 792.0), 0.0);
        assert_eq!(zoom, 1.0);
        assert_eq!(r, RectF { x: 194.0, y: 0.0, w: 612.0, h: 792.0 });
    }

    #[test]
    fn wide_page_in_tall_window_fits_width_and_centers_vertically() {
        let (zoom, r) = fit_page((792.0, 612.0), (396.0, 1000.0), 0.0);
        assert_eq!(zoom, 0.5);
        assert_eq!(r, RectF { x: 0.0, y: 347.0, w: 396.0, h: 306.0 });
    }

    #[test]
    fn margin_is_kept_on_the_tight_side() {
        let (zoom, r) = fit_page((100.0, 100.0), (220.0, 120.0), 10.0);
        assert_eq!(zoom, 1.0);
        assert_eq!(r, RectF { x: 60.0, y: 10.0, w: 100.0, h: 100.0 });
    }

    #[test]
    fn degenerate_sizes_do_not_produce_nan() {
        for (page, vp) in [((0.0, 0.0), (100.0, 100.0)), ((100.0, 100.0), (0.0, 0.0)), ((100.0, 100.0), (10.0, 10.0))] {
            let (zoom, r) = fit_page(page, vp, 20.0);
            assert!(zoom.is_finite() && zoom >= 0.0, "{page:?} {vp:?}: zoom {zoom}");
            assert!([r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()), "{page:?} {vp:?}: {r:?}");
        }
    }

    #[test]
    fn pages_stack_with_padding_and_center_on_the_widest() {
        let l = DocLayout::new(&[page(600.0, 800.0), page(400.0, 300.0), page(600.0, 800.0)], 0.5, 2.0);
        assert_eq!(l.width, 300.0);
        assert_eq!(l.pages, vec![[0.0, 0.0, 300.0, 400.0], [50.0, 402.0, 200.0, 150.0], [0.0, 554.0, 300.0, 400.0]]);
        assert_eq!(l.height, 954.0);
    }

    #[test]
    fn page_at_y_includes_the_gap_below_each_page() {
        let l = DocLayout::new(&[page(100.0, 100.0), page(100.0, 100.0), page(100.0, 100.0)], 1.0, 10.0);
        assert_eq!(l.page_at_y(-5.0), 0);
        assert_eq!(l.page_at_y(0.0), 0);
        assert_eq!(l.page_at_y(105.0), 0);
        assert_eq!(l.page_at_y(110.0), 1);
        assert_eq!(l.page_at_y(229.0), 2);
        assert_eq!(l.page_at_y(10_000.0), 2);
    }

    use crate::Layout;

    #[test]
    fn dual_puts_pages_side_by_side_in_rows() {
        let p = [page(100.0, 200.0), page(100.0, 200.0), page(100.0, 200.0)];
        let l = DocLayout::with(&p, 1.0, 10.0, Layout::Dual { first_alone: false });
        assert_eq!(l.width, 210.0);
        assert_eq!(l.pages, vec![[0.0, 0.0, 100.0, 200.0], [110.0, 0.0, 100.0, 200.0], [55.0, 210.0, 100.0, 200.0]]);
        assert_eq!(l.height, 410.0);
        assert_eq!(l.rows, vec![0, 2]);
    }

    #[test]
    fn dual_with_first_alone_starts_pairs_at_page_two() {
        let p = vec![page(100.0, 200.0); 4];
        let l = DocLayout::with(&p, 1.0, 0.0, Layout::Dual { first_alone: true });
        assert_eq!(l.rows, vec![0, 1, 3]);
        assert_eq!(l.pages[0], [50.0, 0.0, 100.0, 200.0]);
        assert_eq!(l.pages[1][1], l.pages[2][1]);
        assert_eq!(l.row_of(2), 1);
        assert_eq!(l.row_of(3), 2);
    }

    #[test]
    fn rows_are_as_tall_as_their_tallest_page() {
        let p = [page(100.0, 100.0), page(100.0, 300.0), page(100.0, 100.0)];
        let l = DocLayout::with(&p, 1.0, 0.0, Layout::Dual { first_alone: false });
        assert_eq!(l.pages[2][1], 300.0);
    }

    #[test]
    fn page_at_y_gives_the_first_page_of_the_row() {
        let p = vec![page(100.0, 200.0); 4];
        let l = DocLayout::with(&p, 1.0, 0.0, Layout::Dual { first_alone: false });
        assert_eq!(l.page_at_y(50.0), 0);
        assert_eq!(l.page_at_y(250.0), 2);
    }

    #[test]
    fn single_layout_is_one_page_per_row() {
        let p = vec![page(100.0, 200.0); 3];
        let l = DocLayout::with(&p, 1.0, 1.0, Layout::Single);
        assert_eq!(l, DocLayout::new(&p, 1.0, 1.0));
        assert_eq!(l.rows, vec![0, 1, 2]);
    }

    #[test]
    fn empty_document_has_zero_size() {
        let l = DocLayout::new(&[], 1.0, 1.0);
        assert_eq!((l.width, l.height, l.pages.len()), (0.0, 0.0, 0));
        assert_eq!(l.page_at_y(50.0), 0);
    }
}
