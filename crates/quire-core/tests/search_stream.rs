//! Streamed search: the shell reads outward from the current page and sends matches in
//! batches with `SearchPartial`; `SearchResults` brings the last ones and ends the search.

mod common;
use common::*;

fn hit(page: u32) -> (u32, RectF) {
    (page, RectF { x: 100.0, y: 200.0, w: 50.0, h: 12.0 })
}

fn partial(app: &mut App, pages: &[u32]) {
    let hits = pages.iter().map(|&p| hit(p)).collect();
    app.handle(Event::SearchPartial { doc: 0, query: "foo".into(), hits });
}

fn done(app: &mut App, pages: &[u32]) {
    let hits = pages.iter().map(|&p| hit(p)).collect();
    app.handle(Event::SearchResults { doc: 0, query: "foo".into(), hits });
}

/// A search started with `prompt` while page `page` (1-based) is at the top.
fn searching(page: usize, prompt: &str) -> App {
    let mut app = app();
    keys(&mut app, &format!("{page}G{prompt}foo<CR>"));
    app
}

#[test]
fn the_search_starts_at_the_current_page() {
    let app = searching(5, "/");

    let start = app.search_start();

    assert_eq!(start, (4, false));
}

#[test]
fn a_backward_search_says_so_to_the_shell() {
    let app = searching(5, "?");

    let start = app.search_start();

    assert_eq!(start, (4, true));
}

#[test]
fn the_first_batch_goes_to_its_match_at_once() {
    let mut app = searching(4, "/");

    partial(&mut app, &[5]);

    assert_eq!(shown_page(&app), 6);
}

#[test]
fn the_count_is_marked_unfinished_while_searching() {
    let mut app = searching(1, "/");

    partial(&mut app, &[2, 4]);

    assert!(right(&app).contains("1/2+"), "{}", right(&app));
}

#[test]
fn the_last_batch_finishes_the_count() {
    let mut app = searching(1, "/");
    partial(&mut app, &[2, 4]);

    done(&mut app, &[7]);

    assert!(right(&app).contains("1/3 "), "{}", right(&app));
}

#[test]
fn matches_from_earlier_pages_are_numbered_in_document_order() {
    let mut app = searching(5, "/");
    partial(&mut app, &[6]);

    done(&mut app, &[1, 2]);

    assert!(right(&app).contains("3/3"), "{}", right(&app));
}

#[test]
fn later_batches_do_not_move_the_view() {
    let mut app = searching(5, "/");
    partial(&mut app, &[6]);

    done(&mut app, &[1]);

    assert_eq!(shown_page(&app), 7);
}

#[test]
fn a_forward_search_waits_for_a_match_after_the_view_before_wrapping() {
    let mut app = searching(5, "/");

    partial(&mut app, &[1]);

    assert_eq!(shown_page(&app), 5);
}

#[test]
fn a_finished_forward_search_wraps_to_the_first_match() {
    let mut app = searching(5, "/");
    partial(&mut app, &[1]);

    done(&mut app, &[2]);

    assert_eq!(shown_page(&app), 2);
}

#[test]
fn a_backward_search_goes_to_the_nearest_match_before_the_view() {
    let mut app = searching(8, "?");

    partial(&mut app, &[2, 5]);

    assert_eq!(shown_page(&app), 6);
}

#[test]
fn a_finished_backward_search_wraps_to_the_last_match() {
    let mut app = searching(1, "?");
    partial(&mut app, &[8]);

    done(&mut app, &[6]);

    assert_eq!(shown_page(&app), 9);
}

#[test]
fn an_empty_last_batch_after_matches_is_not_an_error() {
    let mut app = searching(1, "/");
    partial(&mut app, &[2]);

    done(&mut app, &[]);

    assert!(app.notification().is_none(), "{:?}", app.notification());
}

#[test]
fn n_does_not_wrap_while_still_searching() {
    let mut app = searching(1, "/");
    partial(&mut app, &[2, 4]);

    keys(&mut app, "nn");

    assert_eq!(shown_page(&app), 5);
}

#[test]
fn n_at_the_last_known_match_says_it_is_still_searching() {
    let mut app = searching(1, "/");
    partial(&mut app, &[2]);

    keys(&mut app, "n");

    assert!(app.notification().is_some_and(|(t, e)| !e && t.contains("searching")), "{:?}", app.notification());
}

#[test]
fn n_before_the_first_match_says_it_is_still_searching() {
    let mut app = searching(1, "/");

    keys(&mut app, "n");

    assert!(app.notification().is_some_and(|(t, e)| !e && t.contains("searching")), "{:?}", app.notification());
}

#[test]
fn batches_after_escape_are_ignored() {
    let mut app = searching(1, "/");
    keys(&mut app, "<Esc>");

    partial(&mut app, &[5]);

    assert_eq!(shown_page(&app), 1);
}

#[test]
fn a_backward_batch_is_put_back_into_document_order() {
    let mut app = searching(8, "?");
    let at = |y| (1, RectF { x: 100.0, y, w: 50.0, h: 12.0 });

    app.handle(Event::SearchPartial { doc: 0, query: "foo".into(), hits: vec![at(300.0), at(100.0)] });

    assert!(right(&app).contains("2/2"), "{}", right(&app));
}

/// Matches drawn this frame.
fn drawn(app: &App) -> usize {
    let c = config("");
    let colors = [c.color("highlight-color"), c.color("highlight-active-color")];
    let ui = app.frame().ui;
    ui.iter().filter(|i| matches!(i, quire_ui::Item::Rect { color, .. } if colors.contains(color))).count()
}

#[test]
fn matches_on_both_pages_of_a_row_are_drawn() {
    let mut app = app();
    keys(&mut app, "d/foo<CR>");

    done(&mut app, &[0, 1, 8]);

    assert_eq!(drawn(&app), 2);
}

/// A generous limit: laying the document out once per match takes seconds here, once per
/// frame a few milliseconds.
#[test]
fn a_frame_with_thousands_of_matches_is_quick() {
    let mut app = app_with("", doc(1000));
    keys(&mut app, "/foo<CR>");
    done(&mut app, &(0..5000).map(|h| h / 5).collect::<Vec<_>>());
    let started = std::time::Instant::now();

    let frame = app.frame();

    let took = started.elapsed();
    assert!(took.as_millis() < 100, "{took:?} for {} items", frame.ui.len());
}
