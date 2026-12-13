//! The quirerc format: option registry, tokenizer, line parser, includes and the merged
//! `Config`. Pure: file reads go through `std::fs` only. Never panics on bad input.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use quire_input::{Binding, KeyPress, Keymap, Mode};

/// Built-in bindings, applied before the user's rc.
pub const DEFAULT_RC: &str = include_str!("../../../assets/default.quirerc");

/// Built-in themes by name, sorted: rc files of `set` lines.
pub static THEMES: &[(&str, &str)] = &[
    ("gruvbox-dark", include_str!("../../../assets/themes/gruvbox-dark")),
    ("nord", include_str!("../../../assets/themes/nord")),
    ("paper", include_str!("../../../assets/themes/paper")),
    ("solarized-light", include_str!("../../../assets/themes/solarized-light")),
];

/// A built-in theme's rc text.
pub fn builtin_theme(name: &str) -> Option<&'static str> {
    THEMES.iter().find(|t| t.0 == name).map(|t| t.1)
}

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
        match self {
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x}"),
            Value::Str(s) => f.write_str(s),
            Value::Color(c) => {
                let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
                write!(f, "#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))?;
                if c[3] < 1.0 { write!(f, "{:02x}", b(c[3])) } else { Ok(()) }
            }
        }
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
    opt("hint-chars", Kind::Str, "asdfghjkl", "Letters for link hint labels"),
    opt("page-padding", Kind::Int { min: 0, max: 200 }, "1", "Gap between pages in px"),
    opt("scroll-step", Kind::Int { min: 1, max: 10000 }, "40", "Points per j/k"),
    opt("zoom-step", Kind::Int { min: 1, max: 100 }, "10", "Percent per zoom in/out"),
    opt("adjust-open", Kind::Choice(&["none", "width", "page", "text"]), "width", "Fit mode for new documents"),
    opt("keymap-timeout", Kind::Int { min: 0, max: 10000 }, "1000", "ms before an ambiguous key prefix fires"),
    opt("statusbar-visible", B, "true", "Show the statusbar"),
    opt("first-page-alone", B, "false", "In two-page mode, page 1 sits alone (a book's cover)"),
    opt("n-completion-items", Kind::Int { min: 1, max: 100 }, "15", "Completion list height in lines"),
    opt("recolor", B, "false", "Recolor pages"),
    opt("recolor-darkcolor", C, "#ebdbb2", "Ink becomes this"),
    opt("recolor-lightcolor", C, "#1d2021", "Paper becomes this"),
    opt("recolor-keephue", B, "false", "Keep hue of colored content"),
    opt("recolor-images", B, "true", "Also recolor raster images; false keeps photos in true color"),
    opt("recolor-gamma", Kind::Float { min: 0.1, max: 10.0 }, "1.0", "Lightness curve"),
    opt("render-threads", Kind::Int { min: 1, max: 32 }, "3", "Render worker count (at launch)"),
    opt("cache-size", Kind::Int { min: 64, max: 65536 }, "256", "Tile cache in MB (at launch)"),
    opt("reload-debounce", Kind::Int { min: 0, max: 10000 }, "150", "ms of quiet before auto-reload"),
    opt("use-page-labels", B, "true", "Use the PDF's page labels"),
    opt("selection-clipboard", Kind::Choice(&["clipboard", "none"]), "clipboard", "Where selections are copied"),
    opt("window-title-basename", B, "false", "Window title shows the file name only"),
    opt("window-buttons-visible", B, "true", "Show the close, minimize and zoom buttons"),
    opt("window-titlebar-visible", B, "false", "Show the title bar with the file's path"),
    opt("window-opacity", Kind::Float { min: 0.0, max: 1.0 }, "1.0", "Window and page background opacity; text and photos stay solid"),
    opt("window-blur", Kind::Int { min: 0, max: 100 }, "0", "Blur radius behind a see-through window, in points"),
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

/// `recolor-reverse-video`, accepted for pasted zathurarc files and stored as the opposite
/// of `recolor-images`. Not in `OPTIONS`, so completion offers only Quire's own name.
static REVERSE_VIDEO: OptionSpec = opt("recolor-reverse-video", B, "false", "Keep images in true colors");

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
        if name.is_empty() {
            return f.write_str(&self.msg);
        }
        if self.line == 0 { write!(f, "{name}: {}", self.msg) } else { write!(f, "{name}:{}: {}", self.line, self.msg) }
    }
}

/// Split a line into words, honoring double quotes and backslash escapes; stop at an unquoted
/// `#` that starts a word.
pub fn tokenize(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut in_word, mut quoted) = (false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
                in_word = true;
            }
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            '#' if !quoted && !in_word => break,
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            c => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    out
}

/// `#rrggbb`, `#rrggbbaa` or `rgba(r,g,b,a)` (0-255 channels, 0-1 alpha) to linear 0-1 floats
/// in sRGB encoding.
pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(hex, 16).ok()?;
        let ch = |shift: u32| ((v >> shift) & 255) as f32 / 255.0;
        return match hex.len() {
            6 => Some([ch(16), ch(8), ch(0), 1.0]),
            8 => Some([ch(24), ch(16), ch(8), ch(0)]),
            _ => None,
        };
    }
    let inner = s.strip_prefix("rgba(")?.strip_suffix(')')?;
    let p: Vec<f32> = inner.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    if p.len() != 4 || p.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some([p[0] / 255.0, p[1] / 255.0, p[2] / 255.0, p[3]].map(|x| x.clamp(0.0, 1.0)))
}

/// Parse `s` as a value of `spec`'s kind, with range and choice checks.
pub fn parse_value(spec: &OptionSpec, s: &str) -> Result<Value, String> {
    let name = spec.name;
    match spec.kind {
        Kind::Bool => match s {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(format!("{name}: expected true or false, got {s:?}")),
        },
        Kind::Int { min, max } => match s.parse::<i64>() {
            Ok(v) if (min..=max).contains(&v) => Ok(Value::Int(v)),
            Ok(_) => Err(format!("{name}: {s} is outside {min}..{max}")),
            Err(_) => Err(format!("{name}: expected a whole number, got {s:?}")),
        },
        Kind::Float { min, max } => match s.parse::<f64>() {
            Ok(v) if v.is_finite() && v >= min && v <= max => Ok(Value::Float(v)),
            Ok(_) => Err(format!("{name}: {s} is outside {min}..{max}")),
            Err(_) => Err(format!("{name}: expected a number, got {s:?}")),
        },
        Kind::Str => Ok(Value::Str(s.to_string())),
        Kind::Color => parse_color(s)
            .map(Value::Color)
            .ok_or_else(|| format!("{name}: expected #rrggbb, #rrggbbaa or rgba(r,g,b,a), got {s:?}")),
        Kind::Choice(choices) => {
            if choices.contains(&s) {
                Ok(Value::Str(s.to_string()))
            } else {
                Err(format!("{name}: expected one of {}, got {s:?}", choices.join(", ")))
            }
        }
    }
}

/// The mode in a `[mode]` word, if the word is one.
fn mode_word(w: &str) -> Option<Result<Mode, String>> {
    let inner = w.strip_prefix('[')?.strip_suffix(']')?;
    Some(Mode::parse(inner).ok_or_else(|| format!("unknown mode [{inner}]")))
}

/// One tokenized line to a directive. Blank and comment lines give `Ok(None)`.
pub fn parse_words(words: &[String]) -> Result<Option<Directive>, String> {
    let Some((cmd, rest)) = words.split_first() else { return Ok(None) };
    if cmd.starts_with('#') {
        return Ok(None);
    }
    let (mode, rest) = match (cmd.as_str(), rest.first().and_then(|w| mode_word(w))) {
        ("map" | "unmap", Some(m)) => (m?, &rest[1..]),
        _ => (Mode::Normal, rest),
    };
    let keys = |k: &str| quire_input::parse_keys(k);
    match (cmd.as_str(), rest) {
        ("set", []) => Err("set: missing option name".into()),
        // zathura's name for keeping images in their true colors: the opposite of recolor-images.
        ("set", [name, value @ ..]) if name == "recolor-reverse-video" => {
            let keep = match value {
                [] => true,
                [v] => matches!(parse_value(&REVERSE_VIDEO, v)?, Value::Bool(true)),
                _ => return Err(format!("set: too many values for {name}")),
            };
            Ok(Some(Directive::Set { name: "recolor-images".into(), value: Value::Bool(!keep) }))
        }
        ("set", [name, value @ ..]) => {
            let spec = find_option(name).ok_or_else(|| format!("set: unknown option {name:?}"))?;
            let value = match (spec.kind, value) {
                (Kind::Bool, []) => Value::Bool(true),
                (_, []) => return Err(format!("set: {name} needs a value")),
                (_, [v]) => parse_value(spec, v)?,
                (Kind::Str, many) => Value::Str(many.join(" ")),
                (_, _) => return Err(format!("set: too many values for {name} (quote values with spaces)")),
            };
            Ok(Some(Directive::Set { name: name.clone(), value }))
        }
        ("map", [k, command, args @ ..]) => {
            Ok(Some(Directive::Map { mode, keys: keys(k)?, command: command.clone(), args: args.to_vec() }))
        }
        ("map", _) => Err("map: expected map [mode] <keys> <command> [args]".into()),
        ("unmap", [k]) => Ok(Some(Directive::Unmap { mode, keys: keys(k)? })),
        ("unmap", _) => Err("unmap: expected unmap [mode] <keys>".into()),
        ("unmap-all", []) => Ok(Some(Directive::UnmapAll)),
        ("unmap-all", _) => Err("unmap-all takes no arguments".into()),
        ("include", [p]) => Ok(Some(Directive::Include(p.clone()))),
        ("include", _) => Err("include: expected one path".into()),
        (other, _) => Err(format!("unknown command {other:?}")),
    }
}

/// `~/x` against `home`, and relative paths against `base`.
pub fn expand_path(p: &str, base: Option<&Path>, home: Option<&Path>) -> PathBuf {
    if let Some(home) = home {
        if p == "~" {
            return home.to_path_buf();
        }
        if let Some(rest) = p.strip_prefix("~/") {
            return home.join(rest);
        }
    }
    let path = PathBuf::from(p);
    match base {
        Some(b) if path.is_relative() && !p.starts_with('~') => b.join(path),
        _ => path,
    }
}

/// Where the user's rc lives: `$XDG_CONFIG_HOME/quire/quirerc`, else `~/.config/quire/quirerc`.
pub fn rc_path(home: &Path, xdg_config_home: Option<&Path>) -> PathBuf {
    xdg_config_home.map(Path::to_path_buf).unwrap_or_else(|| home.join(".config")).join("quire").join("quirerc")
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
    let mut out = Parsed::default();
    let mut seen = vec![canonical(file)];
    parse_into(text, file, home, &mut seen, &mut out);
    out
}

/// Parse a file; a missing top-level file is not an error (there is no rc yet), but it is
/// still listed in `files` so creating it is noticed.
pub fn parse_file(path: &Path, home: Option<&Path>) -> Parsed {
    let mut out = Parsed { files: vec![path.to_path_buf()], ..Default::default() };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let mut seen = vec![canonical(path)];
            parse_into(&text, path, home, &mut seen, &mut out);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => out.errors.push(ParseError { file: path.into(), line: 0, msg: format!("cannot read: {e}") }),
    }
    out
}

/// The built-in theme a `themes/<name>` path names, if any.
fn builtin_for(path: &Path) -> Option<&'static str> {
    let dir = path.parent()?.file_name()?;
    if dir != "themes" {
        return None;
    }
    builtin_theme(path.file_name()?.to_str()?)
}

fn canonical(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

fn parse_into(text: &str, file: &Path, home: Option<&Path>, seen: &mut Vec<PathBuf>, out: &mut Parsed) {
    for (n, raw) in text.lines().enumerate() {
        let err = |msg: String| ParseError { file: file.to_path_buf(), line: n + 1, msg };
        match parse_words(&tokenize(raw)) {
            Ok(None) => {}
            Ok(Some(Directive::Include(p))) => {
                let path = expand_path(&p, file.parent(), home);
                out.files.push(path.clone());
                let canon = canonical(&path);
                if seen.contains(&canon) {
                    out.errors.push(err(format!("include cycle: {p}")));
                    continue;
                }
                match std::fs::read_to_string(&path) {
                    Ok(t) => {
                        seen.push(canon);
                        parse_into(&t, &path, home, seen, out);
                        seen.pop();
                    }
                    Err(e) => match builtin_for(&path) {
                        // `include .../themes/nord` with no such file: the built-in theme.
                        Some(t) if e.kind() == std::io::ErrorKind::NotFound => parse_into(t, &path, home, seen, out),
                        _ => out.errors.push(err(format!("include {p}: {e}"))),
                    },
                }
            }
            Ok(Some(d)) => out.directives.push(d),
            Err(m) => out.errors.push(err(m)),
        }
    }
}

/// The rc, merged over the defaults, ready for the app.
#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    /// `file:line: message`, in file order.
    pub errors: Vec<String>,
    /// The rc and every file it includes, to watch for changes.
    pub files: Vec<PathBuf>,
}

/// Read `rc` and its includes and merge them over the defaults. Never fails: bad lines are
/// skipped and reported.
pub fn load(rc: &Path, home: Option<&Path>) -> Loaded {
    let parsed = parse_file(rc, home);
    let (config, errors) = Config::from_parsed(&parsed);
    Loaded { config, errors: errors.iter().map(ToString::to_string).collect(), files: parsed.files }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    values: BTreeMap<&'static str, Value>,
    keymaps: HashMap<Mode, Keymap>,
}

impl Default for Config {
    /// Option defaults plus the built-in bindings.
    fn default() -> Self {
        let values = OPTIONS.iter().filter_map(|o| parse_value(o, o.default).ok().map(|v| (o.name, v))).collect();
        let mut c = Config { values, keymaps: HashMap::new() };
        for d in parse_text(DEFAULT_RC, Path::new("default.quirerc"), None).directives {
            let _ = c.apply(&d);
        }
        c
    }
}

impl Config {
    /// Apply one directive. Include directives are resolved by the parser and ignored here.
    pub fn apply(&mut self, d: &Directive) -> Result<(), String> {
        match d {
            Directive::Set { name, value } => {
                let spec = find_option(name).ok_or_else(|| format!("unknown option {name:?}"))?;
                let ok = matches!(
                    (spec.kind, value),
                    (Kind::Bool, Value::Bool(_))
                        | (Kind::Int { .. }, Value::Int(_))
                        | (Kind::Float { .. }, Value::Float(_))
                        | (Kind::Str | Kind::Choice(_), Value::Str(_))
                        | (Kind::Color, Value::Color(_))
                );
                if !ok {
                    return Err(format!("{name}: wrong kind of value {value}"));
                }
                self.values.insert(spec.name, value.clone());
            }
            Directive::Map { mode, keys, command, args } => {
                self.keymaps
                    .entry(*mode)
                    .or_default()
                    .bind(keys, Binding { command: command.clone(), args: args.clone() });
            }
            Directive::Unmap { mode, keys } => {
                if let Some(m) = self.keymaps.get_mut(mode) {
                    m.unbind(keys);
                }
            }
            Directive::UnmapAll => self.keymaps.clear(),
            Directive::Include(_) => {}
        }
        Ok(())
    }

    /// Defaults, then `parsed` in order. Returns the config and every error.
    pub fn from_parsed(parsed: &Parsed) -> (Config, Vec<ParseError>) {
        let mut c = Config::default();
        let mut errors = parsed.errors.clone();
        for d in &parsed.directives {
            if let Err(msg) = c.apply(d) {
                errors.push(ParseError { file: PathBuf::new(), line: 0, msg });
            }
        }
        (c, errors)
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
