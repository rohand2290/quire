//! Mouse selection and link clicks: drag selects characters, double-click a word,
//! triple-click a line, Shift-click extends; a click on a link follows it.

mod common;
use common::*;
use quire_core::{Highlight, Link, LinkTarget, TextLine};
use quire_ui::Item;

/// Every line reads "alpha beta gamma": line k starts at character 20k, at y = 72 + 18k.
const TEXT: &str = "alpha beta gamma";
/// Each character is 10 pt wide, from x = 72.
const CHAR_W: f32 = 10.0;

fn line_y(k: usize) -> f32 {
    72.0 + 18.0 * k as f32
}

/// The window point over the left part of character `c` of line `k` on page 1.
fn at(k: usize, c: usize) -> (f32, f32) {
    (72.0 + CHAR_W * c as f32 + 2.0, line_y(k) + 7.0)
}

fn lines() -> Event {
    let lines = (0..40)
        .map(|k| TextLine {
            rect: RectF { x: 72.0, y: line_y(k), w: CHAR_W * TEXT.len() as f32, h: 14.0 },
            start: 20 * k as u32,
            len: TEXT.len() as u32,
            text: TEXT.into(),
        })
        .collect();
    Event::Lines { doc: 0, page: 0, lines }
}

fn chars() -> Event {
    let boxes = (0..40 * 20)
        .map(|i| {
            let (k, c) = (i / 20, i % 20);
            if c < TEXT.len() {
                RectF { x: 72.0 + CHAR_W * c as f32, y: line_y(k), w: CHAR_W, h: 14.0 }
            } else {
                RectF::default()
            }
        })
        .collect();
    Event::Chars { doc: 0, page: 0, boxes }
}

/// The 10-page app with page 1's lines and characters known.
fn reading() -> App {
    let mut app = app();
    app.handle(lines());
    app.handle(chars());
    app
}

fn drag(app: &mut App, from: (f32, f32), to: (f32, f32)) {
    app.handle(Event::MouseDown { at: from, clicks: 1, shift: false });
    app.handle(Event::MouseDrag { at: to });
    app.handle(Event::MouseUp { at: to });
}

/// Clicks `n` times in a row at `p`, as AppKit counts them.
fn click(app: &mut App, p: (f32, f32), n: u32) -> Vec<Effect> {
    let mut fx = vec![];
    for clicks in 1..=n {
        fx.extend(app.handle(Event::MouseDown { at: p, clicks, shift: false }));
        fx.extend(app.handle(Event::MouseUp { at: p }));
    }
    fx
}

fn copy(app: &mut App) -> Vec<Effect> {
    app.handle(Event::Command { name: "copy".into(), args: vec![], count: None })
}

fn copied(fx: &[Effect]) -> Option<String> {
    fx.iter().find_map(|e| match e {
        Effect::CopyText(t) => Some(t.clone()),
        _ => None,
    })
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

fn selection_color() -> [f32; 4] {
    config("").color("highlight-color")
}

#[test]
fn mouse_down_asks_for_the_lines_of_the_page_under_it() {
    let mut app = app();

    let fx = app.handle(Event::MouseDown { at: at(0, 0), clicks: 1, shift: false });

    assert!(fx.contains(&Effect::FindLines { doc: 0, page: 0 }), "{fx:?}");
}

#[test]
fn mouse_down_asks_for_the_characters_of_the_page_under_it() {
    let mut app = app();

    let fx = app.handle(Event::MouseDown { at: at(0, 0), clicks: 1, shift: false });

    assert!(fx.contains(&Effect::FindChars { doc: 0, page: 0 }), "{fx:?}");
}

#[test]
fn mouse_down_on_a_page_already_read_asks_for_nothing() {
    let mut app = reading();

    let fx = app.handle(Event::MouseDown { at: at(0, 0), clicks: 1, shift: false });

    assert!(!fx.iter().any(|e| matches!(e, Effect::FindLines { .. } | Effect::FindChars { .. })), "{fx:?}");
}

#[test]
fn dragging_across_part_of_a_line_copies_just_those_characters() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("alpha"));
}

#[test]
fn dragging_across_lines_copies_the_end_of_one_and_the_start_of_the_next() {
    let mut app = reading();
    drag(&mut app, at(0, 6), at(1, 5));

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("beta gamma\nalpha"));
}

#[test]
fn dragging_backward_selects_the_same_text() {
    let mut app = reading();
    drag(&mut app, at(1, 5), at(0, 6));

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("beta gamma\nalpha"));
}

#[test]
fn dragging_past_the_end_of_a_line_selects_to_its_end() {
    let mut app = reading();
    drag(&mut app, at(0, 11), (500.0, line_y(0) + 7.0));

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("gamma"));
}

#[test]
fn a_selection_made_before_the_text_arrives_copies_once_it_has() {
    let mut app = app();
    drag(&mut app, at(0, 0), at(0, 5));
    app.handle(lines());
    app.handle(chars());

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("alpha"));
}

#[test]
fn selecting_in_a_scrolled_view_selects_the_text_under_the_pointer() {
    let mut app = reading();
    app.handle(Event::Scroll { dx: 0.0, dy: -100.0, precise: true });
    let (from, to) = (at(10, 6), at(10, 10));
    drag(&mut app, (from.0, from.1 - 100.0), (to.0, to.1 - 100.0));

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("beta"));
}

#[test]
fn the_selection_is_drawn_over_just_the_selected_characters() {
    let mut app = reading();

    drag(&mut app, at(0, 0), at(0, 5));

    let drawn = rects(&app, selection_color());
    assert!(
        drawn.len() == 1 && (drawn[0][0] - 72.0).abs() < 1.0 && (drawn[0][2] - 5.0 * CHAR_W).abs() < 1.0,
        "{drawn:?}"
    );
}

#[test]
fn a_click_without_dragging_selects_nothing() {
    let mut app = reading();
    click(&mut app, at(0, 3), 1);

    copy(&mut app);

    assert_eq!(app.last_error.as_deref(), Some("nothing selected"));
}

#[test]
fn a_click_clears_the_selection() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));
    click(&mut app, at(3, 3), 1);

    copy(&mut app);

    assert_eq!(app.last_error.as_deref(), Some("nothing selected"));
}

#[test]
fn double_click_selects_a_word() {
    let mut app = reading();
    click(&mut app, at(0, 7), 2);

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("beta"));
}

#[test]
fn double_click_then_drag_selects_whole_words() {
    let mut app = reading();
    click(&mut app, at(0, 1), 1);
    app.handle(Event::MouseDown { at: at(0, 1), clicks: 2, shift: false });
    app.handle(Event::MouseDrag { at: at(0, 7) });
    app.handle(Event::MouseUp { at: at(0, 7) });

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("alpha beta"));
}

#[test]
fn triple_click_selects_the_line() {
    let mut app = reading();
    click(&mut app, at(2, 7), 3);

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some(TEXT));
}

#[test]
fn shift_click_extends_the_selection() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));
    app.handle(Event::MouseDown { at: at(0, 10), clicks: 1, shift: true });
    app.handle(Event::MouseUp { at: at(0, 10) });

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("alpha beta"));
}

#[test]
fn copying_keeps_the_mouse_selection() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));
    copy(&mut app);

    let fx = copy(&mut app);

    assert_eq!(copied(&fx).as_deref(), Some("alpha"));
}

#[test]
fn escape_clears_the_mouse_selection() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));
    keys(&mut app, "<Esc>");

    copy(&mut app);

    assert_eq!(app.last_error.as_deref(), Some("nothing selected"));
}

#[test]
fn y_copies_the_mouse_selection() {
    let mut app = reading();
    drag(&mut app, at(0, 0), at(0, 5));

    let fx = keys(&mut app, "y");

    assert_eq!(copied(&fx).as_deref(), Some("alpha"));
}

#[test]
fn h_letter_saves_the_mouse_selection_as_a_highlight_of_its_characters() {
    let mut app = reading();
    click(&mut app, at(0, 7), 2);

    let fx = keys(&mut app, "ha");

    let want = Highlight { page: 0, start: 6, len: 4, color: 'a', text: "beta".into() };
    assert!(fx.contains(&Effect::SaveHighlight(want)), "{fx:?}");
}

#[test]
fn a_saved_highlight_inside_a_line_is_drawn_over_its_characters_only() {
    let mut app = reading();

    app.handle(Event::Highlights {
        doc: 0,
        list: vec![Highlight { page: 0, start: 6, len: 4, color: 'a', text: "beta".into() }],
    });

    let drawn = rects(&app, quire_core::highlight_color('a'));
    assert!(
        drawn.len() == 1 && (drawn[0][0] - 132.0).abs() < 1.0 && (drawn[0][2] - 4.0 * CHAR_W).abs() < 1.0,
        "{drawn:?}"
    );
}

#[test]
fn saved_highlights_ask_for_the_characters_of_their_page() {
    let mut app = app();

    let fx = app.handle(Event::Highlights {
        doc: 0,
        list: vec![Highlight { page: 0, start: 6, len: 4, color: 'a', text: "beta".into() }],
    });

    assert!(fx.contains(&Effect::FindChars { doc: 0, page: 0 }), "{fx:?}");
}

// Links

fn links() -> Event {
    let to_page = Link {
        rect: RectF { x: 300.0, y: 400.0, w: 50.0, h: 12.0 },
        target: LinkTarget::Page { page: 5, y: Some(100.0) },
    };
    let to_web = Link {
        rect: RectF { x: 300.0, y: 500.0, w: 50.0, h: 12.0 },
        target: LinkTarget::Url("https://example.com/quire".into()),
    };
    Event::Links { doc: 0, links: vec![(0, vec![to_page, to_web])] }
}

#[test]
fn mouse_down_asks_for_the_links_of_the_page_under_it() {
    let mut app = app();

    let fx = app.handle(Event::MouseDown { at: (310.0, 405.0), clicks: 1, shift: false });

    assert!(fx.contains(&Effect::FindLinks { doc: 0, pages: vec![0] }), "{fx:?}");
}

#[test]
fn clicking_a_link_to_a_page_jumps_there() {
    let mut app = reading();
    app.handle(links());

    click(&mut app, (310.0, 405.0), 1);

    assert_eq!(y(&app), top(5) + 100.0);
}

#[test]
fn clicking_a_web_link_opens_it() {
    let mut app = reading();
    app.handle(links());

    let fx = click(&mut app, (310.0, 505.0), 1);

    assert!(fx.contains(&Effect::OpenUrl("https://example.com/quire".into())), "{fx:?}");
}

#[test]
fn a_link_followed_by_a_click_can_be_jumped_back_from() {
    let mut app = reading();
    app.handle(links());
    click(&mut app, (310.0, 405.0), 1);

    keys(&mut app, "<C-o>");

    assert_eq!(y(&app), 0.0);
}

#[test]
fn dragging_from_a_link_selects_instead_of_following() {
    let mut app = reading();
    app.handle(links());

    drag(&mut app, (310.0, 405.0), (345.0, 405.0));

    assert_eq!(y(&app), 0.0);
}

#[test]
fn shift_click_on_a_link_does_not_follow_it() {
    let mut app = reading();
    app.handle(links());

    app.handle(Event::MouseDown { at: (310.0, 405.0), clicks: 1, shift: true });
    app.handle(Event::MouseUp { at: (310.0, 405.0) });

    assert_eq!(y(&app), 0.0);
}

// Panes

#[test]
fn clicking_in_the_other_pane_focuses_it() {
    let mut app = reading();
    app.handle(Event::Command { name: "split".into(), args: vec![], count: None });
    app.handle(Event::Scroll { dx: 0.0, dy: -300.0, precise: true });

    click(&mut app, (100.0, 300.0), 1);

    assert_eq!(y(&app), 0.0);
}
