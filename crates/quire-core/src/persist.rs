//! What the shell saves between launches (place, zoom, marks), bookmarks, and the open
//! picker. The shell owns the database; the core says what to save and uses what comes back.

use std::path::{Path, PathBuf};

use crate::picker::{Browse, PickAction, PickItem, Picker};
use crate::{App, Bookmark, DocState, Effect, Fit, Layout};

impl App {
    /// The focused document's path and what to remember about it.
    pub fn doc_state(&self) -> Option<(PathBuf, DocState)> {
        let i = self.focused_index()?;
        let v = &self.views[i];
        let doc = self.doc(v.doc)?;
        let marks = self.marks.get(&v.doc).map(|m| m.iter().map(|(c, p)| (*c, *p)).collect()).unwrap_or_default();
        let state = DocState {
            pos: self.pos(i),
            zoom: v.zoom,
            fit: v.fit,
            dual: matches!(v.layout, Layout::Dual { .. }),
            rotation: v.rotation,
            marks,
        };
        Some((doc.path.clone(), state))
    }

    pub(crate) fn restore_state(&mut self, s: DocState, fx: &mut Vec<Effect>) {
        let Some(i) = self.focused_index() else { return };
        let doc = self.views[i].doc;
        let v = &mut self.views[i];
        v.rotation = s.rotation % 360;
        v.layout =
            if s.dual { Layout::Dual { first_alone: self.config.bool("first-page-alone") } } else { Layout::Single };
        v.zoom = s.zoom.clamp(crate::MIN_ZOOM, crate::MAX_ZOOM);
        v.fit = s.fit;
        v.text_span = None;
        self.refit(i);
        if !s.marks.is_empty() {
            self.marks.insert(doc, s.marks.into_iter().collect());
        }
        self.go_pos(i, s.pos);
        if self.views[i].fit == Fit::TextWidth {
            self.fit_text(i, fx);
        }
    }

    pub(crate) fn bookmark_here(&self, name: &str) -> Result<Effect, String> {
        if name.is_empty() {
            return Err("bmark: give the bookmark a name".into());
        }
        let (path, state) = self.doc_state().ok_or("bmark: no document")?;
        Ok(Effect::SaveBookmark(Bookmark { name: name.into(), path, pos: state.pos }))
    }

    /// `~/books` for `/home/r/books/x.pdf`.
    fn short_dir(&self, path: &Path) -> String {
        let dir = path.parent().unwrap_or(Path::new("/"));
        match self.home().and_then(|h| dir.strip_prefix(h).ok()) {
            Some(rest) if rest.as_os_str().is_empty() => "~".into(),
            Some(rest) => format!("~/{}", rest.display()),
            None => dir.display().to_string(),
        }
    }

    fn file_name(path: &Path) -> String {
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn current_path(&self) -> Option<PathBuf> {
        let i = self.focused_index()?;
        self.doc(self.views[i].doc).map(|d| d.path.clone())
    }

    pub(crate) fn bookmarks_arrived(&mut self, list: Vec<Bookmark>, fx: &mut Vec<Effect>) {
        if list.is_empty() {
            self.notify("no bookmarks yet: :bmark <name> adds one".into(), false, fx);
            return;
        }
        let here = self.current_path();
        let items = list
            .into_iter()
            .map(|b| {
                let detail = format!("{} p.{}", Self::file_name(&b.path), b.pos.page + 1);
                let action = if Some(&b.path) == here.as_ref() {
                    PickAction::Here(b.pos)
                } else {
                    PickAction::Open { path: b.path, at: Some(b.pos) }
                };
                PickItem { text: b.name, detail, action, depth: 0 }
            })
            .collect();
        self.open_picker(Picker::new("Bookmarks", items));
    }

    pub(crate) fn files_arrived(&mut self, recent: Vec<PathBuf>, folder: Vec<PathBuf>, fx: &mut Vec<Effect>) {
        let here = self.current_path();
        let mut seen = std::collections::HashSet::new();
        let items: Vec<PickItem> = recent
            .into_iter()
            .chain(folder)
            .filter(|p| Some(p) != here.as_ref() && seen.insert(p.clone()))
            .map(|p| PickItem {
                text: Self::file_name(&p),
                detail: self.short_dir(&p),
                action: PickAction::Open { path: p, at: None },
                depth: 0,
            })
            .collect();
        if items.is_empty() {
            self.notify("no other PDFs: recent files and this folder are empty".into(), false, fx);
            return;
        }
        let mut picker = Picker::new("Open", items.clone());
        picker.browse = Some(Browse {
            recent: items,
            home: self.home().map(Path::to_path_buf),
            cwd: here.as_deref().and_then(Path::parent).map(Path::to_path_buf),
        });
        self.open_picker(picker);
    }

    /// The shell listed a folder for path completion in the open picker.
    pub(crate) fn dir_arrived(&mut self, _dir: PathBuf, _dirs: Vec<PathBuf>, _pdfs: Vec<PathBuf>) {
        todo!()
    }

    pub(crate) fn list_files(&self) -> Effect {
        Effect::ListFiles { dir: self.current_path().and_then(|p| p.parent().map(Path::to_path_buf)) }
    }
}
