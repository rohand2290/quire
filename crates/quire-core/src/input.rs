//! The `:` inputbar: line editing, running the line, and Tab completion.

use quire_input::{Key, KeyPress};

use crate::app::CompletionRow;
use crate::commands::COMMANDS;
use crate::{App, Effect, Mode};

/// The inputbar's text starts with a one-character prompt (`:`) that editing never removes.
#[derive(Clone, Debug, Default)]
pub(crate) struct InputLine {
    pub text: String,
    /// In characters.
    pub cursor: usize,
    pub completion: Option<Completion>,
}

#[derive(Clone, Debug)]
pub(crate) struct Completion {
    pub rows: Vec<CompletionRow>,
    pub selected: Option<usize>,
    /// The text before the word being completed.
    base: String,
}

impl InputLine {
    pub fn set(&mut self, text: &str) {
        self.text = text.to_string();
        self.cursor = text.chars().count();
        self.completion = None;
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(b, _)| b)
    }

    fn insert(&mut self, c: char) {
        let at = self.byte(self.cursor);
        self.text.insert(at, c);
        self.cursor += 1;
    }

    /// Delete the character before the cursor. False when only the prompt is left.
    fn backspace(&mut self) -> bool {
        if self.len() <= 1 {
            return false;
        }
        if self.cursor > 1 {
            let at = self.byte(self.cursor - 1);
            self.text.remove(at);
            self.cursor -= 1;
        }
        true
    }

    /// Delete from `from` (chars) to the cursor.
    fn delete_back_to(&mut self, from: usize) {
        let (a, b) = (self.byte(from), self.byte(self.cursor));
        self.text.replace_range(a..b, "");
        self.cursor = from;
    }

    /// Start of the word before the cursor (Ctrl-W).
    fn word_start(&self) -> usize {
        let chars: Vec<char> = self.text.chars().take(self.cursor).collect();
        let mut i = chars.len();
        while i > 1 && chars[i - 1] == ' ' {
            i -= 1;
        }
        while i > 1 && chars[i - 1] != ' ' {
            i -= 1;
        }
        i
    }
}

impl App {
    pub(crate) fn input_key(&mut self, k: KeyPress, fx: &mut Vec<Effect>) -> Result<(), String> {
        let m = k.mods;
        let plain = !m.ctrl && !m.cmd && !m.alt;
        let len = self.input.len();
        let edited = match k.key {
            Key::Esc => {
                self.close_input();
                return Ok(());
            }
            Key::Enter => {
                let prompt = self.input.text.chars().next();
                let line: String = self.input.text.chars().skip(1).collect();
                self.close_input();
                if let Some(p @ ('/' | '?')) = prompt {
                    fx.extend(self.start_search(&line, p == '?'));
                    return Ok(());
                }
                return self.run_line(&line, fx);
            }
            Key::Tab => {
                self.complete(if m.shift { -1 } else { 1 });
                return Ok(());
            }
            Key::Backspace => {
                if !self.input.backspace() {
                    self.close_input();
                    return Ok(());
                }
                true
            }
            Key::Left => {
                self.input.cursor = self.input.cursor.saturating_sub(1).max(1);
                false
            }
            Key::Right => {
                self.input.cursor = (self.input.cursor + 1).min(len);
                false
            }
            Key::Home => {
                self.input.cursor = 1;
                false
            }
            Key::End => {
                self.input.cursor = len;
                false
            }
            Key::Char('a') if m.ctrl => {
                self.input.cursor = 1;
                false
            }
            Key::Char('e') if m.ctrl => {
                self.input.cursor = len;
                false
            }
            Key::Char('u') if m.ctrl => {
                self.input.delete_back_to(1);
                true
            }
            Key::Char('w') if m.ctrl => {
                let from = self.input.word_start();
                self.input.delete_back_to(from);
                true
            }
            Key::Space if plain => {
                self.input.insert(' ');
                true
            }
            Key::Char(c) if plain => {
                self.input.insert(c);
                true
            }
            _ => false,
        };
        if edited {
            self.input.completion = None;
        }
        Ok(())
    }

    fn close_input(&mut self) {
        self.mode = Mode::Normal;
        self.input = InputLine::default();
    }

    /// Run a typed line: `zoom 200`, `set scroll-step 60`, `open "~/a b.pdf"`.
    fn run_line(&mut self, line: &str, fx: &mut Vec<Effect>) -> Result<(), String> {
        let words = quire_config::tokenize(line);
        let Some((cmd, args)) = words.split_first() else { return Ok(()) };
        self.run(cmd, args, None, fx)
    }

    /// Tab (`step` 1) or Shift-Tab (-1): open the completion list for the word before the
    /// cursor, or move through an open one. The selected row replaces the word.
    fn complete(&mut self, step: isize) {
        if let Some(c) = &mut self.input.completion {
            let n = c.rows.len() as isize;
            let next = c.selected.map_or(0, |s| (s as isize + step).rem_euclid(n)) as usize;
            c.selected = Some(next);
            let text = format!("{}{}", c.base, c.rows[next].0);
            self.input.text = text;
            self.input.cursor = self.input.len();
            return;
        }
        let before: String = self.input.text.chars().take(self.input.cursor).collect();
        let line = &before[1..];
        let (base_len, rows): (usize, Vec<CompletionRow>) = match line.split_once(' ') {
            None => (
                1,
                COMMANDS
                    .iter()
                    .filter(|(n, _, _)| n.starts_with(line))
                    .map(|(n, _, help)| (n.to_string(), help.to_string()))
                    .collect(),
            ),
            Some(("set", word)) if !word.contains(' ') => (
                before.len() - word.len(),
                quire_config::OPTIONS
                    .iter()
                    .filter(|o| o.name.starts_with(word))
                    .map(|o| {
                        let value = self.config.get(o.name).map(|v| v.to_string()).unwrap_or_default();
                        (o.name.to_string(), value)
                    })
                    .collect(),
            ),
            Some(("theme", word)) if !word.contains(' ') => (
                before.len() - word.len(),
                quire_config::THEMES
                    .iter()
                    .filter(|t| t.0.starts_with(word))
                    .map(|t| (t.0.to_string(), String::new()))
                    .collect(),
            ),
            _ => return,
        };
        if rows.is_empty() {
            return;
        }
        let base = before[..base_len].to_string();
        self.input.text = format!("{base}{}", rows[0].0);
        self.input.cursor = self.input.len();
        self.input.completion = Some(Completion { rows, selected: Some(0), base });
    }
}
