//! Reference peek: the target of a citation, figure, equation or theorem reference shown
//! in a floating box over the page, drawn by a hidden view kept after the real ones.

use crate::{App, DocId, Effect, PageIndex, RectF, Ref};

#[derive(Clone, Copy, Debug)]
pub struct Peek {
    /// Index of the box's view: always the last one.
    pub view: usize,
    /// The box in window px.
    pub rect: RectF,
    /// Where the target is: page and the middle of its line (displayed points).
    pub page: PageIndex,
    pub y: f32,
    /// The reference being peeked, to keep the box while the pointer stays on it.
    pub from: (PageIndex, RectF),
    pub hover: bool,
}

const MARGIN: f32 = 16.0;
const BORDER: f32 = 2.0;

impl App {
    /// Refs of the focused view's visible pages, or the pages still to read.
    fn visible_refs(&self, i: usize) -> Result<Vec<(PageIndex, Ref)>, Vec<PageIndex>> {
        let doc = self.views[i].doc;
        let pages = self.visible_pages(i);
        let missing: Vec<PageIndex> = pages.iter().copied().filter(|p| !self.refs.contains_key(&(doc, *p))).collect();
        if !missing.is_empty() {
            return Err(missing);
        }
        Ok(pages.iter().flat_map(|&p| self.refs[&(doc, p)].iter().map(move |r| (p, r.clone()))).collect())
    }

    /// Ask for refs of `pages` not asked for yet.
    fn want_refs(&mut self, doc: DocId, pages: Vec<PageIndex>) -> Vec<Effect> {
        let pages: Vec<PageIndex> = pages.into_iter().filter(|p| self.refs_requested.insert((doc, *p))).collect();
        if pages.is_empty() { vec![] } else { vec![Effect::FindRefs { doc, pages }] }
    }

    /// `gd`: label the references on screen; choosing one peeks at it.
    pub(crate) fn start_peek_hints(&mut self) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        self.close_peek();
        match self.visible_refs(i) {
            Err(missing) => {
                self.hints = Some(crate::hints::Hints { waiting: true, peek: true, ..Default::default() });
                let doc = self.views[i].doc;
                self.want_refs(doc, missing)
            }
            Ok(_) => {
                self.hints = Some(crate::hints::Hints { peek: true, ..Default::default() });
                let mut fx = vec![];
                self.show_hints(i, &mut fx);
                fx
            }
        }
    }

    /// The references with targets on screen, as links to label.
    pub(crate) fn peekable(&self, i: usize) -> Vec<(PageIndex, crate::Link)> {
        self.visible_refs(i)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(p, r)| {
                let (page, t) = r.target?;
                let target = crate::LinkTarget::Page { page, y: Some(t.y + t.h / 2.0) };
                Some((p, crate::Link { rect: r.rect, target }))
            })
            .collect()
    }

    pub(crate) fn refs_arrived(&mut self, doc: DocId, refs: Vec<(PageIndex, Vec<Ref>)>, fx: &mut Vec<Effect>) {
        for (p, r) in refs {
            self.refs.insert((doc, p), r);
            self.refs_requested.remove(&(doc, p));
        }
        let Some(i) = self.focused_index() else { return };
        if self.visible_refs(i).is_err() {
            return;
        }
        if self.hints.as_ref().is_some_and(|h| h.waiting && h.peek) {
            self.show_hints(i, fx);
        }
        if let Some(at) = self.hover_at.take() {
            fx.extend(self.hover(at, true));
        }
    }

    /// The pointer moved: with Cmd, peek at the reference under it.
    pub(crate) fn hover(&mut self, at: (f32, f32), cmd: bool) -> Vec<Effect> {
        let hovering = self.peek.is_some_and(|p| p.hover);
        if !cmd {
            self.hover_at = None;
            if hovering {
                self.close_peek();
            }
            return vec![];
        }
        let Some(i) = self.focused_index() else { return vec![] };
        let (ox, oy) = self.pane_origin(i);
        let (x, y) = ((at.0 - ox) as f64, (at.1 - oy) as f64);
        let refs = match self.visible_refs(i) {
            Ok(r) => r,
            Err(missing) => {
                self.hover_at = Some(at);
                let doc = self.views[i].doc;
                return self.want_refs(doc, missing);
            }
        };
        let under = refs.into_iter().find(|(p, r)| {
            let [rx, ry, rw, rh] = self.page_rect_to_view(i, *p, r.rect);
            r.target.is_some() && x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
        });
        match under {
            Some((p, r)) if self.peek.is_some_and(|k| k.from == (p, r.rect)) => {}
            Some((p, r)) => {
                let (tp, t) = r.target.unwrap();
                self.close_peek();
                self.open_peek(i, (p, r.rect), tp, t.y + t.h / 2.0, true);
            }
            None if hovering => self.close_peek(),
            None => {}
        }
        vec![]
    }

    /// Show page `page` around `y` in a box next to the reference at `from`.
    pub(crate) fn open_peek(&mut self, i: usize, from: (PageIndex, RectF), page: PageIndex, y: f32, hover: bool) {
        self.close_peek();
        let panes = self.pane_views();
        let k = panes.iter().position(|&v| v == i).unwrap_or(0);
        let pane = self.pane_rect(k, panes.len());
        let [_, ry, _, rh] = self.page_rect_to_view(i, from.0, from.1);
        let (ry, rh) = (ry as f32 + pane.y, rh as f32);
        let w = (pane.w - 2.0 * MARGIN).max(50.0);
        let h = (pane.h * 0.4).max(150.0).min(pane.h - 2.0 * MARGIN);
        let below = ry + rh + MARGIN / 2.0;
        let above = ry - MARGIN / 2.0 - h;
        let by = if below + h <= pane.y + pane.h - BORDER {
            below
        } else if above >= pane.y + BORDER {
            above
        } else {
            pane.y + pane.h - BORDER - h
        };
        let rect = RectF { x: pane.x + MARGIN, y: by, w, h };
        let mut view = self.views[i].clone();
        view.viewport = (w, h);
        let target = self.page_rect_to_doc(i, page, RectF { x: 0.0, y, w: 0.0, h: 0.0 });
        view.scroll = (self.views[i].scroll.0 + MARGIN as f64, target[1] - h as f64 / 2.0);
        self.views.push(view);
        self.peek = Some(Peek { view: self.views.len() - 1, rect, page, y, from, hover });
    }

    pub(crate) fn close_peek(&mut self) {
        if let Some(p) = self.peek.take() {
            self.views.truncate(p.view);
        }
    }

    /// A key with the box open: Enter goes to the target; anything else closes it.
    pub(crate) fn peek_key(&mut self, k: quire_input::KeyPress) {
        let Some(p) = self.peek else { return };
        self.close_peek();
        if k.key != quire_input::Key::Enter {
            return;
        }
        let Some(i) = self.focused_index() else { return };
        self.push_jump(i);
        let r = self.page_rect_to_doc(i, p.page, RectF { x: 0.0, y: p.y, w: 0.0, h: 0.0 });
        let top = self.layout(i).pages.get(p.page as usize).map_or(0.0, |pg| pg[1]);
        self.views[i].scroll.1 = (r[1] - self.views[i].viewport.1 as f64 / 8.0).max(top);
        self.clamp(i);
    }

    /// The box's pages, placed and clipped to it.
    pub(crate) fn peek_quads(&self) -> Vec<crate::PageQuad> {
        let Some(p) = self.peek else { return vec![] };
        self.plan_view(p.view)
            .1
            .into_iter()
            .map(|mut q| {
                q.rect.x += p.rect.x;
                q.rect.y += p.rect.y;
                q.clip = p.rect;
                q
            })
            .collect()
    }

    pub(crate) fn peek_tiles(&self) -> Vec<crate::TileKey> {
        self.peek.map(|p| self.plan_view(p.view).0).unwrap_or_default()
    }

    /// A frame around the box.
    pub(crate) fn peek_items(&self) -> Vec<quire_ui::Item> {
        let Some(p) = self.peek else { return vec![] };
        let c = self.config.color("highlight-active-color");
        let c = [c[0], c[1], c[2], 1.0];
        let RectF { x, y, w, h } = p.rect;
        let b = BORDER;
        [[x - b, y - b, w + 2.0 * b, b], [x - b, y + h, w + 2.0 * b, b], [x - b, y, b, h], [x + w, y, b, h]]
            .into_iter()
            .map(|rect| quire_ui::Item::Rect { rect, color: c })
            .collect()
    }
}
