//! Split view: one or two panes side by side, each showing its own view.

use crate::{App, Document, Effect, RectF, View};

impl App {
    /// The views on screen, left to right.
    pub(crate) fn pane_views(&self) -> Vec<usize> {
        if self.panes.is_empty() { self.focused_index().into_iter().collect() } else { self.panes.clone() }
    }

    /// Pane `k` of `n` in window px: the page area split in two with a 1 px divider.
    pub(crate) fn pane_rect(&self, k: usize, n: usize) -> RectF {
        let (w, h) = self.page_area();
        if n < 2 {
            return RectF { x: 0.0, y: 0.0, w, h };
        }
        let half = ((w - 1.0) / 2.0).max(0.0);
        RectF { x: if k == 0 { 0.0 } else { half + 1.0 }, y: 0.0, w: half, h }
    }

    /// Where view `i`'s pane starts in the window.
    pub(crate) fn pane_origin(&self, i: usize) -> (f32, f32) {
        let panes = self.pane_views();
        let k = panes.iter().position(|&v| v == i).unwrap_or(0);
        let r = self.pane_rect(k, panes.len());
        (r.x, r.y)
    }

    /// Size every view to its pane.
    pub(crate) fn size_panes(&mut self) {
        let panes = self.pane_views();
        for (k, &i) in panes.iter().enumerate() {
            let r = self.pane_rect(k, panes.len());
            self.views[i].viewport = (r.w, r.h);
        }
    }

    /// Show `view` next to the focused pane and focus it.
    fn add_pane(&mut self, view: View) {
        let Some(i) = self.focused_index() else { return };
        self.views.push(view);
        let new = self.views.len() - 1;
        let old = self.views[i].viewport.0;
        self.panes = vec![i, new];
        self.focused = new;
        // Keep each pane's reading position while it narrows.
        for v in [i, new] {
            let anchor = self.anchor_at(v, (old / 2.0) as f64, 0.0);
            self.size_panes();
            self.refit(v);
            let w = self.views[v].viewport.0;
            self.restore(v, anchor, (w / 2.0) as f64, 0.0);
        }
    }

    /// `:split`: the same document again; `:split <path>` asks the shell for another.
    pub(crate) fn split(&mut self, path: Option<std::path::PathBuf>) -> Vec<Effect> {
        if let Some(p) = path {
            return vec![Effect::OpenSplit(p)];
        }
        let Some(i) = self.focused_index() else { return vec![] };
        if self.pane_views().len() > 1 {
            return vec![];
        }
        let v = self.views[i].clone();
        self.add_pane(v);
        vec![]
    }

    pub(crate) fn split_opened(&mut self, doc: Document) {
        let Some(i) = self.focused_index() else { return };
        if self.pane_views().len() > 1 {
            self.only();
        }
        let v = View { doc: doc.id, scroll: (0.0, 0.0), text_span: None, rotation: 0, ..self.views[i].clone() };
        let v = View { fit: self.settings.adjust_open, layout: crate::Layout::Single, ..v };
        self.docs.retain(|d| d.id != doc.id);
        self.docs.push(doc);
        self.add_pane(v);
        let new = self.focused;
        self.views[new].scroll = (0.0, 0.0);
        self.clamp(new);
    }

    /// Ctrl-w w: the other pane.
    pub(crate) fn focus_next(&mut self) {
        let panes = self.pane_views();
        if let Some(k) = panes.iter().position(|&v| v == self.focused) {
            self.focused = panes[(k + 1) % panes.len()];
            self.search = None;
            self.hints = None;
        }
    }

    /// Ctrl-w o: keep only the focused pane. Returns the documents no longer shown.
    pub(crate) fn only(&mut self) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        if self.pane_views().len() < 2 {
            return vec![];
        }
        let old_w = self.views[i].viewport.0;
        let anchor = self.anchor_at(i, (old_w / 2.0) as f64, 0.0);
        let keep = self.views[i].clone();
        let gone: Vec<crate::DocId> = self
            .views
            .iter()
            .map(|v| v.doc)
            .filter(|d| *d != keep.doc)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        self.views = vec![keep];
        self.focused = 0;
        self.panes.clear();
        self.docs.retain(|d| !gone.contains(&d.id));
        self.size_panes();
        self.refit(0);
        let w = self.views[0].viewport.0;
        self.restore(0, anchor, (w / 2.0) as f64, 0.0);
        gone.into_iter().map(Effect::CloseDoc).collect()
    }

    /// The divider between two panes.
    pub(crate) fn divider_items(&self) -> Vec<quire_ui::Item> {
        let panes = self.pane_views();
        if panes.len() < 2 {
            return vec![];
        }
        let r = self.pane_rect(0, 2);
        vec![quire_ui::Item::Rect { rect: [r.w, 0.0, 1.0, r.h], color: self.config.color("statusbar-bg") }]
    }
}
