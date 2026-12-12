use super::*;

fn state(page: u32) -> DocState {
    DocState {
        pos: Pos { page, fy: 0.25 },
        zoom: 1.5,
        fit: Fit::TextWidth,
        dual: true,
        rotation: 270,
        marks: vec![('a', Pos { page: 2, fy: 0.5 }), ('Z', Pos { page: 9, fy: 0.0 })],
    }
}

#[test]
fn state_round_trips() {
    let s = Store::in_memory().unwrap();
    s.save_state(Path::new("/p/a.pdf"), &state(4), 100).unwrap();
    assert_eq!(s.load_state(Path::new("/p/a.pdf")).unwrap(), Some(state(4)));
    assert_eq!(s.load_state(Path::new("/p/b.pdf")).unwrap(), None);
}

#[test]
fn saving_again_replaces_the_state() {
    let s = Store::in_memory().unwrap();
    s.save_state(Path::new("/p/a.pdf"), &state(4), 100).unwrap();
    let mut later = state(7);
    later.marks.clear();
    later.fit = Fit::None;
    s.save_state(Path::new("/p/a.pdf"), &later, 200).unwrap();
    assert_eq!(s.load_state(Path::new("/p/a.pdf")).unwrap(), Some(later));
}

#[test]
fn recent_files_are_newest_first_and_touch_counts() {
    let s = Store::in_memory().unwrap();
    s.save_state(Path::new("/p/a.pdf"), &state(1), 100).unwrap();
    s.save_state(Path::new("/p/b.pdf"), &state(1), 200).unwrap();
    s.touch(Path::new("/p/c.pdf"), 150).unwrap();
    s.touch(Path::new("/p/a.pdf"), 300).unwrap();
    let r = s.recent(10).unwrap();
    assert_eq!(r, vec![PathBuf::from("/p/a.pdf"), "/p/b.pdf".into(), "/p/c.pdf".into()]);
    assert_eq!(s.recent(1).unwrap().len(), 1);
    assert_eq!(s.load_state(Path::new("/p/a.pdf")).unwrap(), Some(state(1)), "touch keeps the place");
    assert_eq!(s.load_state(Path::new("/p/c.pdf")).unwrap(), None, "touched only: nothing to restore");
}

fn mark(name: &str, path: &str, page: u32) -> Bookmark {
    Bookmark { name: name.into(), path: path.into(), pos: Pos { page, fy: 0.5 } }
}

#[test]
fn bookmarks_are_listed_by_name_and_replaced_by_name() {
    let s = Store::in_memory().unwrap();
    s.add_bookmark(&mark("lemma", "/b/topology.pdf", 80)).unwrap();
    s.add_bookmark(&mark("intro", "/p/a.pdf", 1)).unwrap();
    s.add_bookmark(&mark("lemma", "/b/topology.pdf", 81)).unwrap();
    assert_eq!(s.bookmarks().unwrap(), vec![mark("intro", "/p/a.pdf", 1), mark("lemma", "/b/topology.pdf", 81)]);
    assert!(s.delete_bookmark("intro").unwrap());
    assert!(!s.delete_bookmark("intro").unwrap());
    assert_eq!(s.bookmarks().unwrap().len(), 1);
}

#[test]
fn a_database_file_keeps_everything_across_opens() {
    let dir = std::env::temp_dir().join(format!("quire-store-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("quire.sqlite3");
    {
        let s = Store::open(&db).unwrap();
        s.save_state(Path::new("/p/a.pdf"), &state(3), 100).unwrap();
        s.add_bookmark(&mark("x", "/p/a.pdf", 2)).unwrap();
    }
    let s = Store::open(&db).unwrap();
    assert_eq!(s.load_state(Path::new("/p/a.pdf")).unwrap(), Some(state(3)));
    assert_eq!(s.bookmarks().unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn highlights_are_kept_by_file_hash_in_page_order() {
    use quire_core::Highlight;
    let s = Store::in_memory().unwrap();
    let h = |page, start, color: char| Highlight { page, start, len: 5, color, text: format!("t{page}") };
    s.add_highlight("abc", &h(3, 10, 'a')).unwrap();
    s.add_highlight("abc", &h(1, 50, 'b')).unwrap();
    s.add_highlight("abc", &h(1, 20, 'c')).unwrap();
    s.add_highlight("other", &h(0, 0, 'a')).unwrap();
    assert_eq!(s.highlights("abc").unwrap(), vec![h(1, 20, 'c'), h(1, 50, 'b'), h(3, 10, 'a')]);
    assert_eq!(s.highlights("none").unwrap(), vec![]);
}
