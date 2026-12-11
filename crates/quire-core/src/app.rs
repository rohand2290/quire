//! The core state machine.

use crate::{Document, Effect, Event, Fit, Frame, View};

/// Options the core needs. The rc file feeds these from M2; M1 uses the built-in defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Logical px per mouse-wheel line (`scroll-step`).
    pub scroll_step: f64,
    /// Gap between pages in logical px (`page-padding`).
    pub page_padding: f64,
    /// Fit mode for newly opened documents (`adjust-open`).
    pub adjust_open: Fit,
    /// Factor per `zoom in` / `zoom out` step.
    pub zoom_step: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scroll_step: 40.0,
            page_padding: 1.0,
            adjust_open: Fit::Width,
            zoom_step: 1.1,
        }
    }
}

pub struct App {
    pub settings: Settings,
    pub docs: Vec<Document>,
    pub views: Vec<View>,
    focused: usize,
    viewport: (f32, f32),
    scale: f32,
    /// The last command error, shown in the inputbar from M2.
    pub last_error: Option<String>,
}

impl App {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            docs: Vec::new(),
            views: Vec::new(),
            focused: 0,
            viewport: (800.0, 600.0),
            scale: 1.0,
            last_error: None,
        }
    }

    pub fn focused_view(&self) -> Option<&View> {
        self.views.get(self.focused)
    }

    pub fn doc(&self, id: crate::DocId) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    pub fn handle(&mut self, ev: Event) -> Vec<Effect> {
        let _ = (ev, self.viewport, self.scale);
        todo!()
    }

    pub fn frame(&self) -> Frame {
        todo!()
    }
}
