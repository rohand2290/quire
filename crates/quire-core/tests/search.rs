//! M4 search: `/` and `?` ask the shell to search, results come back as page rects, `n` and
//! `N` step through them, and every visible match is highlighted.

mod common;
use common::*;
use quire_ui::Item;

fn hit(page: u32, y: f32) -> (u32, RectF) {
    (page, RectF { x: 100.0, y, w: 50.0, h: 12.0 })
}

/// Matches on pages 3, 5 and 8 (indexes 2, 4, 7).
fn results(query: &str) -> Event {
    Event::SearchResults { doc: 0, query: query.into(), hits: vec![hit(2, 200.0), hit(4, 300.0), hit(7, 400.0)] }
}

fn searched(app: &mut App, prompt: &str) {
    let fx = keys(app, &format!("{prompt}foo<CR>"));
    assert!(fx.contains(&Effect::Search { doc: 0, query: "foo".into() }), "{fx:?}");
    app.handle(results("foo"));
}

/// The match rects drawn this frame, with their colors.
fn highlights(app: &App) -> Vec<([f32; 4], [f32; 4])> {
    let c = config("");
    let colors = [c.color("highlight-color"), c.color("highlight-active-color")];
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Rect { rect, color } if colors.contains(color) => Some((*rect, *color)),
            _ => None,
        })
        .collect()
}

fn active(app: &App) -> [f32; 4] {
    let c = config("").color("highlight-active-color");
    highlights(app).into_iter().find(|h| h.1 == c).expect("an active match").0
}

/// The active match is inside the page area.
fn visible(app: &App) -> bool {
    let r = active(app);
    r[1] >= 0.0 && r[1] + r[3] <= PAGE_H as f32
}

#[test]
fn slash_asks_the_shell_to_search_and_returns_to_normal_mode() {
    let mut app = app();
    keys(&mut app, "/");
    assert_eq!(app.input_text(), Some("/"));
    keys(&mut app, "<Esc>");
    searched(&mut app, "/");
    assert_eq!(app.input_text(), None);
}

#[test]
fn results_go_to_the_first_match_after_the_view() {
    let mut app = app();
    keys(&mut app, "4G");
    searched(&mut app, "/");
    assert_eq!(shown_page(&app), 5);
    assert!(visible(&app));
    let r = active(&app);
    let v = app.focused_view().unwrap();
    assert!((r[1] as f64 - (top(4) + 300.0 - v.scroll.1)).abs() < 0.01, "{r:?}");
    assert!((r[0] as f64 - (100.0 - v.scroll.0)).abs() < 0.01, "{r:?}");
}

#[test]
fn question_mark_goes_to_the_first_match_before_the_view() {
    let mut app = app();
    keys(&mut app, "7G");
    searched(&mut app, "?");
    assert_eq!(shown_page(&app), 5);
}

#[test]
fn n_and_shift_n_step_through_matches_and_wrap() {
    let mut app = app();
    searched(&mut app, "/");
    assert_eq!(shown_page(&app), 3);
    keys(&mut app, "n");
    assert_eq!(shown_page(&app), 5);
    keys(&mut app, "n");
    assert_eq!(shown_page(&app), 8);
    keys(&mut app, "n");
    assert_eq!(shown_page(&app), 3, "wrapped to the first");
    keys(&mut app, "N");
    assert_eq!(shown_page(&app), 8, "wrapped to the last");
}

#[test]
fn n_after_a_backward_search_goes_backward() {
    let mut app = app();
    keys(&mut app, "9G");
    searched(&mut app, "?");
    assert_eq!(shown_page(&app), 8);
    keys(&mut app, "n");
    assert_eq!(shown_page(&app), 5);
}

#[test]
fn every_visible_match_is_highlighted_and_the_current_one_stands_out() {
    let mut app = app();
    // Two matches on the same page.
    keys(&mut app, "/foo<CR>");
    app.handle(Event::SearchResults { doc: 0, query: "foo".into(), hits: vec![hit(0, 100.0), hit(0, 300.0)] });
    let h = highlights(&app);
    assert_eq!(h.len(), 2, "{h:?}");
    assert_eq!(h.iter().filter(|x| x.1 == config("").color("highlight-active-color")).count(), 1);
}

#[test]
fn the_statusbar_counts_matches() {
    let mut app = app();
    searched(&mut app, "/");
    keys(&mut app, "n");
    assert!(right(&app).contains("2/3"), "{}", right(&app));
}

#[test]
fn no_matches_is_an_error_and_the_view_stays() {
    let mut app = app();
    keys(&mut app, "3G/zzz<CR>");
    app.handle(Event::SearchResults { doc: 0, query: "zzz".into(), hits: vec![] });
    assert!(app.notification().is_some_and(|(t, e)| e && t.contains("zzz")), "{:?}", app.notification());
    assert_eq!(y(&app), top(2));
}

#[test]
fn escape_clears_the_highlights() {
    let mut app = app();
    searched(&mut app, "/");
    keys(&mut app, "<Esc>");
    assert!(highlights(&app).is_empty());
}

#[test]
fn a_search_is_a_jump() {
    let mut app = app();
    searched(&mut app, "/");
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn results_for_an_older_query_are_ignored() {
    let mut app = app();
    keys(&mut app, "/foo<CR>/bar<CR>");
    app.handle(results("foo"));
    assert!(highlights(&app).is_empty());
    assert_eq!(y(&app), 0.0);
}

#[test]
fn n_without_a_search_says_so() {
    let mut app = app();
    keys(&mut app, "n");
    assert!(app.notification().is_some_and(|(_, e)| e));
}

#[test]
fn wrapping_around_shows_a_warning() {
    let mut app = app();
    searched(&mut app, "/");
    keys(&mut app, "nn");
    assert!(app.notification().is_none());
    keys(&mut app, "n");
    assert_eq!(app.notification_level(), Some(quire_core::Level::Warning));
    assert!(app.notification().unwrap().0.contains("top"), "{:?}", app.notification());
    let bg = config("").color("notification-warning-bg");
    assert!(app.frame().ui.iter().any(|i| matches!(i, Item::Rect { color, .. } if *color == bg)));
}

#[test]
fn wrapping_backward_says_bottom() {
    let mut app = app();
    searched(&mut app, "/");
    keys(&mut app, "N");
    assert!(app.notification().unwrap().0.contains("bottom"), "{:?}", app.notification());
}
