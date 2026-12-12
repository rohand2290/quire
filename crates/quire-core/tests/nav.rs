//! M4 navigation in the core: the jump list, marks and page labels.

mod common;
use common::*;

// --- Jump list ---

#[test]
fn ctrl_o_returns_from_a_jump_and_ctrl_i_goes_forward_again() {
    let mut app = app();
    keys(&mut app, "jj");
    let start = y(&app);
    keys(&mut app, "7G");
    assert_eq!(shown_page(&app), 7);
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), start);
    keys(&mut app, "<C-i>");
    assert_eq!(y(&app), top(6));
}

#[test]
fn the_jump_list_walks_back_through_several_jumps() {
    let mut app = app();
    keys(&mut app, "3G5Ggg");
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 5);
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 3);
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 1);
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 1, "nothing older");
    keys(&mut app, "<C-i><C-i><C-i>");
    assert_eq!(shown_page(&app), 1, "back at the newest: gg");
}

#[test]
fn a_new_jump_after_going_back_drops_the_forward_history() {
    let mut app = app();
    keys(&mut app, "3G5G<C-o>8G<C-o>");
    assert_eq!(shown_page(&app), 3);
    keys(&mut app, "<C-i>");
    assert_eq!(shown_page(&app), 8);
    keys(&mut app, "<C-i>");
    assert_eq!(shown_page(&app), 8);
}

#[test]
fn scrolling_is_not_a_jump() {
    let mut app = app();
    keys(&mut app, "5G");
    keys(&mut app, "jjjJ");
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn jump_positions_survive_a_zoom() {
    let mut app = app();
    keys(&mut app, "4G9G");
    keys(&mut app, "+");
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 4);
    let v = app.focused_view().unwrap();
    let page_top = 3.0 * (792.0 * v.zoom as f64 + 1.0);
    assert!((y(&app) - page_top).abs() < 1.0, "{} vs {page_top}", y(&app));
}

// --- Marks ---

#[test]
fn m_then_a_letter_sets_a_mark_and_quote_returns_to_it() {
    let mut app = app();
    keys(&mut app, "4Gjj");
    let at = y(&app);
    keys(&mut app, "ma");
    keys(&mut app, "G");
    keys(&mut app, "'a");
    assert_eq!(y(&app), at);
}

#[test]
fn going_to_a_mark_is_a_jump() {
    let mut app = app();
    keys(&mut app, "4Gma8G'a<C-o>");
    assert_eq!(shown_page(&app), 8);
}

#[test]
fn quote_quote_goes_back_to_before_the_last_jump() {
    let mut app = app();
    keys(&mut app, "3G9G");
    keys(&mut app, "''");
    assert_eq!(shown_page(&app), 3);
    keys(&mut app, "''");
    assert_eq!(shown_page(&app), 9);
}

#[test]
fn an_unset_mark_is_an_error() {
    let mut app = app();
    keys(&mut app, "'q");
    assert!(app.notification().is_some_and(|(t, e)| e && t.contains("mark")), "{:?}", app.notification());
    assert_eq!(y(&app), 0.0);
}

#[test]
fn escape_cancels_a_mark_key() {
    let mut app = app();
    keys(&mut app, "m<Esc>j");
    assert!(y(&app) > 0.0, "j scrolled after the cancelled m");
    assert!(app.marks().is_empty());
}

#[test]
fn the_statusbar_shows_a_waiting_mark_key() {
    let mut app = app();
    keys(&mut app, "m");
    assert!(right(&app).starts_with('m'), "{}", right(&app));
}

// --- Page labels ---

fn labelled() -> Document {
    // A book: front matter i..iv, then pages 1..8.
    let roman = ["i", "ii", "iii", "iv"];
    let mut d = doc(12);
    for (i, p) in d.pages.iter_mut().enumerate() {
        p.label = Some(if i < 4 { roman[i].to_string() } else { (i - 3).to_string() });
    }
    d
}

#[test]
fn count_g_goes_to_the_printed_page_number() {
    let mut app = app_with("", labelled());
    keys(&mut app, "3G");
    assert_eq!(y(&app), top(6), "printed page 3 is the 7th page");
}

#[test]
fn count_g_uses_the_page_index_when_labels_are_off() {
    let mut app = app_with("set use-page-labels false", labelled());
    keys(&mut app, "3G");
    assert_eq!(y(&app), top(2));
}

#[test]
fn count_g_past_the_labels_falls_back_to_the_index() {
    let mut app = app_with("", labelled());
    keys(&mut app, "11G");
    assert_eq!(shown_page(&app), 11);
}

#[test]
fn page_takes_a_roman_label() {
    let mut app = app_with("", labelled());
    keys(&mut app, ":page iii<CR>");
    assert_eq!(y(&app), top(2));
}
