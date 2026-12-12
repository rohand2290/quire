//! PDFKit wrapper: the only crate with unsafe PDFKit calls. Returns plain Rust types.
//!
//! `PdfDoc` is `!Send` on purpose: each thread that needs PDFKit opens its own copy.

mod coords;
pub use coords::{map_from_display, map_to_display};

#[cfg(target_os = "macos")]
mod doc;
#[cfg(target_os = "macos")]
mod images;
pub mod refs;
#[cfg(target_os = "macos")]
pub use doc::{PdfDoc, PdfError, TileRect};
