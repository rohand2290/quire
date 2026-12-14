//! One NSWindow per document, with a CanvasView as its content.

use std::path::Path;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSScreen, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL};
use quire_core::{Document, PageInfo};
use quire_pdf::PdfDoc;

use crate::canvas::CanvasView;
use crate::shell;

/// Every page size (fast: no rendering). PDFKit is let go after; the render workers open
/// their own copies.
pub fn read_pages(path: &Path) -> Result<Vec<PageInfo>, String> {
    let doc = PdfDoc::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.page_count() == 0 {
        return Err(format!("{}: document has no pages", path.display()));
    }
    (0..doc.page_count())
        .map(|i| doc.page_info(i))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub type DocumentWindow = (Retained<NSWindow>, Retained<CanvasView>);

/// None when the file is locked and the user cancels the password prompt.
pub fn make_document_window(mtm: MainThreadMarker, path: &Path) -> Result<Option<DocumentWindow>, String> {
    if !crate::password::unlock_if_locked(mtm, path)? {
        return Ok(None);
    }
    let pages = read_pages(path)?;
    log::debug!("pdf read ({} pages) at {:.0} ms", pages.len(), crate::since_start_ms());
    let first = pages[0].clone();

    // Size the window to the first page's aspect ratio, 90 % of the screen height at most.
    let visible = NSScreen::mainScreen(mtm)
        .map(|s| s.visibleFrame())
        .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1440.0, 900.0)));
    let h = (visible.size.height * 0.9).min(1100.0);
    let w = (h * first.width as f64 / first.height as f64).min(visible.size.width * 0.9);
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h));

    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    // SAFETY: standard initializer; the window is retained by the app delegate, so it must
    // not also release itself on close.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: the delegate keeps a Retained<NSWindow>, so AppKit must not also release it on close.
    unsafe { window.setReleasedWhenClosed(false) };

    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    window.setTitle(&NSString::from_str(&name));
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    window.setRepresentedURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&abs.to_string_lossy()))));

    let abs_path = abs.clone();
    let id = shell::with(|s| s.open_doc(abs_path.clone()));
    let canvas = CanvasView::new(mtm, frame, Document { id, path: abs_path, pages });
    window.setContentView(Some(&canvas));
    window.makeFirstResponder(Some(&canvas));
    window.center();
    window.makeKeyAndOrderFront(None);
    Ok(Some((window, canvas)))
}
