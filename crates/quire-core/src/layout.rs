//! Page placement math. Pure; the shell and GPU only consume the results.

use crate::RectF;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
