//! Viewer-core behavior: open, scroll, zoom, pinch, fit and tile requests, driven by events.

use quire_core::{
    App, Document, Effect, Event, Fit, PageInfo, Settings, THUMB_SCALE_MILLI, TILE, TileKey,
};

const LETTER: (f32, f32) = (612.0, 792.0);

fn doc(id: u32, n: usize, size: (f32, f32)) -> Document {
    let page = PageInfo {
        width: size.0,
        height: size.1,
        rotation: 0,
        label: None,
    };
    Document {
        id,
        path: format!("/tmp/doc{id}.pdf").into(),
        pages: vec![page; n],
    }
}

/// A 612 x 800 logical-px window on a Retina screen with a 10-page Letter document open.
fn app_with(n: usize, settings: Settings) -> App {
    let mut app = App::new(settings);
    app.handle(Event::Resize {
        width: 612.0,
        height: 800.0,
        scale: 2.0,
    });
    app.handle(Event::DocOpened(doc(0, n, LETTER)));
    app
}

fn app() -> App {
    app_with(10, Settings::default())
}

fn scroll(app: &App) -> (f64, f64) {
    app.focused_view().unwrap().scroll
}

fn zoom(app: &App) -> f32 {
    app.focused_view().unwrap().zoom
}

fn cmd(app: &mut App, name: &str, args: &[&str]) -> Vec<Effect> {
    app.handle(Event::Command {
        name: name.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        count: None,
    })
}

fn requested(fx: &[Effect]) -> Vec<TileKey> {
    fx.iter()
        .find_map(|e| match e {
            Effect::RequestTiles(t) => Some(t.clone()),
            _ => None,
        })
        .expect("RequestTiles")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn opening_fits_width_and_starts_at_the_top() {
    let app = app();
    assert_eq!(zoom(&app), 1.0); // 612 pt page in a 612 px window
    assert_eq!(app.focused_view().unwrap().fit, Fit::Width);
    assert_eq!(scroll(&app), (0.0, 0.0));
}

#[test]
fn opening_requests_thumbnails_then_sharp_visible_tiles() {
    let mut app = App::new(Settings::default());
    app.handle(Event::Resize {
        width: 612.0,
        height: 800.0,
        scale: 2.0,
    });
    let fx = app.handle(Event::DocOpened(doc(0, 10, LETTER)));
    assert!(fx.contains(&Effect::Redraw));
    let tiles = requested(&fx);
    // Page 0 and the top 8 px of page 1 are visible: their thumbnails come first.
    assert_eq!(
        tiles[0],
        TileKey {
            doc: 0,
            page: 0,
            scale_milli: THUMB_SCALE_MILLI,
            col: 0,
            row: 0
        }
    );
    assert_eq!(
        tiles[1],
        TileKey {
            doc: 0,
            page: 1,
            scale_milli: THUMB_SCALE_MILLI,
            col: 0,
            row: 0
        }
    );
    // Then sharp tiles at zoom 1 x Retina 2 = 2000 milli: page 0 is 1224 x 1584 px = 2 x 2 tiles.
    let sharp: Vec<_> = tiles
        .iter()
        .filter(|t| t.scale_milli == 2000)
        .take(4)
        .copied()
        .collect();
    assert_eq!(
        sharp,
        vec![
            TileKey {
                doc: 0,
                page: 0,
                scale_milli: 2000,
                col: 0,
                row: 0
            },
            TileKey {
                doc: 0,
                page: 0,
                scale_milli: 2000,
                col: 1,
                row: 0
            },
            TileKey {
                doc: 0,
                page: 0,
                scale_milli: 2000,
                col: 0,
                row: 1
            },
            TileKey {
                doc: 0,
                page: 0,
                scale_milli: 2000,
                col: 1,
                row: 1
            },
        ]
    );
    assert_eq!(
        tiles.iter().position(|t| t.scale_milli == 2000),
        Some(2),
        "sharp tiles follow visible thumbnails"
    );
}

#[test]
fn requests_prefetch_one_screen_ahead_but_not_far_pages() {
    let app_fx = {
        let mut app = App::new(Settings::default());
        app.handle(Event::Resize {
            width: 612.0,
            height: 800.0,
            scale: 2.0,
        });
        app.handle(Event::DocOpened(doc(0, 10, LETTER)))
    };
    let tiles = requested(&app_fx);
    let pages: std::collections::BTreeSet<_> = tiles.iter().map(|t| t.page).collect();
    // Viewport 0..800, prefetch to 1600: pages 0, 1 and 2 (page 2 starts at 1586).
    assert_eq!(pages.into_iter().collect::<Vec<_>>(), vec![0, 1, 2]);
    // No duplicates.
    let unique: std::collections::HashSet<_> = tiles.iter().collect();
    assert_eq!(unique.len(), tiles.len());
}

#[test]
fn trackpad_scroll_moves_by_pixels_and_wheel_by_scroll_step() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -100.0,
        precise: true,
    });
    assert_eq!(scroll(&app).1, 100.0);
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -2.0,
        precise: false,
    });
    assert_eq!(scroll(&app).1, 180.0);
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: 30.0,
        precise: true,
    });
    assert_eq!(scroll(&app).1, 150.0);
}

#[test]
fn scroll_clamps_at_top_and_bottom() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: 500.0,
        precise: true,
    });
    assert_eq!(scroll(&app).1, 0.0);
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -1e9,
        precise: true,
    });
    // 10 pages of 792 px plus 9 gaps of 1 px, minus the 800 px viewport.
    assert_eq!(scroll(&app).1, 10.0 * 792.0 + 9.0 - 800.0);
}

#[test]
fn horizontal_scroll_is_locked_when_the_page_fits_and_centered() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: -50.0,
        dy: 0.0,
        precise: true,
    });
    assert_eq!(scroll(&app).0, 0.0);
    cmd(&mut app, "zoom", &["50"]);
    // Document 306 px wide in a 612 px window: centered with x = -153.
    assert_eq!(scroll(&app).0, -153.0);
}

#[test]
fn scrolling_requests_the_newly_visible_tiles() {
    let mut app = app();
    let fx = app.handle(Event::Scroll {
        dx: 0.0,
        dy: -2000.0,
        precise: true,
    });
    assert!(fx.contains(&Effect::Redraw));
    let tiles = requested(&fx);
    // y = 2000 is on page 2 (1586..2378): its thumbnail comes first.
    assert_eq!(tiles[0].page, 2);
    assert_eq!(tiles[0].scale_milli, THUMB_SCALE_MILLI);
}

#[test]
fn zoom_command_sets_zoom_keeps_center_and_leaves_fit_mode() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -1000.0,
        precise: true,
    });
    // Viewport center is at y = 1400: on page 1 (793..1585), 607 px in.
    cmd(&mut app, "zoom", &["200"]);
    assert_eq!(zoom(&app), 2.0);
    assert_eq!(app.focused_view().unwrap().fit, Fit::None);
    // Page 1 now starts at 2 * 792 + 1 = 1585; the same spot is 1214 px in; center stays put.
    assert!(
        close(scroll(&app).1 + 400.0, 1585.0 + 1214.0),
        "{:?}",
        scroll(&app)
    );
}

#[test]
fn zoom_in_out_and_reset() {
    let mut app = app();
    cmd(&mut app, "zoom", &["in"]);
    assert!((zoom(&app) - 1.1).abs() < 1e-5);
    cmd(&mut app, "zoom", &["out"]);
    assert!((zoom(&app) - 1.0).abs() < 1e-5);
    cmd(&mut app, "zoom", &["300"]);
    cmd(&mut app, "zoom", &["reset"]);
    assert_eq!(zoom(&app), 1.0);
}

#[test]
fn zoom_is_clamped() {
    let mut app = app();
    cmd(&mut app, "zoom", &["100000"]);
    assert_eq!(zoom(&app), quire_core::MAX_ZOOM);
    cmd(&mut app, "zoom", &["0.0001"]);
    assert_eq!(zoom(&app), quire_core::MIN_ZOOM);
}

#[test]
fn bad_command_sets_an_error_instead_of_panicking() {
    let mut app = app();
    let fx = cmd(&mut app, "zoom", &["sideways"]);
    assert!(app.last_error.as_deref().unwrap_or("").contains("zoom"));
    assert!(!fx.iter().any(|e| matches!(e, Effect::RequestTiles(_))));
    cmd(&mut app, "no-such-command", &[]);
    assert!(
        app.last_error
            .as_deref()
            .unwrap_or("")
            .contains("no-such-command")
    );
}

#[test]
fn adjust_page_fits_a_whole_page_and_adjust_width_fills_the_width() {
    let mut app = app();
    cmd(&mut app, "adjust", &["page"]);
    assert!(close(
        zoom(&app) as f64,
        (612.0f64 / 612.0).min(800.0 / 792.0)
    ));
    assert_eq!(app.focused_view().unwrap().fit, Fit::Page);
    app.handle(Event::Resize {
        width: 1224.0,
        height: 800.0,
        scale: 2.0,
    });
    assert!(
        close(zoom(&app) as f64, 800.0 / 792.0),
        "fit page follows the height"
    );
    cmd(&mut app, "adjust", &["width"]);
    assert_eq!(zoom(&app), 2.0);
}

#[test]
fn resize_in_fit_width_rezooms_and_keeps_the_reading_position() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -(793.0 * 3.0 + 396.0),
        precise: true,
    });
    // Top of the viewport is halfway down page 3.
    app.handle(Event::Resize {
        width: 306.0,
        height: 800.0,
        scale: 2.0,
    });
    assert_eq!(zoom(&app), 0.5);
    // Page 3 now starts at 3 * (396 + 1) = 1191; halfway down is 198 px further.
    assert!(close(scroll(&app).1, 1191.0 + 198.0), "{:?}", scroll(&app));
}

#[test]
fn magnify_keeps_the_point_under_the_cursor() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -100.0,
        precise: true,
    });
    // Cursor at (306, 200): document point (306, 300), page 0, 300 px down.
    app.handle(Event::Magnify {
        factor: 2.0,
        at: (306.0, 200.0),
    });
    assert_eq!(zoom(&app), 2.0);
    assert_eq!(app.focused_view().unwrap().fit, Fit::None);
    let (sx, sy) = scroll(&app);
    assert!(close(sx + 306.0, 612.0), "x {sx}");
    assert!(close(sy + 200.0, 600.0), "y {sy}");
}

#[test]
fn retina_scale_change_requests_tiles_at_the_new_scale() {
    let mut app = app();
    let fx = app.handle(Event::Resize {
        width: 612.0,
        height: 800.0,
        scale: 1.0,
    });
    let tiles = requested(&fx);
    assert!(tiles.iter().any(|t| t.scale_milli == 1000));
    assert!(!tiles.iter().any(|t| t.scale_milli == 2000));
}

#[test]
fn frame_lists_visible_pages_in_viewport_coordinates() {
    let mut app = app();
    app.handle(Event::Scroll {
        dx: 0.0,
        dy: -790.0,
        precise: true,
    });
    let f = app.frame();
    assert_eq!(f.viewport, (612.0, 800.0));
    assert_eq!(f.scale, 2.0);
    let pages: Vec<_> = f.pages.iter().map(|p| p.page).collect();
    assert_eq!(pages, vec![0, 1, 2]); // 790..1590 covers page 0's end, page 1, page 2's top
    let p1 = &f.pages[1];
    assert_eq!(p1.rect.x, 0.0);
    assert_eq!(p1.rect.y, 793.0 - 790.0);
    assert_eq!((p1.rect.w, p1.rect.h), (612.0, 792.0));
    assert_eq!(p1.size, LETTER);
    assert_eq!(p1.scale_milli, 2000);
    assert_eq!(
        p1.tiles.len(),
        4,
        "page 1 is fully visible: all 2 x 2 tiles"
    );
}

#[test]
fn huge_zoom_requests_only_tiles_on_screen() {
    let mut app = app();
    cmd(&mut app, "zoom", &["2000"]);
    let tiles = app
        .frame()
        .pages
        .iter()
        .flat_map(|p| p.tiles.clone())
        .collect::<Vec<_>>();
    // 612 x 800 logical = 1224 x 1600 device px: at most 3 x 3 tiles touch it.
    assert!(
        !tiles.is_empty() && tiles.len() <= 9,
        "{} tiles",
        tiles.len()
    );
    assert!(tiles.iter().all(|t| t.scale_milli == 40_000));
    let _ = TILE;
}

#[test]
fn events_before_a_document_opens_do_nothing() {
    let mut app = App::new(Settings::default());
    assert!(
        app.handle(Event::Scroll {
            dx: 0.0,
            dy: -10.0,
            precise: true
        })
        .is_empty()
    );
    assert!(app.frame().pages.is_empty());
}
