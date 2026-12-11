//! The statusbar, inputbar, notifications and completion list as draw lists: plain rects and
//! text runs in logical window px (top-left origin). The shell measures and draws the text, so
//! nothing here knows about fonts beyond the line height. Pure.

pub type Rgba = [f32; 4];

/// Horizontal text padding inside every bar and completion row.
pub const PAD_X: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    /// `x` is the left edge of the text.
    Left,
    /// `x` is the right edge of the text.
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// `[x, y, w, h]`.
    Rect { rect: [f32; 4], color: Rgba },
    /// One line of text, vertically centered in `[y, y + h]`.
    Text { x: f32, y: f32, h: f32, text: String, color: Rgba, align: Align },
    /// A text cursor at `x` plus the drawn width of `before`.
    Caret { x: f32, y: f32, h: f32, before: String, color: Rgba },
}

/// A full-width line with text at the left and right ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Line<'a> {
    pub left: &'a str,
    pub right: &'a str,
    pub bg: Rgba,
    pub fg: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompletionColors {
    pub bg: Rgba,
    pub fg: Rgba,
    pub highlight_bg: Rgba,
    pub highlight_fg: Rgba,
}

/// A statusbar or notification line at `y`.
pub fn bar(width: f32, y: f32, h: f32, line: &Line) -> Vec<Item> {
    let _ = (width, y, h, line);
    vec![]
}

/// The inputbar: the text with a caret after its first `cursor` characters.
pub fn input(width: f32, y: f32, h: f32, text: &str, cursor: usize, bg: Rgba, fg: Rgba) -> Vec<Item> {
    let _ = (width, y, h, text, cursor, bg, fg);
    vec![]
}

/// The completion list, growing upward from `bottom`: at most `max` rows of (text,
/// description), scrolled so the selected row is visible.
pub fn completion(
    width: f32,
    bottom: f32,
    h: f32,
    rows: &[(String, String)],
    selected: Option<usize>,
    max: usize,
    c: &CompletionColors,
) -> Vec<Item> {
    let _ = (width, bottom, h, rows, selected, max, c);
    vec![]
}

#[cfg(test)]
mod tests;
