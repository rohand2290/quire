use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use objc2::AllocAnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo, CGInterpolationQuality,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSRect, NSString, NSURL};
use objc2_pdf_kit::{PDFDisplayBox, PDFDocument, PDFOutline, PDFPage, PDFSelection};
use quire_core::{OutlineItem, PageIndex, PageInfo, RectF};

use crate::coords::map_to_display;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("cannot open {0}")]
    Open(PathBuf),
    #[error("document is password protected")]
    Locked,
    #[error("page {0} out of range")]
    Page(PageIndex),
    #[error("bitmap allocation failed")]
    Bitmap,
}

/// A tile in device pixels within the displayed page at a given scale (points -> pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Passwords that have worked, so every later `open` of the same file (render workers,
/// search, reload) gets in. In memory only.
static PASSWORDS: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Default::default);

fn passwords() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    PASSWORDS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn password_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// One open PDF. `!Send` (it holds a `Retained<PDFDocument>`): never move it across threads.
pub struct PdfDoc {
    doc: Retained<PDFDocument>,
    path: PathBuf,
}

impl PdfDoc {
    pub fn open(path: &Path) -> Result<Self, PdfError> {
        let doc = Self::load(path)?;
        // SAFETY: plain getter on a live document.
        if unsafe { doc.isLocked() } {
            let known = passwords().get(&password_key(path)).cloned();
            if !known.is_some_and(|p| Self::unlock_loaded(&doc, &p)) {
                return Err(PdfError::Locked);
            }
        }
        Ok(Self { doc, path: path.into() })
    }

    /// PDFKit's document for the file, which may still be locked.
    fn load(path: &Path) -> Result<Retained<PDFDocument>, PdfError> {
        if !path.is_file() {
            return Err(PdfError::Open(path.into()));
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: `url` is a valid file URL; PDFDocument has no thread affinity, it is only !Send.
        unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }.ok_or_else(|| PdfError::Open(path.into()))
    }

    fn unlock_loaded(doc: &PDFDocument, password: &str) -> bool {
        // SAFETY: a live document and a valid string.
        unsafe { doc.unlockWithPassword(&NSString::from_str(password)) }
    }

    /// Try `password` on a locked file. When it opens it, later `open` calls in this process
    /// open the file without asking. Nothing is written to disk.
    pub fn unlock(path: &Path, password: &str) -> Result<bool, PdfError> {
        let doc = Self::load(path)?;
        // SAFETY: plain getter on a live document.
        if !unsafe { doc.isLocked() } {
            return Ok(true);
        }
        let unlocked = Self::unlock_loaded(&doc, password);
        if unlocked {
            passwords().insert(password_key(path), password.to_owned());
        }
        Ok(unlocked)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn page_count(&self) -> u32 {
        // SAFETY: plain getter on a live document.
        unsafe { self.doc.pageCount() as u32 }
    }

    fn page(&self, i: PageIndex) -> Result<Retained<PDFPage>, PdfError> {
        if i >= self.page_count() {
            return Err(PdfError::Page(i));
        }
        // SAFETY: index checked against pageCount above.
        unsafe { self.doc.pageAtIndex(i as usize) }.ok_or(PdfError::Page(i))
    }

    fn crop_and_rotation(page: &PDFPage) -> ([f64; 4], i64) {
        // SAFETY: plain getters on a live page.
        let b = unsafe { page.boundsForBox(PDFDisplayBox::CropBox) };
        let rot = unsafe { page.rotation() } as i64;
        ([b.origin.x, b.origin.y, b.size.width, b.size.height], rot.rem_euclid(360))
    }

    pub fn page_info(&self, i: PageIndex) -> Result<PageInfo, PdfError> {
        let p = self.page(i)?;
        let (crop, rot) = Self::crop_and_rotation(&p);
        let (w, h) = if rot % 180 == 90 { (crop[3], crop[2]) } else { (crop[2], crop[3]) };
        // SAFETY: plain getter on a live page.
        let label = unsafe { p.label() }.map(|s| s.to_string());
        Ok(PageInfo { width: w as f32, height: h as f32, rotation: rot as u16, label })
    }

    /// PDFKit page space -> displayed space (top-left origin, rotation applied).
    fn to_display(page: &PDFPage, r: NSRect) -> RectF {
        let (crop, rot) = Self::crop_and_rotation(page);
        map_to_display(crop, rot, [r.origin.x, r.origin.y, r.size.width, r.size.height])
    }

    /// The union of the page's text, in displayed coordinates; None for a page with no text.
    pub fn text_bounds(&self, i: PageIndex) -> Option<RectF> {
        let page = self.page(i).ok()?;
        // SAFETY: plain getter on a live page.
        let n = unsafe { page.numberOfCharacters() };
        if n == 0 {
            return None;
        }
        // SAFETY: the range covers exactly the page's characters.
        let sel = unsafe { page.selectionForRange(objc2_foundation::NSRange::new(0, n)) }?;
        // SAFETY: `page` is the page the selection was made on.
        let r = unsafe { sel.boundsForPage(&page) };
        if r.size.width <= 0.0 || r.size.height <= 0.0 {
            return None;
        }
        Some(Self::to_display(&page, r))
    }

    /// The page's link annotations in displayed coordinates.
    pub fn links(&self, i: PageIndex) -> Vec<quire_core::Link> {
        use objc2_pdf_kit::{PDFActionGoTo, PDFActionURL, PDFDestination};
        use quire_core::{Link, LinkTarget};
        let Ok(page) = self.page(i) else { return vec![] };
        let dest = |d: &PDFDestination| -> Option<LinkTarget> {
            // SAFETY: plain getters on a destination PDFKit returned.
            let p = unsafe { d.page() }?;
            let idx = unsafe { self.doc.indexForPage(&p) } as PageIndex;
            let pt = unsafe { d.point() };
            // PDFKit marks an unspecified coordinate with a huge value.
            let y = (pt.y.abs() < 1e6).then(|| Self::to_display(&p, NSRect::new(pt, Default::default())).y);
            let (_, h) = self.page_info(idx).map(|info| (info.width, info.height)).unwrap_or((0.0, 0.0));
            Some(LinkTarget::Page { page: idx, y: y.map(|y| y.clamp(0.0, h)) })
        };
        let url = |u: &NSURL| u.absoluteString().map(|s| LinkTarget::Url(s.to_string()));
        let mut out = Vec::new();
        // SAFETY: plain getters on the page's own annotations.
        for ann in unsafe { page.annotations() }.iter() {
            if unsafe { ann.r#type() }.is_none_or(|t| t.to_string() != "Link") {
                continue;
            }
            let target = unsafe { ann.URL() }
                .and_then(|u| url(&u))
                .or_else(|| unsafe { ann.destination() }.and_then(|d| dest(&d)))
                .or_else(|| {
                    let action = unsafe { ann.action() }?;
                    if let Ok(go) = action.clone().downcast::<PDFActionGoTo>() {
                        let d = unsafe { go.destination() };
                        return dest(&d);
                    }
                    action.downcast::<PDFActionURL>().ok().and_then(|a| unsafe { a.URL() }).and_then(|u| url(&u))
                });
            if let Some(target) = target {
                out.push(Link { rect: Self::to_display(&page, unsafe { ann.bounds() }), target });
            }
        }
        out
    }

    /// The page's text lines in reading order, in displayed coordinates.
    pub fn lines(&self, i: PageIndex) -> Vec<quire_core::TextLine> {
        let Ok(page) = self.page(i) else { return vec![] };
        // SAFETY: plain getters on a live page; the range covers exactly its characters.
        let n = unsafe { page.numberOfCharacters() };
        if n == 0 {
            return vec![];
        }
        let Some(all) = (unsafe { page.selectionForRange(objc2_foundation::NSRange::new(0, n)) }) else {
            return vec![];
        };
        unsafe { all.selectionsByLine() }
            .iter()
            .map(|line| {
                // SAFETY: plain getters on a line selection of this page.
                let range = if unsafe { line.numberOfTextRangesOnPage(&page) } > 0 {
                    unsafe { line.rangeAtIndex_onPage(0, &page) }
                } else {
                    objc2_foundation::NSRange::new(0, 0)
                };
                quire_core::TextLine {
                    rect: Self::to_display(&page, unsafe { line.boundsForPage(&page) }),
                    start: range.location as u32,
                    len: range.length as u32,
                    text: unsafe { line.string() }.map(|s| s.to_string()).unwrap_or_default(),
                }
            })
            .filter(|l| l.rect.w > 0.5 && l.rect.h > 0.5)
            .collect()
    }

    /// The box of every character on the page (displayed points), by character index;
    /// zero-sized for characters PDFKit gives no box and for line breaks, which PDFKit puts
    /// on the next line.
    pub fn char_boxes(&self, i: PageIndex) -> Vec<RectF> {
        let Ok(page) = self.page(i) else { return vec![] };
        // SAFETY: plain getters on a live page; every index is below numberOfCharacters.
        let n = unsafe { page.numberOfCharacters() };
        let (crop, rot) = Self::crop_and_rotation(&page);
        // Character indexes count UTF-16 units, as NSString does.
        let text: Vec<u16> = Self::page_text(&page).encode_utf16().collect();
        let breaks = |k: usize| text.get(k).is_some_and(|&c| c == u16::from(b'\n') || c == u16::from(b'\r'));
        (0..n)
            .map(|k| {
                let r = unsafe { page.characterBoundsAtIndex(k as isize) };
                if breaks(k) || r.size.width <= 0.0 || r.size.height <= 0.0 {
                    return RectF::default();
                }
                map_to_display(crop, rot, [r.origin.x, r.origin.y, r.size.width, r.size.height])
            })
            .collect()
    }

    /// Where raster images are drawn on the page (displayed points).
    pub fn image_rects(&self, i: PageIndex) -> Vec<RectF> {
        let Ok(page) = self.page(i) else { return vec![] };
        // SAFETY: a plain getter; the CGPDFPage lives as long as the PDFPage.
        let Some(cg) = (unsafe { page.pageRef() }) else { return vec![] };
        crate::images::image_bounds(&cg)
            .into_iter()
            .map(|(x, y, w, h)| Self::to_display(&page, CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))))
            .collect()
    }

    /// References on the page and their targets.
    pub fn refs(&self, i: PageIndex) -> Vec<quire_core::Ref> {
        let Ok(page) = self.page(i) else { return vec![] };
        let text = Self::page_text(&page);
        let links = self.links(i);
        let mut out = Vec::new();
        let mut texts: Option<Vec<String>> = None;
        for m in crate::refs::find_refs(&text) {
            let Some(rect) = Self::range_rect(&page, &text, m.range.clone()) else { continue };
            // A link annotation over the reference knows its target best.
            let linked = links.iter().find_map(|l| match l.target {
                quire_core::LinkTarget::Page { page, y } if overlaps(l.rect, rect) => Some((page, y)),
                _ => None,
            });
            let target = match linked {
                Some((p, y)) => {
                    let w = self.page_info(p).map_or(612.0, |info| info.width);
                    Some((p, RectF { x: 0.0, y: y.unwrap_or(0.0), w, h: rect.h.max(1.0) }))
                }
                None => {
                    let texts = texts.get_or_insert_with(|| {
                        (0..self.page_count())
                            .map(|p| self.page(p).map(|pg| Self::page_text(&pg)).unwrap_or_default())
                            .collect()
                    });
                    crate::refs::find_target(&m, texts, i).and_then(|(p, range)| {
                        let pg = self.page(p).ok()?;
                        Some((p, Self::range_rect(&pg, &texts[p as usize], range)?))
                    })
                }
            };
            out.push(quire_core::Ref { rect, text: text[m.range.clone()].to_string(), target });
        }
        out
    }

    fn page_text(page: &PDFPage) -> String {
        // SAFETY: a plain getter on a live page.
        unsafe { page.string() }.map(|s| s.to_string()).unwrap_or_default()
    }

    /// The displayed bounds of the characters at `bytes` of the page's `text`.
    fn range_rect(page: &PDFPage, text: &str, bytes: std::ops::Range<usize>) -> Option<RectF> {
        let start = text[..bytes.start].encode_utf16().count();
        let len = text[bytes].encode_utf16().count();
        // SAFETY: the range is inside the page's text, counted in UTF-16 units as NSString does.
        let sel = unsafe { page.selectionForRange(objc2_foundation::NSRange::new(start, len)) }?;
        let r = Self::to_display(page, unsafe { sel.boundsForPage(page) });
        (r.w > 0.0 && r.h > 0.0).then_some(r)
    }

    /// Every match of `query` in document order, as (page, displayed rect). Smart case: a
    /// query with no capitals ignores case.
    pub fn find(&self, query: &str) -> Vec<(PageIndex, RectF)> {
        if query.is_empty() {
            return vec![];
        }
        let options = Self::search_options(query);
        // SAFETY: a plain synchronous search on a live document.
        let found = unsafe { self.doc.findString_withOptions(&NSString::from_str(query), options) };
        let mut out = Vec::with_capacity(found.count());
        for sel in found.iter() {
            out.extend(self.selection_hits(&sel));
        }
        out
    }

    /// The matches of `find`, one at a time: from page `from` onward (or back), then the
    /// rest, wrapping around. Stops when `found` returns false.
    pub fn find_each(
        &self,
        query: &str,
        from: PageIndex,
        backward: bool,
        found: &mut dyn FnMut(PageIndex, RectF) -> bool,
    ) {
        if query.is_empty() {
            return;
        }
        let needle = NSString::from_str(query);
        let mut options = Self::search_options(query);
        if backward {
            options |= objc2_foundation::NSStringCompareOptions::BackwardsSearch;
        }
        // PDFKit searches from a selection: take the character just before page `from`
        // (just after it, going back). With none there, one pass covers everything.
        let start = if backward {
            (from + 1..self.page_count()).find_map(|p| self.edge_char(p, false))
        } else {
            (0..from).rev().find_map(|p| self.edge_char(p, true))
        };
        let wraps = start.is_some();
        let mut pass = |mut at: Option<Retained<PDFSelection>>, wrapped: bool| loop {
            let go_on = autoreleasepool(|_| {
                // SAFETY: a live document, a valid string and a selection of this document.
                let next = unsafe { self.doc.findString_fromSelection_withOptions(&needle, at.as_deref(), options) };
                let sel = next?;
                let hits = self.selection_hits(&sel);
                // The second pass ends where the first one began.
                let met = |&(p, _): &(PageIndex, RectF)| if backward { p <= from } else { p >= from };
                if wrapped && hits.first().is_some_and(met) {
                    return None;
                }
                at = Some(sel);
                Some(hits.into_iter().all(|(p, r)| found(p, r)))
            });
            match go_on {
                Some(true) => {}
                other => return other.is_none(),
            }
        };
        if pass(start, false) && wraps {
            pass(None, true);
        }
    }

    /// The first (or `last`) character of page `p` as a selection; None for a page without text.
    fn edge_char(&self, p: PageIndex, last: bool) -> Option<Retained<PDFSelection>> {
        let page = self.page(p).ok()?;
        // SAFETY: plain getter on a live page.
        let n = unsafe { page.numberOfCharacters() };
        let at = if last { n.checked_sub(1)? } else { 0 };
        if n == 0 {
            return None;
        }
        // SAFETY: the range is one character inside the page.
        unsafe { page.selectionForRange(objc2_foundation::NSRange::new(at, 1)) }
    }

    /// Smart case: a query with no capitals ignores case.
    fn search_options(query: &str) -> objc2_foundation::NSStringCompareOptions {
        if query.chars().any(char::is_uppercase) {
            objc2_foundation::NSStringCompareOptions::empty()
        } else {
            objc2_foundation::NSStringCompareOptions::CaseInsensitiveSearch
        }
    }

    /// A match as (page, displayed rect), one for each page it is on.
    fn selection_hits(&self, sel: &PDFSelection) -> Vec<(PageIndex, RectF)> {
        // SAFETY: plain getters on a selection PDFKit just returned.
        unsafe { sel.pages() }
            .iter()
            .map(|page| {
                let i = unsafe { self.doc.indexForPage(&page) } as PageIndex;
                (i, Self::to_display(&page, unsafe { sel.boundsForPage(&page) }))
            })
            .collect()
    }

    /// Render one tile of the displayed page as tightly packed RGBA, row 0 at the top.
    pub fn render_tile(&self, i: PageIndex, scale: f64, t: &TileRect) -> Result<Vec<u8>, PdfError> {
        let page = self.page(i)?;
        let info = self.page_info(i)?;
        let (w, h) = (t.w as usize, t.h as usize);
        if w == 0 || h == 0 {
            return Err(PdfError::Bitmap);
        }
        let mut buf = vec![0u8; w * h * 4];
        // SAFETY: kCGColorSpaceSRGB is an immutable static CFString provided by CoreGraphics.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        let bitmap_info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
        // SAFETY: `buf` holds w*h*4 bytes, matching width, height and bytes_per_row, and it
        // outlives `ctx`, which is dropped before `buf` is returned.
        let ctx =
            unsafe { CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), bitmap_info) }
                .ok_or(PdfError::Bitmap)?;
        let c = Some(&*ctx);
        CGContext::set_interpolation_quality(c, CGInterpolationQuality::High);
        CGContext::set_rgb_fill_color(c, 1.0, 1.0, 1.0, 1.0);
        CGContext::fill_rect(c, CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)));
        // CG's origin is the bitmap's bottom-left; shift so this tile's slice of the page lands in it.
        let page_h_px = info.height as f64 * scale;
        CGContext::translate_ctm(c, -(t.x as f64), -(page_h_px - (t.y + t.h) as f64));
        CGContext::scale_ctm(c, scale, scale);
        // SAFETY: `ctx` is a valid bitmap context; drawWithBox applies the crop origin and /Rotate.
        unsafe { page.drawWithBox_toContext(PDFDisplayBox::CropBox, &ctx) };
        drop(ctx);
        Ok(buf)
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        fn walk(doc: &PdfDoc, node: &PDFOutline) -> Vec<OutlineItem> {
            // SAFETY: plain getters on live outline nodes; indices are below numberOfChildren.
            (0..unsafe { node.numberOfChildren() })
                .filter_map(|k| {
                    let child = unsafe { node.childAtIndex(k) }?;
                    let title = unsafe { child.label() }.map(|s| s.to_string()).unwrap_or_default();
                    let (page, y) = unsafe { child.destination() }
                        .and_then(|d| unsafe { d.page() }.map(|p| (p, unsafe { d.point() })))
                        .map(|(p, pt)| {
                            let idx = unsafe { doc.doc.indexForPage(&p) } as PageIndex;
                            let y = PdfDoc::to_display(&p, NSRect::new(pt, Default::default())).y;
                            (Some(idx), y)
                        })
                        .unwrap_or((None, 0.0));
                    Some(OutlineItem { title, page, y, children: walk(doc, &child) })
                })
                .collect()
        }
        // SAFETY: plain getter on a live document.
        unsafe { self.doc.outlineRoot() }.map(|root| walk(self, &root)).unwrap_or_default()
    }
}

fn overlaps(a: RectF, b: RectF) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
