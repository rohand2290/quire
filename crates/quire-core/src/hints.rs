//! Link hints: `f` puts a short label on every link on screen; typing a label follows it.

use quire_input::{Key, KeyPress};

use crate::layout::DocLayout;
use crate::{App, Effect, Link, LinkTarget, PageIndex};

#[derive(Clone, Debug, Default)]
pub struct Hints {
    /// Label, page and link, in reading order.
    pub labels: Vec<(String, PageIndex, Link)>,
    pub typed: String,
    /// Asked the shell for links; labels come when they arrive.
    pub waiting: bool,
    /// Labels on references (`gd`): choosing one peeks instead of following.
    pub peek: bool,
}

/// `n` labels from `chars`: single letters when they suffice, else all of one length.
pub fn labels(n: usize, chars: &[char]) -> Vec<String> {
    let k = chars.len().max(1);
    let mut len = 1;
    while k.pow(len as u32) < n {
        len += 1;
    }
    (0..n)
        .map(|mut i| {
            let mut s = vec![' '; len];
            for slot in s.iter_mut().rev() {
                *slot = chars[i % k];
                i /= k;
            }
            s.into_iter().collect()
        })
        .collect()
}

impl App {
    /// Pages of view `i` that are on screen.
    pub(crate) fn visible_pages(&self, i: usize) -> Vec<PageIndex> {
        let v = &self.views[i];
        let (top, bottom) = (v.scroll.1, v.scroll.1 + v.viewport.1 as f64);
        self.layout(i)
            .pages
            .iter()
            .enumerate()
            .filter(|(_, p)| p[1] < bottom && p[1] + p[3] > top)
            .map(|(k, _)| k as PageIndex)
            .collect()
    }

    /// `f`: label the links on screen, asking the shell for pages not read yet.
    pub(crate) fn start_hints(&mut self) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        let doc = self.views[i].doc;
        let missing: Vec<PageIndex> =
            self.visible_pages(i).into_iter().filter(|p| !self.links.contains_key(&(doc, *p))).collect();
        if !missing.is_empty() {
            self.hints = Some(Hints { waiting: true, peek: false, ..Default::default() });
            return vec![Effect::FindLinks { doc, pages: missing }];
        }
        let mut fx = vec![];
        self.show_hints(i, &mut fx);
        fx
    }

    pub(crate) fn links_arrived(
        &mut self,
        doc: crate::DocId,
        links: Vec<(PageIndex, Vec<Link>)>,
        fx: &mut Vec<Effect>,
    ) {
        for (p, l) in links {
            self.links.insert((doc, p), l);
        }
        if self.hints.as_ref().is_some_and(|h| h.waiting && !h.peek)
            && let Some(i) = self.focused_index()
            && self.visible_pages(i).iter().all(|p| self.links.contains_key(&(doc, *p)))
        {
            self.show_hints(i, fx);
        }
    }

    pub(crate) fn show_hints(&mut self, i: usize, fx: &mut Vec<Effect>) {
        let doc = self.views[i].doc;
        let peek = self.hints.as_ref().is_some_and(|h| h.peek);
        let candidates: Vec<(PageIndex, Link)> = if peek {
            self.peekable(i)
        } else {
            self.visible_pages(i)
                .into_iter()
                .flat_map(|p| self.links.get(&(doc, p)).into_iter().flatten().map(move |l| (p, l.clone())))
                .collect()
        };
        let mut found: Vec<(PageIndex, Link)> = Vec::new();
        {
            for (p, l) in &candidates {
                let (p, l) = (*p, l);
                let r = self.page_rect_to_view(i, p, l.rect);
                let v = &self.views[i];
                if r[1] + r[3] > 0.0 && r[1] < v.viewport.1 as f64 && r[0] + r[2] > 0.0 && r[0] < v.viewport.0 as f64 {
                    found.push((p, l.clone()));
                }
            }
        }
        found.sort_by(|a, b| (a.0, a.1.rect.y, a.1.rect.x).partial_cmp(&(b.0, b.1.rect.y, b.1.rect.x)).unwrap());
        if found.is_empty() {
            self.hints = None;
            let what = if peek { "no references on screen" } else { "no links on screen" };
            self.notify(what.into(), false, fx);
            return;
        }
        let chars: Vec<char> = self.config.str("hint-chars").chars().collect();
        let chars = if chars.len() < 2 { "asdfghjkl".chars().collect() } else { chars };
        let names = labels(found.len(), &chars);
        let labels = names.into_iter().zip(found).map(|(n, (p, l))| (n, p, l)).collect();
        self.hints = Some(Hints { labels, typed: String::new(), waiting: false, peek });
    }

    /// A key while hints are up: narrow by it, follow a full label, or cancel.
    pub(crate) fn hint_key(&mut self, k: KeyPress, fx: &mut Vec<Effect>) {
        let Some(h) = self.hints.as_mut() else { return };
        match k.key {
            Key::Char(c) if !k.mods.ctrl && !k.mods.cmd && !h.waiting => {
                h.typed.push(c);
                let typed = h.typed.clone();
                let matching: Vec<_> = h.labels.iter().filter(|l| l.0.starts_with(&typed)).cloned().collect();
                match matching.as_slice() {
                    [] => self.hints = None,
                    [(name, page, link)] if *name == typed => {
                        let (page, link) = (*page, link.clone());
                        let peek = h.peek;
                        self.hints = None;
                        match (peek, &link.target, self.focused_index()) {
                            (true, LinkTarget::Page { page: tp, y }, Some(i)) => {
                                self.open_peek(i, (page, link.rect), *tp, y.unwrap_or(0.0), false)
                            }
                            _ => self.follow(link, fx),
                        }
                    }
                    _ => {}
                }
            }
            Key::Backspace if !h.typed.is_empty() => {
                h.typed.pop();
            }
            _ => self.hints = None,
        }
    }

    /// Go where a link points: a jump inside the document, or the browser for a URL.
    pub(crate) fn follow(&mut self, link: Link, fx: &mut Vec<Effect>) {
        let Some(i) = self.focused_index() else { return };
        match link.target {
            LinkTarget::Url(u) => fx.push(Effect::OpenUrl(u)),
            LinkTarget::Page { page, y } => {
                self.push_jump(i);
                let r = self.page_rect_to_doc(i, page, crate::RectF { x: 0.0, y: y.unwrap_or(0.0), w: 0.0, h: 0.0 });
                self.views[i].scroll.1 = r[1];
                self.clamp(i);
            }
        }
    }

    /// A rect in displayed page points to document space (logical px), `[x, y, w, h]`.
    pub(crate) fn page_rect_to_doc(&self, i: usize, page: PageIndex, r: crate::RectF) -> [f64; 4] {
        self.page_rect_in(&self.layout(i), i, page, r)
    }

    /// `page_rect_to_doc` with view `i`'s layout already built: building it takes time in
    /// proportion to the page count, so callers with many rects do it once.
    pub(crate) fn page_rect_in(&self, l: &DocLayout, i: usize, page: PageIndex, r: crate::RectF) -> [f64; 4] {
        let v = &self.views[i];
        let (Some(p), Some(info)) =
            (l.pages.get(page as usize), self.doc(v.doc).and_then(|d| d.pages.get(page as usize)))
        else {
            return [0.0; 4];
        };
        let r = crate::tiles::rotate_rect(r, (info.width, info.height), v.rotation);
        let z = v.zoom as f64;
        [p[0] + r.x as f64 * z, p[1] + r.y as f64 * z, r.w as f64 * z, r.h as f64 * z]
    }

    /// The same in window space.
    pub(crate) fn page_rect_to_view(&self, i: usize, page: PageIndex, r: crate::RectF) -> [f64; 4] {
        let [x, y, w, h] = self.page_rect_to_doc(i, page, r);
        let (sx, sy) = self.views[i].scroll;
        [x - sx, y - sy, w, h]
    }

    /// Hint labels: a box at each matching link's top-left corner.
    pub(crate) fn hint_items(&self) -> Vec<quire_ui::Item> {
        let (Some(i), Some(h)) = (self.focused_index(), &self.hints) else { return vec![] };
        let lh = self.line_height();
        let bg = self.config.color("highlight-color");
        let fg = self.config.color("highlight-fg");
        let mut out = Vec::new();
        for (name, page, link) in h.labels.iter().filter(|l| l.0.starts_with(&h.typed)) {
            let [x, y, _, _] = self.page_rect_to_view(i, *page, link.rect);
            let (ox, oy) = self.pane_origin(i);
            let (x, y) = (x as f32 + ox, y as f32 + oy);
            let w = name.chars().count() as f32 * lh * 0.4 + 6.0;
            out.push(quire_ui::Item::Rect { rect: [x, y, w, lh], color: [bg[0], bg[1], bg[2], 1.0] });
            out.push(quire_ui::Item::Text {
                x: x + 3.0,
                y,
                h: lh,
                text: name.clone(),
                color: fg,
                align: quire_ui::Align::Left,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::labels;

    #[test]
    fn labels_are_single_letters_until_they_run_out() {
        let c: Vec<char> = "asd".chars().collect();
        assert_eq!(labels(3, &c), vec!["a", "s", "d"]);
        assert_eq!(labels(4, &c), vec!["aa", "as", "ad", "sa"]);
        assert_eq!(labels(10, &c).last().unwrap().len(), 3);
    }
}
