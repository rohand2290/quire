//! The mouse: drag to select characters, double-click for a word, triple-click for a line,
//! Shift-click to extend; a click on a link follows it.

use crate::{App, DocId, Effect, PageIndex, RectF};

/// A selection made with the mouse: both ends are points on pages (displayed points), turned
/// into character positions once the pages' lines and character boxes are known.
#[derive(Clone, Debug)]
pub struct MouseSel {
    pub doc: DocId,
    pub anchor: (PageIndex, (f32, f32)),
    pub head: (PageIndex, (f32, f32)),
}

impl App {
    /// The button went down: start a selection, or extend one with Shift.
    pub(crate) fn mouse_down(&mut self, _at: (f32, f32), _clicks: u32, _shift: bool) -> Vec<Effect> {
        todo!()
    }

    /// The pointer moved with the button down: move the selection's free end.
    pub(crate) fn mouse_drag(&mut self, _at: (f32, f32)) -> Vec<Effect> {
        todo!()
    }

    /// The button came up: a click that did not drag follows the link under it.
    pub(crate) fn mouse_up(&mut self, _at: (f32, f32), _fx: &mut Vec<Effect>) {
        todo!()
    }

    pub(crate) fn chars_arrived(&mut self, _doc: DocId, _page: PageIndex, _boxes: Vec<RectF>) {
        todo!()
    }
}
