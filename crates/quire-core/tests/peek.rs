//! M5 reference peek: `gd` labels the references on screen (citations, figures, equations,
//! theorems); choosing one shows its target in a floating box over the page. Cmd-hover
//! does the same under the pointer.

mod common;
use common::*;
use quire_core::Ref;

const FULL: RectF = RectF { x: 0.0, y: 0.0, w: 612.0, h: PAGE_H as f32 };

/// Page 1 cites "[2]" at y = 100, whose entry is near the top of page 9.
fn refs() -> Event {
    let cite = Ref {
        rect: RectF { x: 200.0, y: 100.0, w: 14.0, h: 12.0 },
        text: "[2]".into(),
        target: Some((8, RectF { x: 72.0, y: 150.0, w: 300.0, h: 12.0 })),
    };
    let fig = Ref {
        rect: RectF { x: 100.0, y: 300.0, w: 40.0, h: 12.0 },
        text: "Figure 1".into(),
        target: Some((2, RectF { x: 72.0, y: 400.0, w: 200.0, h: 12.0 })),
    };
    let lost = Ref { rect: RectF { x: 100.0, y: 500.0, w: 40.0, h: 12.0 }, text: "Theorem 9".into(), target: None };
    Event::Refs { doc: 0, refs: vec![(0, vec![cite, fig, lost]), (1, vec![])] }
}

/// The page quads drawn in the peek box (anything clipped smaller than the window).
fn peeked(app: &App) -> Vec<quire_core::PageQuad> {
    app.frame().pages.into_iter().filter(|q| q.clip != FULL).collect()
}

fn peeking() -> App {
    let mut app = app();
    let fx = keys(&mut app, "gd");
    assert!(fx.contains(&Effect::FindRefs { doc: 0, pages: vec![0] }), "{fx:?}");
    app.handle(refs());
    let labels: Vec<_> = texts(&app).into_iter().map(|t| t.0).collect();
    assert!(labels.contains(&"a".to_string()) && labels.contains(&"s".to_string()), "{labels:?}");
    assert!(!labels.contains(&"d".to_string()), "a reference with no target gets no label: {labels:?}");
    keys(&mut app, "a");
    app
}

#[test]
fn choosing_a_label_shows_the_target_in_a_box_below_the_reference() {
    let app = peeking();
    let q = peeked(&app);
    assert!(!q.is_empty());
    assert!(q.iter().all(|q| q.page == 8), "{q:?}");
    let clip = q[0].clip;
    assert!(clip.y >= 112.0, "below the citation: {clip:?}");
    assert!(clip.y + clip.h <= PAGE_H as f32 && clip.w > 300.0 && clip.h >= 150.0, "{clip:?}");
    // The target line sits in the middle of the box.
    let line_y = q[0].rect.y + 150.0 * (q[0].rect.h / 792.0);
    let mid = clip.y + clip.h / 2.0;
    assert!((line_y + 6.0 - mid).abs() < 3.0, "{line_y} vs {mid}");
    assert_eq!(y(&app), 0.0, "the page itself does not move");
}

#[test]
fn the_box_has_a_border() {
    let app = peeking();
    let clip = peeked(&app)[0].clip;
    let c = config("").color("highlight-active-color");
    // The active-match color, drawn opaque.
    let border = app.frame().ui.iter().any(|i| {
        matches!(i, quire_ui::Item::Rect { rect, color } if color[..3] == c[..3] && rect[1] < clip.y && rect[2] >= clip.w)
    });
    assert!(border);
}

#[test]
fn the_box_asks_for_its_tiles_first() {
    let mut app = app();
    keys(&mut app, "gd");
    app.handle(refs());
    let fx = keys(&mut app, "a");
    let Some(Effect::RequestTiles(t)) = fx.iter().rev().find(|e| matches!(e, Effect::RequestTiles(_))) else {
        panic!("{fx:?}")
    };
    assert_eq!(t[0].page, 8, "{t:?}");
}

#[test]
fn enter_jumps_to_the_target_and_ctrl_o_comes_back() {
    let mut app = peeking();
    keys(&mut app, "<CR>");
    assert!(peeked(&app).is_empty());
    assert_eq!(shown_page(&app), 9);
    keys(&mut app, "<C-o>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn escape_or_any_other_key_closes_the_box() {
    let mut app = peeking();
    keys(&mut app, "<Esc>");
    assert!(peeked(&app).is_empty());
    let mut app = peeking();
    keys(&mut app, "j");
    assert!(peeked(&app).is_empty());
    assert_eq!(y(&app), 0.0, "the key only closed the box");
}

#[test]
fn the_box_never_covers_its_reference() {
    let mut app = app();
    keys(&mut app, "gd");
    app.handle(refs());
    keys(&mut app, "s");
    let clip = peeked(&app)[0].clip;
    assert!(peeked(&app).iter().all(|q| q.page == 2));
    assert!(clip.y + clip.h <= 300.0 || clip.y >= 312.0, "{clip:?}");
}

#[test]
fn no_references_on_screen_says_so() {
    let mut app = app();
    keys(&mut app, "gd");
    app.handle(Event::Refs { doc: 0, refs: vec![(0, vec![]), (1, vec![])] });
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no references")), "{:?}", app.notification());
}

#[test]
fn cmd_hover_over_a_reference_peeks_and_leaving_it_closes() {
    let mut app = app();
    let fx = app.handle(Event::Hover { at: (205.0, 105.0), cmd: true });
    assert!(fx.contains(&Effect::FindRefs { doc: 0, pages: vec![0] }), "{fx:?}");
    app.handle(refs());
    assert!(peeked(&app).iter().all(|q| q.page == 8) && !peeked(&app).is_empty());
    app.handle(Event::Hover { at: (205.0, 105.0), cmd: false });
    assert!(peeked(&app).is_empty());
    app.handle(Event::Hover { at: (205.0, 105.0), cmd: true });
    assert!(!peeked(&app).is_empty(), "refs are kept");
    app.handle(Event::Hover { at: (400.0, 600.0), cmd: true });
    assert!(peeked(&app).is_empty());
}

#[test]
fn hover_without_cmd_does_nothing() {
    let mut app = app();
    let fx = app.handle(Event::Hover { at: (205.0, 105.0), cmd: false });
    assert!(!fx.iter().any(|e| matches!(e, Effect::FindRefs { .. })));
}
