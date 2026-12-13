//! M5 highlights: `v` selects whole lines from the ruler, `h<letter>` saves them in that
//! letter's color, saved highlights are drawn over their lines and export as Markdown.

mod common;
use common::*;
use quire_core::{Highlight, TextLine};
use quire_ui::Item;

/// 40 lines per page; line k covers characters 50k..50k+40 and reads "p<page> line <k>".
fn lines(page: u32) -> Event {
    let lines = (0..40)
        .map(|k| TextLine {
            rect: RectF { x: 72.0, y: 72.0 + 18.0 * k as f32, w: 468.0, h: 14.0 },
            start: 50 * k,
            len: 40,
            text: format!("p{} line {k}", page + 1),
        })
        .collect();
    Event::Lines { doc: 0, page, lines }
}

fn color_of(letter: char) -> [f32; 4] {
    quire_core::highlight_color(letter)
}

fn rects(app: &App, color: [f32; 4]) -> Vec<[f32; 4]> {
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Rect { rect, color: c } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

fn selecting() -> App {
    let mut app = app();
    let fx = keys(&mut app, "v");
    assert!(fx.contains(&Effect::FindLines { doc: 0, page: 0 }), "{fx:?}");
    app.handle(lines(0));
    app
}

#[test]
fn v_then_j_then_h_letter_saves_the_lines_as_a_highlight() {
    let mut app = selecting();
    keys(&mut app, "jj");
    let fx = keys(&mut app, "hb");
    let want = Highlight { page: 0, start: 0, len: 140, color: 'b', text: "p1 line 0\np1 line 1\np1 line 2".into() };
    assert!(fx.contains(&Effect::SaveHighlight(want)), "{fx:?}");
    let drawn = rects(&app, color_of('b'));
    assert_eq!(drawn.len(), 3, "one rect per line: {drawn:?}");
    assert!((drawn[0][1] - 72.0).abs() < 2.5);
}

#[test]
fn the_selection_is_shown_while_selecting() {
    let mut app = selecting();
    keys(&mut app, "j");
    assert_eq!(rects(&app, config("").color("highlight-color")).len(), 2);
}

#[test]
fn selecting_upward_works_too() {
    let mut app = selecting();
    keys(&mut app, "<Esc>");
    // The ruler on line 6, then select up to line 4.
    keys(&mut app, "gr5j");
    keys(&mut app, "v");
    keys(&mut app, "kk");
    let fx = keys(&mut app, "ha");
    assert!(fx.iter().any(|e| matches!(e, Effect::SaveHighlight(h) if h.start == 150 && h.len == 140)), "{fx:?}");
}

#[test]
fn escape_cancels_the_selection() {
    let mut app = selecting();
    let fx = keys(&mut app, "j<Esc>");
    assert!(!fx.iter().any(|e| matches!(e, Effect::SaveHighlight(_))));
    assert!(rects(&app, config("").color("highlight-color")).is_empty());
}

#[test]
fn a_selection_across_a_page_break_saves_one_highlight_per_page() {
    let mut app = selecting();
    keys(&mut app, "39j");
    keys(&mut app, "j");
    app.handle(lines(1));
    keys(&mut app, "j");
    let fx = keys(&mut app, "hc");
    let saved: Vec<_> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SaveHighlight(h) => Some((h.page, h.start, h.len)),
            _ => None,
        })
        .collect();
    assert_eq!(saved, vec![(0, 0, 50 * 39 + 40), (1, 0, 90)]);
}

#[test]
fn saved_highlights_are_drawn_once_their_page_lines_are_known() {
    let mut app = app();
    let fx = app.handle(Event::Highlights {
        doc: 0,
        list: vec![Highlight { page: 0, start: 100, len: 40, color: 'd', text: "p1 line 2".into() }],
    });
    assert!(fx.contains(&Effect::FindLines { doc: 0, page: 0 }), "{fx:?}");
    assert!(rects(&app, color_of('d')).is_empty());
    app.handle(lines(0));
    let drawn = rects(&app, color_of('d'));
    assert_eq!(drawn.len(), 1);
    assert!((drawn[0][1] - (72.0 + 36.0)).abs() < 2.5, "{drawn:?}");
}

#[test]
fn different_letters_get_different_colors() {
    assert_ne!(color_of('a'), color_of('b'));
    assert!(color_of('a')[3] > 0.0 && color_of('a')[3] < 1.0, "translucent");
}

#[test]
fn export_highlights_writes_markdown_by_page() {
    let mut app = app();
    app.handle(Event::Highlights {
        doc: 0,
        list: vec![
            Highlight { page: 4, start: 0, len: 10, color: 'a', text: "later text".into() },
            Highlight { page: 0, start: 0, len: 10, color: 'b', text: "first text".into() },
        ],
    });
    let fx = keys(&mut app, ":export_highlights<CR>");
    let Some(Effect::ExportHighlights { path, markdown }) =
        fx.iter().find(|e| matches!(e, Effect::ExportHighlights { .. }))
    else {
        panic!("{fx:?}")
    };
    assert_eq!(path, &std::path::PathBuf::from("/home/r/papers/doc-highlights.md"));
    assert!(markdown.starts_with("# doc.pdf"), "{markdown}");
    let first = markdown.find("## Page 1").unwrap();
    let fifth = markdown.find("## Page 5").unwrap();
    assert!(first < fifth && markdown.contains("first text") && markdown.contains("later text"), "{markdown}");
}

#[test]
fn export_with_no_highlights_says_so() {
    let mut app = app();
    keys(&mut app, ":export_highlights<CR>");
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no highlights")));
}

fn copied(fx: &[Effect]) -> Vec<&str> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::CopyText(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn y_copies_the_selected_lines_to_the_clipboard_and_ends_the_selection() {
    let mut app = selecting();
    keys(&mut app, "jj");
    let fx = keys(&mut app, "y");
    assert_eq!(copied(&fx), vec!["p1 line 0\np1 line 1\np1 line 2"], "{fx:?}");
    assert!(rects(&app, config("").color("highlight-color")).is_empty(), "selection ended");
    assert!(app.notification().is_some_and(|(t, err)| !err && t.contains("3 lines")), "{:?}", app.notification());
}

#[test]
fn a_copy_across_a_page_break_joins_both_pages() {
    let mut app = selecting();
    keys(&mut app, "39j");
    keys(&mut app, "j");
    app.handle(lines(1));
    let fx = keys(&mut app, "y");
    let text = copied(&fx);
    assert_eq!(text.len(), 1, "{fx:?}");
    assert!(text[0].starts_with("p1 line 0\n") && text[0].ends_with("p1 line 39\np2 line 0"), "{text:?}");
}

#[test]
fn copy_is_a_command_too() {
    let mut app = selecting();
    keys(&mut app, "j");
    let fx = keys(&mut app, ":copy<CR>");
    assert_eq!(copied(&fx), vec!["p1 line 0\np1 line 1"], "{fx:?}");
}

#[test]
fn copy_with_nothing_selected_says_so() {
    let mut app = app();
    let fx = keys(&mut app, "y");
    assert!(copied(&fx).is_empty(), "{fx:?}");
    assert!(
        app.notification().is_some_and(|(t, err)| err && t.contains("nothing selected")),
        "{:?}",
        app.notification()
    );
}

#[test]
fn selection_clipboard_none_keeps_the_clipboard_alone() {
    let mut app = app_with("set selection-clipboard none", doc(10));
    keys(&mut app, "v");
    app.handle(lines(0));
    let fx = keys(&mut app, "jy");
    assert!(copied(&fx).is_empty(), "{fx:?}");
}
