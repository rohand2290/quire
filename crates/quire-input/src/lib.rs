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
        let _ = f;
        todo!()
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

#[derive(Default, Clone, Debug)]
struct Node {
    binding: Option<Binding>,
    next: HashMap<KeyPress, Node>,
}

#[derive(Default, Clone, Debug)]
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
        let _ = (keys, b);
    }

    /// Remove the binding on exactly this sequence; prune nodes left empty.
    pub fn unbind(&mut self, keys: &[KeyPress]) {
        let _ = keys;
    }

    /// Does any binding start with this key? (Lets Cmd-shortcuts fall through to the menu.)
    pub fn starts_with(&self, k: &KeyPress) -> bool {
        let _ = k;
        false
    }

    /// Every binding as (keys, binding), sorted by keys' text, for `:help`.
    pub fn list(&self) -> Vec<(String, Binding)> {
        Vec::new()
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
        let _ = (map, k);
        Lookup::Unbound
    }

    /// The pending prefix timed out: fire its own binding if it has one, then reset.
    pub fn timeout(&mut self, map: &Keymap) -> Option<Lookup> {
        let _ = map;
        None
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
        String::new()
    }
}

/// Parse "gg", "<C-d>", "<S-Space>", "<D-r>", "<A-x>", "<Tab>", "<CR>", "<Esc>" into presses.
pub fn parse_keys(s: &str) -> Result<Vec<KeyPress>, String> {
    let _ = s;
    Err("not implemented".into())
}

#[cfg(test)]
mod tests;
