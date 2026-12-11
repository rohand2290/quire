//! The real renderer: PDFKit through `quire-pdf`. One per worker thread.

use std::collections::HashMap;
use std::path::Path;

use quire_core::{DocId, PageInfo, TileKey};
use quire_pdf::PdfDoc;

use crate::{Renderer, Tile};

#[derive(Default)]
pub struct PdfRenderer {
    docs: HashMap<DocId, (PdfDoc, HashMap<u32, PageInfo>)>,
}

impl Renderer for PdfRenderer {
    fn open(&mut self, doc: DocId, path: &Path) -> Result<(), String> {
        let _ = (doc, path);
        Err("not implemented".into())
    }

    fn close(&mut self, doc: DocId) {
        self.docs.remove(&doc);
    }

    fn render(&mut self, key: TileKey) -> Result<Tile, String> {
        Err(format!("not implemented: {key:?}"))
    }
}
