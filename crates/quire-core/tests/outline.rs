//! M4 outline: Tab opens the document's table of contents in a fuzzy picker.

mod common;
use common::*;
use quire_core::OutlineItem;

fn item(title: &str, page: u32, y: f32, children: Vec<OutlineItem>) -> OutlineItem {
    OutlineItem { title: title.into(), page: Some(page), y, children }
}

fn outline() -> Event {
    Event::Outline {
        doc: 0,
        items: vec![
            item("Introduction", 0, 72.0, vec![]),
            item("Method", 2, 100.0, vec![item("Data collection", 3, 50.0, vec![]), item("Model", 4, 300.0, vec![])]),
            item("Results", 7, 0.0, vec![]),
        ],
    }
}

fn opened() -> App {
    let mut app = app();
    let fx = keys(&mut app, "<Tab>");
    assert!(fx.contains(&Effect::FindOutline { doc: 0 }), "{fx:?}");
    app.handle(outline());
    app
}

fn rows(app: &App) -> Vec<String> {
    app.picker().expect("picker open").1.into_iter().map(|r| r.0).collect()
}

#[test]
fn tab_lists_the_outline_indented_by_depth_with_page_numbers() {
    let app = opened();
    assert_eq!(rows(&app), vec!["Introduction", "Method", "  Data collection", "  Model", "Results"]);
    let (_, r, selected) = app.picker().unwrap();
    assert_eq!(r[1].1, "3", "page number column");
    assert_eq!(selected, 0);
}

#[test]
fn typing_filters_fuzzily() {
    let mut app = opened();
    keys(&mut app, "mdl");
    assert_eq!(rows(&app), vec!["  Model"]);
    assert!(app.picker().unwrap().0.ends_with("mdl"));
}

#[test]
fn enter_goes_to_the_entry_as_a_jump() {
    let mut app = opened();
    keys(&mut app, "<Down><Down><CR>");
    assert!(app.picker().is_none());
    assert_eq!(y(&app), top(3) + 50.0);
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn up_and_down_wrap_and_tab_moves_too() {
    let mut app = opened();
    keys(&mut app, "<Up>");
    assert_eq!(app.picker().unwrap().2, 4);
    keys(&mut app, "<Tab>");
    assert_eq!(app.picker().unwrap().2, 0);
    keys(&mut app, "<C-n><C-n><C-p>");
    assert_eq!(app.picker().unwrap().2, 1);
}

#[test]
fn escape_closes_and_keys_work_again() {
    let mut app = opened();
    keys(&mut app, "<Esc>j");
    assert!(app.picker().is_none());
    assert!(y(&app) > 0.0);
}

#[test]
fn the_outline_is_read_once() {
    let mut app = opened();
    keys(&mut app, "<Esc>");
    let fx = keys(&mut app, "<Tab>");
    assert!(!fx.iter().any(|e| matches!(e, Effect::FindOutline { .. })));
    assert_eq!(rows(&app).len(), 5);
}

#[test]
fn a_document_without_an_outline_says_so() {
    let mut app = app();
    keys(&mut app, "<Tab>");
    app.handle(Event::Outline { doc: 0, items: vec![] });
    assert!(app.picker().is_none());
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no outline")));
}

#[test]
fn the_picker_is_drawn_as_an_input_line_and_rows() {
    let app = opened();
    let t: Vec<String> = texts(&app).into_iter().map(|x| x.0).collect();
    assert!(t.iter().any(|x| x.starts_with("Outline")), "{t:?}");
    assert!(t.iter().any(|x| x.contains("Data collection")), "{t:?}");
}
