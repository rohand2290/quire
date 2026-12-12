//! M5 reading ruler: `gr` highlights the current line and dims the rest; `j` and `k` move it.

mod common;
use common::*;
use quire_ui::Item;

/// 40 lines per page, 14 pt tall, every 18 pt from y = 72.
fn lines(page: u32) -> Event {
    let lines = (0..40)
        .map(|k| quire_core::TextLine {
            rect: RectF { x: 72.0, y: 72.0 + 18.0 * k as f32, w: 468.0, h: 14.0 },
            start: 50 * k,
            len: 40,
            text: String::new(),
        })
        .collect();
    Event::Lines { doc: 0, page, lines }
}

fn dim(app: &App) -> Vec<[f32; 4]> {
    // Black at `ruler-dim` opacity outside the line.
    let c = [0.0, 0.0, 0.0, config("").float("ruler-dim") as f32];
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Rect { rect, color } if *color == c => Some(*rect),
            _ => None,
        })
        .collect()
}

/// The undimmed band: the gap between the dim rect above and the one below.
fn band(app: &App) -> (f32, f32) {
    let d = dim(app);
    let above = d.iter().find(|r| r[1] == 0.0).map_or(0.0, |r| r[3]);
    let below = d.iter().filter(|r| r[1] > 0.0 && r[0] == 0.0).map(|r| r[1]).fold(f32::MAX, f32::min);
    (above, below)
}

fn ruled() -> App {
    let mut app = app();
    let fx = keys(&mut app, "gr");
    assert!(fx.contains(&Effect::FindLines { doc: 0, page: 0 }), "{fx:?}");
    app.handle(lines(0));
    app
}

#[test]
fn gr_dims_everything_but_the_first_line_in_view() {
    let app = ruled();
    let (top, bottom) = band(&app);
    assert!((top - 72.0).abs() < 2.5 && (bottom - 86.0).abs() < 2.5, "{top} {bottom}");
    assert!(dim(&app).len() >= 2);
}

#[test]
fn j_and_k_move_the_ruler_by_lines() {
    let mut app = ruled();
    keys(&mut app, "j");
    assert!((band(&app).0 - 90.0).abs() < 2.5, "{:?}", band(&app));
    keys(&mut app, "3j");
    assert!((band(&app).0 - (72.0 + 4.0 * 18.0)).abs() < 2.5, "{:?}", band(&app));
    keys(&mut app, "k");
    assert!((band(&app).0 - (72.0 + 3.0 * 18.0)).abs() < 2.5);
    assert_eq!(y(&app), 0.0, "the line was already in view");
}

#[test]
fn the_ruler_scrolls_to_keep_its_line_in_view() {
    let mut app = ruled();
    keys(&mut app, "39j");
    let (top, bottom) = band(&app);
    assert!(top > 0.0 && bottom < PAGE_H as f32, "{top} {bottom}");
    assert!(y(&app) > 0.0);
}

#[test]
fn past_the_last_line_it_moves_to_the_next_page() {
    let mut app = ruled();
    let fx = keys(&mut app, "39jj");
    assert!(fx.contains(&Effect::FindLines { doc: 0, page: 1 }), "{fx:?}");
    app.handle(lines(1));
    let (band_top, _) = band(&app);
    let line_y = top(1) + 72.0 - y(&app);
    assert!((band_top as f64 - line_y).abs() < 2.5, "{band_top} vs {line_y}");
}

#[test]
fn escape_ends_the_ruler_and_j_scrolls_again() {
    let mut app = ruled();
    keys(&mut app, "<Esc>");
    assert!(dim(&app).is_empty());
    keys(&mut app, "j");
    assert!(y(&app) > 0.0);
}

#[test]
fn gr_again_ends_the_ruler() {
    let mut app = ruled();
    keys(&mut app, "gr");
    assert!(dim(&app).is_empty());
}

#[test]
fn a_page_without_text_lines_says_so() {
    let mut app = app();
    keys(&mut app, "gr");
    app.handle(Event::Lines { doc: 0, page: 0, lines: vec![] });
    assert!(dim(&app).is_empty());
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no text")), "{:?}", app.notification());
}
