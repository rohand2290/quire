//! M4 link hints: `f` labels the links on screen, typing a label follows it.

mod common;
use common::*;
use quire_core::{Link, LinkTarget};
use quire_ui::Item;

fn link(x: f32, y: f32, target: LinkTarget) -> Link {
    Link { rect: RectF { x, y, w: 40.0, h: 10.0 }, target }
}

fn to_page(page: u32, y: f32) -> LinkTarget {
    LinkTarget::Page { page, y: Some(y) }
}

/// Page 1 (index 0) has a link to page 6 and a URL.
fn links_page0() -> Event {
    Event::Links {
        doc: 0,
        links: vec![(
            0,
            vec![
                link(100.0, 100.0, to_page(5, 200.0)),
                link(100.0, 300.0, LinkTarget::Url("https://example.com".into())),
            ],
        )],
    }
}

fn hinted() -> App {
    let mut app = app();
    let fx = keys(&mut app, "f");
    assert!(fx.contains(&Effect::FindLinks { doc: 0, pages: vec![0] }), "{fx:?}");
    app.handle(links_page0());
    app
}

/// Hint labels drawn this frame with their x, y.
fn labels(app: &App) -> Vec<(String, f32, f32)> {
    let fg = config("").color("highlight-fg");
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Text { x, y, text, color, .. } if *color == fg => Some((text.clone(), *x, *y)),
            _ => None,
        })
        .collect()
}

#[test]
fn f_labels_each_visible_link_at_its_top_left() {
    let app = hinted();
    let l = labels(&app);
    assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["a", "s"]);
    assert!((l[0].1 - 100.0).abs() < 4.0 && (l[0].2 - 100.0).abs() < 4.0, "{l:?}");
    assert!((l[1].2 - 300.0).abs() < 4.0, "{l:?}");
}

#[test]
fn typing_a_label_follows_an_internal_link_as_a_jump() {
    let mut app = hinted();
    keys(&mut app, "a");
    assert!(labels(&app).is_empty());
    assert_eq!(y(&app), top(5) + 200.0);
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn typing_a_label_on_a_url_asks_the_shell_to_open_it() {
    let mut app = hinted();
    let fx = keys(&mut app, "s");
    assert!(fx.contains(&Effect::OpenUrl("https://example.com".into())), "{fx:?}");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn escape_cancels_hints() {
    let mut app = hinted();
    keys(&mut app, "<Esc>");
    assert!(labels(&app).is_empty());
    keys(&mut app, "j");
    assert!(y(&app) > 0.0, "keys work normally again");
}

#[test]
fn known_links_are_not_asked_for_again() {
    let mut app = hinted();
    keys(&mut app, "<Esc>");
    let fx = keys(&mut app, "f");
    assert!(!fx.iter().any(|e| matches!(e, Effect::FindLinks { .. })), "{fx:?}");
    assert_eq!(labels(&app).len(), 2);
}

#[test]
fn many_links_get_two_letter_labels_narrowed_by_the_first_key() {
    let mut app = app();
    keys(&mut app, "f");
    let many = (0..12).map(|k| link(50.0, 20.0 + 50.0 * k as f32, to_page(k + 1, 0.0))).collect();
    app.handle(Event::Links { doc: 0, links: vec![(0, many)] });
    let l = labels(&app);
    assert_eq!(l.len(), 12);
    assert!(l.iter().all(|x| x.0.len() == 2), "{l:?}");
    let first = l[0].0.chars().next().unwrap();
    keys(&mut app, &first.to_string());
    let left = labels(&app);
    assert!(!left.is_empty() && left.len() < 12 && left.iter().all(|x| x.0.starts_with(first)), "{left:?}");
}

#[test]
fn no_links_on_screen_is_a_message() {
    let mut app = app();
    keys(&mut app, "f");
    app.handle(Event::Links { doc: 0, links: vec![(0, vec![])] });
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no links")), "{:?}", app.notification());
    keys(&mut app, "j");
    assert!(y(&app) > 0.0);
}

#[test]
fn links_with_no_y_go_to_the_page_top() {
    let mut app = app();
    keys(&mut app, "f");
    app.handle(Event::Links {
        doc: 0,
        links: vec![(0, vec![link(10.0, 10.0, LinkTarget::Page { page: 3, y: None })])],
    });
    keys(&mut app, "a");
    assert_eq!(y(&app), top(3));
}
