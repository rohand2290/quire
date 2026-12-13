//! Image-preserving recolor: by default photos are recolored with the page; with
//! `recolor-images false`, raster images are drawn in their true colors instead.

mod common;
use common::*;

const PHOTO: RectF = RectF { x: 72.0, y: 300.0, w: 240.0, h: 180.0 };

fn images() -> Event {
    Event::Images { doc: 0, images: vec![(0, vec![PHOTO])] }
}

fn keep(app: &App, page: u32) -> Vec<RectF> {
    app.frame().pages.into_iter().find(|q| q.page == page).map(|q| q.keep).unwrap_or_default()
}

fn find_images(fx: &[Effect]) -> Vec<Vec<u32>> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::FindImages { pages, .. } => Some(pages.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn without_recolor_images_are_not_looked_for() {
    let mut app = app();
    let fx = keys(&mut app, "j");
    assert!(find_images(&fx).is_empty());
    assert!(keep(&app, 0).is_empty());
}

#[test]
fn recoloring_asks_for_images_once_and_keeps_them_in_true_color() {
    let mut app = app();
    keys(&mut app, ":set recolor-images false<CR>");
    let fx = keys(&mut app, ":set recolor true<CR>");
    assert_eq!(find_images(&fx), vec![vec![0]]);
    // Scrolling brings page 2 into view; page 1 is not asked for again.
    let fx = keys(&mut app, "j");
    assert_eq!(find_images(&fx), vec![vec![1]], "{fx:?}");
    app.handle(images());
    assert_eq!(keep(&app, 0), vec![PHOTO], "zoom 1, relative to the page");
}

#[test]
fn keep_areas_follow_zoom_and_rotation() {
    let mut app = app_with("set recolor true\nset recolor-images false", doc(10));
    app.handle(images());
    keys(&mut app, ":zoom 200<CR>");
    assert_eq!(keep(&app, 0), vec![RectF { x: 144.0, y: 600.0, w: 480.0, h: 360.0 }]);
    keys(&mut app, ":zoom 100<CR>:rotate<CR>");
    // Turned clockwise: the displayed page is 792 wide; (x, y) -> (792 - y - h, x).
    assert_eq!(keep(&app, 0), vec![RectF { x: 792.0 - 300.0 - 180.0, y: 72.0, w: 180.0, h: 240.0 }]);
}

#[test]
fn by_default_recoloring_recolors_photos_too() {
    let mut app = app();
    let fx = keys(&mut app, ":set recolor true<CR>j");
    assert!(find_images(&fx).is_empty(), "{fx:?}");
    app.handle(images());
    assert!(keep(&app, 0).is_empty());
}

#[test]
fn recolor_images_true_recolors_them_too() {
    let mut app = app_with("set recolor true\nset recolor-images true", doc(10));
    let fx = keys(&mut app, "j");
    assert!(find_images(&fx).is_empty());
    app.handle(images());
    assert!(keep(&app, 0).is_empty());
}

#[test]
fn a_see_through_window_keeps_photos_solid_without_recolor() {
    let mut app = app_with("set window-opacity 0.8", doc(10));

    app.handle(images());

    assert_eq!(keep(&app, 0), vec![PHOTO]);
}
