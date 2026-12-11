//! Pure Rust state for Quire. No objc2, wgpu or PDFKit: builds and tests on any OS.
//!
//! M0 holds only the plain data types shared with the PDF backend. The state machine
//! (`App`, `Event`, `Effect`) arrives in M1.

pub type PageIndex = u32;
pub type DocId = u32;

/// Rect in PDF points, origin top-left of the page as displayed (after rotation).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageInfo {
    pub width: f32,
    pub height: f32,
    pub rotation: u16,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<PageIndex>,
    pub y: f32,
    pub children: Vec<OutlineItem>,
}

pub mod layout;
