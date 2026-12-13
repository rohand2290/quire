//! A fuzzy picker over a list: the outline, bookmarks and files. Typing filters, Up/Down
//! (Tab, Ctrl-n, Ctrl-p) select, Enter acts, Esc closes.
//!
//! The outline is also a tree: until `/` starts a search, its keys go through the `[index]`
//! keymap to the `outline` command, which moves, folds and unfolds.

use std::path::PathBuf;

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
    /// A folder in the open picker's path completion: list what is inside.
    Browse,
}

#[derive(Clone, Debug)]
pub struct PickItem {
    /// Shown and matched (leading spaces are indentation, not matched).
    pub text: String,
    /// Shown at the right: a page number, a path.
    pub detail: String,
    pub action: PickAction,
    /// Nesting depth in a tree (the outline); 0 elsewhere.
    pub depth: usize,
}

#[derive(Clone, Debug)]
pub struct Picker {
    pub title: String,
    pub items: Vec<PickItem>,
    pub query: String,
    /// Indexes into `items` that match `query`, best first.
    pub shown: Vec<usize>,
    pub selected: usize,
    /// The tree state, for the outline.
    pub tree: Option<Tree>,
    /// Path completion, for the open picker.
    pub browse: Option<Browse>,
}

/// The open picker lists recent and nearby files until the query looks like a path (it
/// starts with `/`, `~` or `.`); then it lists that folder's subfolders and PDFs.
#[derive(Clone, Debug, Default)]
pub struct Browse {
    /// The recent and nearby files, shown when the query is not a path.
    pub recent: Vec<PickItem>,
    /// For `~`, and the folder relative paths start from.
    pub home: Option<std::path::PathBuf>,
    pub cwd: Option<std::path::PathBuf>,
    /// The folder the shell listed last: its path, subfolders and PDFs.
    listing: Option<(PathBuf, Vec<PathBuf>, Vec<PathBuf>)>,
    /// The folder asked for last, so each is asked for once.
    requested: Option<PathBuf>,
    /// The query up to its last `/`: the path rows complete onto it.
    base: String,
    /// Tab put a row into the query; the next Tab moves to another row.
    cycling: bool,
}

impl Browse {
    pub fn new(recent: Vec<PickItem>, home: Option<PathBuf>, cwd: Option<PathBuf>) -> Self {
        Self { recent, home, cwd, ..Self::default() }
    }

    /// The query split into the folder part (up to its last `/`) and the name typed so far.
    /// `~`, `.` and `..` alone are folders.
    fn split(query: &str) -> (String, &str) {
        match query.rfind('/') {
            Some(k) => (query[..=k].to_string(), &query[k + 1..]),
            None => (format!("{query}/"), ""),
        }
    }

    fn folder(&self, base: &str) -> PathBuf {
        quire_config::expand_path(base, self.cwd.as_deref(), self.home.as_deref())
    }

    /// The folder to ask the shell for, when the query names one not yet asked for.
    fn wanted(&self, query: &str) -> Option<PathBuf> {
        if self.cycling || !is_path(query) {
            return None;
        }
        let dir = self.folder(&Self::split(query).0);
        (self.requested.as_ref() != Some(&dir)).then_some(dir)
    }

    /// Subfolders then PDFs of the query's folder whose names start with the typed name.
    /// Hidden entries only when the name starts with a dot.
    fn rows(&mut self, query: &str) -> Vec<PickItem> {
        let (base, name) = Self::split(query);
        let dir = self.folder(&base);
        self.base = base;
        let Some((_, dirs, pdfs)) = self.listing.as_ref().filter(|l| l.0 == dir) else { return vec![] };
        let name = name.to_lowercase();
        let matches = |p: &PathBuf| {
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let shown = !n.starts_with('.') || name.starts_with('.');
            (shown && n.to_lowercase().starts_with(&name)).then_some(n)
        };
        let folders =
            dirs.iter().filter_map(|d| matches(d).map(|n| (format!("{n}/"), PickAction::Browse))).collect::<Vec<_>>();
        let files = pdfs.iter().filter_map(|f| matches(f).map(|n| (n, PickAction::Open { path: f.clone(), at: None })));
        folders
            .into_iter()
            .chain(files)
            .map(|(text, action)| PickItem { text, detail: String::new(), action, depth: 0 })
            .collect()
    }
}

/// Whether the open picker's query is a path rather than a file name to match.
pub fn is_path(query: &str) -> bool {
    query.starts_with(['/', '~', '.'])
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    /// Items whose children are hidden.
    pub folded: std::collections::HashSet<usize>,
    /// `/` was pressed: keys type into the query instead of going through the keymap.
    pub searching: bool,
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
        let mut p = Self {
            title: title.into(),
            items,
            query: String::new(),
            shown: vec![],
            selected: 0,
            tree: None,
            browse: None,
        };
        p.filter();
        p
    }

    /// A tree picker, folded to the top level except the path to item `current`, which is
    /// unfolded and selected.
    pub fn tree(title: &str, items: Vec<PickItem>, current: Option<usize>) -> Self {
        let mut p = Self::new(title, items);
        let mut folded: std::collections::HashSet<usize> = (0..p.items.len()).filter(|&k| p.has_children(k)).collect();
        let mut at = current;
        while let Some(k) = at {
            folded.remove(&k);
            at = p.parent(k);
        }
        p.tree = Some(Tree { folded, searching: false });
        p.filter();
        if let Some(c) = current {
            p.select_item(c);
        }
        p
    }

    /// Whether keys go through the `[index]` keymap rather than into the query.
    pub fn navigating(&self) -> bool {
        self.tree.as_ref().is_some_and(|t| !t.searching)
    }

    fn has_children(&self, k: usize) -> bool {
        self.items.get(k + 1).is_some_and(|n| n.depth > self.items[k].depth)
    }

    fn parent(&self, k: usize) -> Option<usize> {
        let d = self.items[k].depth;
        (0..k).rev().find(|&j| self.items[j].depth < d)
    }

    fn visible(&self, k: usize, folded: &std::collections::HashSet<usize>) -> bool {
        let mut at = self.parent(k);
        while let Some(j) = at {
            if folded.contains(&j) {
                return false;
            }
            at = self.parent(j);
        }
        true
    }

    /// The item under the selection.
    fn current(&self) -> Option<usize> {
        self.shown.get(self.selected).copied()
    }

    /// Select item `k` if it is shown.
    fn select_item(&mut self, k: usize) {
        if let Some(pos) = self.shown.iter().position(|&s| s == k) {
            self.selected = pos;
        }
    }

    /// One `outline <action>` step.
    pub fn tree_action(&mut self, action: &str, count: u32) -> Result<(), String> {
        let n = self.shown.len().max(1);
        let steps = count as usize % n;
        let moved = match action {
            "down" => Some((self.selected + steps) % n),
            "up" => Some((self.selected + n - steps) % n),
            "top" => Some(0),
            "bottom" => Some(n - 1),
            _ => None,
        };
        if let Some(m) = moved {
            self.selected = m;
            return Ok(());
        }
        let cur = self.current();
        let Some(tree) = &mut self.tree else { return Err("not a tree".into()) };
        if action == "search" {
            tree.searching = true;
            return Ok(());
        }
        let mut folded = tree.folded.clone();
        let mut keep = cur;
        match action {
            "expand-all" => folded.clear(),
            "collapse-all" => {
                folded = (0..self.items.len()).filter(|&k| self.has_children(k)).collect();
                // The selection moves to its top-level entry.
                while let Some(p) = keep.and_then(|k| self.parent(k)) {
                    keep = Some(p);
                }
            }
            "expand" => {
                if let Some(k) = cur {
                    folded.remove(&k);
                }
            }
            "collapse" => {
                let Some(k) = cur else { return Ok(()) };
                if self.has_children(k) && !folded.contains(&k) {
                    folded.insert(k);
                } else if let Some(p) = self.parent(k) {
                    self.select_item(p);
                    return Ok(());
                }
            }
            other => return Err(format!("outline: bad argument {other:?}")),
        }
        if let Some(t) = &mut self.tree {
            t.folded = folded;
        }
        self.filter();
        if let Some(k) = keep {
            self.select_item(k);
        }
        Ok(())
    }

    fn filter(&mut self) {
        if let Some(b) = &mut self.browse {
            b.cycling = false;
            if is_path(&self.query) {
                self.items = b.rows(&self.query);
                self.shown = (0..self.items.len()).collect();
                self.selected = 0;
                return;
            }
            self.items = b.recent.clone();
        }
        if let Some(t) = &self.tree
            && self.query.is_empty()
        {
            self.shown = (0..self.items.len()).filter(|&k| self.visible(k, &t.folded)).collect();
            self.selected = 0;
            return;
        }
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

    /// The rows as drawn: in the outline's tree, a fold marker before each title (▸ folded,
    /// ▾ open, two spaces for an entry without sections, so titles line up).
    pub fn drawn_rows(&self) -> Vec<CompletionRow> {
        let Some(t) = self.tree.as_ref().filter(|_| self.query.is_empty()) else { return self.rows() };
        self.shown
            .iter()
            .map(|&k| {
                let it = &self.items[k];
                let (indent, title) = it.text.split_at((2 * it.depth).min(it.text.len()));
                let marker = match (self.has_children(k), t.folded.contains(&k)) {
                    (false, _) => "  ",
                    (true, true) => "▸ ",
                    (true, false) => "▾ ",
                };
                (format!("{indent}{marker}{title}"), it.detail.clone())
            })
            .collect()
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
        if !self.browse_key(k, fx) {
            self.list_key(k, fx);
        }
        let Some(p) = &mut self.picker else { return };
        let Some(b) = &mut p.browse else { return };
        if let Some(dir) = b.wanted(&p.query) {
            b.requested = Some(dir.clone());
            fx.push(Effect::ListDir { dir });
        }
    }

    /// Tab and Enter while the open picker's query is a path. False for any other key.
    /// Tab puts the selected row into the query, and moves on when pressed again; Enter
    /// lists a folder, opens a PDF, or opens the typed path when nothing matches.
    fn browse_key(&mut self, k: KeyPress, fx: &mut Vec<Effect>) -> bool {
        let Some(p) = self.picker.as_mut().filter(|p| p.browse.is_some() && is_path(&p.query)) else { return false };
        let n = p.shown.len();
        let row = p.shown.get(p.selected).map(|&i| p.items[i].clone());
        let Some(b) = p.browse.as_mut() else { return false };
        match k.key {
            Key::Tab if n > 0 => {
                if b.cycling {
                    let step = if k.mods.shift { n - 1 } else { 1 };
                    p.selected = (p.selected + step) % n;
                }
                b.cycling = true;
                p.query = format!("{}{}", b.base, p.items[p.shown[p.selected]].text);
            }
            Key::Enter => match row {
                Some(PickItem { text, action: PickAction::Browse, .. }) => {
                    p.query = format!("{}{text}", b.base);
                    p.filter();
                }
                Some(PickItem { action, .. }) => {
                    self.picker = None;
                    self.pick(action, fx);
                }
                None => {
                    let path = b.folder(&p.query);
                    self.picker = None;
                    fx.push(Effect::OpenDocument(path));
                }
            },
            _ => return false,
        }
        true
    }

    /// A key in the list: typing filters, Up/Down select, Enter acts, Esc closes.
    fn list_key(&mut self, k: KeyPress, fx: &mut Vec<Effect>) {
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
                    match &mut p.tree {
                        // An empty search goes back to the outline's keys.
                        Some(t) => t.searching = false,
                        None => self.picker = None,
                    }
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
            PickAction::Browse => {}
        }
    }

    /// The shell listed a folder for path completion in the open picker.
    pub(crate) fn dir_arrived(&mut self, dir: PathBuf, dirs: Vec<PathBuf>, pdfs: Vec<PathBuf>) {
        let Some(p) = &mut self.picker else { return };
        let Some(b) = p.browse.as_mut().filter(|b| b.requested.as_ref() == Some(&dir)) else { return };
        b.listing = Some((dir, dirs, pdfs));
        p.filter();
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
        // The section being read: the last entry that starts at or above the top of the view.
        let top = self.views[i].scroll.1 + 0.5;
        let current = rows.iter().enumerate().fold(None, |best: Option<(usize, f64)>, (k, r)| {
            let PickAction::Goto { page, y } = r.action else { return best };
            let at = self.page_rect_to_doc(i, page, crate::RectF { x: 0.0, y, w: 0.0, h: 0.0 })[1];
            match best {
                Some((_, b)) if at < b => best,
                _ if at <= top => Some((k, at)),
                _ => best,
            }
        });
        self.open_picker(Picker::tree("Outline", rows, current.map(|c| c.0)));
    }

    /// `outline <action>`: move, fold or unfold in the open outline, go to its entry, start a
    /// search or close it.
    pub(crate) fn outline_action(&mut self, action: &str, count: Option<u32>) -> Result<Vec<Effect>, String> {
        let p = self.picker.as_mut().filter(|p| p.tree.is_some()).ok_or("the outline is not open")?;
        let mut fx = vec![];
        match action {
            "close" => self.picker = None,
            "select" => {
                let a = p.current().map(|k| p.items[k].action.clone());
                self.picker = None;
                if let Some(a) = a {
                    self.pick(a, &mut fx);
                }
            }
            other => p.tree_action(other, count.unwrap_or(1))?,
        }
        Ok(fx)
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
                depth,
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
