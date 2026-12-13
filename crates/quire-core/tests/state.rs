//! M4 persistence in the core: what a document's saved state holds and how it comes back,
//! bookmarks, and the open picker of recent and nearby files. The shell does the SQLite.

mod common;
use common::*;
use quire_core::{Bookmark, DocState, Fit, Pos};

#[test]
fn doc_state_holds_place_zoom_fit_and_marks() {
    let mut app = app();
    keys(&mut app, "3Gjma7Gd");
    let (path, s) = app.doc_state().unwrap();
    assert_eq!(path, std::path::PathBuf::from("/home/r/papers/doc.pdf"));
    assert_eq!(s.pos.page, 6);
    assert_eq!(s.fit, Fit::Width);
    assert!(s.dual);
    assert_eq!(s.marks.len(), 1);
    assert_eq!(s.marks[0].0, 'a');
    assert_eq!(s.marks[0].1.page, 2);
}

#[test]
fn restoring_state_puts_the_view_back() {
    let mut app = app();
    let state = DocState {
        pos: Pos { page: 4, fy: 0.25 },
        zoom: 1.5,
        fit: Fit::None,
        dual: false,
        rotation: 0,
        marks: vec![('b', Pos { page: 8, fy: 0.0 })],
    };
    app.handle(Event::RestoreState(state));
    assert_eq!(zoom(&app), 1.5);
    let v = app.focused_view().unwrap();
    assert!((v.scroll.1 - (4.0 * (792.0 * 1.5 + 1.0) + 0.25 * 792.0 * 1.5)).abs() < 1e-6);
    keys(&mut app, "'b");
    assert_eq!(shown_page(&app), 9);
}

#[test]
fn a_restored_fit_mode_wins_over_the_saved_zoom() {
    let mut app = app();
    let state = DocState {
        pos: Pos { page: 2, fy: 0.0 },
        zoom: 3.0,
        fit: Fit::Width,
        dual: false,
        rotation: 90,
        marks: vec![],
    };
    app.handle(Event::RestoreState(state));
    let v = app.focused_view().unwrap();
    assert_eq!(v.rotation, 90);
    assert!((zoom(&app) - 612.0 / 792.0).abs() < 1e-4, "fit width of the turned page");
    assert_eq!(shown_page(&app), 3);
}

#[test]
fn a_saved_page_past_the_end_lands_on_the_last_page() {
    let mut app = app();
    let state = DocState {
        pos: Pos { page: 40, fy: 0.5 },
        zoom: 1.0,
        fit: Fit::Width,
        dual: false,
        rotation: 0,
        marks: vec![],
    };
    app.handle(Event::RestoreState(state));
    assert_eq!(shown_page(&app), 10);
}

// --- Bookmarks ---

#[test]
fn bmark_saves_a_named_bookmark_here() {
    let mut app = app();
    keys(&mut app, "5G");
    let fx = keys(&mut app, ":bmark intro<CR>");
    let want = Bookmark { name: "intro".into(), path: "/home/r/papers/doc.pdf".into(), pos: Pos { page: 4, fy: 0.0 } };
    assert!(fx.contains(&Effect::SaveBookmark(want)), "{fx:?}");
}

#[test]
fn bmark_needs_a_name() {
    let mut app = app();
    keys(&mut app, ":bmark<CR>");
    assert!(app.notification().is_some_and(|(_, e)| e));
}

fn marks_list() -> Event {
    Event::Bookmarks(vec![
        Bookmark { name: "intro".into(), path: "/home/r/papers/doc.pdf".into(), pos: Pos { page: 4, fy: 0.0 } },
        Bookmark { name: "lemma".into(), path: "/home/r/books/topology.pdf".into(), pos: Pos { page: 80, fy: 0.5 } },
    ])
}

#[test]
fn blist_lists_bookmarks_in_a_picker_and_goes_to_one_here() {
    let mut app = app();
    let fx = keys(&mut app, ":blist<CR>");
    assert!(fx.contains(&Effect::ListBookmarks), "{fx:?}");
    app.handle(marks_list());
    let (_, rows, _) = app.picker().unwrap();
    assert_eq!(rows[0].0, "intro");
    assert!(rows[0].1.contains("doc.pdf") && rows[1].1.contains("topology.pdf"), "{rows:?}");
    keys(&mut app, "<CR>");
    assert_eq!(y(&app), top(4));
}

#[test]
fn a_bookmark_in_another_file_opens_it_there() {
    let mut app = app();
    keys(&mut app, ":blist<CR>");
    app.handle(marks_list());
    let fx = keys(&mut app, "lem<CR>");
    let want =
        Effect::OpenDocumentAt { path: "/home/r/books/topology.pdf".into(), at: Some(Pos { page: 80, fy: 0.5 }) };
    assert!(fx.contains(&want), "{fx:?}");
}

#[test]
fn bdelete_removes_a_bookmark() {
    let mut app = app();
    let fx = keys(&mut app, ":bdelete intro<CR>");
    assert!(fx.contains(&Effect::DeleteBookmark { name: "intro".into() }), "{fx:?}");
}

#[test]
fn no_bookmarks_says_so() {
    let mut app = app();
    keys(&mut app, ":blist<CR>");
    app.handle(Event::Bookmarks(vec![]));
    assert!(app.picker().is_none());
    assert!(app.notification().is_some_and(|(t, _)| t.contains("no bookmarks")));
}

// --- Open picker ---

#[test]
fn o_lists_recent_files_then_pdfs_in_this_folder() {
    let mut app = app();
    let fx = keys(&mut app, "o");
    assert!(fx.contains(&Effect::ListFiles { dir: Some("/home/r/papers".into()) }), "{fx:?}");
    app.handle(Event::Files {
        recent: vec!["/home/r/books/topology.pdf".into(), "/home/r/papers/other.pdf".into()],
        folder: vec!["/home/r/papers/other.pdf".into(), "/home/r/papers/third.pdf".into()],
    });
    let (line, rows, _) = app.picker().unwrap();
    assert!(line.starts_with("Open"));
    let names: Vec<_> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(names, vec!["topology.pdf", "other.pdf", "third.pdf"], "recent first, no repeats");
    assert!(rows[0].1.contains("~/books"), "{rows:?}");
}

#[test]
fn picking_a_file_opens_it_at_its_saved_place() {
    let mut app = app();
    keys(&mut app, "o");
    app.handle(Event::Files { recent: vec!["/home/r/books/topology.pdf".into()], folder: vec![] });
    let fx = keys(&mut app, "<CR>");
    assert!(fx.contains(&Effect::OpenDocumentAt { path: "/home/r/books/topology.pdf".into(), at: None }), "{fx:?}");
}

#[test]
fn the_open_document_is_not_listed() {
    let mut app = app();
    keys(&mut app, "o");
    app.handle(Event::Files {
        recent: vec!["/home/r/papers/doc.pdf".into()],
        folder: vec!["/home/r/papers/doc.pdf".into()],
    });
    assert!(app.picker().is_none());
    assert!(app.notification().is_some());
}

#[test]
fn colon_open_still_takes_a_path() {
    let mut app = app();
    let fx = keys(&mut app, ":open ~/x.pdf<CR>");
    assert!(fx.contains(&Effect::OpenDocument("/home/r/x.pdf".into())), "{fx:?}");
}

#[test]
fn colon_open_without_a_path_lists_recent_and_nearby_files() {
    let mut app = app();

    let fx = keys(&mut app, ":open<CR>");

    assert!(fx.contains(&Effect::ListFiles { dir: Some("/home/r/papers".into()) }), "{fx:?}");
}

// --- Path completion in the open picker ---

/// Press `o` and answer with one recent file, so the picker is open.
fn open_picker() -> App {
    let mut app = app();
    keys(&mut app, "o");
    app.handle(Event::Files { recent: vec!["/home/r/books/topology.pdf".into()], folder: vec![] });
    app
}

fn listing(dir: &str, dirs: &[&str], pdfs: &[&str]) -> Event {
    Event::Dir {
        dir: dir.into(),
        dirs: dirs.iter().map(|d| format!("{dir}/{d}").into()).collect(),
        pdfs: pdfs.iter().map(|f| format!("{dir}/{f}").into()).collect(),
    }
}

fn row_names(app: &App) -> Vec<String> {
    app.picker().unwrap().1.into_iter().map(|r| r.0).collect()
}

#[test]
fn typing_a_path_asks_for_that_folder() {
    let mut app = open_picker();

    let fx = keys(&mut app, "~/books/");

    assert!(fx.contains(&Effect::ListDir { dir: "/home/r/books".into() }), "{fx:?}");
}

#[test]
fn a_relative_path_is_read_from_the_document_folder() {
    let mut app = open_picker();

    let fx = keys(&mut app, "./");

    assert!(fx.contains(&Effect::ListDir { dir: "/home/r/papers".into() }), "{fx:?}");
}

#[test]
fn path_rows_are_matching_folders_then_pdfs() {
    let mut app = open_picker();
    keys(&mut app, "~/b");

    app.handle(listing("/home/r", &["books", "bin", "papers"], &["a.pdf", "big.pdf"]));

    assert_eq!(row_names(&app), vec!["books/", "bin/", "big.pdf"]);
}

#[test]
fn hidden_entries_are_left_out_unless_the_name_starts_with_a_dot() {
    let mut app = open_picker();
    keys(&mut app, "~/");

    app.handle(listing("/home/r", &[".cache", "books"], &[]));

    assert_eq!(row_names(&app), vec!["books/"]);
}

#[test]
fn a_listing_of_another_folder_is_ignored() {
    let mut app = open_picker();
    keys(&mut app, "~/b");

    app.handle(listing("/home/r/papers", &["books"], &[]));

    assert!(row_names(&app).is_empty());
}

#[test]
fn tab_completes_the_path_to_the_selected_row() {
    let mut app = open_picker();
    keys(&mut app, "~/bo");
    app.handle(listing("/home/r", &["books"], &[]));

    keys(&mut app, "<Tab>");

    assert_eq!(app.picker().unwrap().0, "Open: ~/books/");
}

#[test]
fn tab_again_cycles_to_the_next_row() {
    let mut app = open_picker();
    keys(&mut app, "~/b");
    app.handle(listing("/home/r", &["books", "bin"], &[]));

    keys(&mut app, "<Tab><Tab>");

    assert_eq!(app.picker().unwrap().0, "Open: ~/bin/");
}

#[test]
fn enter_on_a_folder_lists_what_is_inside() {
    let mut app = open_picker();
    keys(&mut app, "~/bo");
    app.handle(listing("/home/r", &["books"], &[]));

    let fx = keys(&mut app, "<CR>");

    assert!(fx.contains(&Effect::ListDir { dir: "/home/r/books".into() }), "{fx:?}");
}

#[test]
fn enter_on_a_pdf_opens_it() {
    let mut app = open_picker();
    keys(&mut app, "~/bo");
    app.handle(listing("/home/r", &[], &["book.pdf"]));

    let fx = keys(&mut app, "<CR>");

    assert!(fx.contains(&Effect::OpenDocumentAt { path: "/home/r/book.pdf".into(), at: None }), "{fx:?}");
}

#[test]
fn enter_on_a_path_with_no_rows_opens_that_path() {
    let mut app = open_picker();
    keys(&mut app, "/tmp/x.pdf");

    let fx = keys(&mut app, "<CR>");

    assert!(fx.contains(&Effect::OpenDocument("/tmp/x.pdf".into())), "{fx:?}");
}

#[test]
fn erasing_the_path_brings_back_the_recent_files() {
    let mut app = open_picker();
    keys(&mut app, "~/");

    keys(&mut app, "<BS><BS>");

    assert_eq!(row_names(&app), vec!["topology.pdf"]);
}
