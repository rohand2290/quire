//! M4 outline: Tab opens the document's table of contents, folded to the section being read,
//! with its own keymap (`j` `k` `h` `l` …) and `/` for a fuzzy search.

mod common;
use common::*;
use quire_core::OutlineItem;
use quire_ui::Align;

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
    opened_at("")
}

/// The outline opened after `before` (keys that move the view).
fn opened_at(before: &str) -> App {
    let mut app = app();
    if !before.is_empty() {
        keys(&mut app, before);
    }
    let fx = keys(&mut app, "<Tab>");
    assert!(fx.contains(&Effect::FindOutline { doc: 0 }), "{fx:?}");
    app.handle(outline());
    app
}

fn rows(app: &App) -> Vec<String> {
    app.picker().expect("picker open").1.into_iter().map(|r| r.0).collect()
}

#[test]
fn tab_lists_the_outline_folded_to_the_top_level_with_page_numbers() {
    let app = opened();
    assert_eq!(rows(&app), vec!["Introduction", "Method", "Results"]);
    let (_, r, selected) = app.picker().unwrap();
    assert_eq!(r[1].1, "3", "page number column");
    assert_eq!(selected, 0);
}

#[test]
fn slash_then_typing_filters_fuzzily() {
    let mut app = opened();
    keys(&mut app, "/mdl");
    assert_eq!(rows(&app), vec!["  Model"]);
    assert!(app.picker().unwrap().0.ends_with("mdl"));
}

#[test]
fn enter_goes_to_the_entry_as_a_jump() {
    let mut app = opened();
    keys(&mut app, "<Down>l<Down><CR>");
    assert!(app.picker().is_none());
    assert_eq!(y(&app), top(3) + 50.0);
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn up_and_down_wrap_and_ctrl_n_ctrl_p_move_too() {
    let mut app = opened();
    keys(&mut app, "<Up>");
    assert_eq!(app.picker().unwrap().2, 2);
    keys(&mut app, "<Down>");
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
    assert_eq!(rows(&app).len(), 3);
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
    assert!(t.iter().any(|x| x.contains("Method")), "{t:?}");
}

fn selected(app: &App) -> usize {
    app.picker().expect("picker open").2
}

#[test]
fn the_section_being_read_is_unfolded_and_selected() {
    // The top of page 5 is past "Data collection" (page 4) and before "Model".
    let app = opened_at("5G");
    assert_eq!(rows(&app), vec!["Introduction", "Method", "  Data collection", "  Model", "Results"]);
    assert_eq!(selected(&app), 2);
}

#[test]
fn j_and_k_move_with_counts() {
    let mut app = opened();
    keys(&mut app, "j");
    assert_eq!(selected(&app), 1);
    keys(&mut app, "k");
    assert_eq!(selected(&app), 0);
    keys(&mut app, "2j");
    assert_eq!(selected(&app), 2);
}

#[test]
fn l_unfolds_and_h_goes_to_the_parent_then_folds() {
    let mut app = opened();
    keys(&mut app, "jl");
    assert_eq!(rows(&app).len(), 5);
    assert_eq!(selected(&app), 1);
    keys(&mut app, "jh");
    assert_eq!((rows(&app).len(), selected(&app)), (5, 1), "h on a leaf goes to its parent");
    keys(&mut app, "h");
    assert_eq!((rows(&app).len(), selected(&app)), (3, 1), "h on an open entry folds it");
}

#[test]
fn capital_l_unfolds_everything_and_capital_h_folds_everything() {
    let mut app = opened();
    keys(&mut app, "L");
    assert_eq!(rows(&app).len(), 5);
    keys(&mut app, "3j");
    keys(&mut app, "H");
    assert_eq!(rows(&app), vec!["Introduction", "Method", "Results"]);
    assert_eq!(selected(&app), 1, "the selection moves to its top-level entry");
}

#[test]
fn gg_and_capital_g_go_to_the_ends() {
    let mut app = opened();
    keys(&mut app, "G");
    assert_eq!(selected(&app), 2);
    keys(&mut app, "gg");
    assert_eq!(selected(&app), 0);
}

#[test]
fn space_goes_to_the_entry_too() {
    let mut app = opened();
    keys(&mut app, "jj<Space>");
    assert!(app.picker().is_none());
    assert_eq!(y(&app), top(7));
}

#[test]
fn backspace_on_an_empty_search_goes_back_to_the_keys() {
    let mut app = opened();
    keys(&mut app, "/m<BS><BS>");
    assert_eq!(rows(&app).len(), 3);
    keys(&mut app, "j");
    assert_eq!(selected(&app), 1, "j moves again instead of typing");
}

#[test]
fn tab_and_q_close_the_outline() {
    let mut app = opened();
    keys(&mut app, "<Tab>");
    assert!(app.picker().is_none());
    let mut app = opened();
    keys(&mut app, "q");
    assert!(app.picker().is_none());
}

#[test]
fn outline_keys_can_be_remapped_with_map_index() {
    let mut app = app_with("map [index] n outline down", doc(10));
    keys(&mut app, "<Tab>");
    app.handle(outline());
    keys(&mut app, "n");
    assert_eq!(selected(&app), 1);
}

#[test]
fn other_pickers_still_filter_as_you_type() {
    let mut app = app();
    keys(&mut app, "o");
    app.handle(Event::Files { recent: vec!["/p/alpha.pdf".into(), "/p/beta.pdf".into()], folder: vec![] });
    keys(&mut app, "bet");
    assert_eq!(rows(&app).len(), 1, "{:?}", rows(&app));
}

/// The row texts drawn on screen, left-aligned (the page numbers are right-aligned).
fn drawn(app: &App) -> Vec<String> {
    texts(app).into_iter().filter(|(_, a)| *a == Align::Left).map(|(t, _)| t).skip(1).collect()
}

#[test]
fn entries_with_sections_are_drawn_with_a_fold_marker() {
    let mut app = opened();
    assert_eq!(drawn(&app), vec!["  Introduction", "▸ Method", "  Results"]);
    keys(&mut app, "jl");
    assert_eq!(drawn(&app), vec!["  Introduction", "▾ Method", "    Data collection", "    Model", "  Results"]);
}

#[test]
fn search_results_are_drawn_without_fold_markers() {
    let mut app = opened();
    keys(&mut app, "/met");
    assert_eq!(drawn(&app), vec!["Method"]);
}
