//! Tile grid math shared by the core (what to request), the workers (what to render) and the
//! GPU side (where a cached tile goes).

use crate::{RectF, TILE, TileKey};

/// Pixel size of a page of `size` points at `scale_milli`.
pub fn page_px(size: (f32, f32), scale_milli: u32) -> (u32, u32) {
    let s = scale_milli as f64 / 1000.0;
    ((size.0 as f64 * s).ceil() as u32, (size.1 as f64 * s).ceil() as u32)
}

/// The tile's rect in device pixels within the page rendered at the key's scale:
/// `(x, y, w, h)`. Edge tiles are cut to the page size.
pub fn tile_rect(size: (f32, f32), key: &TileKey) -> (u32, u32, u32, u32) {
    let (pw, ph) = page_px(size, key.scale_milli);
    let (x, y) = (key.col as u32 * TILE, key.row as u32 * TILE);
    (x, y, TILE.min(pw.saturating_sub(x)), TILE.min(ph.saturating_sub(y)))
}

/// Where a tile (at any scale) lands in viewport space when its page is drawn at `page_rect`
/// (logical px).
pub fn tile_dest(page_rect: RectF, size: (f32, f32), key: &TileKey) -> RectF {
    let (x, y, w, h) = tile_rect(size, key);
    // Logical px per device px of this tile: (logical px per point) / (device px per point).
    let k = page_rect.w / size.0 / (key.scale_milli as f32 / 1000.0);
    RectF { x: page_rect.x + x as f32 * k, y: page_rect.y + y as f32 * k, w: w as f32 * k, h: h as f32 * k }
}

/// A rect in an upright page frame of size `frame` (any unit), as it appears after turning
/// the page `rotation` degrees clockwise (0, 90, 180 or 270).
pub fn rotate_rect(r: RectF, frame: (f32, f32), rotation: u16) -> RectF {
    let (w, h) = frame;
    match rotation % 360 {
        90 => RectF { x: h - r.y - r.h, y: r.x, w: r.h, h: r.w },
        180 => RectF { x: w - r.x - r.w, y: h - r.y - r.h, w: r.w, h: r.h },
        270 => RectF { x: r.y, y: w - r.x - r.w, w: r.h, h: r.w },
        _ => r,
    }
}

/// The inverse of `rotate_rect`: a rect in the turned page frame of size `shown`, back in the
/// upright frame.
pub fn unrotate_rect(r: RectF, shown: (f32, f32), rotation: u16) -> RectF {
    rotate_rect(r, shown, (360 - rotation % 360) % 360)
}

/// Whether `rotation` swaps a page's width and height.
pub fn turned(rotation: u16) -> bool {
    rotation % 180 == 90
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(scale_milli: u32, col: u16, row: u16) -> TileKey {
        TileKey { doc: 0, page: 0, scale_milli, col, row }
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF { x, y, w, h }
    }

    #[test]
    fn rotating_moves_the_top_strip_clockwise() {
        // A 100 x 200 upright page; its top 10 px strip.
        let top = rect(0.0, 0.0, 100.0, 10.0);
        assert_eq!(rotate_rect(top, (100.0, 200.0), 0), top);
        assert_eq!(rotate_rect(top, (100.0, 200.0), 90), rect(190.0, 0.0, 10.0, 100.0), "right edge");
        assert_eq!(rotate_rect(top, (100.0, 200.0), 180), rect(0.0, 190.0, 100.0, 10.0), "bottom edge");
        assert_eq!(rotate_rect(top, (100.0, 200.0), 270), rect(0.0, 0.0, 10.0, 100.0), "left edge");
    }

    #[test]
    fn unrotate_undoes_rotate() {
        let r = rect(5.0, 20.0, 30.0, 40.0);
        for rot in [0, 90, 180, 270] {
            let shown = if rot % 180 == 90 { (200.0, 100.0) } else { (100.0, 200.0) };
            assert_eq!(unrotate_rect(rotate_rect(r, (100.0, 200.0), rot), shown, rot), r, "{rot}");
        }
    }

    #[test]
    fn page_px_rounds_up() {
        assert_eq!(page_px((612.0, 792.0), 1000), (612, 792));
        assert_eq!(page_px((612.0, 792.0), 2500), (1530, 1980));
        assert_eq!(page_px((100.0, 100.0), 333), (34, 34));
    }

    #[test]
    fn interior_tiles_are_full_and_edge_tiles_are_cut() {
        let size = (612.0, 792.0); // 1530 x 1980 px at 2.5
        assert_eq!(tile_rect(size, &key(2500, 0, 0)), (0, 0, 1024, 1024));
        assert_eq!(tile_rect(size, &key(2500, 1, 0)), (1024, 0, 506, 1024));
        assert_eq!(tile_rect(size, &key(2500, 1, 1)), (1024, 1024, 506, 956));
    }

    #[test]
    fn tiles_outside_the_page_are_empty() {
        assert_eq!(tile_rect((612.0, 792.0), &key(1000, 3, 0)).2, 0);
    }

    #[test]
    fn tile_dest_maps_device_pixels_back_to_the_page_rect() {
        // Page drawn at 300 x 396 logical px; tile rendered at 2.5 (1530 x 1980 px).
        let rect = RectF { x: 10.0, y: 20.0, w: 306.0, h: 396.0 };
        let d = tile_dest(rect, (612.0, 792.0), &key(2500, 1, 0));
        // 1024 device px at 2.5 px/pt = 409.6 pt; the page is drawn at 0.5 px/pt.
        assert!((d.x - (10.0 + 204.8)).abs() < 1e-3, "{d:?}");
        assert!((d.y - 20.0).abs() < 1e-3, "{d:?}");
        assert!((d.w - 101.2).abs() < 1e-3, "{d:?}");
        assert!((d.h - 204.8).abs() < 1e-3, "{d:?}");
    }
}
