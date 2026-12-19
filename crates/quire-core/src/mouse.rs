//! The mouse: drag to select characters, double-click for a word, triple-click for a line,
//! Shift-click to extend; a click on a link follows it.

use std::ops::Range;

use crate::{App, DocId, Effect, Highlight, PageIndex, RectF, TextLine};

/// How far (window px) the pointer may move before a click counts as a drag.
const DRAG_SLOP: f32 = 3.0;

/// What a selection grows by: characters (drag), words (double-click) or lines (triple-click).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Char,
    Word,
    Line,
}

/// A selection made with the mouse: both ends are points on pages (displayed points), turned
/// into character positions once the pages' lines and character boxes are known.
#[derive(Clone, Debug)]
pub struct MouseSel {
    pub doc: DocId,
    pub anchor: (PageIndex, (f32, f32)),
    pub head: (PageIndex, (f32, f32)),
    pub unit: Unit,
    /// Where the button went down (window px), and whether it is still down.
    pub down: (f32, f32),
    pub pressed: bool,
    /// The pointer moved past `DRAG_SLOP` since the button went down.
    pub dragged: bool,
    /// The button went down with Shift: extending, never following a link.
    pub shift: bool,
}

/// A position between two characters of a page: the line it is on and the index of the
/// character after it.
type Caret = (usize, u32);

impl App {
    /// The button went down: start a selection, or extend one with Shift.
    pub(crate) fn mouse_down(&mut self, at: (f32, f32), clicks: u32, shift: bool) -> Vec<Effect> {
        self.hints = None;
        self.visual = None;
        let Some(i) = self.pane_at(at) else { return vec![] };
        if i != self.focused {
            self.focused = i;
            self.search = None;
        }
        let Some((page, pt)) = self.page_point(i, at) else { return vec![] };
        let doc = self.views[i].doc;
        let unit = match clicks {
            0 | 1 => Unit::Char,
            2 => Unit::Word,
            _ => Unit::Line,
        };
        match &mut self.mouse {
            Some(m) if shift && m.doc == doc => {
                m.head = (page, pt);
                m.down = at;
                m.pressed = true;
                m.shift = true;
            }
            _ => {
                self.mouse = Some(MouseSel {
                    doc,
                    anchor: (page, pt),
                    head: (page, pt),
                    unit,
                    down: at,
                    pressed: true,
                    dragged: false,
                    shift,
                })
            }
        }
        let mut fx = self.want_selection_text();
        if !self.links.contains_key(&(doc, page)) {
            fx.push(Effect::FindLinks { doc, pages: vec![page] });
        }
        fx
    }

    /// The pointer moved with the button down: move the selection's free end.
    pub(crate) fn mouse_drag(&mut self, at: (f32, f32)) -> Vec<Effect> {
        let Some(i) = self.focused_index() else { return vec![] };
        let Some(end) = self.page_point(i, at) else { return vec![] };
        let Some(m) = self.mouse.as_mut().filter(|m| m.pressed) else { return vec![] };
        m.head = end;
        if (at.0 - m.down.0).abs() > DRAG_SLOP || (at.1 - m.down.1).abs() > DRAG_SLOP {
            m.dragged = true;
        }
        self.want_selection_text()
    }

    /// The button came up: a click that did not drag follows the link under it.
    pub(crate) fn mouse_up(&mut self, at: (f32, f32), fx: &mut Vec<Effect>) {
        fx.extend(self.mouse_drag(at));
        let Some(m) = self.mouse.as_mut().filter(|m| m.pressed) else { return };
        m.pressed = false;
        if m.dragged || m.shift || m.unit != Unit::Char {
            return;
        }
        // A plain click: it selects nothing, and follows a link under it.
        m.head = m.anchor;
        let (doc, (page, pt)) = (m.doc, m.anchor);
        let link = self.links.get(&(doc, page)).and_then(|l| l.iter().find(|l| contains(l.rect, pt))).cloned();
        if let Some(link) = link {
            self.mouse = None;
            self.follow(link, fx);
        }
    }

    pub(crate) fn chars_arrived(&mut self, doc: DocId, page: PageIndex, boxes: Vec<RectF>) {
        self.chars.insert((doc, page), boxes);
        self.chars_requested.remove(&(doc, page));
    }

    /// Ask for the lines and character boxes of `page` that are not known or asked for.
    pub(crate) fn want_page_text(&mut self, doc: DocId, page: PageIndex) -> Vec<Effect> {
        let mut fx = vec![];
        if !self.lines.contains_key(&(doc, page)) && self.lines_requested.insert((doc, page)) {
            fx.push(Effect::FindLines { doc, page });
        }
        if !self.chars.contains_key(&(doc, page)) && self.chars_requested.insert((doc, page)) {
            fx.push(Effect::FindChars { doc, page });
        }
        fx
    }

    /// The text of every page the selection touches.
    fn want_selection_text(&mut self) -> Vec<Effect> {
        let Some(m) = &self.mouse else { return vec![] };
        let (doc, a, b) = (m.doc, m.anchor.0.min(m.head.0), m.anchor.0.max(m.head.0));
        (a..=b).flat_map(|p| self.want_page_text(doc, p)).collect()
    }

    /// The view whose pane holds window point `at`.
    fn pane_at(&self, at: (f32, f32)) -> Option<usize> {
        let panes = self.pane_views();
        let n = panes.len();
        panes.into_iter().enumerate().find(|&(k, _)| contains(self.pane_rect(k, n), at)).map(|(_, v)| v)
    }

    /// The page nearest window point `at` in view `i`, and the point on it (displayed points).
    fn page_point(&self, i: usize, at: (f32, f32)) -> Option<(PageIndex, (f32, f32))> {
        let (ox, oy) = self.pane_origin(i);
        let v = &self.views[i];
        let (dx, dy) = (v.scroll.0 + (at.0 - ox) as f64, v.scroll.1 + (at.1 - oy) as f64);
        let off = |p: f64, lo: f64, len: f64| (lo - p).max(p - (lo + len)).max(0.0);
        let far = |r: &[f64; 4]| off(dx, r[0], r[2]).hypot(off(dy, r[1], r[3]));
        let l = self.layout(i);
        let (page, r) = l.pages.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        let z = v.zoom as f64;
        let shown = RectF { x: ((dx - r[0]) / z) as f32, y: ((dy - r[1]) / z) as f32, w: 0.0, h: 0.0 };
        let size = ((r[2] / z) as f32, (r[3] / z) as f32);
        let p = crate::tiles::unrotate_rect(shown, size, v.rotation);
        Some((page as PageIndex, (p.x, p.y)))
    }

    /// The caret nearest `pt` on a page whose lines and character boxes are known.
    fn caret(&self, doc: DocId, page: PageIndex, pt: (f32, f32)) -> Option<Caret> {
        let lines = self.lines.get(&(doc, page))?;
        let boxes = self.chars.get(&(doc, page))?;
        // Being a line above or below costs more than being beside it, so a point in the gap
        // between two lines of one column stays in that column.
        let far = |r: RectF| {
            let dx = (r.x - pt.0).max(pt.0 - (r.x + r.w)).max(0.0);
            let dy = (r.y - pt.1).max(pt.1 - (r.y + r.h)).max(0.0);
            dx + 4.0 * dy
        };
        let (k, line) = lines.iter().enumerate().min_by(|a, b| far(a.1.rect).total_cmp(&far(b.1.rect)))?;
        let end = line.start + line.len;
        let at = (line.start..end)
            .find(|&c| boxes.get(c as usize).is_some_and(|b| b.w > 0.0 && pt.0 < b.x + b.w / 2.0))
            .unwrap_or(end);
        Some((k, at))
    }

    /// The selection's ends in order, grown to whole words or lines: (page, character).
    fn mouse_ends(&self) -> Option<((PageIndex, u32), (PageIndex, u32))> {
        let m = self.mouse.as_ref()?;
        let end = |(page, pt): (PageIndex, (f32, f32))| Some((page, self.caret(m.doc, page, pt)?));
        let (a, h) = (end(m.anchor)?, end(m.head)?);
        let ((ps, (ls, s)), (pe, (le, e))) = if (a.0, a.1.1) <= (h.0, h.1.1) { (a, h) } else { (h, a) };
        let line = |p: PageIndex, k: usize| &self.lines[&(m.doc, p)][k];
        let (s, e) = match m.unit {
            Unit::Char => (s, e),
            Unit::Word => (word_edge(line(ps, ls), s, false), word_edge(line(pe, le), e, true)),
            Unit::Line => (line(ps, ls).start, line(pe, le).start + line(pe, le).len),
        };
        Some(((ps, s), (pe, e)))
    }

    /// The characters of `page` in the mouse selection; None when it has none there.
    pub(crate) fn mouse_range(&self, doc: DocId, page: PageIndex) -> Option<Range<u32>> {
        let m = self.mouse.as_ref().filter(|m| m.doc == doc)?;
        let ((ps, s), (pe, e)) = self.mouse_ends()?;
        if page < ps || page > pe {
            return None;
        }
        let lo = if page == ps { s } else { 0 };
        let hi = if page == pe { e } else { self.lines.get(&(m.doc, page))?.iter().map(|l| l.start + l.len).max()? };
        (lo < hi).then_some(lo..hi)
    }

    /// The text of characters `r` of `page`: one piece per line.
    fn range_text(&self, doc: DocId, page: PageIndex, r: &Range<u32>) -> Vec<String> {
        let Some(lines) = self.lines.get(&(doc, page)) else { return vec![] };
        lines
            .iter()
            .filter_map(|l| {
                let (a, b) = (r.start.max(l.start), r.end.min(l.start + l.len));
                let units: Vec<u16> = l.text.encode_utf16().collect();
                let (a, b) =
                    (((a - l.start) as usize).min(units.len()), ((b.max(a) - l.start) as usize).min(units.len()));
                let piece = String::from_utf16_lossy(&units[a..b]);
                let piece = piece.trim_end_matches(['\n', '\r']);
                (!piece.is_empty()).then(|| piece.to_string())
            })
            .collect()
    }

    /// The mouse selection's text, lines joined by newlines; None when it is empty.
    fn mouse_text(&self) -> Option<String> {
        let doc = self.mouse.as_ref()?.doc;
        let ((ps, _), (pe, _)) = self.mouse_ends()?;
        let pieces: Vec<String> =
            (ps..=pe).filter_map(|p| Some(self.range_text(doc, p, &self.mouse_range(doc, p)?))).flatten().collect();
        (!pieces.is_empty()).then(|| pieces.join("\n"))
    }

    /// Whether `h<letter>` and `y` have mouse-selected text to work on.
    pub(crate) fn has_mouse_selection(&self) -> bool {
        self.mouse_text().is_some()
    }

    /// `y` / `:copy` with text selected by the mouse. The selection stays, as in other Mac apps.
    pub(crate) fn copy_mouse_selection(&mut self) -> Option<Vec<Effect>> {
        let text = self.mouse_text()?;
        let mut fx = vec![];
        if self.config.str("selection-clipboard") == "none" {
            return Some(fx);
        }
        let n = text.chars().filter(|c| *c != '\n').count();
        fx.push(Effect::CopyText(text));
        let noun = if n == 1 { "character" } else { "characters" };
        self.notify(format!("copied {n} {noun}"), false, &mut fx);
        Some(fx)
    }

    /// `h<letter>` with text selected by the mouse: one highlight per page, ending the selection.
    pub(crate) fn save_mouse_highlight(&mut self, color: char) -> Vec<Effect> {
        let Some(doc) = self.mouse.as_ref().map(|m| m.doc) else { return vec![] };
        let Some(((ps, _), (pe, _))) = self.mouse_ends() else { return vec![] };
        let mut fx = vec![];
        for page in ps..=pe {
            let Some(r) = self.mouse_range(doc, page) else { continue };
            let text = self.range_text(doc, page, &r).join("\n");
            let h = Highlight { page, start: r.start, len: r.end - r.start, color, text };
            self.highlights.entry(doc).or_default().push(h.clone());
            fx.push(Effect::SaveHighlight(h));
        }
        self.mouse = None;
        fx
    }

    /// Boxes over characters `r` of `page`, one per line, in displayed points: the line's
    /// height and its characters' width, or the whole line when the boxes are not known.
    pub(crate) fn range_rects(&self, doc: DocId, page: PageIndex, r: &Range<u32>) -> Vec<RectF> {
        let Some(lines) = self.lines.get(&(doc, page)) else { return vec![] };
        let boxes = self.chars.get(&(doc, page));
        lines
            .iter()
            .filter(|l| l.start < r.end && r.start < l.start + l.len)
            .filter_map(|l| {
                let Some(boxes) = boxes else { return Some(l.rect) };
                let (a, b) = (r.start.max(l.start) as usize, r.end.min(l.start + l.len) as usize);
                let (x0, x1) = boxes
                    .get(a..b.min(boxes.len()))?
                    .iter()
                    .filter(|b| b.w > 0.0)
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), b| (lo.min(b.x), hi.max(b.x + b.w)));
                (x0 < x1).then_some(RectF { x: x0, y: l.rect.y, w: x1 - x0, h: l.rect.h })
            })
            .collect()
    }
}

fn contains(r: RectF, (x, y): (f32, f32)) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

/// `caret` moved back to the start of its word, or on to its end with `forward`.
fn word_edge(line: &TextLine, caret: u32, forward: bool) -> u32 {
    let units: Vec<u16> = line.text.encode_utf16().collect();
    let is_word = |k: usize| {
        units.get(k).is_some_and(|&u| char::from_u32(u as u32).is_none_or(|c| c.is_alphanumeric() || c == '_'))
    };
    let mut k = (caret.saturating_sub(line.start) as usize).min(units.len());
    if forward {
        while is_word(k) {
            k += 1;
        }
    } else {
        while k > 0 && is_word(k - 1) {
            k -= 1;
        }
    }
    line.start + k as u32
}
