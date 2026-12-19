//! Positions, the jump list, marks and page-label lookups.

use quire_input::{Key, KeyPress};

use crate::{App, Pos};

/// A command that takes the next key as its argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Await {
    /// `m`: set the mark named by the next key.
    MarkAdd,
    /// `'`: go to the mark named by the next key (`'` again: before the last jump).
    MarkEvaluate,
    /// `h` in a line selection: the highlight color letter.
    Highlight,
}

impl Await {
    /// Shown in the statusbar while waiting.
    pub fn text(self) -> &'static str {
        match self {
            Await::MarkAdd => "m",
            Await::MarkEvaluate => "'",
            Await::Highlight => "h",
        }
    }
}

impl App {
    /// Where view `i` stands now.
    pub(crate) fn pos(&self, i: usize) -> Pos {
        let page = self.current_page(i);
        let l = self.layout(i);
        let fy = l.pages.get(page).map_or(0.0, |p| (self.views[i].scroll.1 - p[1]) / p[3].max(1.0));
        Pos { page: page as u32, fy }
    }

    /// Move view `i` to `p`, clamped to the document.
    pub(crate) fn go_pos(&mut self, i: usize, p: Pos) {
        let l = self.layout(i);
        let last = l.pages.len().saturating_sub(1);
        if let Some(r) = l.pages.get((p.page as usize).min(last)) {
            self.views[i].scroll.1 = r[1] + p.fy * r[3];
            self.clamp(i);
        }
    }

    /// Swap in a re-read document, keeping every view on it at its place.
    pub(crate) fn reload(&mut self, old: crate::DocId, doc: crate::Document, fx: &mut Vec<crate::Effect>) {
        if self.doc(old).is_none() {
            return;
        }
        let new = doc.id;
        let kept: Vec<(usize, Pos)> =
            (0..self.views.len()).filter(|&i| self.views[i].doc == old).map(|i| (i, self.pos(i))).collect();
        self.docs.retain(|d| d.id != old);
        self.docs.push(doc);
        if let Some(m) = self.marks.remove(&old) {
            self.marks.insert(new, m);
        }
        self.text_bounds.retain(|(d, _), _| *d != old);
        self.links.retain(|(d, _), _| *d != old);
        self.search = None;
        self.hints = None;
        self.outlines.remove(&old);
        self.lines.retain(|(d, _), _| *d != old);
        self.lines_requested.retain(|(d, _)| *d != old);
        self.refs.retain(|(d, _), _| *d != old);
        self.refs_requested.retain(|(d, _)| *d != old);
        self.images.retain(|(d, _), _| *d != old);
        self.images_requested.retain(|(d, _)| *d != old);
        self.chars.retain(|(d, _), _| *d != old);
        self.chars_requested.retain(|(d, _)| *d != old);
        self.visual = None;
        self.mouse = None;
        self.ruler = None;
        for (i, p) in kept {
            self.views[i].doc = new;
            self.views[i].text_span = None;
            self.refit(i);
            self.go_pos(i, p);
            if self.views[i].fit == crate::Fit::TextWidth {
                self.fit_text(i, fx);
            }
        }
    }

    /// Record where view `i` stands before a jump. Positions after the jump-list cursor (left
    /// by Ctrl-o) are dropped first.
    pub(crate) fn push_jump(&mut self, i: usize) {
        let here = self.pos(i);
        self.jumps.truncate(self.jump_cursor);
        if self.jumps.last() != Some(&here) {
            self.jumps.push(here);
        }
        self.jump_cursor = self.jumps.len();
    }

    /// Ctrl-o (`back`) and Ctrl-i through the jump list.
    pub(crate) fn walk_jumps(&mut self, i: usize, back: bool) {
        if back {
            if self.jump_cursor >= self.jumps.len() {
                // Leaving the newest position: keep it so Ctrl-i can come back.
                let here = self.pos(i);
                if self.jumps.last() != Some(&here) {
                    self.jumps.push(here);
                }
                self.jump_cursor = self.jumps.len().saturating_sub(1);
            }
            if self.jump_cursor == 0 {
                return;
            }
            self.jump_cursor -= 1;
        } else {
            if self.jump_cursor + 1 >= self.jumps.len() {
                return;
            }
            self.jump_cursor += 1;
        }
        let p = self.jumps[self.jump_cursor];
        self.go_pos(i, p);
    }

    /// Handle the key a `m` or `'` was waiting for.
    pub(crate) fn finish_await(&mut self, a: Await, k: KeyPress, fx: &mut Vec<crate::Effect>) -> Result<(), String> {
        let (Key::Char(c), false, false) = (k.key, k.mods.ctrl, k.mods.cmd) else { return Ok(()) };
        let Some(i) = self.focused_index() else { return Ok(()) };
        let doc = self.views[i].doc;
        match a {
            Await::Highlight => {
                if !c.is_ascii_alphabetic() {
                    return Err(format!("highlight colors are letters, not {c:?}"));
                }
                fx.extend(self.save_highlight(c));
            }
            Await::MarkAdd => {
                if !c.is_ascii_alphanumeric() {
                    return Err(format!("marks are letters and digits, not {c:?}"));
                }
                let here = self.pos(i);
                self.marks.entry(doc).or_default().insert(c, here);
            }
            Await::MarkEvaluate if c == '\'' || c == '`' => {
                // Back to before the last jump; doing it again comes back here.
                let Some(&target) = self.jumps[..self.jump_cursor.min(self.jumps.len())].last() else {
                    return Err("no jump to go back to".into());
                };
                self.push_jump(i);
                self.go_pos(i, target);
            }
            Await::MarkEvaluate => {
                let Some(&target) = self.marks.get(&doc).and_then(|m| m.get(&c)) else {
                    return Err(format!("mark not set: {c}"));
                };
                self.push_jump(i);
                self.go_pos(i, target);
            }
        }
        Ok(())
    }

    /// The page index for a page number typed by the reader: the page whose printed label is
    /// `label` when labels are on, else the `label`-th page.
    pub(crate) fn page_for_label(&self, i: usize, label: &str) -> Option<usize> {
        let doc = self.doc(self.views[i].doc)?;
        if self.config.bool("use-page-labels")
            && let Some(p) = doc.pages.iter().position(|p| p.label.as_deref() == Some(label))
        {
            return Some(p);
        }
        label.parse::<usize>().ok().filter(|n| *n >= 1).map(|n| n - 1)
    }
}
