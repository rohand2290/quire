//! M4 auto-reload: the shell re-reads a changed PDF under a new id and the view keeps its place.

mod common;
use common::*;

fn reloaded(n: usize) -> Document {
    Document { id: 7, ..doc(n) }
}

#[test]
fn reload_keeps_the_page_spot_zoom_and_fit() {
    let mut app = app();
    keys(&mut app, "5Gjj+");
    let (before_y, before_zoom) = (y(&app), zoom(&app));
    app.handle(Event::DocReloaded { old: 0, doc: reloaded(10) });
    let v = app.focused_view().unwrap();
    assert_eq!(v.doc, 7);
    assert_eq!(zoom(&app), before_zoom);
    assert!((y(&app) - before_y).abs() < 1e-6);
    assert!(app.frame().pages.iter().all(|q| q.doc == 7 && q.tiles.iter().all(|t| t.doc == 7)));
    assert_eq!(app.docs.len(), 1, "the old document is dropped");
}

#[test]
fn reload_refits_to_new_page_sizes() {
    let mut app = app();
    let mut d = reloaded(10);
    for p in &mut d.pages {
        p.width = 306.0;
        p.height = 396.0;
    }
    app.handle(Event::DocReloaded { old: 0, doc: d });
    assert_eq!(zoom(&app), 2.0, "still fit width");
}

#[test]
fn reload_with_fewer_pages_lands_on_the_last_page() {
    let mut app = app();
    keys(&mut app, "9G");
    app.handle(Event::DocReloaded { old: 0, doc: reloaded(4) });
    assert_eq!(shown_page(&app), 4);
    assert!(right(&app).contains("/4]"), "{}", right(&app));
}

#[test]
fn marks_and_jumps_survive_a_reload() {
    let mut app = app();
    keys(&mut app, "3Gma7G");
    app.handle(Event::DocReloaded { old: 0, doc: reloaded(10) });
    keys(&mut app, "'a");
    assert_eq!(shown_page(&app), 3);
    keys(&mut app, "<C-o>");
    assert_eq!(shown_page(&app), 7);
}

#[test]
fn a_reload_of_another_document_changes_nothing() {
    let mut app = app();
    keys(&mut app, "5G");
    app.handle(Event::DocReloaded { old: 3, doc: reloaded(2) });
    assert_eq!(app.focused_view().unwrap().doc, 0);
    assert_eq!(shown_page(&app), 5);
}

#[test]
fn shift_r_asks_the_shell_to_reload_the_focused_document() {
    let mut app = app();
    let fx = keys(&mut app, "R");
    assert!(fx.contains(&Effect::ReloadDoc(0)), "{fx:?}");
}

#[test]
fn reload_is_a_command_too() {
    let mut app = app();
    let fx = keys(&mut app, ":reload<CR>");
    assert!(fx.contains(&Effect::ReloadDoc(0)), "{fx:?}");
}

#[test]
fn reload_with_no_document_says_so() {
    let mut app = App::with_config(config(""));
    let fx = keys(&mut app, "R");
    assert!(!fx.iter().any(|e| matches!(e, Effect::ReloadDoc(_))), "{fx:?}");
    assert!(app.notification().is_some_and(|(t, err)| err && t.contains("no document")), "{:?}", app.notification());
}
