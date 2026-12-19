//! Highlights: `v` selects whole text lines from the ruler, `h<letter>` saves them as
//! character ranges in that letter's color, and saved highlights are drawn over the lines
//! their characters sit on, and `y` copies the selected lines to the clipboard.

use crate::{App, DocId, Effect, Highlight, PageIndex, highlight_color};

/// A line selection in progress: where it started (page, line); the ruler is the other end.
#[derive(Clone, Copy, Debug, Default)]
pub struct Visual {
    pub anchor: Option<(PageIndex, usize)>,
}

impl App {
    /// `v`: select from the ruler's line (starting the ruler when it is off).
    pub(crate) fn start_visual(&mut self) -> Vec<Effect> {
        let mut fx = vec![];
        if self.ruler.is_none() {
            fx = self.toggle_ruler();
        }
        self.mouse = None;
        self.visual = Some(Visual { anchor: None });
        self.anchor_visual();
        fx
    }

    /// Pin the selection's start to the ruler once the ruler has a line.
    pub(crate) fn anchor_visual(&mut self) {
        if let (Some(v), Some(r)) = (&mut self.visual, &self.ruler)
            && v.anchor.is_none()
            && r.waiting.is_none()
        {
            v.anchor = Some((r.page, r.line));
        }
    }

    /// The selection as (first, last) (page, line), in order.
    fn selection(&self) -> Option<((PageIndex, usize), (PageIndex, usize))> {
        let a = self.visual?.anchor?;
        let r = self.ruler.as_ref().filter(|r| r.waiting.is_none())?;
        let b = (r.page, r.line);
        Some(if a <= b { (a, b) } else { (b, a) })
    }

    /// Lines of `page` inside the selection, as indexes.
    fn selected_lines(&self, doc: DocId, page: PageIndex) -> std::ops::Range<usize> {
        let n = self.lines.get(&(doc, page)).map_or(0, Vec::len);
        let Some(((p0, l0), (p1, l1))) = self.selection() else { return 0..0 };
        if page < p0 || page > p1 || n == 0 {
            return 0..0;
        }
        let from = if page == p0 { l0.min(n - 1) } else { 0 };
        let to = if page == p1 { l1.min(n - 1) } else { n - 1 };
        from..to + 1
    }

    /// `h<letter>` in a selection: save it, one highlight per page.
    pub(crate) fn save_highlight(&mut self, color: char) -> Vec<Effect> {
        if self.visual.is_none() {
            return self.save_mouse_highlight(color);
        }
        let Some(i) = self.focused_index() else { return vec![] };
        let doc = self.views[i].doc;
        let Some(((p0, _), (p1, _))) = self.selection() else { return vec![] };
        let mut fx = vec![];
        for page in p0..=p1 {
            let range = self.selected_lines(doc, page);
            let Some(lines) = self.lines.get(&(doc, page)) else { continue };
            let picked = &lines[range];
            let (Some(first), Some(last)) = (picked.first(), picked.last()) else { continue };
            let h = Highlight {
                page,
                start: first.start,
                len: last.start + last.len - first.start,
                color,
                text: picked.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"),
            };
            self.highlights.entry(doc).or_default().push(h.clone());
            fx.push(Effect::SaveHighlight(h));
        }
        self.visual = None;
        self.ruler = None;
        fx
    }

    /// `y` / `:copy`: the selected lines' text to the clipboard, ending the selection.
    pub(crate) fn copy_selection(&mut self) -> Result<Vec<Effect>, String> {
        if self.visual.is_none()
            && let Some(fx) = self.copy_mouse_selection()
        {
            return Ok(fx);
        }
        let i = self.focused_index().ok_or("nothing selected")?;
        let doc = self.views[i].doc;
        let ((p0, _), (p1, _)) = self.selection().ok_or("nothing selected")?;
        let mut text: Vec<&str> = vec![];
        for page in p0..=p1 {
            let range = self.selected_lines(doc, page);
            if let Some(lines) = self.lines.get(&(doc, page)) {
                text.extend(lines[range].iter().map(|l| l.text.as_str()));
            }
        }
        let (n, text) = (text.len(), text.join("\n"));
        self.visual = None;
        self.ruler = None;
        let mut fx = vec![];
        if self.config.str("selection-clipboard") == "none" {
            return Ok(fx);
        }
        fx.push(Effect::CopyText(text));
        let noun = if n == 1 { "line" } else { "lines" };
        self.notify(format!("copied {n} {noun}"), false, &mut fx);
        Ok(fx)
    }

    pub(crate) fn highlights_arrived(&mut self, doc: DocId, list: Vec<Highlight>) {
        self.highlights.insert(doc, list);
    }

    /// Ask for the lines and character boxes of visible pages that have highlights to draw.
    pub(crate) fn want_highlight_lines(&mut self) -> Vec<Effect> {
        let mut wanted = vec![];
        for i in self.pane_views() {
            let doc = self.views[i].doc;
            let Some(list) = self.highlights.get(&doc) else { continue };
            for page in self.visible_pages(i) {
                if list.iter().any(|h| h.page == page) {
                    wanted.push((doc, page));
                }
            }
        }
        wanted.into_iter().flat_map(|(doc, page)| self.want_page_text(doc, page)).collect()
    }

    /// Saved highlights over their lines, then the selection, for the focused pane.
    pub(crate) fn highlight_items(&self) -> Vec<quire_ui::Item> {
        let Some(i) = self.focused_index() else { return vec![] };
        let doc = self.views[i].doc;
        let (ox, oy) = self.pane_origin(i);
        let rect = |page: PageIndex, r: crate::RectF, color| {
            let [x, y, w, h] = self.page_rect_to_view(i, page, r);
            quire_ui::Item::Rect { rect: [x as f32 + ox, y as f32 + oy, w as f32, h as f32], color }
        };
        let mut out = vec![];
        for page in self.visible_pages(i) {
            let Some(lines) = self.lines.get(&(doc, page)) else { continue };
            for h in self.highlights.get(&doc).into_iter().flatten().filter(|h| h.page == page) {
                for r in self.range_rects(doc, page, &(h.start..h.start + h.len)) {
                    out.push(rect(page, r, highlight_color(h.color)));
                }
            }
            let sel = self.config.color("highlight-color");
            for k in self.selected_lines(doc, page) {
                out.push(rect(page, lines[k].rect, sel));
            }
            if let Some(r) = self.mouse_range(doc, page) {
                for r in self.range_rects(doc, page, &r) {
                    out.push(rect(page, r, sel));
                }
            }
        }
        out
    }

    /// `:export_highlights`: Markdown by page, next to the PDF.
    pub(crate) fn export_highlights(&mut self) -> Result<Vec<Effect>, String> {
        let i = self.focused_index().ok_or("no document")?;
        let doc = self.doc(self.views[i].doc).ok_or("no document")?;
        let mut list = self.highlights.get(&doc.id).cloned().unwrap_or_default();
        if list.is_empty() {
            return Err("no highlights in this document".into());
        }
        list.sort_by_key(|h| (h.page, h.start));
        let name = doc.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = doc.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut md = format!("# {name}\n");
        let mut page = None;
        for h in &list {
            if page != Some(h.page) {
                page = Some(h.page);
                let label = doc.pages.get(h.page as usize).and_then(|p| p.label.clone());
                md.push_str(&format!("\n## Page {}\n\n", label.unwrap_or_else(|| (h.page + 1).to_string())));
            }
            md.push_str(&format!("- {} ({})\n", h.text.replace('\n', " "), h.color));
        }
        let path = doc.path.with_file_name(format!("{stem}-highlights.md"));
        Ok(vec![Effect::ExportHighlights { path, markdown: md }])
    }
}
