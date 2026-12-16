//! `find_each`: the matches of `find`, one at a time, starting from a page.
#![cfg(target_os = "macos")]

use std::path::Path;

use quire_core::{PageIndex, RectF};
use quire_pdf::PdfDoc;

const QUERY: &str = "the";

fn open() -> PdfDoc {
    PdfDoc::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/text-paper.pdf")).unwrap()
}

fn collect(doc: &PdfDoc, from: PageIndex, backward: bool) -> Vec<(PageIndex, RectF)> {
    let mut out = vec![];
    doc.find_each(QUERY, from, backward, &mut |page, rect| {
        out.push((page, rect));
        true
    });
    out
}

fn sorted(mut hits: Vec<(PageIndex, RectF)>) -> Vec<(PageIndex, RectF)> {
    hits.sort_by(|a, b| (a.0, a.1.y, a.1.x).partial_cmp(&(b.0, b.1.y, b.1.x)).unwrap());
    hits
}

/// A page in the middle of the matches, so there are some on both sides.
fn middle(doc: &PdfDoc) -> PageIndex {
    let all = doc.find(QUERY);
    let (first, last) = (all.first().unwrap().0, all.last().unwrap().0);
    assert!(last > first, "the fixture needs matches on two pages");
    first.midpoint(last).max(first + 1)
}

#[test]
fn from_the_first_page_it_finds_what_find_finds() {
    let doc = open();

    let hits = collect(&doc, 0, false);

    assert_eq!(hits, doc.find(QUERY));
}

#[test]
fn from_a_later_page_it_finds_every_match_once() {
    let doc = open();
    let from = middle(&doc);

    let hits = collect(&doc, from, false);

    assert_eq!(sorted(hits), sorted(doc.find(QUERY)));
}

#[test]
fn forward_it_starts_on_the_given_page() {
    let doc = open();
    let from = middle(&doc);

    let hits = collect(&doc, from, false);

    assert_eq!(hits[0].0, from);
}

#[test]
fn backward_it_starts_on_the_given_page() {
    let doc = open();
    let from = middle(&doc) - 1;

    let hits = collect(&doc, from, true);

    assert_eq!(hits[0].0, from);
}

#[test]
fn backward_it_finds_every_match_once() {
    let doc = open();
    let from = middle(&doc);

    let hits = collect(&doc, from, true);

    assert_eq!(sorted(hits), sorted(doc.find(QUERY)));
}

#[test]
fn it_stops_when_told_to() {
    let doc = open();
    let mut seen = 0;

    doc.find_each(QUERY, 0, false, &mut |_, _| {
        seen += 1;
        false
    });

    assert_eq!(seen, 1);
}
