//! Page placement math. Pure; the shell and GPU only consume the results.

use crate::{PageInfo, RectF};

/// Scale a page to fit entirely inside `viewport` (both in logical px or points), keeping its
/// aspect ratio, with `margin` px on every side, centered. Returns the zoom (px per point) and
/// the page's destination rect in viewport coordinates (top-left origin).
pub fn fit_page(page: (f32, f32), viewport: (f32, f32), margin: f32) -> (f32, RectF) {
    let avail = (
        (viewport.0 - 2.0 * margin).max(0.0),
        (viewport.1 - 2.0 * margin).max(0.0),
    );
    if page.0 <= 0.0 || page.1 <= 0.0 {
        return (
            0.0,
            RectF {
                x: viewport.0 / 2.0,
                y: viewport.1 / 2.0,
                w: 0.0,
                h: 0.0,
            },
        );
    }
    let zoom = (avail.0 / page.0).min(avail.1 / page.1);
    let (w, h) = (page.0 * zoom, page.1 * zoom);
    let rect = RectF {
        x: (viewport.0 - w) / 2.0,
        y: (viewport.1 - h) / 2.0,
        w,
        h,
    };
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
}

impl DocLayout {
    pub fn new(pages: &[PageInfo], zoom: f64, padding: f64) -> Self {
        let width = pages
            .iter()
            .map(|p| p.width as f64 * zoom)
            .fold(0.0, f64::max);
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
        Self {
            pages: out,
            width,
            height: y,
        }
    }

    /// Index of the page at document-space `y`: the page whose box, plus the gap below it,
    /// contains `y`. Clamped to the first and last page.
    pub fn page_at_y(&self, y: f64) -> usize {
        // Pages are sorted by top; the answer is the last page whose top is <= y.
        let n = self.pages.partition_point(|p| p[1] <= y);
        n.saturating_sub(1).min(self.pages.len().saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: f32, h: f32) -> PageInfo {
        PageInfo {
            width: w,
            height: h,
            rotation: 0,
            label: None,
        }
    }

    #[test]
    fn tall_page_in_wide_window_fits_height_and_centers_horizontally() {
        let (zoom, r) = fit_page((612.0, 792.0), (1000.0, 792.0), 0.0);
        assert_eq!(zoom, 1.0);
        assert_eq!(
            r,
            RectF {
                x: 194.0,
                y: 0.0,
                w: 612.0,
                h: 792.0
            }
        );
    }

    #[test]
    fn wide_page_in_tall_window_fits_width_and_centers_vertically() {
        let (zoom, r) = fit_page((792.0, 612.0), (396.0, 1000.0), 0.0);
        assert_eq!(zoom, 0.5);
        assert_eq!(
            r,
            RectF {
                x: 0.0,
                y: 347.0,
                w: 396.0,
                h: 306.0
            }
        );
    }

    #[test]
    fn margin_is_kept_on_the_tight_side() {
        let (zoom, r) = fit_page((100.0, 100.0), (220.0, 120.0), 10.0);
        assert_eq!(zoom, 1.0);
        assert_eq!(
            r,
            RectF {
                x: 60.0,
                y: 10.0,
                w: 100.0,
                h: 100.0
            }
        );
    }

    #[test]
    fn degenerate_sizes_do_not_produce_nan() {
        for (page, vp) in [
            ((0.0, 0.0), (100.0, 100.0)),
            ((100.0, 100.0), (0.0, 0.0)),
            ((100.0, 100.0), (10.0, 10.0)),
        ] {
            let (zoom, r) = fit_page(page, vp, 20.0);
            assert!(
                zoom.is_finite() && zoom >= 0.0,
                "{page:?} {vp:?}: zoom {zoom}"
            );
            assert!(
                [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()),
                "{page:?} {vp:?}: {r:?}"
            );
        }
    }

    #[test]
    fn pages_stack_with_padding_and_center_on_the_widest() {
        let l = DocLayout::new(
            &[page(600.0, 800.0), page(400.0, 300.0), page(600.0, 800.0)],
            0.5,
            2.0,
        );
        assert_eq!(l.width, 300.0);
        assert_eq!(
            l.pages,
            vec![
                [0.0, 0.0, 300.0, 400.0],
                [50.0, 402.0, 200.0, 150.0],
                [0.0, 554.0, 300.0, 400.0]
            ]
        );
        assert_eq!(l.height, 954.0);
    }

    #[test]
    fn page_at_y_includes_the_gap_below_each_page() {
        let l = DocLayout::new(
            &[page(100.0, 100.0), page(100.0, 100.0), page(100.0, 100.0)],
            1.0,
            10.0,
        );
        assert_eq!(l.page_at_y(-5.0), 0);
        assert_eq!(l.page_at_y(0.0), 0);
        assert_eq!(l.page_at_y(105.0), 0);
        assert_eq!(l.page_at_y(110.0), 1);
        assert_eq!(l.page_at_y(229.0), 2);
        assert_eq!(l.page_at_y(10_000.0), 2);
    }

    #[test]
    fn empty_document_has_zero_size() {
        let l = DocLayout::new(&[], 1.0, 1.0);
        assert_eq!((l.width, l.height, l.pages.len()), (0.0, 0.0, 0));
        assert_eq!(l.page_at_y(50.0), 0);
    }
}
