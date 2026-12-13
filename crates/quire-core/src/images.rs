//! Image-preserving recolor (opt-in; photos recolor with the page by default): while
//! recoloring with `recolor-images false`, the shell reports
//! where raster images sit on each page and those areas are drawn in their true colors.

use crate::{App, Effect, PageIndex, RectF};

impl App {
    /// Photos keep their true colors while recoloring with `recolor-images false`, and,
    /// without recolor, in a see-through window, where they stay solid while paper does not.
    fn keeping_images(&self) -> bool {
        if self.config.bool("recolor") {
            !self.config.bool("recolor-images")
        } else {
            self.config.float("window-opacity") < 1.0
        }
    }

    /// Ask for the image areas of the pages on screen not known or asked for yet.
    pub(crate) fn want_images(&mut self) -> Vec<Effect> {
        if !self.keeping_images() {
            return vec![];
        }
        let mut views = self.pane_views();
        views.extend(self.peek.map(|p| p.view));
        let mut fx = vec![];
        for i in views {
            let doc = self.views[i].doc;
            let pages: Vec<PageIndex> = self
                .visible_pages(i)
                .into_iter()
                .filter(|p| !self.images.contains_key(&(doc, *p)) && self.images_requested.insert((doc, *p)))
                .collect();
            if !pages.is_empty() {
                fx.push(Effect::FindImages { doc, pages });
            }
        }
        fx
    }

    /// Page `page`'s image areas in view `i`, relative to the page's top-left corner on
    /// screen at `origin` (view px).
    pub(crate) fn keep_areas(&self, i: usize, page: PageIndex, origin: (f64, f64)) -> Vec<RectF> {
        if !self.keeping_images() {
            return vec![];
        }
        let doc = self.views[i].doc;
        self.images
            .get(&(doc, page))
            .into_iter()
            .flatten()
            .map(|r| {
                let [x, y, w, h] = self.page_rect_to_view(i, page, *r);
                RectF { x: (x - origin.0) as f32, y: (y - origin.1) as f32, w: w as f32, h: h as f32 }
            })
            .collect()
    }
}
