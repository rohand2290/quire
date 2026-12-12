//! A fuzzy picker over a list: the outline now, bookmarks and files later. Typing filters,
//! Up/Down (Tab, Ctrl-n, Ctrl-p) select, Enter acts, Esc closes.

use quire_input::{Key, KeyPress};

use crate::app::CompletionRow;
use crate::{App, Effect, OutlineItem, PageIndex};

#[derive(Clone, Debug, PartialEq)]
pub enum PickAction {
    /// A spot in the open document: page and displayed points from its top.
    Goto { page: PageIndex, y: f32 },
    /// A saved position in the open document.
    Here(crate::Pos),
    /// Open (or switch to) a file, at a spot when one is known.
    Open { path: std::path::PathBuf, at: Option<crate::Pos> },
}

#[derive(Clone, Debug)]
pub struct PickItem {
    /// Shown and matched (leading spaces are indentation, not matched).
    pub text: String,
    /// Shown at the right: a page number, a path.
    pub detail: String,
    pub action: PickAction,
}

#[derive(Clone, Debug)]
pub struct Picker {
    pub title: String,
    pub items: Vec<PickItem>,
    pub query: String,
    /// Indexes into `items` that match `query`, best first.
    pub shown: Vec<usize>,
    pub selected: usize,
}

/// Score `text` against `query` as a case-insensitive subsequence; None when it does not
/// match. Matches at word starts and runs of consecutive letters score higher.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    let t: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let mut score = 0;
    let mut at = 0;
    let mut prev: Option<usize> = None;
    for q in query.chars().flat_map(char::to_lowercase) {
        if q == ' ' {
            continue;
        }
        let k = (at..t.len()).find(|&k| t[k] == q)?;
        let word_start = k == 0 || !t[k - 1].is_alphanumeric();
        score += 1 + if word_start { 8 } else { 0 } + if prev == Some(k.wrapping_sub(1)) { 5 } else { 0 };
        score -= (k - at).min(10) as i32 / 2;
        prev = Some(k);
        at = k + 1;
    }
    Some(score)
}

impl Picker {
    pub fn new(title: &str, items: Vec<PickItem>) -> Self {
        let mut p = Self { title: title.into(), items, query: String::new(), shown: vec![], selected: 0 };
        p.filter();
        p
    }

    fn filter(&mut self) {
        let mut scored: Vec<(i32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(k, it)| fuzzy(&self.query, it.text.trim_start()).map(|s| (s, k)))
            .collect();
        if !self.query.is_empty() {
            scored.sort_by_key(|&(s, k)| (std::cmp::Reverse(s), k));
        }
        self.shown = scored.into_iter().map(|(_, k)| k).collect();
        self.selected = 0;
    }

    pub fn line(&self) -> String {
        format!("{}: {}", self.title, self.query)
    }

    pub fn rows(&self) -> Vec<CompletionRow> {
        self.shown.iter().map(|&k| (self.items[k].text.clone(), self.items[k].detail.clone())).collect()
    }
}

impl App {
    pub(crate) fn open_picker(&mut self, picker: Picker) {
        self.picker = Some(picker);
    }

    /// A key while the picker is open.
    pub(crate) fn picker_key(&mut self, k: KeyPress, fx: &mut Vec<Effect>) {
        let Some(p) = self.picker.as_mut() else { return };
        let n = p.shown.len().max(1);
        let m = k.mods;
        let plain = !m.ctrl && !m.cmd && !m.alt;
        match k.key {
            Key::Esc => self.picker = None,
            Key::Enter => {
                let action = p.shown.get(p.selected).map(|&i| p.items[i].action.clone());
                self.picker = None;
                if let Some(a) = action {
                    self.pick(a, fx);
                }
            }
            Key::Up => p.selected = (p.selected + n - 1) % n,
            Key::Down => p.selected = (p.selected + 1) % n,
            Key::Tab if m.shift => p.selected = (p.selected + n - 1) % n,
            Key::Tab => p.selected = (p.selected + 1) % n,
            Key::Char('p') if m.ctrl => p.selected = (p.selected + n - 1) % n,
            Key::Char('n') if m.ctrl => p.selected = (p.selected + 1) % n,
            Key::Backspace => {
                if p.query.pop().is_none() {
                    self.picker = None;
                } else {
                    p.filter();
                }
            }
            Key::Space if plain => {
                p.query.push(' ');
                p.filter();
            }
            Key::Char(c) if plain => {
                p.query.push(c);
                p.filter();
            }
            _ => {}
        }
    }

    fn pick(&mut self, action: PickAction, fx: &mut Vec<Effect>) {
        let Some(i) = self.focused_index() else { return };
        match action {
            PickAction::Goto { page, y } => {
                self.push_jump(i);
                let r = self.page_rect_to_doc(i, page, crate::RectF { x: 0.0, y, w: 0.0, h: 0.0 });
                self.views[i].scroll.1 = r[1];
                self.clamp(i);
            }
            PickAction::Here(p) => {
                self.push_jump(i);
                self.go_pos(i, p);
            }
            PickAction::Open { path, at } => fx.push(Effect::OpenDocumentAt { path, at }),
        }
    }

    /// Tab: the outline, read from the shell on first use.
    pub(crate) fn show_outline(&mut self, fx: &mut Vec<Effect>) {
        let Some(i) = self.focused_index() else { return };
        let doc = self.views[i].doc;
        let Some(items) = self.outlines.get(&doc) else {
            self.outline_wanted = true;
            fx.push(Effect::FindOutline { doc });
            return;
        };
        if items.is_empty() {
            self.notify("no outline in this document".into(), false, fx);
            return;
        }
        let labels: Vec<Option<String>> =
            self.doc(doc).map(|d| d.pages.iter().map(|p| p.label.clone()).collect()).unwrap_or_default();
        let mut rows = Vec::new();
        flatten(items, 0, &labels, self.config.bool("use-page-labels"), &mut rows);
        self.open_picker(Picker::new("Outline", rows));
    }

    pub(crate) fn outline_arrived(&mut self, doc: crate::DocId, items: Vec<OutlineItem>, fx: &mut Vec<Effect>) {
        self.outlines.insert(doc, items);
        if std::mem::take(&mut self.outline_wanted) {
            self.show_outline(fx);
        }
    }
}

fn flatten(items: &[OutlineItem], depth: usize, labels: &[Option<String>], use_labels: bool, out: &mut Vec<PickItem>) {
    for it in items {
        if let Some(page) = it.page {
            let n = (page + 1).to_string();
            let detail = match labels.get(page as usize) {
                Some(Some(l)) if use_labels => l.clone(),
                _ => n,
            };
            out.push(PickItem {
                text: format!("{}{}", "  ".repeat(depth), it.title),
                detail,
                action: PickAction::Goto { page, y: it.y },
            });
        }
        flatten(&it.children, depth + 1, labels, use_labels, out);
    }
}

#[cfg(test)]
mod tests {
    use super::fuzzy;

    #[test]
    fn fuzzy_matches_subsequences_and_prefers_word_starts() {
        assert!(fuzzy("mdl", "Model").is_some());
        assert!(fuzzy("mdl", "Method").is_none());
        assert!(fuzzy("", "anything").is_some());
        assert!(fuzzy("dc", "Data collection") > fuzzy("dc", "abdicate"));
        assert!(fuzzy("res", "Results") > fuzzy("res", "Procedures"));
    }
}
