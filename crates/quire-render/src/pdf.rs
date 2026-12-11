//! The real renderer: PDFKit through `quire-pdf`. One per worker thread.

use std::collections::HashMap;
use std::path::Path;

use quire_core::tiles::tile_rect;
use quire_core::{DocId, PageInfo, TileKey};
use quire_pdf::{PdfDoc, TileRect};

use crate::{Renderer, Tile};

#[derive(Default)]
pub struct PdfRenderer {
    docs: HashMap<DocId, (PdfDoc, HashMap<u32, PageInfo>)>,
}

impl Renderer for PdfRenderer {
    fn open(&mut self, doc: DocId, path: &Path) -> Result<(), String> {
        let pd = objc2::rc::autoreleasepool(|_| PdfDoc::open(path)).map_err(|e| e.to_string())?;
        self.docs.insert(doc, (pd, HashMap::new()));
        Ok(())
    }

    fn close(&mut self, doc: DocId) {
        self.docs.remove(&doc);
    }

    fn render(&mut self, key: TileKey) -> Result<Tile, String> {
        let (pd, infos) = self
            .docs
            .get_mut(&key.doc)
            .ok_or_else(|| format!("document {} is not open", key.doc))?;
        // Every PDFKit call inside a pool: workers have no run loop to drain autoreleased objects.
        objc2::rc::autoreleasepool(|_| {
            let info = match infos.get(&key.page) {
                Some(i) => i.clone(),
                None => {
                    let i = pd.page_info(key.page).map_err(|e| e.to_string())?;
                    infos.insert(key.page, i.clone());
                    i
                }
            };
            let (x, y, w, h) = tile_rect((info.width, info.height), &key);
            if w == 0 || h == 0 {
                return Err(format!("tile {key:?} is outside the page"));
            }
            let rgba = pd
                .render_tile(
                    key.page,
                    key.scale_milli as f64 / 1000.0,
                    &TileRect { x, y, w, h },
                )
                .map_err(|e| e.to_string())?;
            Ok(Tile { key, w, h, rgba })
        })
    }
}
