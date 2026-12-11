//! Coordinate mapping between PDFKit page space and Quire's displayed space.
//!
//! PDFKit page space: origin bottom-left of the media box, ignores `/Rotate`.
//! Displayed space: points, origin top-left of the crop box after rotation.
//! Pure functions, so they are tested on any OS.

use quire_core::RectF;

/// Map a page-space point into displayed space.
fn point_to_display(crop: [f64; 4], rotation: i64, x: f64, y: f64) -> (f64, f64) {
    let [cx, cy, cw, ch] = crop;
    match rotation.rem_euclid(360) {
        90 => (y - cy, x - cx),
        180 => (cx + cw - x, y - cy),
        270 => (cy + ch - y, cx + cw - x),
        _ => (x - cx, cy + ch - y),
    }
}

/// Map a page-space rect `[x, y, w, h]` into displayed space.
/// `crop` is the crop box `[x, y, w, h]` in page space; `rotation` is the page's `/Rotate`.
pub fn map_to_display(crop: [f64; 4], rotation: i64, r: [f64; 4]) -> RectF {
    let (x0, y0) = point_to_display(crop, rotation, r[0], r[1]);
    let (x1, y1) = point_to_display(crop, rotation, r[0] + r[2], r[1] + r[3]);
    RectF {
        x: x0.min(x1) as f32,
        y: y0.min(y1) as f32,
        w: (x1 - x0).abs() as f32,
        h: (y1 - y0).abs() as f32,
    }
}

/// Map a displayed-space point back into page space (the inverse of `map_to_display`).
pub fn map_from_display(crop: [f64; 4], rotation: i64, x: f64, y: f64) -> (f64, f64) {
    let [cx, cy, cw, ch] = crop;
    match rotation.rem_euclid(360) {
        90 => (cx + y, cy + x),
        180 => (cx + cw - x, cy + y),
        270 => (cx + cw - y, cy + ch - x),
        _ => (cx + x, cy + ch - y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

    fn rect(x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF { x, y, w, h }
    }

    #[test]
    fn unrotated_flips_y_to_top_left_origin() {
        // A 100 pt square at the page's top-left in PDF space is at (0, 0) displayed.
        assert_eq!(
            map_to_display(LETTER, 0, [0.0, 692.0, 100.0, 100.0]),
            rect(0.0, 0.0, 100.0, 100.0)
        );
    }

    #[test]
    fn rotate_90_moves_page_bottom_left_to_display_top_left() {
        assert_eq!(
            map_to_display(LETTER, 90, [0.0, 0.0, 100.0, 50.0]),
            rect(0.0, 0.0, 50.0, 100.0)
        );
    }

    #[test]
    fn rotate_180_moves_page_bottom_right_to_display_top_left() {
        assert_eq!(
            map_to_display(LETTER, 180, [512.0, 0.0, 100.0, 100.0]),
            rect(0.0, 0.0, 100.0, 100.0)
        );
    }

    #[test]
    fn rotate_270_moves_page_top_right_to_display_top_left() {
        assert_eq!(
            map_to_display(LETTER, 270, [512.0, 692.0, 100.0, 100.0]),
            rect(0.0, 0.0, 100.0, 100.0)
        );
    }

    #[test]
    fn negative_rotation_is_normalized() {
        assert_eq!(
            map_to_display(LETTER, -90, [512.0, 692.0, 100.0, 100.0]),
            rect(0.0, 0.0, 100.0, 100.0)
        );
    }

    #[test]
    fn crop_box_origin_is_subtracted() {
        let crop = [36.0, 36.0, 540.0, 720.0];
        assert_eq!(
            map_to_display(crop, 0, [36.0, 656.0, 10.0, 100.0]),
            rect(0.0, 0.0, 10.0, 100.0)
        );
    }

    #[test]
    fn from_display_inverts_to_display_for_every_rotation() {
        let crop = [36.0, 18.0, 540.0, 720.0];
        for rot in [0, 90, 180, 270] {
            let (x, y) = map_from_display(crop, rot, 0.0, 0.0);
            let d = map_to_display(crop, rot, [x, y, 0.0, 0.0]);
            assert_eq!((d.x, d.y), (0.0, 0.0), "rotation {rot}");
            let (x, y) = map_from_display(crop, rot, 123.0, 45.0);
            let d = map_to_display(crop, rot, [x, y, 0.0, 0.0]);
            assert_eq!((d.x, d.y), (123.0, 45.0), "rotation {rot}");
        }
    }
}
