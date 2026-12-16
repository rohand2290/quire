//! Search: the query goes to the shell, matches come back as page rects, and the core moves
//! between them and draws them.

use crate::layout::DocLayout;
use crate::{App, DocId, Effect, PageIndex, RectF};

#[derive(Clone, Debug)]
pub struct Search {
    pub doc: DocId,
    pub query: String,
    /// `?`: the first match is the one before the view, and `n` goes backward.
    pub backward: bool,
    pub hits: Vec<(PageIndex, RectF)>,
    pub current: Option<usize>,
    /// The page the shell started reading at.
    pub from: PageIndex,
    /// Every match has arrived.
    pub done: bool,
}

impl App {
    /// `/query` or `?query` from the inputbar.
    pub(crate) fn start_search(&mut self, query: &str, backward: bool) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        if query.is_empty() {
            return vec![];
        }
        let doc = self.views[i].doc;
        let from = self.current_page(i) as PageIndex;
        self.search =
            Some(Search { doc, query: query.into(), backward, hits: vec![], current: None, from, done: false });
        vec![Effect::Search { doc, query: query.into() }]
    }

    /// Where the shell starts reading for the search just asked for: the page at the top
    /// of the view, and whether to go backward.
    pub fn search_start(&self) -> (PageIndex, bool) {
        self.search.as_ref().map_or((0, false), |s| (s.from, s.backward))
    }

    /// Matches from the shell; `done` with the last of them.
    pub(crate) fn search_batch(
        &mut self,
        doc: DocId,
        query: &str,
        hits: Vec<(PageIndex, RectF)>,
        done: bool,
        fx: &mut Vec<Effect>,
    ) {
        let Some(i) = self.focused_index() else { return };
        let Some(s) = self.search.as_mut().filter(|s| s.doc == doc && s.query == query && !s.done) else { return };
        // Keep the matches in document order. A backward search meets a page's last match
        // first, so each new one goes in front of its page's others.
        for hit in hits {
            let backward = s.backward;
            let k = s.hits.partition_point(|h| h.0 < hit.0 || (!backward && h.0 == hit.0));
            s.hits.insert(k, hit);
            if let Some(c) = s.current.as_mut().filter(|c| **c >= k) {
                *c += 1;
            }
        }
        s.done = done;
        if s.hits.is_empty() {
            if done {
                self.search = None;
                self.notify_error(format!("pattern not found: {query}"), fx);
            }
            return;
        }
        if s.current.is_none()
            && let Some(first) = self.first_hit(i)
        {
            self.go_hit(i, first);
        }
    }

    /// The match a new search goes to: the first after the top of the view (the last before
    /// it for `?`), wrapping around only once every match is in.
    fn first_hit(&self, i: usize) -> Option<usize> {
        let s = self.search.as_ref()?;
        let top = self.views[i].scroll.1 - 0.5;
        let page = self.current_page(i) as PageIndex;
        let l = self.layout(i);
        let y = |h: usize| self.hit_in(&l, i, h)[1];
        // Skip pages that cannot qualify. Two-page rows share a top, hence `page + 1`.
        if s.backward {
            let end = s.hits.partition_point(|h| h.0 <= page + 1);
            (0..end).rev().find(|&h| y(h) < top).or(s.done.then(|| s.hits.len() - 1))
        } else {
            let start = s.hits.partition_point(|h| h.0 < page);
            (start..s.hits.len()).find(|&h| y(h) >= top).or(s.done.then_some(0))
        }
    }

    /// `n` (`forward`) and `N`: the next match in the search's direction, or against it.
    pub(crate) fn step_search(&mut self, forward: bool, count: u32) -> Result<Vec<Effect>, String> {
        let Some(i) = self.focused_index() else { return Ok(vec![]) };
        let Some(s) = self.search.as_ref() else {
            return Err("no search: type /pattern first".into());
        };
        let n = s.hits.len() as i64;
        let step = if forward != s.backward { 1 } else { -1 } * count.max(1) as i64;
        let raw = s.current.unwrap_or(0) as i64 + step;
        // Until every match is in, there is no end to wrap around from.
        if !s.done && (s.current.is_none() || raw < 0 || raw >= n) {
            let mut fx = vec![];
            self.notify("still searching".into(), false, &mut fx);
            return Ok(fx);
        }
        let next = raw.rem_euclid(n) as usize;
        self.go_hit(i, next);
        let mut fx = vec![];
        if raw >= n {
            self.notify_level("search hit bottom, continuing at top".into(), crate::Level::Warning, &mut fx);
        } else if raw < 0 {
            self.notify_level("search hit top, continuing at bottom".into(), crate::Level::Warning, &mut fx);
        }
        Ok(fx)
    }

    /// Match `h`'s rect in document space (logical px), `[x, y, w, h]`.
    fn hit_in(&self, l: &DocLayout, i: usize, h: usize) -> [f64; 4] {
        let Some(s) = &self.search else { return [0.0; 4] };
        let (page, r) = s.hits[h];
        self.page_rect_in(l, i, page, r)
    }

    /// Make match `h` current and bring it into view (a jump), near the top but keeping its
    /// page the current one when it can.
    fn go_hit(&mut self, i: usize, h: usize) {
        self.push_jump(i);
        if let Some(s) = &mut self.search {
            s.current = Some(h);
        }
        let l = self.layout(i);
        let [x, y, w, hh] = self.hit_in(&l, i, h);
        let (vw, vh) = (self.views[i].viewport.0 as f64, self.views[i].viewport.1 as f64);
        let (sx, sy) = self.views[i].scroll;
        if y < sy || y + hh > sy + vh {
            let page = self.search.as_ref().map_or(0, |s| s.hits[h].0 as usize);
            let page_top = l.pages.get(page).map_or(0.0, |p| p[1]);
            self.views[i].scroll.1 = (y - vh / 8.0).max(page_top.min(y));
        }
        if x < sx || x + w > sx + vw {
            self.views[i].scroll.0 = x - vw / 3.0;
        }
        self.clamp(i);
    }

    /// Highlight rects for the matches on screen, in window px; the current one in the
    /// active color.
    pub(crate) fn search_items(&self) -> Vec<quire_ui::Item> {
        let (Some(i), Some(s)) = (self.focused_index(), &self.search) else { return vec![] };
        if s.doc != self.views[i].doc {
            return vec![];
        }
        let (sx, sy) = self.views[i].scroll;
        let (vw, vh) = (self.views[i].viewport.0 as f64, self.views[i].viewport.1 as f64);
        let (ox, oy) = self.pane_origin(i);
        let normal = self.config.color("highlight-color");
        let active = self.config.color("highlight-active-color");
        // Only the matches on pages in view: they are in page order.
        let pages = self.visible_pages(i);
        let (Some(&top), Some(&bottom)) = (pages.first(), pages.last()) else { return vec![] };
        let start = s.hits.partition_point(|h| h.0 < top);
        let end = s.hits.partition_point(|h| h.0 <= bottom);
        let l = self.layout(i);
        (start..end)
            .filter_map(|h| {
                let [x, y, w, hh] = self.hit_in(&l, i, h);
                let (x, y) = (x - sx, y - sy);
                if x + w < 0.0 || y + hh < 0.0 || x > vw || y > vh {
                    return None;
                }
                let color = if s.current == Some(h) { active } else { normal };
                Some(quire_ui::Item::Rect { rect: [x as f32 + ox, y as f32 + oy, w as f32, hh as f32], color })
            })
            .collect()
    }

    /// `2/17` while a search has matches; `2/17+` while more may come.
    pub(crate) fn search_count(&self) -> Option<String> {
        let s = self.search.as_ref().filter(|s| !s.hits.is_empty())?;
        let more = if s.done { "" } else { "+" };
        Some(format!("{}/{}{more}", s.current.map_or(0, |c| c + 1), s.hits.len()))
    }
}
