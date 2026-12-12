//! Keys, key sequences and the per-mode keymap trie with counts and timeouts. Pure.

use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Esc,
    Enter,
    Tab,
    Backspace,
    Space,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    F(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
}

/// One key press. Shift is folded into printable characters ('G', not Shift+g); named keys
/// keep it (`<S-Space>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyPress {
    pub key: Key,
    pub mods: Mods,
}

impl KeyPress {
    pub fn plain(key: Key) -> Self {
        Self { key, mods: Mods::default() }
    }
    pub fn char(c: char) -> Self {
        Self::plain(Key::Char(c))
    }
}

/// The rc syntax for a key: `g`, `<C-d>`, `<S-Space>`, `<D-r>`, `<Tab>`, `<CR>`, `<lt>`.
impl fmt::Display for KeyPress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.mods;
        let name = match self.key {
            Key::Char('<') => "lt".to_string(),
            Key::Char(c) if m == Mods::default() => return write!(f, "{c}"),
            Key::Char(c) => c.to_string(),
            Key::Esc => "Esc".into(),
            Key::Enter => "CR".into(),
            Key::Tab => "Tab".into(),
            Key::Backspace => "BS".into(),
            Key::Space => "Space".into(),
            Key::Up => "Up".into(),
            Key::Down => "Down".into(),
            Key::Left => "Left".into(),
            Key::Right => "Right".into(),
            Key::PageUp => "PageUp".into(),
            Key::PageDown => "PageDown".into(),
            Key::Home => "Home".into(),
            Key::End => "End".into(),
            Key::F(n) => format!("F{n}"),
        };
        f.write_str("<")?;
        for (on, p) in [(m.ctrl, "C-"), (m.alt, "A-"), (m.shift, "S-"), (m.cmd, "D-")] {
            if on {
                f.write_str(p)?;
            }
        }
        write!(f, "{name}>")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub command: String,
    pub args: Vec<String>,
}

impl Binding {
    pub fn new(command: &str, args: &[&str]) -> Self {
        Self { command: command.into(), args: args.iter().map(|s| s.to_string()).collect() }
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
struct Node {
    binding: Option<Binding>,
    next: HashMap<KeyPress, Node>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Keymap {
    root: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lookup {
    Fire { binding: Binding, count: Option<u32> },
    Pending,
    Unbound,
}

impl Keymap {
    pub fn bind(&mut self, keys: &[KeyPress], b: Binding) {
        if keys.is_empty() {
            return;
        }
        let mut n = &mut self.root;
        for k in keys {
            n = n.next.entry(*k).or_default();
        }
        n.binding = Some(b);
    }

    /// Remove the binding on exactly this sequence; prune nodes left empty.
    pub fn unbind(&mut self, keys: &[KeyPress]) {
        fn go(n: &mut Node, keys: &[KeyPress]) {
            let Some((first, rest)) = keys.split_first() else {
                n.binding = None;
                return;
            };
            if let Some(child) = n.next.get_mut(first) {
                go(child, rest);
                if child.binding.is_none() && child.next.is_empty() {
                    n.next.remove(first);
                }
            }
        }
        if !keys.is_empty() {
            go(&mut self.root, keys);
        }
    }

    /// Does any binding start with this key? (Lets Cmd-shortcuts fall through to the menu.)
    pub fn starts_with(&self, k: &KeyPress) -> bool {
        self.root.next.contains_key(k)
    }

    /// The binding on exactly this sequence, if any.
    pub fn get(&self, keys: &[KeyPress]) -> Option<&Binding> {
        let mut n = &self.root;
        for k in keys {
            n = n.next.get(k)?;
        }
        n.binding.as_ref()
    }

    /// Every binding as (keys, binding), sorted by keys' text, for `:help`.
    pub fn list(&self) -> Vec<(String, Binding)> {
        fn go(n: &Node, prefix: &str, out: &mut Vec<(String, Binding)>) {
            if let Some(b) = &n.binding {
                out.push((prefix.to_string(), b.clone()));
            }
            for (k, child) in &n.next {
                go(child, &format!("{prefix}{k}"), out);
            }
        }
        let mut out = Vec::new();
        go(&self.root, "", &mut out);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

/// Per-mode input state: pending prefix and count.
#[derive(Default, Debug)]
pub struct Matcher {
    pending: Vec<KeyPress>,
    count: Option<u32>,
}

impl Matcher {
    pub fn feed(&mut self, map: &Keymap, k: KeyPress) -> Lookup {
        // Digits build a count, except a leading 0, which is an ordinary key.
        if let Key::Char(c @ '0'..='9') = k.key
            && self.pending.is_empty()
            && k.mods == Mods::default()
            && !(c == '0' && self.count.is_none())
        {
            let d = c.to_digit(10).unwrap_or(0);
            self.count = Some(self.count.unwrap_or(0).saturating_mul(10).saturating_add(d));
            return Lookup::Pending;
        }
        self.pending.push(k);
        let Some(n) = self.node(map) else {
            self.reset();
            return Lookup::Unbound;
        };
        match (&n.binding, n.next.is_empty()) {
            (Some(b), true) => {
                let out = Lookup::Fire { binding: b.clone(), count: self.count };
                self.reset();
                out
            }
            (_, false) => Lookup::Pending,
            (None, true) => {
                self.reset();
                Lookup::Unbound
            }
        }
    }

    fn node<'a>(&self, map: &'a Keymap) -> Option<&'a Node> {
        let mut n = &map.root;
        for p in &self.pending {
            n = n.next.get(p)?;
        }
        Some(n)
    }

    /// The pending prefix timed out: fire its own binding if it has one, then reset.
    pub fn timeout(&mut self, map: &Keymap) -> Option<Lookup> {
        let out = if self.pending.is_empty() {
            None
        } else {
            self.node(map).and_then(|n| n.binding.clone()).map(|binding| Lookup::Fire { binding, count: self.count })
        };
        self.reset();
        out
    }

    pub fn is_pending(&self) -> bool {
        !self.pending.is_empty() || self.count.is_some()
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.count = None;
    }

    /// "12g": shown at the right of the statusbar.
    pub fn pending_text(&self) -> String {
        let mut s = self.count.map(|c| c.to_string()).unwrap_or_default();
        for k in &self.pending {
            s.push_str(&k.to_string());
        }
        s
    }
}

/// Parse "gg", "<C-d>", "<S-Space>", "<D-r>", "<A-x>", "<Tab>", "<CR>", "<Esc>" into presses.
pub fn parse_keys(s: &str) -> Result<Vec<KeyPress>, String> {
    if s.is_empty() {
        return Err("empty key sequence".into());
    }
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            let end = rest.find('>').ok_or_else(|| format!("unclosed '<' in {s:?}"))?;
            // "<C->>" style: a '>' right after a modifier dash is the key itself.
            let end = if rest[..end].ends_with('-') && rest[end + 1..].starts_with('>') { end + 1 } else { end };
            out.push(parse_group(&rest[1..end]).ok_or_else(|| format!("bad key <{}> in {s:?}", &rest[1..end]))?);
            rest = &rest[end + 1..];
        } else {
            out.push(if c == ' ' { KeyPress::plain(Key::Space) } else { KeyPress::char(c) });
            rest = &rest[c.len_utf8()..];
        }
    }
    Ok(out)
}

/// The inside of a `<...>` group: modifiers (`C-`, `A-`/`M-`, `S-`, `D-`) then a key name.
fn parse_group(g: &str) -> Option<KeyPress> {
    let mut mods = Mods::default();
    let mut name = g;
    loop {
        let mut it = name.chars();
        let (Some(m), Some('-')) = (it.next(), it.next()) else { break };
        let rest = it.as_str();
        if rest.is_empty() {
            break;
        }
        match m.to_ascii_uppercase() {
            'C' => mods.ctrl = true,
            'A' | 'M' => mods.alt = true,
            'S' => mods.shift = true,
            'D' => mods.cmd = true,
            _ => return None,
        }
        name = rest;
    }
    let mut chars = name.chars();
    let key = match (chars.next(), chars.next()) {
        (Some(c), None) => {
            if mods.shift && !c.is_whitespace() {
                // Shift is folded into printable characters.
                mods.shift = false;
                Key::Char(c.to_uppercase().next().unwrap_or(c))
            } else if (mods.ctrl || mods.cmd || mods.alt) && c.is_ascii_alphabetic() {
                Key::Char(c.to_ascii_lowercase())
            } else {
                Key::Char(c)
            }
        }
        _ => match name.to_ascii_lowercase().as_str() {
            "esc" | "escape" => Key::Esc,
            "cr" | "enter" | "return" => Key::Enter,
            "tab" => Key::Tab,
            "bs" | "backspace" => Key::Backspace,
            "space" => Key::Space,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "home" => Key::Home,
            "end" => Key::End,
            "lt" => Key::Char('<'),
            f if f.starts_with('f') => Key::F(f[1..].parse().ok().filter(|n| (1..=20).contains(n))?),
            _ => return None,
        },
    };
    if g.is_empty() {
        return None;
    }
    Some(KeyPress { key, mods })
}

/// An AppKit key-down as a key press: `key_code` is `NSEvent.keyCode`, `chars` its
/// `characters` and `chars_ignoring` its `charactersIgnoringModifiers`. None for keys Quire
/// has no name for (bare modifiers, dead keys).
pub fn from_mac(key_code: u16, chars: &str, chars_ignoring: &str, mods: Mods) -> Option<KeyPress> {
    let named = match key_code {
        53 => Some(Key::Esc),
        36 | 76 => Some(Key::Enter),
        48 => Some(Key::Tab),
        51 => Some(Key::Backspace),
        49 => Some(Key::Space),
        126 => Some(Key::Up),
        125 => Some(Key::Down),
        123 => Some(Key::Left),
        124 => Some(Key::Right),
        116 => Some(Key::PageUp),
        121 => Some(Key::PageDown),
        115 => Some(Key::Home),
        119 => Some(Key::End),
        122 => Some(Key::F(1)),
        120 => Some(Key::F(2)),
        99 => Some(Key::F(3)),
        118 => Some(Key::F(4)),
        96 => Some(Key::F(5)),
        97 => Some(Key::F(6)),
        98 => Some(Key::F(7)),
        100 => Some(Key::F(8)),
        101 => Some(Key::F(9)),
        109 => Some(Key::F(10)),
        103 => Some(Key::F(11)),
        111 => Some(Key::F(12)),
        _ => None,
    };
    if let Some(key) = named {
        return Some(KeyPress { key, mods });
    }
    // With Control, Command or Option, `characters` is a control code or an Option glyph;
    // the binding names the plain key.
    let modified = mods.ctrl || mods.cmd || mods.alt;
    let source = if modified { chars_ignoring } else { chars };
    let mut it = source.chars();
    let (Some(c), None) = (it.next(), it.next()) else { return None };
    // AppKit puts arrows and function keys in the private use area U+F700..U+F8FF.
    if c.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&c) {
        return None;
    }
    let c = if modified && c.is_ascii_alphabetic() { c.to_ascii_lowercase() } else { c };
    Some(KeyPress { key: Key::Char(c), mods: Mods { shift: false, ..mods } })
}

#[cfg(test)]
mod tests;

/// Keymap modes, written `[normal]` and so on in `map` lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mode {
    Normal,
    Fullscreen,
    Presentation,
    Index,
    Visual,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Normal, Mode::Fullscreen, Mode::Presentation, Mode::Index, Mode::Visual];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Fullscreen => "fullscreen",
            Mode::Presentation => "presentation",
            Mode::Index => "index",
            Mode::Visual => "visual",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.name() == s)
    }
}
