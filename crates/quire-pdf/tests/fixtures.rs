//! Integration tests on the committed fixture PDFs (macOS only: PDFKit).
#![cfg(target_os = "macos")]

use std::path::PathBuf;

use quire_pdf::{PdfDoc, PdfError, TileRect};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
}

fn open(name: &str) -> PdfDoc {
    PdfDoc::open(&fixture(name)).unwrap_or_else(|e| panic!("open {name}: {e}"))
}

/// Mean RGB of a w x h block at (x, y) in an RGBA buffer `stride` pixels wide.
fn mean(rgba: &[u8], stride: u32, x: u32, y: u32, w: u32, h: u32) -> [f32; 3] {
    let mut sum = [0f32; 3];
    for yy in y..y + h {
        for xx in x..x + w {
            let i = ((yy * stride + xx) * 4) as usize;
            for c in 0..3 {
                sum[c] += rgba[i + c] as f32;
            }
        }
    }
    sum.map(|s| s / (w * h) as f32)
}

#[test]
fn missing_file_is_an_open_error() {
    assert!(matches!(PdfDoc::open(&fixture("does-not-exist.pdf")), Err(PdfError::Open(_))));
}

#[test]
fn truncated_file_is_an_error_not_a_panic() {
    // PDFKit may repair or refuse a truncated file; either way it must not panic, and if it
    // opens it must not claim more pages than the original had.
    match PdfDoc::open(&fixture("broken.pdf")) {
        Err(_) => {}
        Ok(doc) => assert!(doc.page_count() <= 4),
    }
}

#[test]
fn rotated_has_four_pages() {
    assert_eq!(open("rotated.pdf").page_count(), 4);
}

#[test]
fn rotated_page_sizes_swap_for_quarter_turns() {
    let doc = open("rotated.pdf");
    let sizes: Vec<_> = (0..4)
        .map(|i| {
            let p = doc.page_info(i).unwrap();
            (p.width, p.height, p.rotation)
        })
        .collect();
    assert_eq!(sizes, vec![(612.0, 792.0, 0), (792.0, 612.0, 90), (612.0, 792.0, 180), (792.0, 612.0, 270),]);
}

#[test]
fn page_out_of_range_is_an_error() {
    assert!(matches!(open("rotated.pdf").page_info(4), Err(PdfError::Page(4))));
}

#[test]
fn render_tile_shows_every_rotated_page_upright() {
    // Each page has a black 100 pt square in its displayed top-left corner (see fixtures README).
    let doc = open("rotated.pdf");
    let scale = 0.5;
    for i in 0..4 {
        let info = doc.page_info(i).unwrap();
        let (w, h) = ((info.width as f64 * scale) as u32, (info.height as f64 * scale) as u32);
        let rgba = doc.render_tile(i, scale, &TileRect { x: 0, y: 0, w, h }).unwrap();
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let top_left = mean(&rgba, w, 5, 5, 40, 40);
        let top_right = mean(&rgba, w, w - 45, 5, 40, 40);
        let bottom_left = mean(&rgba, w, 5, h - 45, 40, 40);
        let bottom_right = mean(&rgba, w, w - 45, h - 45, 40, 40);
        assert!(top_left.iter().all(|&c| c < 20.0), "page {i}: top-left not black: {top_left:?}");
        for (name, c) in [("top-right", top_right), ("bottom-left", bottom_left), ("bottom-right", bottom_right)] {
            assert!(c.iter().all(|&v| v > 235.0), "page {i}: {name} not white: {c:?}");
        }
    }
}

#[test]
fn render_tile_offsets_into_the_page() {
    // A tile starting at (50 px, 50 px) at scale 1 sees the marker's inner corner at its origin
    // and white beyond the marker's 100 pt edge.
    let doc = open("rotated.pdf");
    let rgba = doc.render_tile(1, 1.0, &TileRect { x: 50, y: 50, w: 100, h: 100 }).unwrap();
    assert!(mean(&rgba, 100, 0, 0, 40, 40).iter().all(|&c| c < 20.0));
    assert!(mean(&rgba, 100, 60, 60, 40, 40).iter().all(|&c| c > 235.0));
}

#[test]
fn render_tile_rows_start_at_the_top() {
    // Row 0 of the buffer is the top of the page: the first rows are dark, the last rows white.
    let doc = open("rotated.pdf");
    let rgba = doc.render_tile(0, 0.25, &TileRect { x: 0, y: 0, w: 153, h: 198 }).unwrap();
    assert!(mean(&rgba, 153, 0, 0, 20, 4).iter().all(|&c| c < 20.0));
    assert!(mean(&rgba, 153, 0, 194, 20, 4).iter().all(|&c| c > 235.0));
}

#[test]
fn text_paper_opens_with_letter_pages() {
    let doc = open("text-paper.pdf");
    assert!(doc.page_count() >= 2, "page count {}", doc.page_count());
    let p = doc.page_info(0).unwrap();
    assert_eq!((p.width, p.height, p.rotation), (612.0, 792.0, 0));
}

#[test]
fn page_labels_roman_then_arabic() {
    let doc = open("labels.pdf");
    let labels: Vec<_> = (0..doc.page_count()).map(|i| doc.page_info(i).unwrap().label).collect();
    let want = ["i", "ii", "iii", "1", "2", "3"].map(|s| Some(s.to_string()));
    assert_eq!(labels, want);
}

#[test]
fn outline_lists_top_level_headings_with_pages() {
    let doc = open("text-paper.pdf");
    let outline = doc.outline();
    let titles: Vec<_> = outline.iter().map(|o| o.title.as_str()).collect();
    assert_eq!(titles, ["1 Introduction", "2 Method", "3 Results", "4 References"]);
    assert_eq!(outline[0].page, Some(0));
    assert_eq!(outline[1].children.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["2.1 Details"]);
    assert!(outline[0].y >= 0.0 && outline[0].y < 792.0);
}

#[test]
fn text_bounds_cover_the_text_inside_the_margins() {
    let doc = open("text-paper.pdf");
    let b = doc.text_bounds(0).expect("page 1 has text");
    // 0.8 in margins (57.6 pt) on a 612 x 792 page.
    assert!(b.x >= 50.0 && b.x <= 70.0, "{b:?}");
    assert!(b.x + b.w <= 562.0 && b.x + b.w >= 540.0, "{b:?}");
    assert!(b.y >= 40.0 && b.h > 500.0, "{b:?}");
}

#[test]
fn text_bounds_are_in_displayed_coordinates_on_rotated_pages() {
    let doc = open("rotated.pdf");
    for i in 0..4 {
        let info = doc.page_info(i).unwrap();
        let b = doc.text_bounds(i).expect("label text");
        assert!(b.x >= 0.0 && b.y >= 0.0, "page {i}: {b:?}");
        assert!(b.x + b.w <= info.width + 0.5 && b.y + b.h <= info.height + 0.5, "page {i}: {b:?} in {info:?}");
        // The label sits near the displayed top-left, under the black square.
        assert!(b.x < info.width / 2.0 && b.y < info.height / 2.0, "page {i}: {b:?}");
    }
}

#[test]
fn image_only_pages_have_no_text_bounds() {
    assert_eq!(open("scanned-pset.pdf").text_bounds(0), None);
}

#[test]
fn find_returns_matches_in_document_order_in_displayed_coordinates() {
    let doc = open("text-paper.pdf");
    let hits = doc.find("Fixture Paper");
    assert!(!hits.is_empty());
    let (page, r) = hits[0];
    assert_eq!(page, 0);
    // The title is near the top of page 1, centered.
    assert!(r.y < 150.0 && r.x > 100.0 && r.w > 40.0 && r.h > 5.0, "{r:?}");
    let all = doc.find("lorem");
    assert!(all.len() > 3, "{}", all.len());
    // Reading order: pages ascend (within a two-column page, y does not).
    assert!(all.windows(2).all(|w| w[0].0 <= w[1].0));
}

#[test]
fn find_is_smart_case() {
    let doc = open("text-paper.pdf");
    assert!(!doc.find("fixture paper").is_empty(), "lower case ignores case");
    assert!(doc.find("FIXTURE PAPER").is_empty(), "upper case is exact");
}

#[test]
fn find_on_rotated_pages_stays_inside_the_displayed_page() {
    let doc = open("rotated.pdf");
    let hits = doc.find("Rotate");
    assert_eq!(hits.len(), 4, "one label per page");
    for (page, r) in hits {
        let info = doc.page_info(page).unwrap();
        assert!(
            r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= info.width + 0.5 && r.y + r.h <= info.height + 0.5,
            "{page}: {r:?}"
        );
    }
}

#[test]
fn links_read_internal_targets_and_urls() {
    use quire_core::LinkTarget;
    let doc = open("text-paper.pdf");
    let links: Vec<_> = (0..doc.page_count()).flat_map(|p| doc.links(p).into_iter().map(move |l| (p, l))).collect();
    let internal: Vec<_> = links.iter().filter(|(_, l)| matches!(l.target, LinkTarget::Page { .. })).collect();
    assert!(internal.len() >= 2, "@fig-plot and @method: {links:?}");
    for (_, l) in &internal {
        let LinkTarget::Page { page, y } = l.target else { unreachable!() };
        assert!(page < doc.page_count());
        assert!(y.is_none_or(|y| (0.0..=792.0).contains(&y)), "{y:?}");
    }
    assert!(links.iter().any(|(_, l)| l.target == LinkTarget::Url("https://example.com/quire".into())), "{links:?}");
    for (p, l) in &links {
        let info = doc.page_info(*p).unwrap();
        assert!(l.rect.x >= 0.0 && l.rect.y >= 0.0 && l.rect.x + l.rect.w <= info.width + 0.5, "{l:?}");
    }
}

#[test]
fn pages_without_links_have_none() {
    assert!(open("scanned-pset.pdf").links(0).is_empty());
}

#[test]
fn lines_are_text_line_boxes_in_reading_order() {
    let doc = open("text-paper.pdf");
    let lines = doc.lines(0);
    assert!(lines.len() > 30, "{}", lines.len());
    // The title line comes first and is near the top.
    assert!(lines[0].rect.y < 150.0, "{:?}", lines[0]);
    for l in &lines {
        assert!(l.rect.h > 3.0 && l.rect.h < 40.0 && l.rect.w > 0.0, "{l:?}");
    }
    // Each line knows its characters and text, in order and without overlap.
    assert!(lines[0].text.contains("Fixture"), "{:?}", lines[0]);
    assert!(lines.iter().all(|l| l.len > 0 && !l.text.trim().is_empty()), "{:?}", &lines[..3]);
    assert!(lines.windows(2).all(|w| w[0].start + w[0].len <= w[1].start), "{:?}", &lines[..3]);
    assert!(open("scanned-pset.pdf").lines(0).is_empty());
}

#[test]
fn char_boxes_cover_every_character_of_the_page_lines() {
    let doc = open("text-paper.pdf");
    let lines = doc.lines(0);

    let boxes = doc.char_boxes(0);

    let last = lines.iter().map(|l| l.start + l.len).max().unwrap();
    assert!(boxes.len() >= last as usize, "{} boxes for {last} characters", boxes.len());
}

#[test]
fn char_boxes_of_a_line_run_left_to_right_inside_it() {
    let doc = open("text-paper.pdf");
    let line = doc.lines(0).remove(0);

    let boxes = doc.char_boxes(0);

    let own: Vec<_> =
        boxes[line.start as usize..(line.start + line.len) as usize].iter().filter(|b| b.w > 0.0).copied().collect();
    let r = line.rect;
    let inside = |b: &quire_core::RectF| b.x >= r.x - 0.5 && b.x + b.w <= r.x + r.w + 0.5 && b.y + b.h / 2.0 > r.y;
    assert!(own.len() > 3 && own.windows(2).all(|w| w[0].x <= w[1].x) && own.iter().all(inside), "{line:?}\n{own:?}");
}

#[test]
fn char_boxes_are_empty_on_a_page_without_text() {
    let doc = open("scanned-pset.pdf");

    let boxes = doc.char_boxes(0);

    assert!(boxes.is_empty());
}

#[test]
fn refs_find_citations_figures_equations_and_theorems_with_targets() {
    let doc = open("text-paper.pdf");
    let last = doc.page_count() - 1;
    let all: Vec<(u32, quire_core::Ref)> =
        (0..doc.page_count()).flat_map(|p| doc.refs(p).into_iter().map(move |r| (p, r))).collect();
    // A use of the reference: captions, statements and list entries match too, without a
    // target (they would point at themselves).
    let find = |text: &str| {
        all.iter()
            .filter(|(_, r)| r.text.replace('\n', " ") == text)
            .find(|(_, r)| r.target.is_some())
            .unwrap_or_else(|| panic!("{text} not in {:?}", all.iter().map(|r| &r.1.text).collect::<Vec<_>>()))
            .1
            .clone()
    };
    for cite in ["[1]", "[2]", "[3]"] {
        let r = find(cite);
        let (page, t) = r.target.unwrap_or_else(|| panic!("{cite} has no target"));
        assert!(page >= last.saturating_sub(1), "{cite} points to the reference list, not page {page}");
        assert!(t.x < 100.0 || t.x > 290.0, "a reference entry starts its line: {t:?}");
    }
    for name in ["Figure 1", "Table 1", "Theorem 1", "Equation (1)", "Eq. (2)"] {
        let r = find(name);
        let (_, t) = r.target.unwrap_or_else(|| panic!("{name} has no target"));
        assert!(t.w > 0.0 && t.h > 0.0, "{name}: {t:?}");
        assert!(r.rect != t, "{name} points somewhere else than itself");
    }
}

#[test]
fn image_rects_are_where_raster_images_are_drawn() {
    let close = |a: quire_core::RectF, b: [f32; 4]| {
        (a.x - b[0]).abs() < 0.5 && (a.y - b[1]).abs() < 0.5 && (a.w - b[2]).abs() < 0.5 && (a.h - b[3]).abs() < 0.5
    };
    let photos = open("photo-page.pdf").image_rects(0);
    assert_eq!(photos.len(), 2, "{photos:?}");
    assert!(close(photos[0], [72.0, 300.0, 240.0, 180.0]), "{photos:?}");
    assert!(close(photos[1], [350.0, 300.0, 160.0, 160.0]), "inside a scaled form: {photos:?}");
    let scan = open("scanned-pset.pdf").image_rects(0);
    assert!(scan.len() == 1 && close(scan[0], [0.0, 0.0, 612.0, 792.0]), "{scan:?}");
    assert!(open("text-paper.pdf").image_rects(0).is_empty());
}
