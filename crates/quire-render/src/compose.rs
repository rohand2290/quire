//! Turns a core `Frame` plus what is in the tile cache into draw lists: page backgrounds,
//! then placeholders (the page thumbnail, then the nearest cached scale), then sharp tiles.
//! Pure and generic over the cached tile type, so it is tested without a GPU.

use quire_core::tiles::{rotate_rect, tile_dest, turned};
use quire_core::{Frame, RectF, THUMB_SCALE_MILLI, TileKey};

use crate::TileCache;

/// One frame's draw lists, in device pixels.
#[derive(Debug, Default, PartialEq)]
pub struct Composition {
    /// Page backgrounds.
    pub pages: Vec<RectF>,
    /// Tiles to draw, bottom to top.
    pub tiles: Vec<(TileKey, RectF)>,
    /// Visible pages with nothing but a background: a blank frame for that page.
    pub blank_pages: usize,
    /// Sharp tiles the frame wants that are not cached yet.
    pub missing: Vec<TileKey>,
    /// Clockwise turn to give each tile's texture (its dest is already turned).
    pub rotation: u16,
    /// Every drawn tile with its own rotation and pane clip (device px), in draw order.
    pub placed: Vec<Placed>,
}

/// A tile to draw: where, turned how far, and clipped to which pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub key: TileKey,
    pub dest: RectF,
    pub rotation: u16,
    pub clip: RectF,
    /// False for the image areas drawn again in true colors.
    pub recolor: bool,
}

pub fn compose<T>(frame: &Frame, cache: &TileCache<T>) -> Composition {
    let s = frame.scale;
    let (vw, vh) = (frame.viewport.0 * s, frame.viewport.1 * s);
    let on_screen = |r: &RectF| r.x < vw && r.y < vh && r.x + r.w > 0.0 && r.y + r.h > 0.0;
    let rot = frame.rotation;
    let mut out = Composition { rotation: rot, ..Default::default() };
    for p in &frame.pages {
        let rot = p.rotation;
        let rect = RectF { x: p.rect.x * s, y: p.rect.y * s, w: p.rect.w * s, h: p.rect.h * s };
        let clip = RectF { x: p.clip.x * s, y: p.clip.y * s, w: p.clip.w * s, h: p.clip.h * s };
        // The page background stays inside its pane or peek box.
        let bx0 = rect.x.max(clip.x);
        let bx1 = (rect.x + rect.w).min(clip.x + clip.w);
        let by0 = rect.y.max(clip.y);
        let by1 = (rect.y + rect.h).min(clip.y + clip.h);
        out.pages.push(RectF { x: bx0, y: by0, w: (bx1 - bx0).max(0.0), h: (by1 - by0).max(0.0) });
        // Tiles are placed on the upright page, then the page is turned into `rect`.
        let upright = if turned(rot) { (rect.h, rect.w) } else { (rect.w, rect.h) };
        let mut covered = false;
        let first = out.placed.len();
        let mut draw = |k: TileKey, out: &mut Composition| {
            let d = tile_dest(RectF { x: 0.0, y: 0.0, w: upright.0, h: upright.1 }, p.size, &k);
            let d = rotate_rect(d, upright, rot);
            let d = RectF { x: d.x + rect.x, y: d.y + rect.y, ..d };
            if on_screen(&d) {
                out.tiles.push((k, d));
                out.placed.push(Placed { key: k, dest: d, rotation: rot, clip, recolor: true });
                covered = true;
            }
        };
        let thumb = TileKey { doc: p.doc, page: p.page, scale_milli: THUMB_SCALE_MILLI, col: 0, row: 0 };
        if cache.contains(&thumb) {
            draw(thumb, &mut out);
        }
        if let Some(near) = cache.nearest_scale(p.doc, p.page, p.scale_milli, THUMB_SCALE_MILLI) {
            let mut keys = cache.keys_at(p.doc, p.page, near);
            keys.sort_by_key(|k| (k.row, k.col));
            for k in keys {
                draw(k, &mut out);
            }
        }
        for &k in &p.tiles {
            if cache.contains(&k) {
                draw(k, &mut out);
            } else {
                out.missing.push(k);
            }
        }
        if !covered {
            out.blank_pages += 1;
        }
        // Image areas: the same tiles again in true colors, clipped to each image, right
        // after the page so a peek box drawn later still covers them.
        for k in &p.keep {
            let area = RectF { x: rect.x + k.x * s, y: rect.y + k.y * s, w: k.w * s, h: k.h * s };
            let Some(area) = intersect(area, clip) else { continue };
            for i in first..out.placed.len() {
                let t = out.placed[i];
                if t.recolor && intersect(t.dest, area).is_some() {
                    out.placed.push(Placed { clip: area, recolor: false, ..t });
                }
            }
        }
    }
    out
}

fn intersect(a: RectF, b: RectF) -> Option<RectF> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    (x1 > x0 && y1 > y0).then_some(RectF { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use quire_core::PageQuad;

    const LETTER: (f32, f32) = (612.0, 792.0);

    fn frame(pages: Vec<PageQuad>) -> Frame {
        Frame { viewport: (612.0, 800.0), scale: 2.0, pages, rotation: 0, ui: vec![] }
    }

    /// Page `p` at logical y, zoom 1, sharp scale 2000 with its 2 x 2 tiles all visible.
    fn page(p: u32, y: f32) -> PageQuad {
        let tiles = (0..2).flat_map(|row| (0..2).map(move |col| sharp(p, col, row))).collect();
        PageQuad {
            doc: 0,
            page: p,
            size: LETTER,
            rect: RectF { x: 0.0, y, w: 612.0, h: 792.0 },
            scale_milli: 2000,
            tiles,
            rotation: 0,
            clip: RectF { x: 0.0, y: 0.0, w: 612.0, h: 800.0 },
            keep: vec![],
        }
    }

    fn sharp(p: u32, col: u16, row: u16) -> TileKey {
        TileKey { doc: 0, page: p, scale_milli: 2000, col, row }
    }

    fn thumb(p: u32) -> TileKey {
        TileKey { doc: 0, page: p, scale_milli: THUMB_SCALE_MILLI, col: 0, row: 0 }
    }

    #[test]
    fn nothing_cached_draws_backgrounds_and_counts_blank_pages() {
        let c = compose(&frame(vec![page(0, 0.0), page(1, 793.0)]), &TileCache::<()>::new(1 << 30));
        assert_eq!(
            c.pages,
            // The second page's background ends at the pane's bottom edge.
            vec![RectF { x: 0.0, y: 0.0, w: 1224.0, h: 1584.0 }, RectF { x: 0.0, y: 1586.0, w: 1224.0, h: 14.0 }]
        );
        assert!(c.tiles.is_empty());
        assert_eq!(c.blank_pages, 2);
        assert_eq!(c.missing.len(), 8);
    }

    #[test]
    fn thumbnail_covers_the_whole_page_until_sharp_tiles_arrive() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(thumb(0), (), 1);
        let c = compose(&frame(vec![page(0, 0.0)]), &cache);
        assert_eq!(c.blank_pages, 0);
        assert_eq!(c.tiles.len(), 1);
        assert_eq!(c.tiles[0].0, thumb(0));
        // The thumbnail is 184 x 238 px for a 612 x 792 page: stretched to the page size.
        let d = c.tiles[0].1;
        assert!((d.w - 1224.0 * 184.0 / 183.6).abs() < 1.0 && d.x == 0.0 && d.y == 0.0, "{d:?}");
    }

    #[test]
    fn sharp_tiles_draw_above_placeholders() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(sharp(0, 1, 0), (), 1);
        cache.insert(thumb(0), (), 1);
        let c = compose(&frame(vec![page(0, 0.0)]), &cache);
        let keys: Vec<_> = c.tiles.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, vec![thumb(0), sharp(0, 1, 0)]);
        assert_eq!(c.tiles[1].1, RectF { x: 1024.0, y: 0.0, w: 200.0, h: 1024.0 });
        assert_eq!(c.missing, vec![sharp(0, 0, 0), sharp(0, 0, 1), sharp(0, 1, 1)]);
    }

    #[test]
    fn nearest_cached_scale_fills_in_while_zooming() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(thumb(0), (), 1);
        // Tiles from the previous zoom (1.0 x Retina = 2000) while the frame wants 2.2 x 2 = 4400.
        cache.insert(sharp(0, 0, 0), (), 1);
        cache.insert(sharp(0, 1, 1), (), 1);
        let mut p = page(0, 0.0);
        p.scale_milli = 4400;
        p.rect = RectF { x: 0.0, y: 0.0, w: 1346.4, h: 1742.4 };
        p.tiles = vec![TileKey { doc: 0, page: 0, scale_milli: 4400, col: 0, row: 0 }];
        let c = compose(&frame(vec![p]), &cache);
        let keys: Vec<_> = c.tiles.iter().map(|(k, _)| *k).collect();
        // Only the old tile that is on screen (the viewport is 1224 x 1600 device px).
        assert_eq!(keys, vec![thumb(0), sharp(0, 0, 0)]);
        // 1024 px at 2.0 px/pt drawn at 4.4 px/pt -> 2252.8 px.
        assert!((c.tiles[1].1.w - 2252.8).abs() < 0.01, "{:?}", c.tiles[1].1);
        assert_eq!(c.blank_pages, 0);
    }

    #[test]
    fn rotated_pages_turn_their_tile_destinations() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(sharp(0, 0, 0), (), 1);
        // Turned 90 degrees: the Letter page is drawn 792 wide and 612 tall.
        let mut p = page(0, 0.0);
        p.rect = RectF { x: 0.0, y: 0.0, w: 792.0, h: 612.0 };
        p.rotation = 90;
        let f = Frame { rotation: 90, ..frame(vec![p]) };
        let c = compose(&f, &cache);
        assert_eq!(c.rotation, 90);
        // Upright tile (0, 0) is the top-left 1024 x 1024 px of a 1224 x 1584 px page; turned
        // clockwise it is the top-right of the 1584 x 1224 px drawn page.
        assert_eq!(c.tiles, vec![(sharp(0, 0, 0), RectF { x: 560.0, y: 0.0, w: 1024.0, h: 1024.0 })]);
    }

    #[test]
    fn each_tile_carries_its_pages_rotation_and_pane_clip_in_device_px() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(sharp(0, 0, 0), (), 1);
        cache.insert(sharp(1, 0, 0), (), 1);
        let mut left = page(0, 0.0);
        left.clip = RectF { x: 0.0, y: 0.0, w: 305.5, h: 800.0 };
        let mut right = page(1, 0.0);
        right.rotation = 90;
        right.rect = RectF { x: 306.5, y: 0.0, w: 792.0, h: 612.0 };
        right.clip = RectF { x: 306.5, y: 0.0, w: 305.5, h: 800.0 };
        let c = compose(&frame(vec![left, right]), &cache);
        let l = c.placed.iter().find(|t| t.key.page == 0).unwrap();
        let r = c.placed.iter().find(|t| t.key.page == 1).unwrap();
        assert_eq!((l.rotation, l.clip), (0, RectF { x: 0.0, y: 0.0, w: 611.0, h: 1600.0 }));
        assert_eq!((r.rotation, r.clip), (90, RectF { x: 613.0, y: 0.0, w: 611.0, h: 1600.0 }));
        assert_eq!(r.dest, RectF { x: 613.0 + 560.0, y: 0.0, w: 1024.0, h: 1024.0 });
    }

    #[test]
    fn a_page_background_stays_inside_its_clip_both_ways() {
        // A peek box: a page much taller than the box it shows through.
        let mut p = page(0, -300.0);
        p.clip = RectF { x: 16.0, y: 130.0, w: 580.0, h: 313.0 };
        let c = compose(&frame(vec![p]), &TileCache::<()>::new(1 << 30));
        assert_eq!(c.pages, vec![RectF { x: 32.0, y: 260.0, w: 1160.0, h: 626.0 }]);
    }

    #[test]
    fn image_areas_draw_the_tiles_again_unrecolored_inside_them() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(sharp(0, 0, 0), (), 1);
        cache.insert(sharp(0, 1, 0), (), 1);
        let mut p = page(0, 10.0);
        p.keep = vec![RectF { x: 72.0, y: 300.0, w: 240.0, h: 180.0 }];
        let c = compose(&frame(vec![p]), &cache);
        let (normal, kept): (Vec<&Placed>, Vec<&Placed>) = c.placed.iter().partition(|t| t.recolor);
        assert_eq!(normal.len(), 2);
        // Only the top-left tile (1024 device px square) reaches the photo.
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(kept[0].key, sharp(0, 0, 0));
        assert_eq!(kept[0].clip, RectF { x: 144.0, y: 620.0, w: 480.0, h: 360.0 });
        let last = c.placed.last().unwrap();
        assert!(!last.recolor, "drawn over the recolored tiles");
    }

    #[test]
    fn a_page_with_only_some_sharp_tiles_is_not_blank() {
        let mut cache = TileCache::new(1 << 30);
        cache.insert(sharp(0, 0, 0), (), 1);
        assert_eq!(compose(&frame(vec![page(0, 0.0)]), &cache).blank_pages, 0);
    }
}
