use std::path::{Path, PathBuf};

use quire_core::{OutlineItem, PageIndex, PageInfo};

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

pub struct PdfDoc {
    _path: PathBuf,
}

impl PdfDoc {
    pub fn open(path: &Path) -> Result<Self, PdfError> {
        Err(PdfError::Open(path.into()))
    }
    pub fn page_count(&self) -> u32 {
        0
    }
    pub fn page_info(&self, i: PageIndex) -> Result<PageInfo, PdfError> {
        Err(PdfError::Page(i))
    }
    pub fn render_tile(&self, i: PageIndex, _scale: f64, _t: &TileRect) -> Result<Vec<u8>, PdfError> {
        Err(PdfError::Page(i))
    }
    pub fn outline(&self) -> Vec<OutlineItem> {
        Vec::new()
    }
}
