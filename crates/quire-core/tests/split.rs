//! M5 split view: two panes side by side in one window, each its own view.

mod common;
use common::*;
use quire_ui::Item;

const HALF: f32 = (612.0 - 1.0) / 2.0;

fn split() -> App {
    let mut app = app();
    keys(&mut app, "<C-w>v");
    app
}

#[test]
fn ctrl_w_v_shows_the_document_twice_side_by_side() {
    let app = split();
    let f = app.frame();
    let left: Vec<_> = f.pages.iter().filter(|q| q.clip.x == 0.0).collect();
    let right: Vec<_> = f.pages.iter().filter(|q| q.clip.x > 0.0).collect();
    assert!(!left.is_empty() && !right.is_empty());
    assert_eq!(left[0].clip, RectF { x: 0.0, y: 0.0, w: HALF, h: PAGE_H as f32 });
    assert_eq!(right[0].clip, RectF { x: HALF + 1.0, y: 0.0, w: HALF, h: PAGE_H as f32 });
    assert!((left[0].rect.w - HALF).abs() < 0.01, "fit width in the pane: {:?}", left[0].rect);
    assert!((right[0].rect.x - (HALF + 1.0)).abs() < 0.01, "{:?}", right[0].rect);
}

#[test]
fn keys_move_only_the_focused_pane_and_ctrl_w_w_switches() {
    let mut app = split();
    keys(&mut app, "5G");
    assert_eq!(shown_page(&app), 5);
    keys(&mut app, "<C-w>w");
    assert_eq!(shown_page(&app), 1, "the left pane did not move");
    keys(&mut app, "2G<C-w>w");
    assert_eq!(shown_page(&app), 5);
}

#[test]
fn panes_rotate_independently() {
    let mut app = split();
    keys(&mut app, "r");
    let f = app.frame();
    assert!(f.pages.iter().filter(|q| q.clip.x > 0.0).all(|q| q.rotation == 90));
    assert!(f.pages.iter().filter(|q| q.clip.x == 0.0).all(|q| q.rotation == 0));
}

#[test]
fn ctrl_w_o_keeps_only_the_focused_pane() {
    let mut app = split();
    keys(&mut app, "5G<C-w>o");
    let f = app.frame();
    assert!(f.pages.iter().all(|q| q.clip.w == 612.0), "{:?}", f.pages.iter().map(|q| q.clip).collect::<Vec<_>>());
    assert_eq!(shown_page(&app), 5);
    assert_eq!(zoom(&app), 1.0);
}

#[test]
fn split_with_a_path_opens_that_file_in_the_new_pane() {
    let mut app = app();
    let fx = keys(&mut app, ":split ~/sol.pdf<CR>");
    assert!(fx.contains(&Effect::OpenSplit("/home/r/sol.pdf".into())), "{fx:?}");
    app.handle(Event::SplitOpened(Document { id: 5, path: "/home/r/sol.pdf".into(), pages: vec![page(); 3] }));
    let f = app.frame();
    assert!(f.pages.iter().filter(|q| q.clip.x > 0.0).all(|q| q.doc == 5));
    assert!(f.pages.iter().filter(|q| q.clip.x == 0.0).all(|q| q.doc == 0));
    assert!(left(&app).contains("sol.pdf"), "{}", left(&app));
    keys(&mut app, "<C-w>w");
    assert!(left(&app).contains("doc.pdf"));
}

#[test]
fn tiles_are_wanted_for_both_panes() {
    let mut app = split();
    let fx = keys(&mut app, "7G");
    let Some(Effect::RequestTiles(t)) = fx.iter().rev().find(|e| matches!(e, Effect::RequestTiles(_))) else {
        panic!("{fx:?}")
    };
    assert!(t.iter().any(|k| k.page == 6) && t.iter().any(|k| k.page == 0), "{t:?}");
    assert!(t.iter().position(|k| k.page == 6) < t.iter().position(|k| k.page == 0), "focused pane first");
}

#[test]
fn a_divider_separates_the_panes() {
    let app = split();
    assert!(app.frame().ui.iter().any(|i| matches!(i, Item::Rect { rect, .. } if rect[0] == HALF && rect[2] == 1.0)));
}

#[test]
fn search_highlights_sit_in_the_focused_pane() {
    let mut app = split();
    keys(&mut app, "/foo<CR>");
    app.handle(Event::SearchResults {
        doc: 0,
        query: "foo".into(),
        hits: vec![(0, RectF { x: 10.0, y: 50.0, w: 20.0, h: 10.0 })],
    });
    let c = config("").color("highlight-active-color");
    let r = app
        .frame()
        .ui
        .iter()
        .find_map(|i| match i {
            Item::Rect { rect, color } if *color == c => Some(*rect),
            _ => None,
        })
        .unwrap();
    assert!(r[0] >= HALF + 1.0, "{r:?}");
}

#[test]
fn closing_the_split_file_pane_drops_its_document() {
    let mut app = app();
    keys(&mut app, ":split ~/sol.pdf<CR>");
    app.handle(Event::SplitOpened(Document { id: 5, path: "/home/r/sol.pdf".into(), pages: vec![page(); 3] }));
    let fx = keys(&mut app, "<C-w>w<C-w>o");
    assert!(fx.contains(&Effect::CloseDoc(5)), "{fx:?}");
    assert!(app.frame().pages.iter().all(|q| q.doc == 0));
}
