//! Coordinate mapping between PDFKit page space and Quire's displayed space.
//!
//! PDFKit page space: origin bottom-left of the media box, ignores `/Rotate`.
//! Displayed space: points, origin top-left of the crop box after rotation.
//! Pure functions, so they are tested on any OS.

use quire_core::RectF;

/// Map a page-space rect `[x, y, w, h]` into displayed space.
/// `crop` is the crop box `[x, y, w, h]` in page space; `rotation` is the page's `/Rotate`.
pub fn map_to_display(crop: [f64; 4], rotation: i64, r: [f64; 4]) -> RectF {
    let _ = (crop, rotation, r);
    RectF::default()
}

/// Map a displayed-space point back into page space.
pub fn map_from_display(crop: [f64; 4], rotation: i64, x: f64, y: f64) -> (f64, f64) {
    let _ = (crop, rotation, x, y);
    (0.0, 0.0)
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
        assert_eq!(map_to_display(LETTER, 0, [0.0, 692.0, 100.0, 100.0]), rect(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn rotate_90_moves_page_bottom_left_to_display_top_left() {
        assert_eq!(map_to_display(LETTER, 90, [0.0, 0.0, 100.0, 50.0]), rect(0.0, 0.0, 50.0, 100.0));
    }

    #[test]
    fn rotate_180_moves_page_bottom_right_to_display_top_left() {
        assert_eq!(map_to_display(LETTER, 180, [512.0, 0.0, 100.0, 100.0]), rect(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn rotate_270_moves_page_top_right_to_display_top_left() {
        assert_eq!(map_to_display(LETTER, 270, [512.0, 692.0, 100.0, 100.0]), rect(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn negative_rotation_is_normalized() {
        assert_eq!(map_to_display(LETTER, -90, [512.0, 692.0, 100.0, 100.0]), rect(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn crop_box_origin_is_subtracted() {
        let crop = [36.0, 36.0, 540.0, 720.0];
        assert_eq!(map_to_display(crop, 0, [36.0, 656.0, 10.0, 100.0]), rect(0.0, 0.0, 10.0, 100.0));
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
