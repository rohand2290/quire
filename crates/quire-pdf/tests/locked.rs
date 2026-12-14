//! Password-protected files (macOS only: PDFKit). Passwords are remembered for the whole
//! process, so each test works on its own copy of the fixture.
#![cfg(target_os = "macos")]

use std::path::PathBuf;

use quire_pdf::{PdfDoc, PdfError};

fn locked_copy(test: &str) -> PathBuf {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/locked.pdf");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("locked.pdf");
    std::fs::copy(fixture, &copy).unwrap();
    copy
}

#[test]
fn a_locked_file_does_not_open_without_its_password() {
    let path = locked_copy("no-password");

    let opened = PdfDoc::open(&path);

    assert!(matches!(opened, Err(PdfError::Locked)));
}

#[test]
fn a_wrong_password_is_refused() {
    let path = locked_copy("wrong-password");

    let unlocked = PdfDoc::unlock(&path, "nope").unwrap();

    assert!(!unlocked);
}

#[test]
fn the_right_password_is_accepted() {
    let path = locked_copy("right-password");

    let unlocked = PdfDoc::unlock(&path, "quire").unwrap();

    assert!(unlocked);
}

#[test]
fn an_unlocked_file_then_opens_with_all_its_pages() {
    let path = locked_copy("then-open");
    PdfDoc::unlock(&path, "quire").unwrap();

    let doc = PdfDoc::open(&path).unwrap();

    assert_eq!(doc.page_count(), 4);
}

#[test]
fn the_password_applies_to_another_spelling_of_the_path() {
    let path = locked_copy("spelling");
    PdfDoc::unlock(&path, "quire").unwrap();
    let other = path.parent().unwrap().join(".").join("locked.pdf");

    let opened = PdfDoc::open(&other);

    assert!(opened.is_ok());
}
