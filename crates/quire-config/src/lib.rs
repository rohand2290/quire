//! The quirerc format: option registry, tokenizer, line parser, includes and the merged
//! `Config`. Pure: file reads go through `std::fs` only. Never panics on bad input.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use quire_input::{Binding, KeyPress, Keymap, Mode};

/// Built-in bindings, applied before the user's rc.
pub const DEFAULT_RC: &str = include_str!("../../../assets/default.quirerc");

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Color([f32; 4]),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _ = f;
        todo!()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    Float { min: f64, max: f64 },
    Str,
    Color,
    Choice(&'static [&'static str]),
}

pub struct OptionSpec {
    pub name: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub help: &'static str,
}

const fn opt(name: &'static str, kind: Kind, default: &'static str, help: &'static str) -> OptionSpec {
    OptionSpec { name, kind, default, help }
}

const C: Kind = Kind::Color;
const B: Kind = Kind::Bool;

/// Every option, its type, default and help. `:set` completion, type checks and the README
/// list all come from here.
pub static OPTIONS: &[OptionSpec] = &[
    opt("font", Kind::Str, "Menlo 12", "UI font family and size"),
    opt("page-padding", Kind::Int { min: 0, max: 200 }, "1", "Gap between pages in px"),
    opt("scroll-step", Kind::Int { min: 1, max: 10000 }, "40", "Points per j/k"),
    opt("zoom-step", Kind::Int { min: 1, max: 100 }, "10", "Percent per zoom in/out"),
    opt("adjust-open", Kind::Choice(&["none", "width", "page", "text"]), "width", "Fit mode for new documents"),
    opt("keymap-timeout", Kind::Int { min: 0, max: 10000 }, "1000", "ms before an ambiguous key prefix fires"),
    opt("statusbar-visible", B, "true", "Show the statusbar"),
    opt("n-completion-items", Kind::Int { min: 1, max: 100 }, "15", "Completion list height in lines"),
    opt("recolor", B, "false", "Recolor pages"),
    opt("recolor-darkcolor", C, "#ebdbb2", "Ink becomes this"),
    opt("recolor-lightcolor", C, "#1d2021", "Paper becomes this"),
    opt("recolor-keephue", B, "false", "Keep hue of colored content"),
    opt("recolor-images", B, "false", "Also recolor raster images"),
    opt("recolor-gamma", Kind::Float { min: 0.1, max: 10.0 }, "1.0", "Lightness curve"),
    opt("render-threads", Kind::Int { min: 1, max: 32 }, "3", "Render worker count (at launch)"),
    opt("cache-size", Kind::Int { min: 64, max: 65536 }, "512", "Tile cache in MB (at launch)"),
    opt("reload-debounce", Kind::Int { min: 0, max: 10000 }, "150", "ms of quiet before auto-reload"),
    opt("use-page-labels", B, "true", "Use the PDF's page labels"),
    opt("selection-clipboard", Kind::Choice(&["clipboard", "none"]), "clipboard", "Where selections are copied"),
    opt("window-title-basename", B, "false", "Window title shows the file name only"),
    opt("default-bg", C, "#1d2021", "Canvas color"),
    opt("default-fg", C, "#ebdbb2", "Canvas text color"),
    opt("statusbar-bg", C, "#282828", "Statusbar background"),
    opt("statusbar-fg", C, "#ebdbb2", "Statusbar text"),
    opt("inputbar-bg", C, "#1d2021", "Inputbar background"),
    opt("inputbar-fg", C, "#ebdbb2", "Inputbar text"),
    opt("completion-bg", C, "#282828", "Completion background"),
    opt("completion-fg", C, "#ebdbb2", "Completion text"),
    opt("completion-highlight-bg", C, "#458588", "Selected completion background"),
    opt("completion-highlight-fg", C, "#ebdbb2", "Selected completion text"),
    opt("completion-group-bg", C, "#1d2021", "Completion group header background"),
    opt("completion-group-fg", C, "#a89984", "Completion group header text"),
    opt("notification-bg", C, "#282828", "Message background"),
    opt("notification-fg", C, "#ebdbb2", "Message text"),
    opt("notification-error-bg", C, "#cc241d", "Error background"),
    opt("notification-error-fg", C, "#ebdbb2", "Error text"),
    opt("notification-warning-bg", C, "#d79921", "Warning background"),
    opt("notification-warning-fg", C, "#1d2021", "Warning text"),
    opt("highlight-color", C, "rgba(250,189,47,0.5)", "Search match"),
    opt("highlight-active-color", C, "rgba(254,128,25,0.5)", "Current search match"),
    opt("highlight-fg", C, "#1d2021", "Hint label text"),
    opt("selection-color", C, "rgba(69,133,136,0.4)", "Text selection"),
    opt("index-bg", C, "#1d2021", "Outline background"),
    opt("index-fg", C, "#ebdbb2", "Outline text"),
    opt("index-active-bg", C, "#458588", "Selected outline entry"),
    opt("index-active-fg", C, "#ebdbb2", "Selected outline entry text"),
    opt("ruler-color", C, "rgba(250,189,47,0.25)", "Reading ruler"),
    opt("ruler-dim", Kind::Float { min: 0.0, max: 1.0 }, "0.5", "Dimming outside the ruler"),
];

pub fn find_option(name: &str) -> Option<&'static OptionSpec> {
    OPTIONS.iter().find(|o| o.name == name)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Directive {
    Set { name: String, value: Value },
    Map { mode: Mode, keys: Vec<KeyPress>, command: String, args: Vec<String> },
    Unmap { mode: Mode, keys: Vec<KeyPress> },
    UnmapAll,
    Include(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    pub file: PathBuf,
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        if self.line == 0 { write!(f, "{name}: {}", self.msg) } else { write!(f, "{name}:{}: {}", self.line, self.msg) }
    }
}

/// Split a line into words, honoring double quotes and backslash escapes; stop at an unquoted
/// `#` that starts a word.
pub fn tokenize(line: &str) -> Vec<String> {
    let _ = line;
    Vec::new()
}

/// `#rrggbb`, `#rrggbbaa` or `rgba(r,g,b,a)` (0-255 channels, 0-1 alpha) to linear 0-1 floats
/// in sRGB encoding.
pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let _ = s;
    None
}

/// Parse `s` as a value of `spec`'s kind, with range and choice checks.
pub fn parse_value(spec: &OptionSpec, s: &str) -> Result<Value, String> {
    let _ = (spec, s);
    Err("todo".into())
}

/// One tokenized line to a directive. Blank and comment lines give `Ok(None)`.
pub fn parse_words(words: &[String]) -> Result<Option<Directive>, String> {
    let _ = words;
    Ok(None)
}

/// `~/x` against `home`, and relative paths against `base`.
pub fn expand_path(p: &str, base: Option<&Path>, home: Option<&Path>) -> PathBuf {
    let _ = (p, base, home);
    PathBuf::new()
}

/// Where the user's rc lives: `$XDG_CONFIG_HOME/quire/quirerc`, else `~/.config/quire/quirerc`.
pub fn rc_path(home: &Path, xdg_config_home: Option<&Path>) -> PathBuf {
    let _ = (home, xdg_config_home);
    PathBuf::new()
}

/// The result of reading the rc and everything it includes.
#[derive(Debug, Default)]
pub struct Parsed {
    pub directives: Vec<Directive>,
    pub errors: Vec<ParseError>,
    /// Every file read or attempted, to watch for changes.
    pub files: Vec<PathBuf>,
}

/// Parse rc text that came from `file`, following includes (cycles are errors).
pub fn parse_text(text: &str, file: &Path, home: Option<&Path>) -> Parsed {
    let _ = (text, file, home);
    Parsed::default()
}

/// Parse a file; a missing top-level file is not an error (there is no rc yet), but it is
/// still listed in `files` so creating it is noticed.
pub fn parse_file(path: &Path, home: Option<&Path>) -> Parsed {
    let _ = (path, home);
    Parsed::default()
}

#[derive(Clone, Debug)]
pub struct Config {
    values: BTreeMap<&'static str, Value>,
    keymaps: HashMap<Mode, Keymap>,
}

impl Default for Config {
    /// Option defaults plus the built-in bindings.
    fn default() -> Self {
        Config { values: BTreeMap::new(), keymaps: HashMap::new() }
    }
}

impl Config {
    /// Apply one directive. Include directives are resolved by the parser and ignored here.
    pub fn apply(&mut self, d: &Directive) -> Result<(), String> {
        let _ = d;
        Ok(())
    }

    /// Defaults, then `parsed` in order. Returns the config and every error.
    pub fn from_parsed(parsed: &Parsed) -> (Config, Vec<ParseError>) {
        let _ = parsed;
        (Config::default(), Vec::new())
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }
    pub fn bool(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Bool(true)))
    }
    pub fn int(&self, name: &str) -> i64 {
        match self.get(name) {
            Some(Value::Int(v)) => *v,
            _ => 0,
        }
    }
    pub fn float(&self, name: &str) -> f64 {
        match self.get(name) {
            Some(Value::Float(v)) => *v,
            _ => 0.0,
        }
    }
    pub fn str(&self, name: &str) -> &str {
        match self.get(name) {
            Some(Value::Str(v)) => v,
            _ => "",
        }
    }
    pub fn color(&self, name: &str) -> [f32; 4] {
        match self.get(name) {
            Some(Value::Color(v)) => *v,
            _ => [0.0, 0.0, 0.0, 1.0],
        }
    }

    pub fn keymap(&self, mode: Mode) -> &Keymap {
        static EMPTY: std::sync::OnceLock<Keymap> = std::sync::OnceLock::new();
        self.keymaps.get(&mode).unwrap_or_else(|| EMPTY.get_or_init(Keymap::default))
    }

    #[doc(hidden)]
    pub fn binding(&self, mode: Mode, keys: &str) -> Option<&Binding> {
        self.keymap(mode).get(&quire_input::parse_keys(keys).ok()?)
    }
}

#[cfg(test)]
mod tests;
