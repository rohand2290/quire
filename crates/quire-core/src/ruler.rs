//! The reading ruler: one text line stays bright, the rest of the pane is dimmed, and the
//! scroll keys step through lines.

use crate::{App, DocId, Effect, PageIndex, TextLine};

#[derive(Clone, Debug)]
pub struct Ruler {
    pub doc: DocId,
    pub page: PageIndex,
    pub line: usize,
    /// Waiting for this page's lines: true to land on its first line, false on its last.
    pub waiting: Option<(PageIndex, Option<bool>)>,
}

impl App {
    /// `gr`: start the ruler on the first line in view, or end it.
    pub(crate) fn toggle_ruler(&mut self) -> Vec<Effect> {
        if self.ruler.take().is_some() {
            return vec![];
        }
        let Some(i) = self.focused_index() else { return vec![] };
        let doc = self.views[i].doc;
        let page = self.current_page(i) as PageIndex;
        self.ruler = Some(Ruler { doc, page, line: 0, waiting: Some((page, None)) });
        let mut fx = vec![];
        if self.lines.contains_key(&(doc, page)) {
            self.ruler_arrived(doc, page, &mut fx);
        } else {
            fx.push(Effect::FindLines { doc, page });
        }
        fx
    }

    pub(crate) fn lines_arrived(&mut self, doc: DocId, page: PageIndex, lines: Vec<TextLine>, fx: &mut Vec<Effect>) {
        self.lines.insert((doc, page), lines);
        self.lines_requested.remove(&(doc, page));
        self.ruler_arrived(doc, page, fx);
    }

    /// Lines for `page` are known: finish what the ruler was waiting for.
    fn ruler_arrived(&mut self, doc: DocId, page: PageIndex, fx: &mut Vec<Effect>) {
        let Some(r) = &self.ruler else { return };
        let Some((want, first)) = r.waiting.filter(|w| r.doc == doc && w.0 == page) else { return };
        let Some(i) = self.focused_index() else { return };
        let lines = self.lines.get(&(doc, want)).cloned().unwrap_or_default();
        if lines.is_empty() {
            if first.is_none() {
                self.ruler = None;
                self.notify("no text lines on this page".into(), false, fx);
            } else if let Some(r) = &mut self.ruler {
                r.waiting = None;
            }
            return;
        }
        let line = match first {
            Some(true) => 0,
            Some(false) => lines.len() - 1,
            None => {
                // The first line at or below the top of the view.
                let top = self.views[i].scroll.1;
                (0..lines.len()).find(|&k| self.page_rect_to_doc(i, want, lines[k].rect)[1] >= top - 0.5).unwrap_or(0)
            }
        };
        self.ruler = Some(Ruler { doc, page: want, line, waiting: None });
        self.anchor_visual();
        self.ruler_into_view(i);
    }

    /// Step the ruler `delta` lines, crossing pages (and asking for their lines) as needed.
    pub(crate) fn ruler_step(&mut self, delta: i64) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        let pages = self.doc(self.views[i].doc).map_or(0, |d| d.pages.len()) as PageIndex;
        for _ in 0..delta.unsigned_abs() {
            let Some(r) = self.ruler.clone() else { break };
            if r.waiting.is_some() {
                break;
            }
            let n = self.lines.get(&(r.doc, r.page)).map_or(0, Vec::len);
            let (page, first) = if delta > 0 && r.line + 1 < n {
                self.ruler.as_mut().unwrap().line += 1;
                continue;
            } else if delta < 0 && r.line > 0 {
                self.ruler.as_mut().unwrap().line -= 1;
                continue;
            } else if delta > 0 && r.page + 1 < pages {
                (r.page + 1, true)
            } else if delta < 0 && r.page > 0 {
                (r.page - 1, false)
            } else {
                break;
            };
            self.ruler.as_mut().unwrap().waiting = Some((page, Some(first)));
            if self.lines.contains_key(&(r.doc, page)) {
                let mut fx = vec![];
                self.ruler_arrived(r.doc, page, &mut fx);
            } else {
                return vec![Effect::FindLines { doc: r.doc, page }];
            }
        }
        self.ruler_into_view(i);
        vec![]
    }

    /// The ruler's line in document space.
    fn ruler_line(&self, i: usize) -> Option<[f64; 4]> {
        let r = self.ruler.as_ref().filter(|r| r.waiting.is_none() && r.doc == self.views[i].doc)?;
        let line = self.lines.get(&(r.doc, r.page))?.get(r.line)?.rect;
        Some(self.page_rect_to_doc(i, r.page, line))
    }

    /// Scroll so the ruler's line is in view, a third of the way down when it was not.
    fn ruler_into_view(&mut self, i: usize) {
        let Some([_, y, _, h]) = self.ruler_line(i) else { return };
        let (sy, vh) = (self.views[i].scroll.1, self.views[i].viewport.1 as f64);
        if y < sy || y + h > sy + vh {
            self.views[i].scroll.1 = y - vh / 3.0;
            self.clamp(i);
        }
    }

    /// The dimmed pane above and below the line, and a tint on the line.
    pub(crate) fn ruler_items(&self) -> Vec<quire_ui::Item> {
        let Some(i) = self.focused_index() else { return vec![] };
        let Some([x, y, w, h]) = self.ruler_line(i) else { return vec![] };
        let (sx, sy) = self.views[i].scroll;
        let panes = self.pane_views();
        let k = panes.iter().position(|&v| v == i).unwrap_or(0);
        let p = self.pane_rect(k, panes.len());
        let pad = 2.0;
        let top = (p.y + (y - sy) as f32 - pad).clamp(p.y, p.y + p.h);
        let bottom = (p.y + (y + h - sy) as f32 + pad).clamp(p.y, p.y + p.h);
        let dim = [0.0, 0.0, 0.0, self.config.float("ruler-dim") as f32];
        vec![
            quire_ui::Item::Rect { rect: [p.x, p.y, p.w, top - p.y], color: dim },
            quire_ui::Item::Rect { rect: [p.x, bottom, p.w, p.y + p.h - bottom], color: dim },
            quire_ui::Item::Rect {
                rect: [p.x + (x - sx) as f32 - pad, top, w as f32 + 2.0 * pad, bottom - top],
                color: self.config.color("ruler-color"),
            },
        ]
    }
}
