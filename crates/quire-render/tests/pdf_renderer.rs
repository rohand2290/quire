#![cfg(target_os = "macos")]

use std::path::PathBuf;

use quire_core::tiles::page_px;
use quire_core::{THUMB_SCALE_MILLI, TileKey};
use quire_render::Renderer;
use quire_render::pdf::PdfRenderer;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

#[test]
fn renders_thumbnail_and_edge_tiles_at_grid_sizes() {
    let mut r = PdfRenderer::default();
    r.open(1, &fixture("rotated.pdf")).unwrap();
    // Page 1 is rotated 90 degrees: 792 x 612 points.
    let thumb = r
        .render(TileKey {
            doc: 1,
            page: 1,
            scale_milli: THUMB_SCALE_MILLI,
            col: 0,
            row: 0,
        })
        .unwrap();
    assert_eq!(
        (thumb.w, thumb.h),
        page_px((792.0, 612.0), THUMB_SCALE_MILLI)
    );
    assert_eq!(thumb.rgba.len(), (thumb.w * thumb.h * 4) as usize);
    // At 2.0, page 1 is 1584 x 1224 px: the right column of tiles is 560 px wide.
    let edge = r
        .render(TileKey {
            doc: 1,
            page: 1,
            scale_milli: 2000,
            col: 1,
            row: 1,
        })
        .unwrap();
    assert_eq!((edge.w, edge.h), (560, 200));
}

#[test]
fn errors_for_unopened_docs_bad_pages_and_bad_files() {
    let mut r = PdfRenderer::default();
    assert!(
        r.render(TileKey {
            doc: 9,
            page: 0,
            scale_milli: 1000,
            col: 0,
            row: 0
        })
        .is_err()
    );
    assert!(r.open(2, &fixture("does-not-exist.pdf")).is_err());
    r.open(1, &fixture("rotated.pdf")).unwrap();
    assert!(
        r.render(TileKey {
            doc: 1,
            page: 99,
            scale_milli: 1000,
            col: 0,
            row: 0
        })
        .is_err()
    );
    assert!(
        r.render(TileKey {
            doc: 1,
            page: 0,
            scale_milli: 1000,
            col: 5,
            row: 0
        })
        .is_err(),
        "tile outside the page"
    );
    r.close(1);
    assert!(
        r.render(TileKey {
            doc: 1,
            page: 0,
            scale_milli: 1000,
            col: 0,
            row: 0
        })
        .is_err()
    );
}
